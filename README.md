# RustBoard

Soundboard desktop native untuk Windows, ditulis dengan Rust (egui/eframe + rodio/cpal).
Semua berjalan lokal di komputer: tidak ada akun, server, telemetry, pengecekan update, atau request jaringan saat runtime.

## Fitur

- Soundboard grid responsif: klik kartu untuk memutar (bisa layer suara yang sama), klik kanan untuk menu (Play, Stop, Edit, Favorite, Loop, Move earlier/later, Remove).
- Tambah sound lewat dialog file (bisa banyak file sekaligus), rename, ganti warna, kategori, volume per-sound, loop, favorite, reorder (drag & drop atau Move earlier/later).
- Pencarian, filter All / Favorites / kategori, kategori bawaan (Meme, Gaming, Horror, Anime, Music, Custom) yang bisa ditambah, diubah nama, dan dihapus.
- Import duplikat terdeteksi dan dijelaskan. File yang hilang tidak membuat aplikasi crash dan entri di config tidak dihapus. Menghapus sound tidak pernah menghapus file audio asli.
- Multi-playback dengan batas default 16 (bisa diubah 1-64), notifikasi saat batas tercapai, indikator jumlah aktif, Stop All, master volume, Pause/Resume.
- Global hotkey per sound: assign, ubah, hapus, deteksi konflik di dalam RustBoard, laporan kegagalan registrasi dari Windows. Tetap bekerja saat jendela di-minimize atau tidak fokus.
- Output device: daftar perangkat, pilih device, fallback ke system default dengan pesan bila device tidak tersedia/terputus.
- **Microphone passthrough (monitoring manual)**: pilih mikrofon di Settings, lalu centang **Monitor microphone** secara manual untuk mencampur suara mikrofon + soundboard ke Output device. Memilih mikrofon saja tidak pernah langsung memantulkan suara.
- **Set up for Discord / Roblox**: satu tombol di Settings > Audio yang mengarahkan Output ke virtual audio device yang terpasang (prioritas: Voicemeeter Input, CABLE Input, AUX, VAIO3, lalu input Voicemeeter lain), memilih mikrofon fisik bila belum ada (tidak pernah memilih endpoint virtual seperti Voicemeeter Out/CABLE Output agar tidak feedback), dan menampilkan nama mikrofon virtual yang harus dipilih di aplikasi lain (dengan tombol **Copy name**). Bila tidak ada virtual audio device terpasang, Settings menjelaskan bahwa RustBoard tidak bisa membuat perangkat mikrofon Windows tanpa driver dan menyarankan memasang Voicemeeter atau VB-CABLE.
- Tema Dark / Midnight, pengaturan konfirmasi hapus, kartu compact, lokasi config, dan reset settings dengan konfirmasi.

### Memakai di Discord / Roblox (mode "input device")

RustBoard tidak memasang driver audio virtual sendiri; ia memakai virtual audio device yang sudah terpasang di Windows (di mesin uji: Voicemeeter, yang harus berjalan). Inilah cara Voicemeeter sendiri bisa dipakai di Roblox/Discord: driver virtualnya menjadi perangkat mikrofon bagi aplikasi lain, dan RustBoard mengirim audionya ke driver itu.

1. Pastikan Voicemeeter (atau VB-CABLE) terpasang dan sedang berjalan.
2. Di RustBoard: **Settings > Audio > Use in Discord, Roblox or other apps**, klik **Set up for Discord / Roblox**. RustBoard otomatis memilih Output `Voicemeeter Input (VB-Audio Voicemeeter VAIO)` (atau virtual device lain yang terpasang) dan memilih mikrofon fisik bila belum ada. Bila ingin memilih manual, gunakan dropdown **Output device**.
3. Bila muncul tulisan hijau **"Ready. In Discord/Roblox choose ... as the microphone"**, itulah perangkat yang harus dipilih di aplikasi lain. Untuk Roblox, jadikan perangkat tersebut **Default Device** di Windows Sound settings > Recording (Roblox memakai default recording device Windows).
4. Jika ingin mikrofon ikut terkirim, centang **Monitor microphone (mix it into the Output device)** secara manual. Indikator **Mic level** akan bergerak saat kamu bicara. Di Voicemeeter pastikan tombol **B1** aktif pada strip `Voicemeeter Input` (dan **A1** bila ingin ikut mendengar lewat headphone/speaker yang terhubung ke A1).
5. Di Discord (User Settings > Voice & Video > Input Device) pilih mikrofon virtual tersebut, mis. `Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)`.

