//
// RustBoard Virtual Audio - PortCls WaveRT kernel driver (original implementation)
//
// One adapter exposes:
//   - Render endpoint  "RustBoard Virtual Output"  (WaveRT render stream)
//   - Capture endpoint "RustBoard Input Device"    (WaveRT capture stream)
//   - Two minimal topology filters to satisfy the KS graph.
//
// Audio played into the render stream is copied by a high resolution timer
// callback into a shared ring buffer; the capture stream reads that ring buffer
// (or silence when empty). Both endpoints use 48 kHz / 16-bit / stereo PCM.
//

#pragma once

#include <portcls.h>
#include <ks.h>
#include <ksmedia.h>

#define RB_TAG              'BbsR'
#define RB_SAMPLE_RATE      48000
#define RB_CHANNELS         2
#define RB_BITS             16
#define RB_BLOCK_ALIGN      4
#define RB_BYTES_PER_SEC    (RB_SAMPLE_RATE * RB_BLOCK_ALIGN)
#define RB_BLOCKS_PER_SEC   (RB_BYTES_PER_SEC / RB_BLOCK_ALIGN)
#define RB_RING_BYTES       65536
#define RB_TIMER_PERIOD_100NS 10000LL   // 1 ms
#define RB_MAX_SUBDEVICES   4

// Pin indices.
#define RB_RENDER_PIN_HOST   0
#define RB_RENDER_PIN_BRIDGE 1
#define RB_CAPTURE_PIN_BRIDGE 0
#define RB_CAPTURE_PIN_HOST  1
#define RB_TOPO_PIN_IN       0
#define RB_TOPO_PIN_OUT      1

// Subdevice reference strings (must match the INF AddInterface reference strings).
#define RB_NAME_RENDER       L"RustBoardRender"
#define RB_NAME_TOPO_RENDER  L"RustBoardTopoRender"
#define RB_NAME_CAPTURE      L"RustBoardCapture"
#define RB_NAME_TOPO_CAPTURE L"RustBoardTopoCapture"

// {6F2C5B1A-7E44-4D2B-9C2F-3A1D8B6E5C40}
DEFINE_GUID(IID_IRustBoardLink,
    0x6f2c5b1a, 0x7e44, 0x4d2b, 0x9c, 0x2f, 0x3a, 0x1d, 0x8b, 0x6e, 0x5c, 0x40);

// Internal interface between the adapter (ring buffer owner) and miniports.
class IRustBoardLink : public IUnknown
{
public:
    virtual void LoopbackWrite(_In_reads_bytes_(Bytes) const BYTE* Data, _In_ ULONG Bytes) = 0;
    virtual void LoopbackRead(_Out_writes_bytes_(Bytes) BYTE* Data, _In_ ULONG Bytes) = 0;
    virtual void LoopbackFlushRead() = 0;
};

// Kernel C++ allocation support.
void* __cdecl operator new(size_t Size, POOL_FLAGS Flags, ULONG Tag);
void __cdecl operator delete(void* Ptr);
void __cdecl operator delete(void* Ptr, size_t Size);
void __cdecl operator delete(void* Ptr, POOL_FLAGS Flags, ULONG Tag);

// Filter descriptors exported from the table section below.
extern const PCFILTER_DESCRIPTOR g_RenderWaveDesc;
extern const PCFILTER_DESCRIPTOR g_CaptureWaveDesc;
extern const PCFILTER_DESCRIPTOR g_RenderTopoDesc;
extern const PCFILTER_DESCRIPTOR g_CaptureTopoDesc;

inline bool RbIsSupportedFormat(_In_opt_ PKSDATAFORMAT Format)
{
    if (Format == NULL || Format->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEX))
    {
        return false;
    }
    if (!IsEqualGUID(Format->MajorFormat, KSDATAFORMAT_TYPE_AUDIO) ||
        !IsEqualGUID(Format->SubFormat, KSDATAFORMAT_SUBTYPE_PCM) ||
        !IsEqualGUID(Format->Specifier, KSDATAFORMAT_SPECIFIER_WAVEFORMATEX))
    {
        return false;
    }

    const WAVEFORMATEX* wf = reinterpret_cast<const WAVEFORMATEX*>(Format + 1);
    if (wf->wFormatTag == WAVE_FORMAT_EXTENSIBLE)
    {
        if (Format->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE))
        {
            return false;
        }
        const WAVEFORMATEXTENSIBLE* we = reinterpret_cast<const WAVEFORMATEXTENSIBLE*>(Format + 1);
        if (!IsEqualGUID(we->SubFormat, KSDATAFORMAT_SUBTYPE_PCM))
        {
            return false;
        }
    }
    else if (wf->wFormatTag != WAVE_FORMAT_PCM)
    {
        return false;
    }

    return wf->nChannels == RB_CHANNELS &&
           wf->nSamplesPerSec == RB_SAMPLE_RATE &&
           wf->wBitsPerSample == RB_BITS &&
           wf->nBlockAlign == RB_BLOCK_ALIGN;
}

