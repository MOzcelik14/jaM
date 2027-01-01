<div align="center">

<img src="assets/jam-icon.svg" alt="jaM. icon" width="96" />

<h1>jaM.</h1>

<p><strong>A fast, lightweight, native DAW inspired by FL Studio — built in pure Rust.</strong><br/>No Electron, no browser wrappers, no telemetry. Just open it and make music.</p>

<p>
  <a href="README.md"><strong>English</strong></a> ·
  <a href="README.tr.md">Türkçe</a>
</p>

<p>
  <a href="https://github.com/MOzcelik14/jaM/releases"><img src="https://img.shields.io/github/v/release/MOzcelik14/jaM?style=flat-square&color=FF8C2A&label=release" alt="Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-2DD4BF?style=flat-square" alt="License: GPL-3.0" /></a>
  <img src="https://img.shields.io/badge/built%20with-Rust-2f3542?style=flat-square" alt="Built with Rust" />
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-2f3542?style=flat-square" alt="Platforms" />
</p>

</div>

---

## Why jaM.?

Modern DAWs are heavy, expensive, or trapped inside web runtimes. **jaM.** takes the workflow you love — **Channel Rack, Piano Roll, Playlist, Mixer, Automation Clips** — and runs it natively on your GPU and audio interface with a tiny memory footprint and hard real-time safety.

- **Zero web wrappers:** Native `eframe` / `egui` (`glow`) + `cpal` audio engine.
- **Hard real-time audio:** No heap allocations, no mutex locks, and no blocking I/O inside the audio callback.
- **Ready out of the box:** Ships with **5 full-length procedural demo songs** (including an 80-bar *Synthwave / Retro* track!) — zero external samples required to hit Play.
- **Bilingual UI:** Switch cleanly between **English** and **Türkçe** anytime.

---

## What's Inside

- **Channel Rack & Synths**
  - 16/32-step sequencer with 4-step grouping, Mute/Solo, Cut/Cut By choke groups, and mixer routing.
  - Built-in procedural **Kick**, **Snare**, **Hi-Hat**, and **PolySynth** with **3x Supersaw Unison**, detune, sub-oscillator, filter/pitch **LFO**, and 8 instant presets.
  - **Sampler** with `.wav`, `.mp3`, `.flac`, and `.ogg` support, pitch shift, reverse, and interactive **draggable Start/End trim handles**.
- **Piano Roll**
  - Multi-octave grid with Scale Highlighting, Chord Stamp, **Slide/Portamento** notes, **Arpeggiator** (`Up` / `Down` / `Up-Down`), Humanize, Strum, and **Velocity Ramp**.
  - Quick transpose (`↑ / ↓` semitone, `Ctrl+↑ / Ctrl+↓` octave) + pure-Rust `.mid` import/export.
- **Playlist (Arrangement)**
  - Pinned track headers on the left, auto-expanding timeline (up to 1024 bars), live **waveforms & pattern note previews**, and time markers.
  - Draw (`P`), Paint (`B`), Slice (`C`), Select (`E` or **`Ctrl+Drag`** from any tool!), Mute (`T`), Slip (`S`), plus **pick-up brush** (click any clip to paint with it).
  - Real-time **Automation Clips** with tension curves, live mic/line-in recording straight onto the timeline, and edge **Time-Stretch** (pitch-preserving WSOLA & Resample).
- **16-Track Mixer & Effects**
  - Vertical faders, pan, mute/solo, sidechain compression, dual Send buses, custom track **names & neon colors**, live **16-band spectrum analyzer**, **oscilloscope**, **LUFS meter**, and **Safety Limiter**.
  - 4 reorderable FX slots per track: **5-Band Interactive Parametric EQ** (drag nodes!), **Biquad Filter** (live curve), **BPM-Synced Stereo Delay**, **Reverb** (decay preview), **Compressor** (live GR bar), **Tape Saturation**, **Bitcrusher**, **Chorus**, and **Stereo Widener**.
  - **Right-click almost any Mixer knob or FX slider** → *Create Automation Clip*.
- **Export, Recording & Portability**
  - Multi-format bounce: **WAV** (16/24-bit, pure Rust), **FLAC**, **MP3**, **OPUS** (48 kHz), and **M4A** (via optional `ffmpeg`).
  - One-click **Stems Export** (one file per active Mixer Insert) + live duration & size estimator.
  - **Collect All Samples** folder bundle & **Export as `.zip`** archive.
  - **Global Undo/Redo** (`Ctrl+Z` / `Ctrl+Y`), **Metronome + Count-In** (`0/1/2` bars), and Linux raw-MIDI keyboard input (`/dev/snd/midiC*D*`).
  - Drag and drop `.jam`, `.wav`, `.mp3`, `.flac`, or `.ogg` straight onto the window.

---

## Shortcuts

| Key | Action |
| :--- | :--- |
| `Space` | Play / Stop |
| `F5` / `F6` / `F7` / `F9` | Playlist / Channel Rack / Piano Roll / Mixer |
| `Ctrl+Z` / `Ctrl+Y` | Global Undo / Redo |
| `Ctrl+S` / `Ctrl+O` / `Ctrl+N` | Save / Open / New `.jam` project |
| `Ctrl+Drag` (Playlist) | Box-select clips from any tool |
| `↑ / ↓` & `Ctrl+↑ / ↓` (Piano Roll) | Semitone / Octave transpose |
| `Z..M` / `Q..I` | Typing keyboard piano (when `KB` is active) |

---

## Downloads

Grab the latest native build from [Releases](https://github.com/MOzcelik14/jaM/releases):

- **Linux:** `.deb` (Debian/Ubuntu/Mint), `.rpm` (Fedora/openSUSE), `.AppImage` (any distro — *no Flatpak*)
- **Windows:** `jaM-windows-x86_64.zip`
- **macOS:** `jaM-macos.dmg` (contains `jaM.app`)

---

## Build from Source

On Ubuntu/Debian, install the audio & GUI dev libraries first:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libgtk-3-dev
```

*(Optional, for MP3/FLAC/Opus/M4A export: `sudo apt install ffmpeg`.)*

Then build and run:

```bash
git clone https://github.com/MOzcelik14/jaM.git
cd jaM
cargo run --release
```

---

## License

Released under the **[GNU General Public License v3.0 (GPL-3.0-only)](LICENSE)**.

---

<div align="center">

### Part of **prisM. Suite**

**jaM.** is part of **[prisM. Suite](https://github.com/MOzcelik14/prism-suite)** — an open-source, local-first creative app ecosystem built in Rust:

**triM.** (video) · **steM.** (audio editing) · **beaM.** (RAW photo) · **draM.** (screenwriting) · **jaM.** (music studio)

</div>
