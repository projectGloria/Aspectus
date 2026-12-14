<div align="center">

<img src="assets/logo.png" width="110" alt="Aspectus icon" />

# Aspectus

A native YouTube desktop client for Windows 10 and 11 (x64).

<img src="https://img.shields.io/badge/Built%20with-Rust-FF0033?style=flat-square" alt="Built with Rust" />
<img src="https://img.shields.io/badge/version-1.0.0-2b2d34?style=flat-square" alt="Version 1.0.0" />
<img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-2b2d34?style=flat-square" alt="Windows 10 and 11 x64" />
<img src="https://img.shields.io/github/last-commit/projectGloria/Aspectus?style=flat-square&amp;color=FF0033" alt="Last commit" />

<br /><br />

<img src="assets/banner.svg" alt="Aspectus banner" width="100%" />

<br /><br />

[Features](#features) • [Screenshots](#screenshots) • [How it works](#how-it-works) • [Installation](#installation) • [Usage](#usage) • [Configuration](#configuration) • [Troubleshooting](#troubleshooting)

</div>

## About

Aspectus uses Rust and GPUI for its interface and loads libmpv at runtime for playback. The app fetches videos and metadata from YouTube and keeps local subscriptions, playlists, and watch history in SQLite. Connecting a YouTube account is optional. projectGloria maintains Aspectus, which is derived from [Stream-Tube-Desktop](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop) and distributed under the [MIT License](LICENSE).

## Features

- **Browse YouTube** with search, channel pages, playlists, Shorts, and tabs. Paste a YouTube link to open it directly.
- **Control playback** with quality and speed settings, captions, a queue, picture-in-picture, and Windows media controls.
- **Customize what you see** with SponsorBlock segment skipping, optional DeArrow titles and thumbnails, and Return YouTube Dislike.
- **Keep a local library** of subscriptions, playlists, favorites, Watch Later, and watch history. Import subscriptions or export a full backup from Settings.
- **Save videos, audio, and transcripts** from the watch page. Higher-quality video downloads use yt-dlp and FFmpeg to combine separate video and audio streams.

## Screenshots

<p align="center">
  <img src="assets/screenshot-main.png" alt="Aspectus Home with the search bar, sidebar, and video feed" width="720" />
  <br />
  <em>The Home feed and library navigation in a fresh, signed-out profile.</em>
</p>

## How it works

```mermaid
flowchart LR
    A["Search, paste a link, or select a video"] --> B["GPUI opens the matching page"]
    B --> C{"Is this a video?"}
    C -- "Yes" --> D["Resolve streams with YouTube or yt-dlp"]
    D --> E["Play the selected streams in libmpv"]
    E --> F["Save watch progress to SQLite when history is enabled"]
    C -- "No" --> G["Load and display search, channel, or playlist results"]
```

## Installation

**Installer.** Download and run the Windows x64 setup executable, which bundles libmpv. [GitHub Releases](https://github.com/projectGloria/Aspectus/releases)

**Portable ZIP.** Run the Windows build workflow with `package` enabled to produce the ZIP. Extract it in full, then run `Aspectus.exe` from the extracted folder. [Windows build workflow](.github/workflows/windows.yml)

**Build from source.** On Windows x64, use stable Rust with the MSVC toolchain and Windows SDK.

```powershell
git clone https://github.com/projectGloria/Aspectus.git
cd Aspectus
cargo build --release --locked
```

The executable is `target\release\Aspectus.exe`. For playback, place the x64 `libmpv-2.dll` next to the executable. The workflow pins the tested archive and checksum. [Windows build workflow](.github/workflows/windows.yml)

## Usage

1. Type a search query or paste a YouTube link into **Search or paste a YouTube link**, then press **Enter**.
2. Use **Subscriptions**, **History**, **Playlists**, or **Watch later** in the sidebar to return to saved channels and videos.
3. Select **Download** on a video’s watch page to save a copy. Check progress under **Downloads**.
4. Press **Ctrl+T** to open a tab, **Ctrl+Tab** to switch tabs, or **F5** to refresh the current page.

## Configuration

- Open **Settings** in the sidebar to change appearance, playback, content filters, network options, and the download folder. **Import / export** handles backups and subscription transfers.
- Aspectus stores preferences in `%APPDATA%\Aspectus\settings.json` and local library data in `%APPDATA%\Aspectus\aspectus.db`. Set `ASPECTUS_DATA_DIR` before launching to use a different profile directory.
- Add an optional `mpv.conf` to the profile directory to set libmpv options such as `hwdec` or `scale`.

## Troubleshooting

| Symptom | What to do |
| --- | --- |
| Playback reports that `libmpv-2.dll` is missing | Use the installer or fully extract the portable ZIP. For a source build, place the x64 DLL alongside `Aspectus.exe`. |
| A higher-quality download requests yt-dlp or FFmpeg | Use the **Get yt-dlp** or **Get FFmpeg** prompt, or choose **Download 360p** when offered. |
| YouTube asks for a signed-in viewer | Open **Settings → General → YouTube watch history** and connect a browser session. |