// ---------------------------------------------------------------------------
// Adapter object: owns the loopback ring and registers the four subdevices.
// ---------------------------------------------------------------------------
class CAdapter : public IAdapterPowerManagement, public IRustBoardLink
{
public:
    CAdapter();
    ~CAdapter();

    // IUnknown (shared by both interface bases).
    STDMETHODIMP_(NTSTATUS) QueryInterface(REFIID Riid, PVOID* Out) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    // IAdapterPowerManagement
    STDMETHODIMP_(void) PowerChangeState(POWER_STATE NewState) override;
    STDMETHODIMP_(NTSTATUS) QueryPowerChangeState(POWER_STATE NewStateQuery) override;
    STDMETHODIMP_(NTSTATUS) QueryDeviceCapabilities(PDEVICE_CAPABILITIES PowerDeviceCaps) override;

    // IRustBoardLink
    void LoopbackWrite(_In_reads_bytes_(Bytes) const BYTE* Data, _In_ ULONG Bytes) override;
    void LoopbackRead(_Out_writes_bytes_(Bytes) BYTE* Data, _In_ ULONG Bytes) override;
    void LoopbackFlushRead() override;

    NTSTATUS Start(_In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp, _In_ PRESOURCELIST ResourceList);

private:
    void ReleasePorts();
    NTSTATUS InstallWave(_In_ BOOLEAN Capture, _In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp,
                         _In_ PRESOURCELIST ResourceList, _Out_ PUNKNOWN* Port);
    NTSTATUS InstallTopology(_In_ BOOLEAN Capture, _In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp,
                             _In_ PRESOURCELIST ResourceList, _Out_ PUNKNOWN* Port);

    LONG                m_Ref;
    PDEVICE_OBJECT      m_DeviceObject;
    PUNKNOWN            m_RenderWave;
    PUNKNOWN            m_RenderTopo;
    PUNKNOWN            m_CaptureWave;
    PUNKNOWN            m_CaptureTopo;
    BOOLEAN             m_PowerRegistered;

    KSPIN_LOCK          m_RingLock;
    BYTE*               m_Ring;
    ULONG               m_RingSize;
    ULONGLONG           m_RingWritten;
    ULONGLONG           m_RingRead;
};

// ---------------------------------------------------------------------------
// WaveRT miniport (one instance for render, one for capture).
// ---------------------------------------------------------------------------
class CMiniportWaveRT : public IMiniportWaveRT
{
public:
    CMiniportWaveRT(_In_ BOOLEAN Capture);
    ~CMiniportWaveRT();

    STDMETHODIMP_(NTSTATUS) QueryInterface(REFIID Riid, PVOID* Out) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    STDMETHODIMP_(NTSTATUS) GetDescription(_Out_ PPCFILTER_DESCRIPTOR* Description) override;
    STDMETHODIMP_(NTSTATUS) DataRangeIntersection(
        _In_ ULONG PinId, _In_ PKSDATARANGE DataRange, _In_ PKSDATARANGE MatchingDataRange,
        _In_ ULONG OutputBufferLength, _Out_writes_bytes_to_opt_(OutputBufferLength, *ResultantFormatLength) PVOID ResultantFormat,
        _Out_ PULONG ResultantFormatLength) override;

    STDMETHODIMP_(NTSTATUS) Init(
        _In_ PUNKNOWN UnknownAdapter, _In_ PRESOURCELIST ResourceList, _In_ PPORTWAVERT Port) override;
    STDMETHODIMP_(NTSTATUS) NewStream(
        _Out_ PMINIPORTWAVERTSTREAM* Stream, _In_ PPORTWAVERTSTREAM PortStream,
        _In_ ULONG Pin, _In_ BOOLEAN Capture, _In_ PKSDATAFORMAT DataFormat) override;
    STDMETHODIMP_(NTSTATUS) GetDeviceDescription(_Out_ PDEVICE_DESCRIPTION DeviceDescription) override;

private:
    LONG                        m_Ref;
    BOOLEAN                     m_Capture;
    IRustBoardLink*             m_Link;
    const PCFILTER_DESCRIPTOR*  m_Desc;
};

