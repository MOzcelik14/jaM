<h1 align="center">jaM.</h1>

<p align="center">
  <b>Beats, patterns and songs — the pattern-based music production studio in <a href="https://github.com/MOzcelik14/prism-suite">prisM. Suite</a>, built in pure Rust.</b>
</p>

<p align="center">
  A fast, open-source way to write, arrange and mix music alongside <b>triM.</b>, <b>steM.</b>, <b>beaM.</b> and <b>draM.</b>.<br>
  Based on <a href="https://github.com/storytold/loopcraft">LoopCraft</a> (MIT OR Apache-2.0); see <code>LICENSE-MIT</code>, <code>LICENSE-APACHE</code>, <code>NOTICE</code> and <code>ATTRIBUTION.md</code>.
</p>

<p align="center">
  <img alt="Written in pure Rust" src="https://img.shields.io/badge/pure-Rust-fb7185?style=flat-square&logo=rust&logoColor=white">
  <img alt="Runs on Linux and Windows" src="https://img.shields.io/badge/runs%20on-Linux%20%C2%B7%20Windows-555555?style=flat-square">
  <img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-555555?style=flat-square">
  <img alt="Languages: English & Turkish" src="https://img.shields.io/badge/i18n-EN%20%C2%B7%20TR-555555?style=flat-square">
</p>

<p align="center">
  <a href="https://github.com/MOzcelik14/jaM/releases"><b>Releases</b></a> ·
  <a href="https://github.com/MOzcelik14/prism-suite"><b>prisM. Suite</b></a> ·
  <a href="docs/manual/README.md"><b>Manual</b></a>
</p>

<br>

<p align="center">
  <a href="#highlights">Highlights</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="#prism-suite">prisM. Suite</a> ·
  <a href="#license-and-credits">License &amp; credits</a>
</p>

## Highlights

- **Pattern-based workflow**: Channel rack with step sequencer, piano roll, playlist with audio stretching and fine snap-to-grid subdivisions (`1/6`, `1/4`, `1/3`, `1/2` step and beat), mixer, and drum pads with per-pad mixer routing.
- **Built-in Turkish & English UI**: Turkish (`tr`) and English (`en`) catalogs are embedded directly at build time with zero external setup required.
- **Playlist stretching & tempo controls**: Stretch mode toggle (`STR`), left-edge stretch, per-clip `Resample` mode, mouse-wheel BPM adjustment, right-click tempo presets (`70–220 BPM`), and halve/double actions.
- **Plugin hosting**: Built-in synthesizers and effects plus CLAP and VST3 plugin support.
- **Open & scriptable**: JSON project format, WAV/FLAC/MP3/OGG export, MIDI import/export, JSON control channel, and MCP server support.
- **Rose/Coral theme**: Aligned with the `prisM. Suite` palette with WCAG AA contrast checks across Charcoal, Dark, Light, and High-Contrast themes.

## Demo Songs

Four demo songs come with **jaM.**, synthesized using built-in instruments and effects:

| Song | Style | Open it with |
|---|---|---|
| **First Light** | Electronic at 126 BPM, Am–F–C–G | `--demo` |
| **After Hours** | House | `--demo after-hours` |
| **Rainy Window** | Swung lo-fi beat | `--demo rainy-window` |
| **Tide Pools** | Ambient, in 6/8 | `--demo tide-pools` |

## Quick start

Requires [Rust](https://rustup.rs/) 1.95 or newer; on Linux, install the X11/Wayland/ALSA development packages (`libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libgl1-mesa-dev`).

```sh
git clone https://github.com/MOzcelik14/jaM
cd jaM

cargo run --release -p loopcraft -- --demo                        # desktop app with demo song
cargo run --release -p loopcraft -- --demo --control 9878         # + JSON control channel
cargo run --release -p loopcraft-cli -- render --demo -o song.wav # render without a window
cargo run --release -p loopcraft-cli -- mcp                       # MCP server (stdio)
```

Key shortcuts: <kbd>Space</kbd> play/stop, <kbd>F5</kbd> playlist, <kbd>F6</kbd> channel rack, <kbd>F7</kbd> piano roll, <kbd>F9</kbd> mixer, <kbd>L</kbd> pattern/song mode, <kbd>Ctrl</kbd>+<kbd>Z</kbd> undo.

## Downloads

Install **jaM.** directly through [prisM. Suite](https://github.com/MOzcelik14/prism-suite/releases) (recommended), or download standalone archives from [MOzcelik14/jaM Releases](https://github.com/MOzcelik14/jaM/releases):

| Platform | File | Notes |
|---|---|---|
| Linux (`x86_64`) | `jam-<ver>-linux-x86_64.tar.gz` | Standalone `jam` binary |
| Windows (`x86_64`) | `jam-<ver>-windows-x86_64.zip` | Standalone `jam.exe` binary |
| Checksums | `SHA256SUMS.txt` | SHA-256 verification |

## prisM. Suite

**jaM.** is the 5th application in [prisM. Suite](https://github.com/MOzcelik14/prism-suite), an open-source ecosystem of native Rust creative desktop apps:

| App | Category | Repository |
|---|---|---|
| **triM.** | Non-linear video editor | [MOzcelik14/triM](https://github.com/MOzcelik14/triM) |
| **steM.** | Multi-track audio workstation | [MOzcelik14/steM](https://github.com/MOzcelik14/steM) |
| **beaM.** | Non-destructive RAW photo editor | [MOzcelik14/beaM](https://github.com/MOzcelik14/beaM) |
| **draM.** | Screenplay editor (TR/EN) | [MOzcelik14/draM](https://github.com/MOzcelik14/draM) |
| **jaM.** | Pattern-based music production studio | [MOzcelik14/jaM](https://github.com/MOzcelik14/jaM) |

## License and credits

**jaM.** is based on [LoopCraft](https://github.com/storytold/loopcraft) and is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

Copyright (c) 2026 ArtCraft Team and the LoopCraft contributors, and `jaM.` / `prisM. Suite` contributors. Required notices are preserved in [NOTICE](NOTICE) and asset/translation credits in [ATTRIBUTION.md](ATTRIBUTION.md).

Upstream ArtCraft trademarked brand assets (`docs/brand/`) have been removed from this fork in accordance with their trademark license terms.
