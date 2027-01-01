# jaM.

**jaM.** is a lightweight, native Linux DAW (Digital Audio Workstation) inspired by FL Studio's workflow, written in pure Rust (`eframe` / `egui` with the `glow` OpenGL backend + `cpal` ALSA/PipeWire audio). No Electron, Tauri, or web wrappers.

- **Binary / Cargo package:** `jam`
- **Window title:** `jaM.`
- **Project file extension:** `.jam` (JSON with relative sample paths)
- **UI Languages:** Turkish (`TR`, default) & English (`EN`) with instant toolbar toggle and native Linux system font loading (`Noto Sans` / `Ubuntu` / `DejaVu Sans`) for full Turkish glyph support (`ğ Ğ ı İ ö Ö ş Ş ü Ü ç Ç`) and vector-drawn icons.
- **Split View:** Dock Mixer or Piano Roll beneath Channel Rack / Playlist for a multi-panel studio layout.

---

## Features (Phases 1–6)

1. **Audio Engine, Transport & Channel Rack**
   - Low-latency `cpal` output adapting dynamically to host sample rate (e.g., 44.1 kHz / 48 kHz / 96 kHz), channel count (mono / stereo / multichannel), and sample format (`f32` / `i16` / `u16`).
   - Transport bar with Play/Stop (`Space`), Pattern/Song toggle, BPM (`40–240`, default `128`), Swing, Master volume & stereo peak meter, Beat:Step LCD counter, CPU load indicator, and audio reconnect recovery.
   - 16/32-step Channel Rack grouped visually in 4s with per-channel Mute, Solo, Volume, Pan, Mixer routing (`M`, `1..=16`), and inline parameter inspector.
   - Built-in procedural synths (works out of the box with no external samples): **Kick** (pitch-swept sine + drive), **Snare** (triangle body + HP noise), **Hi-Hat** (metallic HP noise), and **PolySynth** (PolyBLEP Saw/Square, Sine, Triangle + ADSR + TPT SVF low-pass filter).
2. **Sample Engine & File Browser**
   - Background-threaded `.wav` decoder (`hound`, supporting 8/16/24/32-bit PCM & 32-bit float, mono/stereo/multichannel).
   - Collapsible left-sidebar cached directory browser with search filter, single-click instant preview, `+` add button, and drag-and-drop into the Channel Rack.
   - Sampler inspector with pitch shift (`-24..+24` st), start/end trim, reverse toggle, and live waveform preview.
3. **Full Piano Roll & Pattern System**
   - Pattern Manager in the toolbar (switch, `+ New`, `Clone`, inline rename, delete).
   - Multi-octave Piano Roll (`C2–C6`) with clickable preview keys, snap-to-grid (`1/4`, `1/8`, `1/16`, `None`), left-click note placement, right-click delete, body drag move, right-edge drag resize, horizontal/vertical zoom, moving playhead, and bottom velocity lane.
4. **Playlist (Arrangement View) & Song Mode**
   - Multi-track horizontal arrangement timeline with Pattern & Audio sample clip picker palette, plus direct **Browser → Playlist** drag-and-drop.
   - FL-style tools with vector icons: **Draw (`P`)**, **Paint (`B`)**, **Slice (`C`)**, **Select (`E`)**, **Mute (`T`)**, **Slip (`S`)**, plus **Undo/Redo (`Ctrl+Z` / `Ctrl+Y`)**, **Duplicate (`Ctrl+B`)**, **Delete (`Del`)**, left/right edge trimming, and `Alt` temporary snap bypass.
   - Interactive Track Headers: **Mute (`M`)**, **Solo (`S`)**, double-click rename, clickable track color cycling, and optional **Mixer Insert** routing override.
   - **Pro Audio Clip Editing (Phase P2):** Per-clip equal-power **Fade-In / Fade-Out** draggable handles & curve overlays, **Auto Crossfade** toggle for overlapping clips on the same track, per-clip **Gain (`-inf..+12 dB`)** handle with smoothed live playback and waveform scaling/clip warnings, live **Pitch (`-24..+24 st`)** & **Reverse** controls, and a top-left **Clip Menu** (`Shift+Right-Click` too) with **Make Unique** (independent pattern clone / unique audio label), Mixer routing, Gain, Pitch, Reverse, Mute, Duplicate, and Delete.
   - **Markers, Navigation & Organization (Phase P3):** Time Markers lane (`Alt+T`, click to seek, drag to move, double-click / `Alt+Click` to loop section, right-click menu to rename/recolor/delete), cursor-centered **`Ctrl+Wheel`** horizontal zoom, **`Alt+Wheel`** vertical track-height zoom, **Middle-Mouse pan** / **`Shift+Wheel`** horizontal scroll, **Clip Grouping** (`Shift+G` / `Alt+G`, duplicate remaps groups), **Insert / Delete Space** (`Ctrl+Ins` / `Ctrl+Shift+Del`), collapsible **Track Groups** (parent chevron + `(+N)` badge), and **`Shift+Click` Track Mute Lock** (protects track from Solo and parent Mute).
   - **Automation Clips (Phase P4):** Right-click any Mixer fader/pan knob, FX parameter slider (EQ, Filter, Delay, Reverb), or Channel Rack volume/pan knob and select **Create Automation Clip** (or use `+ New Automation` in the Playlist picker). Edit curves directly on the timeline: right-click to add/remove breakpoints, drag points with live value readout, drag midpoint tension handles to bend segments, double-click to reset, and use the clip menu to flatten or invert curves. Evaluated smoothly and lock-free in real time (zero allocations on the audio callback) and in offline WAV export.
   - **Consolidate / Freeze & Time-Stretch (Phase P5):** Press **`Ctrl+Alt+C`** or click **Consolidate** in the Playlist toolbar to render the selected clips, loop region, or track range in the background via the exact same `AudioEngineState` graph & FX chain into a new Audio Clip (automatically muting overlapping non-automation source clips and pushing Undo). Audio Clips also feature a zero-allocation dual-head Hann-windowed pitch-preserving granular **Time-Stretch (`0.25x..=4.0x`)** slider with `1x` reset, quick bar-fit buttons (`1B`, `2B`, `4B`, `8B`), scaled waveform preview, and header rate badge.
   - Snap options (`Bar`, `1/2 Bar`, `Beat`, `1/2 Beat`, `Step 1/16`, `None`), ruler scrubbing (`SeekTick`), Loop Region selection (right-drag / Shift-drag on ruler), mini waveforms inside Audio Clips, and live real-time Song Mode playback/editing.
