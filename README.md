<p align="center">
  <img src="assets/logo.png" alt="Aspectus" width="120">
</p>

<h1 align="center">Aspectus</h1>

<p align="center">
  A fast, lightweight, native YouTube desktop client for Windows in Rust.<br>
  No browser, no ads, no tracking. Built on <a href="https://www.gpui.rs">GPUI</a> and <a href="https://mpv.io">libmpv</a>, with SponsorBlock, DeArrow, and Return YouTube Dislike built in.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20(x64)-0078D6" alt="Windows">
  <img src="https://img.shields.io/badge/built%20with-Rust-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license">
</p>

## Features

- **Native GPU-accelerated UI** via GPUI — fast startup, low memory footprint, smooth scrolling.
- **Direct stream playback via `libmpv`** — no ads, no promoted cards, no browser overhead.
- **Built-in extensions**: SponsorBlock, DeArrow, Return YouTube Dislike, and local subscriptions/history in SQLite (`%APPDATA%\Aspectus\aspectus.db`).
- **Downloads & transcripts** powered by `yt-dlp` and `ffmpeg`.
- **Windows-first**: system tray, Windows media controls (SMTC), Picture-in-Picture, and `aspectus://` protocol support.

## Building (Windows)

Prerequisites:

- **Rust 1.85+** (2024 edition) via [rustup.rs](https://rustup.rs)
- **libmpv**: download `mpv-dev-x86_64` from [shinchiro's mpv builds](https://github.com/shinchiro/mpv-winbuild-cmake/releases) and place `libmpv-2.dll` in `third_party/mpv/` (or alongside `aspectus.exe`).
- **yt-dlp** & **ffmpeg** (optional, recommended for downloads and fallback extraction).

```powershell
git clone https://github.com/projectGloria/Aspectus.git
cd Aspectus
cargo build --release
```

The binary is output to `target\release\aspectus.exe`.

To build the Windows installer with [Inno Setup 6](https://jrsoftware.org/isinfo.php):

```powershell
ISCC.exe /DAppVersion=0.1.0 installer\aspectus.iss
```

## Configuration & Data

- Data directory: `%APPDATA%\Aspectus\` (`aspectus.db`, `settings.json`).
- Custom `mpv` options: place an optional `mpv.conf` in `%APPDATA%\Aspectus\mpv.conf` (e.g. `hwdec`, `scale`, `deband`, `icc-profile-auto`) to override embedded `libmpv` defaults.
- Override data dir with `ASPECTUS_DATA_DIR` for portable profiles.

## Attribution & License

Licensed under the [MIT License](LICENSE).

Aspectus is derived from [Stream-Tube-Desktop](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop) (MIT, Copyright (c) 2026 Avaneesh Inamdar) and maintained under [projectGloria](https://github.com/projectGloria).
