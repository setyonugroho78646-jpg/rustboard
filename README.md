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
- **Use as a microphone in any app**: satu tombol di Settings > Audio yang mengarahkan Output ke virtual audio device yang terpasang (prioritas: driver sendiri `RustBoard Virtual Output`, lalu Voicemeeter Input, CABLE Input, AUX, VAIO3, input Voicemeeter lain), memilih mikrofon fisik bila belum ada (tidak pernah memilih endpoint virtual seperti `RustBoard Input Device`/Voicemeeter Out/CABLE Output agar tidak feedback), dan menampilkan nama mikrofon virtual yang harus dipilih di aplikasi lain (dengan tombol **Copy name**). Untuk driver RustBoard ada tombol **Open Windows Sound settings** agar endpoint bisa dijadikan Default Device. Bila tidak ada virtual audio device terpasang, Settings menjelaskan bahwa perangkat mikrofon berasal dari driver (RustBoard Virtual Audio driver, Voicemeeter, atau VB-CABLE) dan meminta memasangnya lalu Refresh.
- Tema Dark / Midnight, pengaturan konfirmasi hapus, kartu compact, lokasi config, dan reset settings dengan konfirmasi.

### Memakai sebagai mikrofon di aplikasi apa pun (Discord, Roblox, OBS, Zoom, game, browser, dll.)

RustBoard punya driver audio virtual sendiri (source di `driver/`, dibangun di CI lewat `.github/workflows/driver-ci.yml`). Driver ini memasang satu adapter audio dengan dua endpoint:

- `RustBoard Virtual Output` (playback/render): RustBoard memutar suara soundboard (dan mikrofon bila monitoring dicentang) ke endpoint ini.
- `RustBoard Input Device` (recording/capture): endpoint yang dipilih aplikasi apa pun sebagai mikrofon. Isinya salinan audio yang diputar ke `RustBoard Virtual Output` (48 kHz, 16-bit, stereo PCM); bila belum ada yang diputar, isinya hening.

Audio diputar ke `RustBoard Virtual Output` dan dibaca dari `RustBoard Input Device` oleh driver itu sendiri (loopback internal), jadi tidak perlu Voicemeeter/VB-CABLE dan mikrofon bawaan Windows tidak dipakai. Driver ini belum ditandatangani dengan sertifikat rilis; untuk mencobanya lihat bagian **Driver audio virtual RustBoard** di bawah. Tanpa driver terpasang, Voicemeeter/VB-CABLE tetap didukung sebagai fallback.

1. Pastikan driver RustBoard terpasang (otomatis lewat installer RustBoard Setup; atau Voicemeeter/VB-CABLE terpasang dan berjalan sebagai fallback).
2. Di RustBoard: **Settings > Audio > Use as a microphone in any app**, klik **Set up virtual microphone**. RustBoard otomatis memilih Output `RustBoard Virtual Output` bila driver RustBoard terpasang (atau virtual device lain yang terpasang) dan memilih mikrofon fisik bila belum ada. Bila ingin memilih manual, gunakan dropdown **Output device**.
3. Bila muncul tulisan hijau **"Ready. In any app choose ... as the microphone"**, itulah perangkat yang harus dipilih di aplikasi lain (`RustBoard Input Device` untuk driver RustBoard, atau mis. `Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)` untuk Voicemeeter). Klik **Open Windows Sound settings** lalu jadikan perangkat itu **Default Device** dan **Default Communication Device** di tab Recording/Input — aplikasi yang hanya memakai mikrofon default Windows (Roblox, banyak game, browser) akan otomatis memakainya.
4. Jika ingin mikrofon ikut terkirim, centang **Monitor microphone (mix it into the Output device)** secara manual. Indikator **Mic level** akan bergerak saat kamu bicara. Khusus Voicemeeter, pastikan tombol **B1** aktif pada strip `Voicemeeter Input` (dan **A1** bila ingin ikut mendengar lewat headphone/speaker yang terhubung ke A1).
5. Di aplikasi mana pun (Discord: User Settings > Voice & Video > Input Device; OBS: Settings > Audio > Mic/Auxiliary; Zoom, Steam, game, browser): pilih mikrofon virtual tersebut, mis. `RustBoard Input Device` atau `Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)`.