Catatan:
- RustBoard tidak bisa menambah perangkat input baru atas namanya sendiri tanpa driver audio virtual; yang muncul di daftar Discord/Roblox adalah nama perangkat virtual dari driver tersebut. Sebagai trik kosmetik, perangkat rekaman itu bisa di-rename di Windows Sound settings > Recording (Properties) menjadi "RustBoard" agar tampil dengan nama tersebut di aplikasi lain (belum diverifikasi di Discord/Roblox).
- Jika Output masih speaker/headphone fisik, tombol Set up tampil untuk mengarahkannya ke virtual device; menyalakan monitoring saat Output fisik akan memantulkan mikrofon ke speaker/headphone dan bisa menyebabkan feedback (Settings memberi peringatan).
- Master volume, Pause, dan Stop All hanya memengaruhi suara soundboard; jalur mikrofon (passthrough) tidak ikut dikecilkan atau dihentikan.
- Pilihan mikrofon tetap tersimpan saat monitoring dimatikan. Monitoring dimatikan otomatis (dan pengaturan dikembalikan ke off) bila device input tidak tersedia, gagal dibuka, atau dicabut, disertai pesan di Settings.

## Format audio

WAV, MP3, OGG (Vorbis), FLAC. Format ditentukan oleh decoder rodio/symphonia yang diaktifkan di `Cargo.toml`; file tidak didukung/rusak ditolak dengan pesan dan tidak pernah membuat aplikasi crash. File di-stream dari path aslinya (tidak disalin).

## Prasyarat build (hanya untuk developer)

- Windows 10/11 x64.
- Rust toolchain GNU: target `x86_64-pc-windows-gnu` (mis. lewat `rustup`), versi yang dipakai saat pengembangan: rustc/cargo 1.100.1.
- MSYS2 UCRT64 (GCC MinGW-w64, diuji gcc 16.2.0) untuk linker; letakkan `C:\msys64\ucrt64\bin` di `PATH` saat build.
- Koneksi internet hanya dibutuhkan saat pertama kali Cargo mengunduh dependency. Build berikutnya bisa memakai `--offline` bila cache Cargo sudah lengkap.

Pengguna akhir **tidak perlu** Rust, Cargo, MSYS2, GCC, MSVC, atau Visual Studio.

