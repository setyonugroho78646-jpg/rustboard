//! Microphone passthrough: captures a microphone and mixes it into the soundboard's output.
//!
//! The capture callback runs on the OS audio thread and only pushes mono samples into a small
//! shared buffer. A `MicSource` (an infinite rodio `Source`) running on its own `Sink` in the
//! audio worker resamples those samples to the output stream's rate and channels. Sounds and
//! microphone audio therefore leave through the same output device, which can be a virtual
//! audio cable that other apps (Discord, Roblox, OBS, games, ...) then use as their microphone.

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::SampleFormat;
use rodio::{OutputStreamHandle, Sink, Source};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Buffer length. Large enough to absorb OS scheduling jitter, short enough to keep latency low.
const BUFFER_MS: usize = 120;

/// Shared between the capture callback (producer) and the playback `MicSource` (consumer).
#[derive(Clone)]
pub(crate) struct MicShared {
    samples: Arc<Mutex<VecDeque<f32>>>,
    capacity: usize,
    /// Bits of the loudest absolute sample since the last `take_peak` (non-negative f32 order
    /// matches integer order, so `fetch_max` is a correct peak tracker).
    peak: Arc<AtomicU32>,
}

impl MicShared {
    fn new(input_rate: u32) -> Self {
        let capacity = (input_rate as usize * BUFFER_MS / 1000).max(256);
        Self {
            samples: Arc::new(Mutex::new(VecDeque::with_capacity(capacity))),
            capacity,
            peak: Arc::new(AtomicU32::new(0)),
        }
    }

    /// Called from the capture callback with one mono sample.
    fn push(&self, sample: f32) {
        let sample = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        if let Ok(mut buffer) = self.samples.lock() {
            if buffer.len() >= self.capacity {
                buffer.pop_front();
            }
            buffer.push_back(sample);
        }
        self.peak
            .fetch_max(sample.abs().to_bits(), Ordering::Relaxed);
    }

    fn pop(&self) -> Option<f32> {
        self.samples.lock().ok()?.pop_front()
    }

    /// Peak level since the previous call, then resets the meter.
    pub(crate) fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }
}

/// Infinite source that turns buffered mono microphone samples into the output stream format.
pub(crate) struct MicSource {
    shared: MicShared,
    out_rate: u32,
    out_channels: u16,
    /// Input samples advanced per output frame (input rate / output rate).
    step: f64,
    /// Fractional interpolation position between `prev` and `next`.
    pos: f64,
    prev: f32,
    next: f32,
    current: f32,
    channel: u16,
}

impl MicSource {
    pub(crate) fn new(shared: MicShared, in_rate: u32, out_rate: u32, out_channels: u16) -> Self {
        let in_rate = in_rate.max(1);
        let out_rate = out_rate.max(1);
        let out_channels = out_channels.max(1);
        let prev = shared.pop().unwrap_or(0.0);
        let next = shared.pop().unwrap_or(0.0);
        Self {
            shared,
            out_rate,
            out_channels,
            step: f64::from(in_rate) / f64::from(out_rate),
            pos: 0.0,
            prev,
            next,
            current: 0.0,
            channel: 0,
        }
    }

    /// Computes the next interpolated mono frame. Missing input samples become silence.
    fn advance_frame(&mut self) {
        let p = self.pos as f32;
        self.current = self.prev + (self.next - self.prev) * p;
        self.pos += self.step;
        while self.pos >= 1.0 {
            self.pos -= 1.0;
            self.prev = self.next;
            self.next = self.shared.pop().unwrap_or(0.0);
        }
    }
}

impl Iterator for MicSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 {
            self.advance_frame();
        }
        let value = self.current;
        self.channel += 1;
        if self.channel >= self.out_channels {
            self.channel = 0;
        }
        Some(value)
    }
}

impl Source for MicSource {
    fn current_frame_len(&self) -> Option<usize> {
        // Infinite: passthrough runs until the user turns it off.
        None
    }

    fn channels(&self) -> u16 {
        self.out_channels
    }