// ---------------------------------------------------------------------------
// WaveRT stream: position tracking + timer driven loopback pump.
// ---------------------------------------------------------------------------
class CMiniportWaveRTStream : public IMiniportWaveRTStream
{
public:
    CMiniportWaveRTStream(
        _In_ IRustBoardLink* Link, _In_ PPORTWAVERTSTREAM PortStream,
        _In_ BOOLEAN Capture, _In_ PKSDATAFORMAT Format);
    ~CMiniportWaveRTStream();

    STDMETHODIMP_(NTSTATUS) QueryInterface(REFIID Riid, PVOID* Out) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    STDMETHODIMP_(NTSTATUS) SetFormat(_In_ PKSDATAFORMAT DataFormat) override;
    STDMETHODIMP_(NTSTATUS) SetState(_In_ KSSTATE State) override;
    STDMETHODIMP_(NTSTATUS) GetPosition(_Out_ PKSAUDIO_POSITION Position) override;
    STDMETHODIMP_(NTSTATUS) AllocateAudioBuffer(
        _In_ ULONG RequestedSize, _Out_ PMDL* AudioBufferMdl, _Out_ ULONG* ActualSize,
        _Out_ ULONG* OffsetFromFirstPage, _Out_ MEMORY_CACHING_TYPE* CacheType) override;
    STDMETHODIMP_(VOID) FreeAudioBuffer(_In_opt_ PMDL AudioBufferMdl, _In_ ULONG BufferSize) override;
    STDMETHODIMP_(VOID) GetHWLatency(_Out_ KSRTAUDIO_HWLATENCY* hwLatency) override;
    STDMETHODIMP_(NTSTATUS) GetPositionRegister(_Out_ KSRTAUDIO_HWREGISTER* Register) override;
    STDMETHODIMP_(NTSTATUS) GetClockRegister(_Out_ KSRTAUDIO_HWREGISTER* Register) override;

    bool IsValid() const { return m_Timer != NULL; }

private:
    static VOID TimerCallback(_In_ PEX_TIMER Timer, _In_opt_ PVOID Context);
    void OnTimer();
    ULONGLONG TotalBytesAt(_In_ ULONGLONG NowQpc) const;
    void PumpLocked(_In_ ULONGLONG NowQpc);

    LONG                m_Ref;
    IRustBoardLink*     m_Link;
    PPORTWAVERTSTREAM   m_PortStream;
    BOOLEAN             m_Capture;

    ULONGLONG           m_QpcFreq;
    KSPIN_LOCK          m_Lock;
    KSSTATE             m_State;
    PMDL                m_Mdl;
    BYTE*               m_Buffer;
    ULONG               m_BufferSize;
    PEX_TIMER           m_Timer;
    ULONGLONG           m_BaseBytes;
    ULONGLONG           m_AnchorQpc;
    ULONGLONG           m_PumpedBytes;
};

// ---------------------------------------------------------------------------
// Topology miniport (static pass-through filter with two pins).
// ---------------------------------------------------------------------------
class CMiniportTopology : public IMiniportTopology
{
public:
    CMiniportTopology(_In_ BOOLEAN Capture);
    ~CMiniportTopology();

    STDMETHODIMP_(NTSTATUS) QueryInterface(REFIID Riid, PVOID* Out) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    STDMETHODIMP_(NTSTATUS) GetDescription(_Out_ PPCFILTER_DESCRIPTOR* Description) override;
    STDMETHODIMP_(NTSTATUS) DataRangeIntersection(
        _In_ ULONG PinId, _In_ PKSDATARANGE DataRange, _In_ PKSDATARANGE MatchingDataRange,
        _In_ ULONG OutputBufferLength, _Out_writes_bytes_to_opt_(OutputBufferLength, *ResultantFormatLength) PVOID ResultantFormat,
        _Out_ PULONG ResultantFormatLength) override;

    STDMETHODIMP_(NTSTATUS) Init(
        _In_ PUNKNOWN UnknownAdapter, _In_ PRESOURCELIST ResourceList, _In_ PPORTTOPOLOGY Port) override;

private:
    LONG                        m_Ref;
    const PCFILTER_DESCRIPTOR*  m_Desc;
};