## Build dan jalankan

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\msys64\ucrt64\bin;$env:Path"
cargo run --release --target x86_64-pc-windows-gnu
```

Build rilis:

```powershell
cargo build --release --offline --target x86_64-pc-windows-gnu
```

Artefak: `target/x86_64-pc-windows-gnu/release/RustBoard.exe`.

Pemeriksaan mutu:

```powershell
cargo fmt --all -- --check
cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-gnu -- -D warnings
cargo test --offline --target x86_64-pc-windows-gnu
```

Tes runtime audio (membuka hardware audio nyata, butuh output device; opsional arahkan `RB_TEST_AUDIO_DIR` ke folder berisi `beep.wav`, `bruh.mp3`, `ghost.ogg`, `lofi.flac`):

```powershell
$env:RB_TEST_AUDIO_DIR = 'D:\path\ke\audio'
cargo test --offline --target x86_64-pc-windows-gnu --test audio_engine_runtime -- --ignored --nocapture --test-threads=1
```

## Distribusi portable satu file

- Cukup salin `RustBoard.exe` (tidak ada DLL pihak ketiga di sebelahnya; runtime GNU di-link statis).
- Ini executable portable, bukan installer. Tidak ada entri registry atau service. Shortcut boleh dibuat manual oleh pengguna.
- Config tidak disimpan di folder exe, jadi memindahkan/mengganti `RustBoard.exe` tidak menghapus settings.

## Lokasi data

- Config: `%APPDATA%\RustBoard\config\config.json` (ditulis atomik, JSON berversi).
- Config rusak/tidak terbaca dicadangkan menjadi `config.damaged-*.json` lalu aplikasi mulai dengan konfigurasi bersih; config dari versi lebih baru yang tidak dikenal tidak ditimpa (mode aman).
- File audio tetap di lokasi aslinya.

## Pilihan dependency

- `eframe` / `egui` 0.31.1 (backend glow, font bawaan): UI native tanpa aset CDN.
- `rodio` 0.20.1 (fitur wav, mp3, vorbis, flac, cpal-shared-stdcxx) + `cpal` 0.15.3: playback, mixing, enumerasi output dan input device (WASAPI).
- `global-hotkey` 0.6.4: registrasi hotkey global Windows.
- `rfd` 0.15.4: dialog file native.
- `directories` 6.0.0: path config per pengguna.
- `serde` / `serde_json`: penyimpanan JSON lokal.
- `thiserror` 2.0: error type.

## Struktur singkat

- `src/main.rs`, `src/app.rs`: entry point dan state aplikasi/event loop.
- `src/ui/`: sidebar, bottom controls, soundboard grid, kategori, editor suara, settings/about.
- `src/audio/`: worker thread audio (`engine.rs`), device output/input (`device.rs`), microphone passthrough (`mic.rs`), pesan `Command`/`EngineEvent`.
- `src/hotkeys/`: manajer hotkey global.
- `src/storage/`: load/save config JSON.
- `src/models/`: sound, kategori, settings.
- `tests/audio_engine_runtime.rs`: tes runtime hardware (di-ignore secara default).

## Status verifikasi

Diverifikasi di mesin pengembangan (Windows 10 x64 build 19045, target `x86_64-pc-windows-gnu`):

- `cargo fmt --all -- --check`: lulus.
- `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-gnu -- -D warnings`: lulus.
- `cargo test --offline --target x86_64-pc-windows-gnu`: 31 unit test lulus (termasuk pemilihan virtual output berprioritas dan pemilihan mikrofon fisik yang tidak pernah mengambil endpoint virtual), 8 tes runtime hardware di-ignore secara default.
- Tes runtime hardware (`--ignored`): 8 lulus — playback WAV/MP3/OGG/FLAC nyata, durasi probe (1200/600/2500/3000 ms), file rusak/hilang ditolak dengan pesan, batas 16 playback + naik batas + Stop All, loop, pause/resume, stop saat pause, enumerasi & ganti semua output device + fallback; mikrofon: memilih mikrofon tanpa centang monitoring tidak menangkap apa pun (tidak ada InputChanged/InputLevel), semua input device bisa dibuka atau ditolak dengan pesan, level meter dilaporkan, passthrough dibangun ulang saat output diganti, mematikan monitoring menghentikan capture tanpa menghapus pilihan mikrofon, menyalakan ulang berfungsi, startup dengan monitoring on/off berperilaku benar, dan device tidak dikenal ditolak; serta rantai Voicemeeter: nada yang diputar ke `Voicemeeter Input (VB-Audio Voicemeeter VAIO)` tertangkap di endpoint rekaman `Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)` dengan peak 0.2502 saat Voicemeeter Pro berjalan.
- PE import `RustBoard.exe` (objdump): hanya DLL sistem Windows (advapi32, bcryptprimitives, combase, dwmapi, gdi32, imm32, kernel32, ntdll, ole32, oleaut32, opengl32, shell32, shlwapi, user32, uxtheme, api-ms-win-core-synch-l1-2-0, api-ms-win-crt-*). Tidak ada `libgcc`, `libstdc++`, `libwinpthread`, atau DLL pihak ketiga.
- Salinan `RustBoard.exe` saja di folder bersih berhasil dijalankan. Halaman Settings dengan config lama (`input_device` tanpa `mic_passthrough`) tampil dengan checkbox **Monitor microphone** tidak tercentang, status "Microphone monitoring: off", dan bagian **Use in Discord, Roblox or other apps** berisi tombol **Set up for Discord / Roblox**. Setelah tombol diklik (diuji pada build rilis dengan Voicemeeter Pro berjalan): Output berpindah ke `Voicemeeter Input (VB-Audio Voicemeeter VAIO)`, pilihan mikrofon `Microphone (YU7)` tidak berubah, monitoring tetap off, muncul toast berisi nama endpoint tujuan dan teks hijau **"Ready. In Discord/Roblox choose \"Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)\" as the microphone."** dengan tombol **Copy name**; config tersimpan dengan `"output_device":"Voicemeeter Input (VB-Audio Voicemeeter VAIO)"` dan `"mic_passthrough":false`.

### Belum teruji / batasan yang diketahui

- **RustBoard tidak membuat driver audio virtual sendiri.** Windows hanya menampilkan perangkat mikrofon dari driver audio (nyata atau virtual). Agar muncul di Discord/Roblox, gunakan virtual audio device yang sudah terpasang seperti Voicemeeter atau VB-CABLE: Output RustBoard diarahkan ke `Voicemeeter Input`/`CABLE Input`, lalu di Discord/Roblox pilih `Voicemeeter Out B1`/`CABLE Output`. Tanpa itu, Discord/Roblox tidak akan pernah melihat "RustBoard" sebagai mikrofon.
- **Deteksi mikrofon virtual di dalam UI Discord/Roblox belum diverifikasi langsung oleh pengembang.** Yang sudah diverifikasi di mesin uji: audio dari RustBoard ke Voicemeeter Input tertangkap di endpoint rekaman Voicemeeter Out B1 (Voicemeeter Pro berjalan), dan tombol Set up mengarahkan Output ke Voicemeeter Input di aplikasi nyata. Roblox memakai default recording device Windows; mengubah default device tidak dilakukan otomatis oleh RustBoard.
- **Kualitas audio campuran mikrofon belum diverifikasi secara akustik** (level input `Microphone (YU7)` yang terbaca 0 pada saat pengujian bisa karena mikrofonnya senyap/muted; `Microphone Array (Realtek)` menunjukkan noise kecil). Yang sudah diuji: device input terbuka dan menghasilkan level, logika resampling/interpolasi di unit test, rebuild saat output diganti, dan rantai output virtual ke endpoint rekaman.
- **Windows 11 x64 belum diuji.** Kompatibilitas diklaim hanya untuk Windows 10 x64 yang dipakai pengujian.
- Hanya sample format input `F32`, `I16`, `U16` yang ditangani (format umum WASAPI); device dengan format eksotis akan ditolak dengan pesan.
- Pada Voicemeeter, tombol **B1** pada strip input yang dipakai harus aktif agar audionya sampai ke `Voicemeeter Out B1`; ini konfigurasi Voicemeeter, bukan sesuatu yang diatur RustBoard.
- Belum ada tray icon dan auto-update (sengaja tidak dibuat).
- Hotkey yang dikombinasikan dengan tombol yang di-reserve Windows/aplikasi lain bisa gagal terdaftar atau dikonsumsi; kegagalan dilaporkan di Settings.
- Volume mikrofon belum bisa diatur terpisah (mengikuti volume input di Windows).

## Berkas uji manual

Tidak ada file audio biner yang di-commit. Tes runtime membuat WAV nada sinus sendiri dan/atau memakai file dari `RB_TEST_AUDIO_DIR`.