Catatan:
- Nama perangkat yang muncul di daftar aplikasi adalah nama endpoint dari driver yang terpasang. Dengan driver RustBoard, nama itu sudah `RustBoard Input Device`; tanpa driver, yang muncul adalah nama endpoint virtual dari driver lain (Voicemeeter/VB-CABLE).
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

## Instalasi (RustBoard Setup)

Rilis resmi berupa installer: unduh `RustBoard-Setup-0.1.0.exe` dari halaman Releases, jalankan, lalu ikuti wizard (butuh hak admin).

- Installer menyalin `RustBoard.exe` ke `C:\Program Files\RustBoard\`, membuat shortcut Start Menu (opsional Desktop), dan mendaftarkan uninstaller di Add/Remove Programs.
- Secara default installer juga memasang driver virtual microphone RustBoard: mengimpor sertifikat dev/test-signing ke store mesin (`Root` + `TrustedPublisher`), mengaktifkan test signing Windows (`bcdedit /set testsigning on`), dan memasang `Root\RustBoardAudio` dengan `devcon.exe`. Restart Windows diminta di akhir instalasi.
- Jika Secure Boot aktif, driver test-signed tidak bisa dimuat: installer menampilkan peringatan dan melewati pemasangan driver (aplikasi tetap terpasang dan bisa memakai virtual device lain seperti Voicemeeter/VB-CABLE sebagai fallback).
- Uninstaller (Settings > Apps > RustBoard > Uninstall) melepas driver `Root\RustBoardAudio` dan sertifikat dev dari store mesin. Uninstaller tidak mematikan test signing otomatis dan tidak menghapus config di `%APPDATA%\RustBoard`.
- Installer sendiri belum ditandatangani sertifikat code-signing, jadi Windows SmartScreen bisa menampilkan peringatan saat pertama dijalankan (pilih **More info > Run anyway**).
- Build dari source: `installer/build-installer.ps1 -DriverDir <folder paket driver> -Iscc <path ISCC.exe>` (Inno Setup 6, hanya saat build) menghasilkan `dist\RustBoard-Setup-<versi>.exe` dari `installer/RustBoard.iss`.

## Rilis GitHub

Rilis publik: <https://github.com/setyonugroho78646-jpg/rustboard/releases>

- `RustBoard-Setup-0.1.0.exe`: installer RustBoard + driver audio virtual (satu-satunya paket rilis untuk pengguna).

## Driver audio virtual RustBoard

- Source orisinal (C++ WDM/PortCls WaveRT, tanpa Sysvad/Voicemeeter): `driver/src/rustboard.h`, `driver/src/rustboard.cpp`.
- INF: `driver/RustBoardAudio.inf` (root-enumerated `Root\RustBoardAudio`; endpoint `RustBoard Virtual Output` dan `RustBoard Input Device`; koneksi fisik wave render ↔ topology render dan topology capture ↔ wave capture).
- Build: `.github/workflows/driver-ci.yml` di GitHub Actions `windows-latest` (Visual Studio Build Tools milik runner + header/library WDK & Windows SDK 10.0.26100 dari NuGet). Tidak perlu memasang WDK/Visual Studio di PC pengembang.
- Artifact CI `RustBoardAudio-driver` berisi `RustBoardAudio.sys`, `RustBoardAudio.inf`, `rustboardaudio.cat`, `RustBoardDevTest.cer`, `RustBoardDevTest.pfx`, `devcon.exe` (dari WDK NuGet), `install-dev.cmd`, dan `uninstall-dev.cmd`.
- Sertifikat di artifact adalah sertifikat test-signing sementara yang dibuat ulang di tiap run CI (PFX tanpa enkripsi berarti; sandi `rustboard-dev`), bukan untuk distribusi. Karena nama subjek sertifikat selalu sama, installer/uninstaller bekerja dengan nama `RustBoard Dev Test Signing`.
- Instalasi normal lewat **RustBoard Setup** sudah memasang driver otomatis. Untuk memasang manual: impor `RustBoardDevTest.cer` ke `Root` + `TrustedPublisher`, `bcdedit /set testsigning on` + reboot, lalu `devcon.exe install RustBoardAudio.inf Root\RustBoardAudio`, atau jalankan `install-dev.cmd` sebagai Administrator (setelah test signing aktif + reboot).
- Melepas manual: `uninstall-dev.cmd` sebagai Administrator, lalu `bcdedit /set testsigning off` + reboot bila tidak dipakai driver dev lain.
- Batasan signing: driver ini test-signed, jadi hanya bisa dimuat saat test signing aktif (Secure Boot harus nonaktif). Untuk bisa dipasang di PC dengan Secure Boot tanpa test signing, driver harus ditandatangani ulang dengan sertifikat EV code signing + attestation signing Microsoft (tugas pemilik proyek).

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
- `driver/`: source driver audio virtual RustBoard + INF + `build.cmd` (compiler/CI) + `install-dev.cmd` / `uninstall-dev.cmd` (pasang/lepas driver dev test-signed).
- `installer/RustBoard.iss`, `installer/build-installer.ps1`: skrip Inno Setup yang membuat `RustBoard-Setup-<versi>.exe` (aplikasi + driver).
- `.github/workflows/driver-ci.yml`: build driver di GitHub Actions (Windows runner), stamp INF, Inf2Cat, test-sign, upload artifact.

## Status verifikasi

Diverifikasi di mesin pengembangan (Windows 10 x64 build 19045, target `x86_64-pc-windows-gnu`):

- `cargo fmt --all -- --check`: lulus.
- `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-gnu -- -D warnings`: lulus.
- `cargo test --offline --target x86_64-pc-windows-gnu`: 31 unit test lulus (termasuk pemilihan virtual output berprioritas — `RustBoard Virtual Output` di atas Voicemeeter/CABLE, deteksi `RustBoard Input Device`, dan pemilihan mikrofon fisik yang tidak pernah mengambil endpoint virtual), 8 tes runtime hardware di-ignore secara default.
- Tes runtime hardware (`--ignored`): 8 lulus — playback WAV/MP3/OGG/FLAC nyata, durasi probe (1200/600/2500/3000 ms), file rusak/hilang ditolak dengan pesan, batas 16 playback + naik batas + Stop All, loop, pause/resume, stop saat pause, enumerasi & ganti semua output device + fallback; mikrofon: memilih mikrofon tanpa centang monitoring tidak menangkap apa pun (tidak ada InputChanged/InputLevel), semua input device bisa dibuka atau ditolak dengan pesan, level meter dilaporkan, passthrough dibangun ulang saat output diganti, mematikan monitoring menghentikan capture tanpa menghapus pilihan mikrofon, menyalakan ulang berfungsi, startup dengan monitoring on/off berperilaku benar, dan device tidak dikenal ditolak; serta rantai Voicemeeter: nada yang diputar ke `Voicemeeter Input (VB-Audio Voicemeeter VAIO)` tertangkap di endpoint rekaman `Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)` dengan peak 0.2502 saat Voicemeeter Pro berjalan.
- PE import `RustBoard.exe` (objdump): hanya DLL sistem Windows (advapi32, bcryptprimitives, combase, dwmapi, gdi32, imm32, kernel32, ntdll, ole32, oleaut32, opengl32, shell32, shlwapi, user32, uxtheme, api-ms-win-core-synch-l1-2-0, api-ms-win-crt-*). Tidak ada `libgcc`, `libstdc++`, `libwinpthread`, atau DLL pihak ketiga.
- Salinan `RustBoard.exe` saja di folder bersih berhasil dijalankan. Halaman Settings dengan config lama (`input_device` tanpa `mic_passthrough`) tampil dengan checkbox **Monitor microphone** tidak tercentang, status "Microphone monitoring: off", dan bagian **Use as a microphone in any app**. Diuji pada build rilis dengan Voicemeeter Pro berjalan sebagai virtual device fallback: tombol Set up mengarahkan Output ke `Voicemeeter Input (VB-Audio Voicemeeter VAIO)`, pilihan mikrofon `Microphone (YU7)` tidak berubah, monitoring tetap off, muncul toast berisi nama endpoint tujuan dan teks hijau yang menyebut endpoint mikrofon yang harus dipilih, config tersimpan dengan `"output_device":"Voicemeeter Input (VB-Audio Voicemeeter VAIO)"` dan `"mic_passthrough":false`. (Nama tombol/teks pada build saat pengujian itu masih "Set up for Discord / Roblox"; build sekarang memakai istilah universal "Set up virtual microphone" / "Use as a microphone in any app" dan menambahkan tombol **Open Windows Sound settings**.)

- Driver CI (`Driver CI`, run `50581856117`, commit `48d0f2f`): sukses — `cl /W3` tanpa warning, `link` menghasilkan `RustBoardAudio.sys` x64 (22.944 byte), `stampinf` + `Inf2Cat /os:10_X64` selesai dengan 0 error / 0 warning, `signtool` menandatangani `.sys` dan `.cat` dengan sertifikat test-signing sementara, artifact `RustBoardAudio-driver` (termasuk `install-dev.cmd`/`uninstall-dev.cmd`) terunggah. Pemeriksaan Inf2Cat lokal atas INF yang sama juga 0 error / 0 warning.
- Installer (`RustBoard-Setup-0.1.0.exe`, 4.3 MB): kompilasi Inno Setup sukses; uji `/VERYSILENT /TASKS=""` ke folder sementara menyalin `RustBoard.exe` + paket driver lengkap, uninstaller senyap menghapus semuanya, dan `bcdedit` tetap menunjukkan `testsigning No` (tidak ada perubahan sistem).

### Belum teruji / batasan yang diketahui

- **Instalasi driver lewat installer dan audio runtime driver `RustBoardAudio.sys` belum diuji di mesin nyata.** Yang sudah terverifikasi: kompilasi/link driver bersih, INF lolos Inf2Cat, tanda tangan test-signing terbentuk, installer `RustBoard-Setup-0.1.0.exe` berhasil dikompilasi Inno Setup, dan uji instalasi senyap tanpa task driver lalu uninstall senyap berhasil (file tersalin dan terhapus bersih; test signing tetap `No`, tidak ada perubahan driver/sertifikat). Belum diuji: wizard interaktif, langkah pemasangan driver di installer (`certutil`, `bcdedit`, `devcon`), apakah endpoint muncul di Windows Sound settings, dan apakah audio dari render tertangkap di capture; belum diuji di Discord/Roblox/OBS dengan driver ini.
- **Driver belum ditandatangani untuk rilis.** Artifact CI memakai sertifikat test-signing sementara; publikasi butuh sertifikat EV code signing + attestation signing Microsoft. Sampai itu ada, pengguna umum belum bisa memasang driver tanpa test signing.
- **Driver lain (Voicemeeter/VB-CABLE) tetap jalur yang terverifikasi di mesin uji.** Windows hanya menampilkan perangkat mikrofon dari driver audio; tanpa driver RustBoard terpasang, gunakan virtual audio device seperti Voicemeeter atau VB-CABLE: Output RustBoard diarahkan ke `Voicemeeter Input`/`CABLE Input`, lalu di Discord/Roblox pilih `Voicemeeter Out B1`/`CABLE Output`.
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