5. **Mixer & Real-Time DSP Effects**
   - Pinned **Master** track + **16 Insert tracks**, each with vertical volume fader, rotary pan knob, Mute/Solo, stereo peak meter (dB readout), and **4 FX slots**.
   - Pure-Rust, real-time safe DSP processors: **3-Band EQ** (Low Shelf, Mid Bell, High Shelf), **Biquad Filter** (LP/HP with smoothed cutoff & safe Q), **Stereo Delay** (BPM-synced, optional ping-pong, damped feedback), and **Algorithmic Reverb** (Freeverb/Schroeder-style 4 comb + 2 allpass per channel).
6. **Project Persistence & Offline WAV Export**
   - Save / Load `.jam` projects with relative sample path resolution via native Linux `rfd` (`xdg-portal`) dialogs on background threads.
   - Faster-than-realtime offline WAV export (`16-bit` or `24-bit` PCM, `44.1 kHz` stereo, Active Pattern or Full Song, configurable FX tail) using the exact same `AudioEngineState` DSP graph as live playback.

---

## Architecture & Real-Time Audio Safety

- **Strict UI / Audio separation:** UI owns `ProjectState`; the audio thread owns `AudioEngineState` (`src/audio/engine.rs`).
- **Lock-free communication:** Discrete `AudioCommand` messages flow UI → Audio via `ringbuf` SPSC queue; meters, playhead, and CPU load flow Audio → UI via `std::sync::atomic`.
- **Zero alloc & zero dealloc on the audio callback:** Voice pool (`64`), sample slots (`256`), stereo mixer buses (`17 × 4096`), and DSP buffers are pre-allocated off the audio thread. Replaced heap objects (`AudioPatternData`, `AudioPlaylistData`, `Arc<SampleData>`, `Box<FxProcessor>`) are pushed onto a GC retirement ring buffer and dropped exclusively on the UI thread.
- **DSP stability:** Every DSP stage flushes `NaN`/`Inf`/denormals to zero (`dsp::sanitize`), applies one-pole parameter smoothing on volume/pan/cutoff/mix, and finishes the master bus with a `tanh` soft clipper / safety limiter (`[-1.0, 1.0]`).

---

## Project Structure

```text
src/
  main.rs            # App entry point, eframe/glow window setup ("jaM.")
  app.rs             # JamApp state, shortcuts, async loaders/dialogs/export modal
  model/             # Project, Channel, Pattern, Playlist, Mixer structs (.jam serde)
  audio/             # cpal engine, lock-free commands, synths, sampler, offline WAV export
  dsp/               # Sanitizer, smoothers, TPT SVF, 3-Band EQ, Biquad Filter, Delay, Reverb
  ui/                # Theme, Transport, Browser, Channel Rack, Piano Roll, Playlist, Mixer
```

---

## Linux System Dependencies

Install the development headers required for ALSA, OpenGL (`glow`), X11/Wayland (`winit`), and native file dialogs (`xdg-desktop-portal`):

### Ubuntu / Debian / Linux Mint
```bash
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev libwayland-dev libx11-dev xdg-desktop-portal
```

### Fedora
```bash
sudo dnf install gcc pkg-config alsa-lib-devel libxkbcommon-devel mesa-libGL-devel wayland-devel libX11-devel xdg-desktop-portal
```

### Arch Linux
```bash
sudo pacman -S base-devel pkgconf alsa-lib libxkbcommon mesa wayland libx11 xdg-desktop-portal
```

---

## Build, Run & Test

```bash
# Run unit tests (DSP, synths, sampler, piano roll, song mode, .jam persistence, WAV export)
cargo test

# Build and run jaM. (release profile recommended for lowest audio latency)
cargo run --release
```

The compiled release binary is located at `target/release/jam`.

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Space` | Play / Stop |
| `F5` | Open Playlist (Arrangement View) |
| `F6` | Open Channel Rack |
| `F7` | Open Piano Roll |
| `F9` | Open Mixer |
| `Ctrl+N` | New Project |
| `Ctrl+O` | Open `.jam` Project |
| `Ctrl+S` | Save Project |
| `Ctrl+Shift+S` | Save Project As… |