    fn sample_rate(&self) -> u32 {
        self.out_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// A live microphone passthrough. Dropping it stops capture and silences the mic sink.
pub(crate) struct MicStream {
    /// Capture stream; kept alive only for as long as passthrough is active.
    _stream: cpal::Stream,
    pub(crate) shared: MicShared,
    sink: Sink,
}

impl Drop for MicStream {
    fn drop(&mut self) {
        self.sink.stop();
    }
}

/// Opens the input device and starts mixing it into `out_handle`.
/// `on_error` receives runtime errors reported by the OS audio thread.
pub(crate) fn open_mic(
    device: &cpal::Device,
    out_handle: &OutputStreamHandle,
    out_rate: u32,
    out_channels: u16,
    on_error: impl FnMut(String) + Send + 'static,
) -> Result<MicStream, String> {
    let supported = device
        .default_input_config()
        .map_err(|error| format!("could not read its format ({error})"))?;
    let sample_format = supported.sample_format();
    let in_channels = supported.channels() as usize;
    let in_rate = supported.sample_rate().0;
    let config: cpal::StreamConfig = supported.into();
    let shared = MicShared::new(in_rate);

    let stream = match sample_format {
        SampleFormat::F32 => {
            build_stream::<f32>(device, &config, shared.clone(), in_channels, on_error)?
        }
        SampleFormat::I16 => {
            build_stream::<i16>(device, &config, shared.clone(), in_channels, on_error)?
        }
        SampleFormat::U16 => {
            build_stream::<u16>(device, &config, shared.clone(), in_channels, on_error)?
        }
        other => return Err(format!("unsupported input sample format ({other})")),
    };
    stream
        .play()
        .map_err(|error| format!("could not start capture ({error})"))?;

    let sink = Sink::try_new(out_handle)
        .map_err(|error| format!("could not open the output mixer ({error})"))?;
    sink.append(MicSource::new(
        shared.clone(),
        in_rate,
        out_rate,
        out_channels,
    ));
    Ok(MicStream {
        _stream: stream,
        shared,
        sink,
    })
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: MicShared,
    in_channels: usize,
    mut on_error: impl FnMut(String) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let channels = in_channels.max(1);
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                for frame in data.chunks_exact(channels) {
                    let mono: f32 = frame
                        .iter()
                        .map(|sample| sample.to_sample::<f32>())
                        .sum::<f32>()
                        / channels as f32;
                    shared.push(mono);
                }
            },
            move |error| on_error(format!("microphone input error ({error})")),
            None,
        )
        .map_err(|error| format!("could not open the device ({error})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(source: &mut MicSource, values: usize) -> Vec<f32> {
        (0..values).map(|_| source.next().unwrap_or(0.0)).collect()
    }

    #[test]
    fn buffer_is_bounded_and_drops_oldest_samples() {
        let rate = 48_000;
        let shared = MicShared::new(rate);
        let capacity = rate as usize * BUFFER_MS / 1000;
        assert!(
            capacity >= 256,
            "test expects a buffer larger than the minimum"
        );
        let value = |i: usize| (i % 100) as f32 / 100.0;
        for i in 0..(capacity + 10) {
            shared.push(value(i));
        }
        let mut popped = Vec::new();
        while let Some(value) = shared.pop() {
            popped.push(value);
        }
        assert_eq!(popped.len(), capacity);
        // The first 10 pushed samples were dropped, so the oldest kept one is i = 10.
        assert_eq!(popped[0], value(10));
        assert_eq!(popped[capacity - 1], value(capacity + 9));
    }

    #[test]
    fn peak_tracks_loudest_sample_and_resets() {
        let shared = MicShared::new(48000);
        shared.push(0.25);
        shared.push(-0.8);
        shared.push(0.5);
        assert!((shared.take_peak() - 0.8).abs() < 1e-6);
        assert_eq!(shared.take_peak(), 0.0);

        let shared = MicShared::new(48000);
        shared.push(0.0);
        assert_eq!(shared.take_peak(), 0.0);
    }

    #[test]
    fn same_rate_stereo_passes_samples_through_duplicated() {
        let shared = MicShared::new(48000);
        for value in [0.1f32, 0.2, 0.3, 0.4] {
            shared.push(value);
        }
        let mut source = MicSource::new(shared, 48000, 48000, 2);
        let out = collect(&mut source, 8);
        // First output frame interpolates at position 0 -> x[0], then advances one input sample.
        assert!((out[0] - 0.1).abs() < 1e-6);
        assert!((out[1] - 0.1).abs() < 1e-6);
        assert!((out[2] - 0.2).abs() < 1e-6);
        assert!((out[3] - 0.2).abs() < 1e-6);
        assert!((out[4] - 0.3).abs() < 1e-6);
        assert!((out[6] - 0.4).abs() < 1e-6);
        assert!((out[7] - 0.4).abs() < 1e-6);

        // Input ran out: silence instead of a stuck value or noise.
        let more = collect(&mut source, 4);
        assert!(more.iter().all(|v| *v == 0.0));
        assert_eq!(source.current_frame_len(), None);
        assert_eq!(source.channels(), 2);
        assert_eq!(source.sample_rate(), 48000);
        assert_eq!(source.total_duration(), None);
    }

    #[test]
    fn downsampling_halves_the_frame_count_and_keeps_amplitude() {
        let shared = MicShared::new(48000);
        for _ in 0..200 {
            shared.push(0.5);
        }
        let mut source = MicSource::new(shared, 48000, 24000, 1);
        let out = collect(&mut source, 100);
        // 200 input samples at 48 kHz are 100 output frames at 24 kHz, all at the input level.
        assert!(out.iter().all(|v| (v - 0.5).abs() < 1e-6));
        let tail = collect(&mut source, 4);
        assert!(tail.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn upsampling_produces_more_frames_and_interpolates() {
        let shared = MicShared::new(24000);
        for _ in 0..10 {
            shared.push(1.0);
        }
        let mut source = MicSource::new(shared, 24000, 48000, 1);
        let out = collect(&mut source, 20);
        // 10 input samples at 24 kHz become 20 frames at 48 kHz.
        assert!(out[..18].iter().all(|v| (v - 1.0).abs() < 1e-3));
        // The last two frames ramp down to silence once the buffer runs dry.
        assert!(out[19] < 0.75 && out[19] >= 0.0);
        let tail = collect(&mut source, 6);
        assert!(tail.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn non_finite_and_out_of_range_input_is_sanitized() {
        let shared = MicShared::new(48000);
        shared.push(f32::NAN);
        shared.push(5.0);
        shared.push(-5.0);
        let mut source = MicSource::new(shared, 48000, 48000, 1);
        let out = collect(&mut source, 3);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 1.0);
        assert_eq!(out[2], -1.0);
        // 5.0 peaked at 1.0, not 5.0.
        assert!((source.shared.take_peak() - 1.0).abs() < 1e-6);
    }
}
