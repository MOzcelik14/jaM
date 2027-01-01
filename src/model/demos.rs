use super::project::PROJECT_FORMAT_VERSION;
use super::{
    AutomationPoint, AutomationTarget, DelaySync, FilterMode, FxType, InstrumentKind, MixerState,
    Note, Pattern, PlayMode, Playlist, PlaylistClipKind, ProjectState, SynthWaveform,
    TICKS_PER_BAR,
};
use crate::model::Channel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoId {
    HouseGroove,
    LoFiChill,
    DarkTrap808,
    SynthwaveRetro,
    LiquidDnB,
}

impl DemoId {
    pub const ALL: [DemoId; 5] = [
        DemoId::HouseGroove,
        DemoId::LoFiChill,
        DemoId::DarkTrap808,
        DemoId::SynthwaveRetro,
        DemoId::LiquidDnB,
    ];

    pub fn bpm(self) -> u32 {
        match self {
            DemoId::HouseGroove => 128,
            DemoId::LoFiChill => 85,
            DemoId::DarkTrap808 => 140,
            DemoId::SynthwaveRetro => 112,
            DemoId::LiquidDnB => 174,
        }
    }

    pub fn build(self) -> ProjectState {
        let mut p = match self {
            DemoId::HouseGroove => build_house_groove(),
            DemoId::LoFiChill => build_lofi_chill(),
            DemoId::DarkTrap808 => build_dark_trap(),
            DemoId::SynthwaveRetro => build_synthwave(),
            DemoId::LiquidDnB => build_liquid_dnb(),
        };
        p.ensure_valid();
        p
    }
}

#[inline]
fn n(midi: u8, start: u32, dur: u32, vel: f32) -> Note {
    Note {
        midi_note: midi,
        start_tick: start,
        duration_ticks: dur,
        velocity: vel,
        slide: false,
    }
}

#[inline]
fn sl(midi: u8, start: u32, dur: u32, vel: f32) -> Note {
    Note {
        midi_note: midi,
        start_tick: start,
        duration_ticks: dur,
        velocity: vel,
        slide: true,
    }
}

fn empty_project(bpm: f32, swing: f32, channels: Vec<Channel>) -> ProjectState {
    ProjectState {
        format_version: PROJECT_FORMAT_VERSION,
        bpm,
        swing,
        play_mode: PlayMode::Song,
        active_pattern: 0,
        channels,
        patterns: Vec::new(),
        playlist: Playlist::default(),
        mixer: MixerState::default(),
    }
}

fn add_bars(proj: &mut ProjectState, track: usize, start_bar: u32, count: u32, pat_idx: usize) {
    for b in start_bar..start_bar + count {
        proj.playlist
            .add_pattern_clip(track, b * TICKS_PER_BAR, TICKS_PER_BAR, pat_idx);
    }
}

fn add_chord_prog(
    proj: &mut ProjectState,
    track: usize,
    start_bar: u32,
    bars: u32,
    cycle: &[usize],
) {
    for i in 0..bars {
        let p = cycle[i as usize % cycle.len()];
        proj.playlist
            .add_pattern_clip(track, (start_bar + i) * TICKS_PER_BAR, TICKS_PER_BAR, p);
    }
}

fn add_auto_curve(
    proj: &mut ProjectState,
    track_idx: usize,
    start_bar: u32,
    len_bars: u32,
    target: AutomationTarget,
    name: &str,
    pts: &[(f32, f32, f32)],
) {
    let start_tick = start_bar * TICKS_PER_BAR;
    let len_ticks = len_bars.max(1) * TICKS_PER_BAR;
    let init_val = pts.first().map(|p| p.1).unwrap_or(0.5);
    let cid = proj.playlist.add_automation_clip(
        track_idx,
        start_tick,
        len_ticks,
        target,
        name.to_string(),
        init_val,
    );
    if let Some(clip) = proj.playlist.clips.iter_mut().find(|c| c.id == cid) {
        if let PlaylistClipKind::Automation { points, .. } = &mut clip.kind {
            points.clear();
            for &(nx, val, tension) in pts {
                points.push(AutomationPoint {
                    tick: (nx.clamp(0.0, 1.0) * len_ticks as f32).round() as u32,
                    value: val.clamp(0.0, 1.0),
                    tension: tension.clamp(-1.0, 1.0),
                });
            }
        }
    }
}

fn make_synth(
    name: &str,
    mixer_track: usize,
    wf: SynthWaveform,
    a: f32,
    d: f32,
    s: f32,
    r: f32,
    cutoff: f32,
    res: f32,
    env_amt: f32,
    vol: f32,
    pan: f32,
) -> Channel {
    let mut ch = Channel::new_poly_synth(name, mixer_track);
    ch.volume = vol;
    ch.pan = pan;
    if let InstrumentKind::PolySynth(ref mut p) = ch.instrument {
        p.waveform = wf;
        p.attack = a;
        p.decay = d;
        p.sustain = s;
        p.release = r;
        p.filter_cutoff = cutoff;
        p.filter_res = res;
        p.filter_env_amt = env_amt;
    }
    ch
}

/// 1. Synthwave / Retro — "Neon Horizon" (112 BPM — 80 Bars ≈ 2:51 full studio track!)
/// Key: A Minor (Am9 -> Fmaj7 -> Cmaj7 -> G6 | Pre/Bridge: Dm9 -> Am9 -> Fmaj7 -> G)
/// 9 Channels: Retro Kick, Gated Snare, Analog Hat, Simmons Toms, Outrun Bass,
///             Juno Pad, Starlight Arp, Synth Brass, Neon Lead, Sparkle Bell (10 ch!)
/// Structure (80 bars):
///   0..8   Intro        (Juno Pad + rising filtered bass + shimmering arp + Tom Fill)
///   8..24  Verse 1      (Driving Outrun bass w/ passing tones, retro drums, Verse Bell motif)
///  24..32  Pre-Chorus   (Dm9->Am9->Fmaj7->G lift, Juno Brass stabs, snare & tom build)
///  32..48  Chorus 1     (Full 8-bar Anthem Neon Lead A+B w/ Slides, Brass, 16th hats, Bell counter)
///  48..60  Breakdown    (Stripped drums, dreamy 8-bar Bell solo over Bridge chords + Build-Up)
///  60..76  Chorus 2     (Climax: Full 10 layers + soaring octave Climax Solo + Tom fills)
///  76..80  Outro        (Filter closing sweep + pad/arp reverb tail + master fade)
fn build_synthwave() -> ProjectState {
    let kick = {
        let mut k = Channel::new_kick("Retro Kick", 1);
        k.volume = 0.96;
        if let InstrumentKind::Kick(ref mut p) = k.instrument {
            p.base_freq = 47.0;
            p.punch_freq = 178.0;
            p.pitch_decay = 0.048;
            p.amp_decay = 0.34;
            p.drive = 1.55;
        }
        k
    };
    let snare = {
        let mut s = Channel::new_snare("Gated Snare", 2);
        s.volume = 0.86;
        if let InstrumentKind::Snare(ref mut p) = s.instrument {
            p.tone_freq = 192.0;
            p.snappy = 0.88;
            p.decay = 0.25;
            p.noise_hp = 1150.0;
        }
        s
    };
    let mut hat = Channel::new_hihat("Analog Hat", 3);
    hat.volume = 0.52;
    hat.pan = 0.14;
    hat.cut_group = 1;
    hat.cut_by = 1;

    // Classic 80s Simmons / LinnDrum pitched Toms using KickVoice pitch tracking!
    let toms = {
        let mut t = Channel::new_kick("Simmons Toms", 4);
        t.volume = 0.78;
        t.pan = -0.10;
        if let InstrumentKind::Kick(ref mut p) = t.instrument {
            p.base_freq = 92.0;
            p.punch_freq = 235.0;
            p.pitch_decay = 0.075;
            p.amp_decay = 0.26;
            p.drive = 1.35;
        }
        t
    };

    let bass = make_synth(
        "Outrun Bass",
        5,
        SynthWaveform::Saw,
        0.003,
        0.10,
        0.52,
        0.06,
        960.0,
        0.34,
        0.58,
        0.84,
        0.0,
    );
    let pad = make_synth(
        "Juno Pad",
        6,
        SynthWaveform::Saw,
        0.14,
        0.42,
        0.74,
        0.44,
        1550.0,
        0.16,
        0.22,
        0.44,
        -0.08,
    );
    let arp = make_synth(
        "Starlight Arp",
        7,
        SynthWaveform::Square,
        0.003,
        0.11,
        0.20,
        0.11,
        2450.0,
        0.24,
        0.42,
        0.40,
        0.24,
    );
    let brass = make_synth(
        "Juno Brass",
        8,
        SynthWaveform::Saw,
        0.026,
        0.26,
        0.58,
        0.24,
        1900.0,
        0.26,
        0.65,
        0.54,
        -0.16,
    );
    let lead = make_synth(
        "Neon Lead",
        9,
        SynthWaveform::Saw,
        0.010,
        0.20,
        0.70,
        0.28,
        4400.0,
        0.26,
        0.38,
        0.70,
        0.04,
    );
    let bell = make_synth(
        "Sparkle Bell",
        10,
        SynthWaveform::Triangle,
        0.004,
        0.26,
        0.18,
        0.36,
        5200.0,
        0.15,
        0.28,
        0.42,
        -0.22,
    );

    let ch_count = 10;
    // Channel indices:
    // 0: Kick, 1: Snare, 2: Hat, 3: Toms, 4: Bass, 5: Pad, 6: Arp, 7: Brass, 8: Lead, 9: Bell
    let mut proj = empty_project(
        112.0,
        0.0,
        vec![kick, snare, hat, toms, bass, pad, arp, brass, lead, bell],
    );

    // --- DRUM PATTERNS ---
    // Pat 0: Verse Drums (4-on-the-floor + gated snare + 8th analog hat)
    let mut d_verse = Pattern::new("Retro Drums A", ch_count, 16);
    for s in [0, 4, 8, 12] {
        d_verse.step_lanes[0].set_step(s, true);
    }
    for s in [4, 12] {
        d_verse.step_lanes[1].set_step(s, true);
    }
    for s in (0..16).step_by(2) {
        d_verse.step_lanes[2].set_step(s, true);
        d_verse.step_lanes[2].velocities[s] = if s % 4 == 2 { 0.72 } else { 0.44 };
    }

    // Pat 1: Chorus Drums (16th hats + syncopated kick pickup + snare punch)
    let mut d_chorus = d_verse.clone();
    d_chorus.name = "Retro Drums B".to_string();
    d_chorus.step_lanes[0].set_step(14, true);
    d_chorus.step_lanes[0].velocities[14] = 0.66;
    for s in 0..16 {
        d_chorus.step_lanes[2].set_step(s, true);
        d_chorus.step_lanes[2].velocities[s] = match s % 4 {
            2 => 0.78,
            0 => 0.48,
            _ => 0.34,
        };
    }

    // Pat 2: 80s Simmons Descending Tom Fill (1 bar — iconic transition!)
    let mut d_tom_fill = Pattern::new("80s Tom Fill", ch_count, 16);
    for s in [0, 4] {
        d_tom_fill.step_lanes[0].set_step(s, true);
    }
    d_tom_fill.step_lanes[1].set_step(4, true);
    for s in [0, 2, 4, 6] {
        d_tom_fill.step_lanes[2].set_step(s, true);
        d_tom_fill.step_lanes[2].velocities[s] = 0.56;
    }
    // Descending LinnDrum/Simmons tom cascade on beats 3 & 4
    d_tom_fill.piano_roll[3] = vec![
        n(72, 192, 36, 0.86), // High Tom
        n(72, 216, 24, 0.74),
        n(67, 240, 36, 0.88), // Mid-High Tom
        n(64, 288, 36, 0.90), // Mid Tom
        n(62, 312, 24, 0.82),
        n(59, 336, 48, 0.95), // Low Floor Tom
    ];

    // Pat 3: Pre-Chorus / Bridge Snare + Tom Build-Up (1 bar)
    let mut d_build = Pattern::new("Snare+Tom Build", ch_count, 16);
    for s in [0, 4, 8] {
        d_build.step_lanes[0].set_step(s, true);
    }
    for s in [0, 2, 4, 6, 8, 9, 10, 11] {
        d_build.step_lanes[1].set_step(s, true);
        d_build.step_lanes[1].velocities[s] = 0.36 + (s as f32 / 11.0) * 0.58;
    }
    d_build.piano_roll[3] = vec![
        n(71, 288, 24, 0.88),
        n(67, 312, 24, 0.90),
        n(64, 336, 24, 0.94),
        n(60, 360, 24, 0.98),
    ];

    // --- 4-BAR HARMONIC OUTRUN BASS PATTERNS ---
    // Pat 4: Main 4-Bar Driving Outrun Bass (Am -> F -> C -> G with melodic passing tones!)
    let mut bass_main = Pattern::new("Outrun Bass Main (4B)", ch_count, 16);
    let main_bars: [(u8, u8, u8); 4] = [
        (45, 43, 41), // Bar 0: Am -> walk down G -> F
        (41, 40, 38), // Bar 1: F  -> walk down E -> D (-> C)
        (36, 40, 41), // Bar 2: C  -> walk up   E -> F (-> G)
        (43, 47, 45), // Bar 3: G  -> turnaround B -> A
    ];
    for (bar, &(root, pass1, pass2)) in main_bars.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for s in 0..16u32 {
            let midi = match s {
                14 => pass1,
                15 => pass2,
                7 | 11 => root + 12, // subtle octave pop on offbeats
                _ => root,
            };
            let vel = match s {
                0 | 4 | 8 | 12 => 0.92,
                14 | 15 => 0.80,
                7 | 11 => 0.72,
                _ => 0.76,
            };
            bass_main.piano_roll[4].push(n(midi, base + s * 24, 20, vel));
        }
    }

    // Pat 5: Pre-Chorus / Bridge 4-Bar Bass (Dm -> Am -> F -> G ascending tension)
    let mut bass_bridge = Pattern::new("Outrun Bass Bridge (4B)", ch_count, 16);
    let br_bars: [(u8, u8, u8); 4] = [
        (38, 41, 43), // Bar 0: Dm -> F -> G (-> Am)
        (45, 43, 41), // Bar 1: Am -> G -> F
        (41, 43, 45), // Bar 2: F  -> G -> A
        (43, 45, 47), // Bar 3: G  -> A -> B (strong lift into Am!)
    ];
    for (bar, &(root, pass1, pass2)) in br_bars.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for s in 0..16u32 {
            let midi = match s {
                14 => pass1,
                15 => pass2,
                7 | 11 => root + 12,
                _ => root,
            };
            let vel = if s % 4 == 0 { 0.90 } else { 0.74 };
            bass_bridge.piano_roll[4].push(n(midi, base + s * 24, 20, vel));
        }
    }

    // --- 4-BAR JUNO PAD PATTERNS ---
    // Pat 6: Main Pad (Am9 -> Fmaj7 -> Cmaj7 -> G6)
    let mut pad_main = Pattern::new("Juno Pad Main (4B)", ch_count, 16);
    let main_chords: [&[u8]; 4] = [
        &[57, 60, 64, 71], // Am9
        &[53, 60, 64, 69], // Fmaj7
        &[55, 59, 60, 64], // Cmaj7
        &[55, 59, 62, 64], // G6
    ];
    for (bar, chord) in main_chords.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for &m in *chord {
            pad_main.piano_roll[5].push(n(m, base, TICKS_PER_BAR - 12, 0.56));
        }
    }

    // Pat 7: Bridge / Pre-Chorus Pad (Dm9 -> Am9 -> Fmaj7 -> Gsus4->G)
    let mut pad_bridge = Pattern::new("Juno Pad Bridge (4B)", ch_count, 16);
    let br_chords: [&[u8]; 3] = [
        &[50, 57, 60, 64], // Dm9
        &[57, 60, 64, 71], // Am9
        &[53, 57, 60, 64], // Fmaj7
    ];
    for (bar, chord) in br_chords.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for &m in *chord {
            pad_bridge.piano_roll[5].push(n(m, base, TICKS_PER_BAR - 12, 0.58));
        }
    }
    // Bar 3: Gsus4 (beats 1-2) resolving to G (beats 3-4)
    let b3 = 3 * TICKS_PER_BAR;
    for &m in &[55u8, 60, 62, 67] {
        pad_bridge.piano_roll[5].push(n(m, b3, 188, 0.58));
    }
    for &m in &[55u8, 59, 62, 67] {
        pad_bridge.piano_roll[5].push(n(m, b3 + 192, 184, 0.62));
    }

    // --- 4-BAR STARLIGHT ARPEGGIO PATTERNS ---
    // Pat 8: Main 4-Bar Arp (flowing 8-note up-down figures per chord)
    let mut arp_main = Pattern::new("Starlight Arp Main (4B)", ch_count, 16);
    let arp_main_seqs: [[u8; 8]; 4] = [
        [69, 72, 76, 79, 76, 72, 71, 72], // Am9
        [65, 69, 72, 76, 72, 69, 67, 69], // Fmaj7
        [64, 67, 72, 76, 72, 67, 71, 67], // Cmaj7
        [62, 67, 71, 74, 71, 67, 64, 67], // G6
    ];
    for (bar, seq) in arp_main_seqs.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for s in 0..16u32 {
            let m = seq[(s % 8) as usize];
            let vel = if s % 4 == 0 { 0.66 } else { 0.48 };
            arp_main.piano_roll[6].push(n(m, base + s * 24, 18, vel));
        }
    }

    // Pat 9: Bridge 4-Bar Arp (Dm9 -> Am9 -> Fmaj7 -> G)
    let mut arp_bridge = Pattern::new("Starlight Arp Bridge (4B)", ch_count, 16);
    let arp_br_seqs: [[u8; 8]; 4] = [
        [62, 65, 69, 72, 76, 72, 69, 65], // Dm9
        [64, 69, 72, 76, 72, 69, 71, 69], // Am9
        [65, 69, 72, 76, 79, 76, 72, 69], // Fmaj7
        [67, 71, 74, 79, 74, 71, 74, 79], // G lift
    ];
    for (bar, seq) in arp_br_seqs.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for s in 0..16u32 {
            let m = seq[(s % 8) as usize];
            let vel = if s % 4 == 0 { 0.64 } else { 0.46 };
            arp_bridge.piano_roll[6].push(n(m, base + s * 24, 18, vel));
        }
    }

    // --- 4-BAR JUNO SYNTH BRASS STABS ---
    // Pat 10: Chorus Brass Stabs (punchy 80s syncopated accents on Am -> F -> C -> G)
    let mut brass_chorus = Pattern::new("Juno Brass Chorus (4B)", ch_count, 16);
    let brass_chords: [&[u8]; 4] = [
        &[57, 60, 64], // Am
        &[53, 57, 60], // F
        &[55, 60, 64], // C
        &[55, 59, 62], // G
    ];
    for (bar, ch) in brass_chords.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for &(off, dur, vel) in &[(0u32, 72u32, 0.72f32), (144, 48, 0.64), (240, 84, 0.70)] {
            for &m in *ch {
                brass_chorus.piano_roll[7].push(n(m, base + off, dur, vel));
            }
        }
    }

    // Pat 11: Pre-Chorus Swelling Brass (Dm -> Am -> F -> G power hits)
    let mut brass_pre = Pattern::new("Juno Brass Pre (4B)", ch_count, 16);
    let pre_chords: [&[u8]; 4] = [
        &[50, 57, 60], // Dm
        &[57, 60, 64], // Am
        &[53, 57, 60], // F
        &[55, 59, 62], // G
    ];
    for (bar, ch) in pre_chords.iter().enumerate() {
        let base = bar as u32 * TICKS_PER_BAR;
        for &(off, dur, vel) in &[(0u32, 144u32, 0.66f32), (192, 144, 0.74)] {
            for &m in *ch {
                brass_pre.piano_roll[7].push(n(m, base + off, dur, vel));
            }
        }
    }

    // --- 8-BAR SINGABLE NEON LEAD ANTHEM MELODIES ---
    // Pat 12: Chorus 1 Full 8-Bar Anthem Theme (A phrase + B soaring answer!)
    let mut lead_anthem = Pattern::new("Neon Anthem Lead (8B)", ch_count, 16);
    let b = TICKS_PER_BAR;
    lead_anthem.piano_roll[8] = vec![
        // Bar 0 (Am9): nostalgic descending motif
        n(76, 0, 120, 0.86),           // E5
        n(74, 144, 48, 0.78),          // D5
        n(72, 192, 72, 0.82),          // C5
        n(71, 264, 48, 0.76),          // B4
        n(72, 312, 72, 0.84),          // C5
        // Bar 1 (Fmaj7): warm lift + Slide to G5
        n(69, b, 72, 0.80),            // A4
        n(72, b + 72, 48, 0.78),       // C5
        n(76, b + 120, 120, 0.88),     // E5
        sl(79, b + 192, 48, 0.86),     // -> slide G5
        n(76, b + 288, 84, 0.82),      // E5
        // Bar 2 (Cmaj7): shimmering hook
        n(79, 2 * b, 120, 0.90),       // G5
        n(76, 2 * b + 144, 48, 0.80),  // E5
        n(74, 2 * b + 192, 72, 0.82),  // D5
        n(72, 2 * b + 264, 48, 0.78),  // C5
        n(74, 2 * b + 312, 72, 0.84),  // D5
        // Bar 3 (G6): open turnaround
        n(74, 3 * b, 96, 0.82),        // D5
        n(71, 3 * b + 96, 96, 0.76),   // B4
        n(67, 3 * b + 192, 72, 0.74),  // G4
        n(71, 3 * b + 264, 48, 0.78),  // B4
        n(74, 3 * b + 312, 72, 0.84),  // D5
        // Bar 4 (Am9): B phrase — emotional octave reach to A5!
        n(76, 4 * b, 72, 0.86),        // E5
        n(79, 4 * b + 72, 72, 0.88),   // G5
        n(81, 4 * b + 144, 144, 0.94), // A5 peak!
        n(79, 4 * b + 288, 48, 0.82),  // G5
        n(76, 4 * b + 336, 48, 0.80),  // E5
        // Bar 5 (Fmaj7): bittersweet descent
        n(77, 5 * b, 96, 0.86),        // F5
        n(76, 5 * b + 96, 96, 0.84),   // E5
        n(72, 5 * b + 192, 72, 0.80),  // C5
        n(76, 5 * b + 264, 48, 0.82),  // E5
        n(74, 5 * b + 312, 72, 0.80),  // D5
        // Bar 6 (Cmaj7): grand sustain
        n(72, 6 * b, 72, 0.82),        // C5
        n(74, 6 * b + 72, 72, 0.84),   // D5
        n(76, 6 * b + 144, 96, 0.88),  // E5
        n(79, 6 * b + 240, 144, 0.92), // G5
        // Bar 7 (G6): graceful resolution with Slide lift back into Am!
        n(74, 7 * b, 144, 0.84),        // D5
        n(71, 7 * b + 144, 120, 0.78),  // B4
        n(74, 7 * b + 264, 114, 0.82),  // D5
        sl(76, 7 * b + 336, 42, 0.84),  // -> slide E5 into Bar 0!
    ];

    // Pat 13: Chorus 2 Climax 8-Bar Synth Solo (soaring high register + Slide bends!)
    let mut lead_solo = Pattern::new("Neon Climax Solo (8B)", ch_count, 16);
    lead_solo.piano_roll[8] = vec![
        // Bar 0 (Am9)
        n(81, 0, 144, 0.92),           // A5
        n(79, 144, 48, 0.84),          // G5
        n(76, 192, 72, 0.86),          // E5
        n(74, 264, 48, 0.80),          // D5
        n(76, 312, 72, 0.88),          // E5
        // Bar 1 (Fmaj7)
        n(72, b, 48, 0.82),            // C5
        n(76, b + 48, 48, 0.84),       // E5
        n(77, b + 96, 120, 0.90),      // F5
        sl(81, b + 168, 48, 0.88),     // -> slide A5
        n(79, b + 240, 72, 0.86),      // G5
        n(76, b + 312, 72, 0.82),      // E5
        // Bar 2 (Cmaj7)
        n(79, 2 * b, 96, 0.90),        // G5
        n(84, 2 * b + 96, 144, 0.95),  // C6 soaring high!
        n(83, 2 * b + 240, 48, 0.84),  // B5
        n(79, 2 * b + 288, 96, 0.86),  // G5
        // Bar 3 (G6)
        n(76, 3 * b, 72, 0.84),        // E5
        n(74, 3 * b + 72, 120, 0.86),  // D5
        n(71, 3 * b + 192, 72, 0.80),  // B4
        n(74, 3 * b + 264, 48, 0.84),  // D5
        n(76, 3 * b + 312, 72, 0.88),  // E5
        // Bar 4 (Am9) — fast 80s hero run with full-length Slide bend to C6
        n(76, 4 * b, 48, 0.86),
        n(79, 4 * b + 48, 48, 0.88),
        n(81, 4 * b + 96, 132, 0.94),
        sl(84, 4 * b + 168, 48, 0.92), // slide up to C6 while A5 sustains
        n(81, 4 * b + 240, 72, 0.88),
        n(79, 4 * b + 312, 72, 0.84),
        // Bar 5 (Fmaj7)
        n(77, 5 * b, 72, 0.86),
        n(76, 5 * b + 72, 72, 0.84),
        n(72, 5 * b + 144, 96, 0.82),
        n(76, 5 * b + 240, 72, 0.86),
        n(79, 5 * b + 312, 72, 0.88),
        // Bar 6 (Cmaj7)
        n(76, 6 * b, 192, 0.90),       // E5 heroic hold
        n(79, 6 * b + 192, 96, 0.92),  // G5
        n(81, 6 * b + 288, 96, 0.94),  // A5
        // Bar 7 (G6 -> resolve to Am)
        n(79, 7 * b, 120, 0.88),       // G5
        n(76, 7 * b + 144, 72, 0.84),  // E5
        n(74, 7 * b + 216, 72, 0.82),  // D5
        n(71, 7 * b + 288, 96, 0.80),  // B4
    ];

    // --- 4-BAR & 8-BAR SPARKLE BELL MOTIFS (chord-aware!) ---
    // Pat 14: Verse Bell Counter-Melody (4 bars following Am -> F -> C -> G)
    let mut bell_verse = Pattern::new("Bell Verse (4B)", ch_count, 16);
    bell_verse.piano_roll[9] = vec![
        // Bar 0 (Am)
        n(76, 0, 72, 0.56),
        n(72, 144, 48, 0.50),
        n(71, 240, 72, 0.54),
        // Bar 1 (F)
        n(72, b, 72, 0.56),
        n(69, b + 144, 48, 0.50),
        n(76, b + 240, 72, 0.58),
        // Bar 2 (C)
        n(79, 2 * b, 72, 0.58),
        n(76, 2 * b + 144, 48, 0.52),
        n(72, 2 * b + 240, 72, 0.54),
        // Bar 3 (G)
        n(74, 3 * b, 96, 0.58),
        n(71, 3 * b + 192, 72, 0.50),
        n(74, 3 * b + 288, 72, 0.54),
    ];

    // Pat 15: Midnight Breakdown Dreamy Bell Solo (8 bars over Dm9->Am9->Fmaj7->G x2)
    let mut bell_break = Pattern::new("Midnight Bell Solo (8B)", ch_count, 16);
    bell_break.piano_roll[9] = vec![
        // Bar 0 (Dm9)
        n(76, 0, 120, 0.64),
        n(74, 144, 96, 0.60),
        n(72, 264, 96, 0.58),
        // Bar 1 (Am9)
        n(71, b, 144, 0.62),
        n(69, b + 192, 144, 0.58),
        // Bar 2 (Fmaj7)
        n(72, 2 * b, 96, 0.62),
        n(76, 2 * b + 120, 120, 0.66),
        n(72, 2 * b + 264, 96, 0.58),
        // Bar 3 (G)
        n(74, 3 * b, 192, 0.64),
        n(79, 3 * b + 240, 120, 0.62),
        // Bar 4 (Dm9)
        n(77, 4 * b, 120, 0.66),
        n(76, 4 * b + 144, 96, 0.62),
        n(74, 4 * b + 264, 96, 0.60),
        // Bar 5 (Am9)
        n(76, 5 * b, 168, 0.66),
        n(72, 5 * b + 192, 144, 0.60),
        // Bar 6 (Fmaj7)
        n(69, 6 * b, 96, 0.60),
        n(72, 6 * b + 96, 96, 0.64),
        n(76, 6 * b + 192, 168, 0.68),
        // Bar 7 (G lift)
        n(79, 7 * b, 144, 0.68),
        n(74, 7 * b + 192, 168, 0.64),
    ];

    proj.patterns = vec![
        d_verse,      // 0 (1B)
        d_chorus,     // 1 (1B)
        d_tom_fill,   // 2 (1B)
        d_build,      // 3 (1B)
        bass_main,    // 4 (4B)
        bass_bridge,  // 5 (4B)
        pad_main,     // 6 (4B)
        pad_bridge,   // 7 (4B)
        arp_main,     // 8 (4B)
        arp_bridge,   // 9 (4B)
        brass_chorus, // 10 (4B)
        brass_pre,    // 11 (4B)
        lead_anthem,  // 12 (8B)
        lead_solo,    // 13 (8B)
        bell_verse,   // 14 (4B)
        bell_break,   // 15 (8B)
    ];

    // Helper for multi-bar clips (4B / 8B)
    let add_clip = |pr: &mut ProjectState, tr: usize, bar: u32, len_bars: u32, pat: usize| {
        pr.playlist
            .add_pattern_clip(tr, bar * TICKS_PER_BAR, len_bars * TICKS_PER_BAR, pat);
    };

    // === 80-BAR ARRANGEMENT (≈ 2:51 at 112 BPM) ===
    // Neon retro track naming & palette for the Playlist
    let pl_meta: [(&str, [u8; 3]); 10] = [
        ("Drums & Toms", [255, 118, 68]),
        ("Outrun Bass", [0, 212, 224]),
        ("Juno Pad", [168, 108, 255]),
        ("Starlight Arp", [72, 218, 172]),
        ("Juno Brass", [255, 178, 64]),
        ("Neon Lead", [255, 76, 172]),
        ("Sparkle Bell", [122, 188, 255]),
        ("Bass Filter Auto", [0, 190, 210]),
        ("Pad Swell Auto", [185, 130, 255]),
        ("Master Fade Auto", [255, 136, 96]),
    ];
    for (idx, &(tname, col)) in pl_meta.iter().enumerate() {
        if let Some(tr) = proj.playlist.tracks.get_mut(idx) {
            tr.name = tname.to_string();
            tr.color = col;
        }
    }

    // Track 0: Drums & 80s Tom Fills
    add_clip(&mut proj, 0, 7, 1, 2); // Intro -> Verse Tom Fill!
    add_bars(&mut proj, 0, 8, 7, 0); // Verse 1A
    add_clip(&mut proj, 0, 15, 1, 2); // Mid-verse Tom Fill
    add_bars(&mut proj, 0, 16, 7, 0); // Verse 1B
    add_clip(&mut proj, 0, 23, 1, 2); // Verse -> Pre-Chorus Tom Fill
    add_bars(&mut proj, 0, 24, 7, 0); // Pre-Chorus
    add_clip(&mut proj, 0, 31, 1, 3); // Pre-Chorus -> Chorus Snare+Tom Build!
    add_bars(&mut proj, 0, 32, 7, 1); // Chorus 1A
    add_clip(&mut proj, 0, 39, 1, 2); // Mid-chorus Tom Fill
    add_bars(&mut proj, 0, 40, 7, 1); // Chorus 1B
    add_clip(&mut proj, 0, 47, 1, 2); // Chorus -> Midnight Breakdown Tom Fill
    // 48..56: Midnight Breakdown (no drums — pure space!)
    add_bars(&mut proj, 0, 56, 3, 0); // Build-Up return
    add_clip(&mut proj, 0, 59, 1, 3); // Final Build-Up Snare+Tom!
    add_bars(&mut proj, 0, 60, 7, 1); // Chorus 2A
    add_clip(&mut proj, 0, 67, 1, 2); // Tom Fill into Climax Solo!
    add_bars(&mut proj, 0, 68, 7, 1); // Chorus 2B Climax
    add_clip(&mut proj, 0, 75, 1, 2); // Outro Tom Fill

    // Track 1: Outrun Bass (4B blocks — starts muffled right at Bar 0 for iconic intro pulse!)
    for &bar in &[0u32, 4, 8, 12, 16, 20, 32, 36, 40, 44, 60, 64, 68, 72, 76] {
        add_clip(&mut proj, 1, bar, 4, 4);
    }
    for &bar in &[24u32, 28, 56] {
        add_clip(&mut proj, 1, bar, 4, 5);
    }

    // Track 2: Juno Pad (4B blocks across the entire 80-bar track)
    for &bar in &[0u32, 4, 8, 12, 16, 20, 32, 36, 40, 44, 60, 64, 68, 72, 76] {
        add_clip(&mut proj, 2, bar, 4, 6);
    }
    for &bar in &[24u32, 28, 48, 52, 56] {
        add_clip(&mut proj, 2, bar, 4, 7);
    }

    // Track 3: Starlight Arp (4B blocks)
    for &bar in &[4u32, 8, 12, 16, 20, 32, 36, 40, 44, 60, 64, 68, 72, 76] {
        add_clip(&mut proj, 3, bar, 4, 8);
    }
    for &bar in &[24u32, 28, 52, 56] {
        add_clip(&mut proj, 3, bar, 4, 9);
    }

    // Track 4: Juno Brass Stabs (Pre-Chorus & Choruses)
    add_clip(&mut proj, 4, 24, 4, 11);
    add_clip(&mut proj, 4, 28, 4, 11);
    add_clip(&mut proj, 4, 32, 4, 10);
    add_clip(&mut proj, 4, 36, 4, 10);
    add_clip(&mut proj, 4, 40, 4, 10);
    add_clip(&mut proj, 4, 44, 4, 10);
    add_clip(&mut proj, 4, 56, 4, 11);
    add_clip(&mut proj, 4, 60, 4, 10);
    add_clip(&mut proj, 4, 64, 4, 10);
    add_clip(&mut proj, 4, 68, 4, 10);
    add_clip(&mut proj, 4, 72, 4, 10);

    // Track 5: Neon Lead (8B Anthem in Chorus 1, Anthem + Climax Solo in Chorus 2!)
    add_clip(&mut proj, 5, 32, 8, 12);
    add_clip(&mut proj, 5, 40, 8, 12);
    add_clip(&mut proj, 5, 60, 8, 12);
    add_clip(&mut proj, 5, 68, 8, 13); // Final Climax Solo!

    // Track 6: Sparkle Bell (Verse 1B, Chorus 1B, Midnight Breakdown Solo, Chorus 2B)
    add_clip(&mut proj, 6, 16, 4, 14);
    add_clip(&mut proj, 6, 20, 4, 14);
    add_clip(&mut proj, 6, 40, 4, 14);
    add_clip(&mut proj, 6, 44, 4, 14);
    add_clip(&mut proj, 6, 48, 8, 15); // 8-bar Midnight Breakdown Bell Solo!
    add_clip(&mut proj, 6, 68, 4, 14);
    add_clip(&mut proj, 6, 72, 4, 14);

    // Time Markers
    proj.playlist.add_marker(0, "Intro");
    proj.playlist.add_marker(8 * TICKS_PER_BAR, "Verse 1");
    proj.playlist.add_marker(24 * TICKS_PER_BAR, "Pre-Chorus");
    proj.playlist.add_marker(32 * TICKS_PER_BAR, "Chorus 1");
    proj.playlist.add_marker(48 * TICKS_PER_BAR, "Breakdown");
    proj.playlist.add_marker(56 * TICKS_PER_BAR, "Build-Up");
    proj.playlist.add_marker(60 * TICKS_PER_BAR, "Chorus 2");
    proj.playlist.add_marker(68 * TICKS_PER_BAR, "Climax Solo");
    proj.playlist.add_marker(76 * TICKS_PER_BAR, "Outro");
    proj.playlist.loop_enabled = true;
    proj.playlist.loop_start_tick = 0;
    proj.playlist.loop_end_tick = 80 * TICKS_PER_BAR;

    // === STUDIO MIXER & FX CHAIN ===
    for (idx, name) in [
        (1usize, "Retro Kick"),
        (2, "Gated Snare"),
        (3, "Analog Hat"),
        (4, "Simmons Toms"),
        (5, "Outrun Bass"),
        (6, "Juno Pad"),
        (7, "Starlight Arp"),
        (8, "Juno Brass"),
        (9, "Neon Lead"),
        (10, "Sparkle Bell"),
    ] {
        proj.mixer.tracks[idx].name = name.to_string();
    }

    // Insert 1 (Kick): warm punch EQ
    proj.mixer.tracks[1].fx_slots[0].fx_type = FxType::Eq3Band;
    proj.mixer.tracks[1].fx_slots[0].eq.low_gain_db = 3.0;
    proj.mixer.tracks[1].fx_slots[0].eq.high_gain_db = 1.5;

    // Insert 2 (Gated Snare): big 80s Reverb + Saturation punch
    proj.mixer.tracks[2].fx_slots[0].fx_type = FxType::Saturation;
    proj.mixer.tracks[2].fx_slots[0].saturation.drive = 2.0;
    proj.mixer.tracks[2].fx_slots[0].saturation.mix = 0.35;
    proj.mixer.tracks[2].fx_slots[1].fx_type = FxType::Reverb;
    proj.mixer.tracks[2].fx_slots[1].reverb.room_size = 0.78;
    proj.mixer.tracks[2].fx_slots[1].reverb.damping = 0.28;
    proj.mixer.tracks[2].fx_slots[1].reverb.mix = 0.44;

    // Insert 4 (Simmons Toms): lush 80s tom reverb + slight pan width
    proj.mixer.tracks[4].send_target = Some(16);
    proj.mixer.tracks[4].send_amount = 0.48;

    // Insert 5 (Outrun Bass): Kick Sidechain + Automated LP Filter + Analog Tape Drive
    proj.mixer.tracks[5].sidechain_source = Some(1);
    proj.mixer.tracks[5].sidechain_amount = 0.56;
    proj.mixer.tracks[5].fx_slots[0].fx_type = FxType::BiquadFilter;
    proj.mixer.tracks[5].fx_slots[0].filter.mode = FilterMode::LowPass;
    proj.mixer.tracks[5].fx_slots[0].filter.cutoff = 1250.0;
    proj.mixer.tracks[5].fx_slots[0].filter.resonance = 1.45;
    proj.mixer.tracks[5].fx_slots[1].fx_type = FxType::Saturation;
    proj.mixer.tracks[5].fx_slots[1].saturation.drive = 1.9;
    proj.mixer.tracks[5].fx_slots[1].saturation.mix = 0.38;

    // Insert 6 (Juno Pad): Sidechain + High-clean EQ + Lush Chorus + Widener + Reverb Send
    proj.mixer.tracks[6].sidechain_source = Some(1);
    proj.mixer.tracks[6].sidechain_amount = 0.40;
    proj.mixer.tracks[6].fx_slots[0].fx_type = FxType::Eq3Band;
    proj.mixer.tracks[6].fx_slots[0].eq.low_gain_db = -5.0; // leave room for Outrun Bass!
    proj.mixer.tracks[6].fx_slots[0].eq.high_gain_db = 2.0;
    proj.mixer.tracks[6].fx_slots[1].fx_type = FxType::Chorus;
    proj.mixer.tracks[6].fx_slots[1].chorus.rate_hz = 0.85;
    proj.mixer.tracks[6].fx_slots[1].chorus.depth = 0.68;
    proj.mixer.tracks[6].fx_slots[1].chorus.mix = 0.56;
    proj.mixer.tracks[6].fx_slots[2].fx_type = FxType::Widener;
    proj.mixer.tracks[6].fx_slots[2].widener.width = 1.55;
    proj.mixer.tracks[6].send_target = Some(16);
    proj.mixer.tracks[6].send_amount = 0.42;

    // Insert 7 (Starlight Arp): Delay + Reverb dual sends
    proj.mixer.tracks[7].send_target = Some(15);
    proj.mixer.tracks[7].send_amount = 0.36;
    proj.mixer.tracks[7].send2_target = Some(16);
    proj.mixer.tracks[7].send2_amount = 0.24;

    // Insert 8 (Juno Brass): Chorus + Reverb Send
    proj.mixer.tracks[8].sidechain_source = Some(1);
    proj.mixer.tracks[8].sidechain_amount = 0.34;
    proj.mixer.tracks[8].fx_slots[0].fx_type = FxType::Chorus;
    proj.mixer.tracks[8].fx_slots[0].chorus.depth = 0.50;
    proj.mixer.tracks[8].fx_slots[0].chorus.mix = 0.45;
    proj.mixer.tracks[8].send_target = Some(16);
    proj.mixer.tracks[8].send_amount = 0.36;

    // Insert 9 (Neon Lead): Chorus + Widener + Dual Delay/Reverb Sends
    proj.mixer.tracks[9].fx_slots[0].fx_type = FxType::Eq3Band;
    proj.mixer.tracks[9].fx_slots[0].eq.low_gain_db = -3.5;
    proj.mixer.tracks[9].fx_slots[0].eq.high_gain_db = 2.5;
    proj.mixer.tracks[9].fx_slots[1].fx_type = FxType::Chorus;
    proj.mixer.tracks[9].fx_slots[1].chorus.rate_hz = 1.15;
    proj.mixer.tracks[9].fx_slots[1].chorus.depth = 0.52;
    proj.mixer.tracks[9].fx_slots[1].chorus.mix = 0.46;
    proj.mixer.tracks[9].fx_slots[2].fx_type = FxType::Widener;
    proj.mixer.tracks[9].fx_slots[2].widener.width = 1.60;
    proj.mixer.tracks[9].send_target = Some(15);
    proj.mixer.tracks[9].send_amount = 0.38;
    proj.mixer.tracks[9].send2_target = Some(16);
    proj.mixer.tracks[9].send2_amount = 0.34;

    // Insert 10 (Sparkle Bell): Shimmering Delay + Reverb
    proj.mixer.tracks[10].send_target = Some(15);
    proj.mixer.tracks[10].send_amount = 0.42;
    proj.mixer.tracks[10].send2_target = Some(16);
    proj.mixer.tracks[10].send2_amount = 0.48;

    // Bus 15: Ping-Pong Dotted 8th Stereo Delay
    proj.mixer.tracks[15].name = "Delay Bus".to_string();
    proj.mixer.tracks[15].fx_slots[0].fx_type = FxType::StereoDelay;
    proj.mixer.tracks[15].fx_slots[0].delay.sync = DelaySync::DottedEighth;
    proj.mixer.tracks[15].fx_slots[0].delay.feedback = 0.48;
    proj.mixer.tracks[15].fx_slots[0].delay.mix = 0.90;
    proj.mixer.tracks[15].fx_slots[0].delay.ping_pong = true;

    // Bus 16: Lush 80s Hall Reverb
    proj.mixer.tracks[16].name = "Reverb Bus".to_string();
    proj.mixer.tracks[16].fx_slots[0].fx_type = FxType::Reverb;
    proj.mixer.tracks[16].fx_slots[0].reverb.room_size = 0.85;
    proj.mixer.tracks[16].fx_slots[0].reverb.damping = 0.32;
    proj.mixer.tracks[16].fx_slots[0].reverb.mix = 0.90;

    // Master Bus: Analog Tape Glue + Bus Compressor
    proj.mixer.tracks[0].fx_slots[0].fx_type = FxType::Saturation;
    proj.mixer.tracks[0].fx_slots[0].saturation.drive = 1.35;
    proj.mixer.tracks[0].fx_slots[0].saturation.mix = 0.25;
    proj.mixer.tracks[0].fx_slots[1].fx_type = FxType::Compressor;
    proj.mixer.tracks[0].fx_slots[1].compressor.threshold_db = -10.0;
    proj.mixer.tracks[0].fx_slots[1].compressor.ratio = 2.8;
    proj.mixer.tracks[0].fx_slots[1].compressor.makeup_db = 1.5;

    // === AUTOMATION CLIPS (full 0..80 coverage so seeking & looping always stay exact!) ===
    // Track 7: Outrun Bass LP Filter (40 Hz * 350^n) — contiguous per-section sweeps
    add_auto_curve(
        &mut proj,
        7,
        0,
        8,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Intro Bass Open",
        &[(0.0, 0.10, 0.20), (0.5, 0.28, 0.15), (1.0, 0.52, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        7,
        8,
        16,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Verse Bass Drive",
        &[(0.0, 0.52, 0.0), (0.5, 0.56, 0.0), (1.0, 0.58, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        7,
        24,
        8,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Pre-Chorus Sweep",
        &[(0.0, 0.44, 0.22), (1.0, 0.80, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        7,
        32,
        16,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Chorus 1 Open",
        &[(0.0, 0.72, 0.0), (0.5, 0.76, 0.0), (1.0, 0.70, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        7,
        48,
        12,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Break & Build",
        &[(0.0, 0.24, 0.0), (0.66, 0.28, 0.25), (1.0, 0.86, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        7,
        60,
        16,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Chorus 2 Climax",
        &[(0.0, 0.76, 0.0), (0.5, 0.84, 0.0), (1.0, 0.74, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        7,
        76,
        4,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Outro Close",
        &[(0.0, 0.72, 0.0), (1.0, 0.08, 0.25)],
    );

    // Track 8: Juno Pad Breathing Dynamics (MixerVolume: norm * 1.5 -> 0.67 = unity)
    add_auto_curve(
        &mut proj,
        8,
        0,
        80,
        AutomationTarget::MixerVolume { track_idx: 6 },
        "Juno Pad Swell",
        &[
            (0.00, 0.36, -0.15), // Bar 0: gentle analog intro rise
            (0.10, 0.60, 0.0),   // Bar 8: Verse 1
            (0.30, 0.56, 0.10),  // Bar 24: Pre-Chorus lift
            (0.40, 0.68, 0.0),   // Bar 32: Chorus 1 lush
            (0.60, 0.66, -0.15), // Bar 48: Midnight Breakdown swell starts
            (0.67, 0.80, 0.0),   // Bar 54: Dreamy Breakdown peak
            (0.75, 0.68, 0.0),   // Bar 60: Chorus 2 Climax
            (0.95, 0.64, 0.15),  // Bar 76: Outro tail
            (1.00, 0.24, 0.0),   // Bar 80: Soft fade
        ],
    );

    // Track 9: Master Volume (flat unity 0.60 = 0.90 linear gain until Bar 76, then clean fade!)
    add_auto_curve(
        &mut proj,
        9,
        0,
        80,
        AutomationTarget::MixerVolume { track_idx: 0 },
        "Master Outro",
        &[
            (0.00, 0.60, 0.0),
            (0.95, 0.60, 0.22),
            (1.00, 0.04, 0.0),
        ],
    );

    proj
}

/// 2. House Groove (128 BPM — 64 Bars ≈ 2:00 full club track)
fn build_house_groove() -> ProjectState {
    let kick = Channel::new_kick("House Kick", 1);
    let snare = Channel::new_snare("Clap/Snare", 2);
    let hat = Channel::new_hihat("Offbeat Hat", 3);
    let bass = make_synth(
        "House Bass",
        4,
        SynthWaveform::Saw,
        0.004,
        0.13,
        0.34,
        0.09,
        580.0,
        0.30,
        0.55,
        0.86,
        0.0,
    );
    let chords = make_synth(
        "Deep Stabs",
        5,
        SynthWaveform::Saw,
        0.006,
        0.18,
        0.22,
        0.18,
        2400.0,
        0.20,
        0.35,
        0.56,
        -0.12,
    );
    let lead = make_synth(
        "Pluck Lead",
        6,
        SynthWaveform::Triangle,
        0.004,
        0.20,
        0.28,
        0.24,
        3600.0,
        0.24,
        0.32,
        0.60,
        0.14,
    );
    let arp = make_synth(
        "Acid Top",
        7,
        SynthWaveform::Square,
        0.003,
        0.09,
        0.18,
        0.08,
        1800.0,
        0.48,
        0.50,
        0.38,
        -0.20,
    );
    let ch_count = 7;
    let mut proj = empty_project(128.0, 0.14, vec![kick, snare, hat, bass, chords, lead, arp]);

    let mut d_intro = Pattern::new("Intro Drums", ch_count, 16);
    for s in [0, 4, 8, 12] {
        d_intro.step_lanes[0].set_step(s, true);
    }
    for s in [2, 6, 10, 14] {
        d_intro.step_lanes[2].set_step(s, true);
        d_intro.step_lanes[2].velocities[s] = 0.56;
    }

    let mut d_main = Pattern::new("Main Drums", ch_count, 16);
    for s in [0, 4, 8, 12] {
        d_main.step_lanes[0].set_step(s, true);
    }
    for s in [4, 12] {
        d_main.step_lanes[1].set_step(s, true);
    }
    for s in [2, 6, 10, 14] {
        d_main.step_lanes[2].set_step(s, true);
        d_main.step_lanes[2].velocities[s] = 0.84;
    }
    for s in [7, 15] {
        d_main.step_lanes[2].set_step(s, true);
        d_main.step_lanes[2].velocities[s] = 0.42;
    }

    let mut d_fill = Pattern::new("Build Roll", ch_count, 16);
    for s in [0, 4, 8, 12] {
        d_fill.step_lanes[0].set_step(s, true);
    }
    for s in [0, 2, 4, 6, 8, 9, 10, 11, 12, 13, 14, 15] {
        d_fill.step_lanes[1].set_step(s, true);
        d_fill.step_lanes[1].velocities[s] = 0.34 + (s as f32 / 15.0) * 0.62;
    }

    let mut bass_a = Pattern::new("Bass Am", ch_count, 16);
    bass_a.piano_roll[3] = vec![
        n(45, 48, 36, 0.90),
        n(45, 120, 24, 0.72),
        n(48, 168, 36, 0.88),
        n(43, 240, 36, 0.82),
        n(45, 312, 36, 0.88),
        n(48, 360, 24, 0.74),
    ];
    let mut bass_b = Pattern::new("Bass F-G", ch_count, 16);
    bass_b.piano_roll[3] = vec![
        n(41, 48, 36, 0.90),
        n(53, 120, 24, 0.78),
        n(43, 192, 36, 0.88),
        n(48, 264, 36, 0.84),
        n(45, 336, 36, 0.88),
    ];

    let mut stab_a = Pattern::new("Stabs Am7", ch_count, 16);
    for &st in &[0u32, 72, 144, 240, 312] {
        for &m in &[57u8, 60, 64, 67] {
            stab_a.piano_roll[4].push(n(m, st, 34, 0.56));
        }
    }
    let mut stab_b = Pattern::new("Stabs Fmaj7", ch_count, 16);
    for &st in &[0u32, 72, 144, 240, 312] {
        for &m in &[53u8, 57, 60, 64] {
            stab_b.piano_roll[4].push(n(m, st, 34, 0.56));
        }
    }

    let mut lead_a = Pattern::new("Lead A", ch_count, 16);
    lead_a.piano_roll[5] = vec![
        n(72, 0, 48, 0.78),
        n(74, 72, 36, 0.74),
        n(76, 120, 48, 0.84),
        n(72, 192, 48, 0.76),
        n(69, 264, 48, 0.80),
        n(71, 312, 36, 0.72),
        n(72, 360, 24, 0.70),
    ];
    let mut lead_b = Pattern::new("Lead B", ch_count, 16);
    lead_b.piano_roll[5] = vec![
        n(76, 0, 48, 0.82),
        n(79, 72, 36, 0.80),
        n(76, 120, 48, 0.84),
        n(74, 192, 48, 0.76),
        n(72, 240, 48, 0.78),
        n(74, 312, 60, 0.82),
    ];

    let mut acid = Pattern::new("Acid Riff", ch_count, 16);
    for (s, m) in [
        (0u32, 69u8),
        (3, 72),
        (6, 76),
        (8, 72),
        (10, 69),
        (12, 67),
        (14, 72),
    ] {
        acid.piano_roll[6].push(n(m, s * 24, 18, 0.62));
    }

    proj.patterns = vec![
        d_intro, d_main, d_fill, bass_a, bass_b, stab_a, stab_b, lead_a, lead_b, acid,
    ];

    // 64-bar arrangement
    add_bars(&mut proj, 0, 0, 8, 0);
    add_bars(&mut proj, 0, 8, 7, 1);
    add_bars(&mut proj, 0, 15, 1, 2);
    add_bars(&mut proj, 0, 16, 16, 1);
    add_bars(&mut proj, 0, 39, 1, 2);
    add_bars(&mut proj, 0, 40, 16, 1);
    add_bars(&mut proj, 0, 56, 8, 0);

    add_chord_prog(&mut proj, 1, 16, 16, &[3, 3, 4, 3]);
    add_chord_prog(&mut proj, 1, 40, 16, &[3, 4, 3, 4]);

    add_chord_prog(&mut proj, 2, 8, 56, &[5, 5, 6, 6]);
    add_chord_prog(&mut proj, 3, 24, 8, &[7, 8]);
    add_chord_prog(&mut proj, 3, 40, 16, &[7, 8]);
    add_bars(&mut proj, 4, 44, 12, 9);

    proj.playlist.add_marker(0, "Intro");
    proj.playlist.add_marker(8 * TICKS_PER_BAR, "Groove");
    proj.playlist.add_marker(16 * TICKS_PER_BAR, "Drop A");
    proj.playlist.add_marker(32 * TICKS_PER_BAR, "Break");
    proj.playlist.add_marker(40 * TICKS_PER_BAR, "Drop B");
    proj.playlist.add_marker(56 * TICKS_PER_BAR, "Outro");
    proj.playlist.loop_enabled = true;
    proj.playlist.loop_start_tick = 0;
    proj.playlist.loop_end_tick = 64 * TICKS_PER_BAR;

    proj.mixer.tracks[4].sidechain_source = Some(1);
    proj.mixer.tracks[4].sidechain_amount = 0.68;
    proj.mixer.tracks[5].sidechain_source = Some(1);
    proj.mixer.tracks[5].sidechain_amount = 0.50;
    proj.mixer.tracks[5].fx_slots[0].fx_type = FxType::BiquadFilter;
    proj.mixer.tracks[5].fx_slots[0].filter.mode = FilterMode::LowPass;
    proj.mixer.tracks[5].fx_slots[0].filter.cutoff = 2200.0;
    proj.mixer.tracks[5].send_target = Some(15);
    proj.mixer.tracks[5].send_amount = 0.25;
    proj.mixer.tracks[5].send2_target = Some(16);
    proj.mixer.tracks[5].send2_amount = 0.30;
    proj.mixer.tracks[6].send_target = Some(15);
    proj.mixer.tracks[6].send_amount = 0.34;
    proj.mixer.tracks[7].send_target = Some(15);
    proj.mixer.tracks[7].send_amount = 0.30;
    proj.mixer.tracks[15].name = "Delay Bus".to_string();
    proj.mixer.tracks[15].fx_slots[0].fx_type = FxType::StereoDelay;
    proj.mixer.tracks[15].fx_slots[0].delay.sync = DelaySync::DottedEighth;
    proj.mixer.tracks[15].fx_slots[0].delay.mix = 0.88;
    proj.mixer.tracks[16].name = "Reverb Bus".to_string();
    proj.mixer.tracks[16].fx_slots[0].fx_type = FxType::Reverb;
    proj.mixer.tracks[16].fx_slots[0].reverb.room_size = 0.74;
    proj.mixer.tracks[16].fx_slots[0].reverb.mix = 0.85;
    proj.mixer.tracks[0].fx_slots[0].fx_type = FxType::Compressor;

    add_auto_curve(
        &mut proj,
        5,
        8,
        8,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Build Sweep",
        &[(0.0, 0.14, 0.2), (1.0, 0.86, 0.0)],
    );
    add_auto_curve(
        &mut proj,
        5,
        32,
        8,
        AutomationTarget::FxFilterCutoff {
            track_idx: 5,
            slot_idx: 0,
        },
        "Break Filter",
        &[(0.0, 0.7, 0.0), (0.5, 0.16, 0.25), (1.0, 0.92, 0.0)],
    );

    proj
}

/// 3. Lo-Fi Chill (85 BPM — 44 Bars ≈ 2:04 full jazz-hop beat)
fn build_lofi_chill() -> ProjectState {
    let mut kick = Channel::new_kick("Dusty Kick", 1);
    if let InstrumentKind::Kick(ref mut k) = kick.instrument {
        k.punch_freq = 128.0;
        k.amp_decay = 0.32;
        k.drive = 1.15;
    }
    let snare = Channel::new_snare("Soft Snare", 2);
    let hat = Channel::new_hihat("Brush Hat", 3);
    let keys = make_synth(
        "Warm Rhodes",
        4,
        SynthWaveform::Triangle,
        0.025,
        0.44,
        0.62,
        0.48,
        1180.0,
        0.14,
        0.20,
        0.62,
        -0.06,
    );
    let bass = make_synth(
        "Jazz Bass",
        5,
        SynthWaveform::Sine,
        0.012,
        0.35,
        0.65,
        0.22,
        420.0,
        0.10,
        0.15,
        0.82,
        0.0,
    );
    let mel = make_synth(
        "Tape Flute",
        6,
        SynthWaveform::Sine,
        0.035,
        0.32,
        0.40,
        0.45,
        2400.0,
        0.12,
        0.15,
        0.54,
        0.16,
    );
    let ch_count = 6;
    let mut proj = empty_project(85.0, 0.32, vec![kick, snare, hat, keys, bass, mel]);

    let make_ch = |name: &str, notes_list: &[u8]| -> Pattern {
        let mut p = Pattern::new(name, ch_count, 16);
        for &m in notes_list {
            p.piano_roll[3].push(n(m, 0, TICKS_PER_BAR - 20, 0.58));
        }
        p
    };
    let c_dm9 = make_ch("Dm9", &[50, 53, 57, 60, 64]);
    let c_g13 = make_ch("G13", &[43, 53, 57, 59, 64]);
    let c_cmaj9 = make_ch("Cmaj9", &[48, 52, 55, 59, 62]);
    let c_a7 = make_ch("A7", &[45, 52, 55, 61]);

    let mut d_a = Pattern::new("Lo-Fi A", ch_count, 16);
    for s in [0, 7, 10] {
        d_a.step_lanes[0].set_step(s, true);
    }
    for s in [4, 12] {
        d_a.step_lanes[1].set_step(s, true);
        d_a.step_lanes[1].velocities[s] = 0.68;
    }
    for s in (0..16).step_by(2) {
        d_a.step_lanes[2].set_step(s, true);
        d_a.step_lanes[2].velocities[s] = if s % 4 == 0 { 0.56 } else { 0.36 };
    }
    let mut d_b = d_a.clone();
    d_b.name = "Lo-Fi B".to_string();
    d_b.step_lanes[0].set_step(15, true);
    d_b.step_lanes[0].velocities[15] = 0.52;
    d_b.step_lanes[1].set_step(14, true);
    d_b.step_lanes[1].velocities[14] = 0.42;

    let mut bass_walk = Pattern::new("Walking Bass", ch_count, 16);
    bass_walk.piano_roll[4] = vec![
        n(38, 0, 120, 0.80),
        n(41, 144, 48, 0.72),
        n(43, 192, 120, 0.78),
        n(45, 336, 48, 0.70),
    ];

    let mut mel_a = Pattern::new("Melody A", ch_count, 16);
    mel_a.piano_roll[5] = vec![
        n(69, 48, 72, 0.66),
        n(65, 144, 48, 0.58),
        n(67, 216, 72, 0.68),
        n(64, 312, 60, 0.56),
    ];
    let mut mel_b = Pattern::new("Melody B", ch_count, 16);
    mel_b.piano_roll[5] = vec![
        n(72, 0, 72, 0.68),
        n(71, 96, 48, 0.60),
        n(69, 168, 72, 0.66),
        n(67, 264, 48, 0.58),
        n(64, 312, 60, 0.54),
    ];

    proj.patterns = vec![c_dm9, c_g13, c_cmaj9, c_a7, d_a, d_b, bass_walk, mel_a, mel_b];

    add_chord_prog(&mut proj, 0, 0, 44, &[0, 1, 2, 3]);
    add_chord_prog(&mut proj, 1, 4, 20, &[4, 5]);
    add_chord_prog(&mut proj, 1, 28, 12, &[4, 5]);
    add_bars(&mut proj, 2, 4, 20, 6);
    add_bars(&mut proj, 2, 28, 12, 6);
    add_chord_prog(&mut proj, 3, 12, 12, &[7, 8]);
    add_chord_prog(&mut proj, 3, 28, 12, &[7, 8]);

    proj.playlist.add_marker(0, "Intro");
    proj.playlist.add_marker(4 * TICKS_PER_BAR, "Verse 1");
    proj.playlist.add_marker(12 * TICKS_PER_BAR, "Hook 1");
    proj.playlist.add_marker(24 * TICKS_PER_BAR, "Bridge");
    proj.playlist.add_marker(28 * TICKS_PER_BAR, "Hook 2");
    proj.playlist.add_marker(40 * TICKS_PER_BAR, "Outro");
    proj.playlist.loop_enabled = true;
    proj.playlist.loop_start_tick = 0;
    proj.playlist.loop_end_tick = 44 * TICKS_PER_BAR;

    proj.mixer.tracks[4].fx_slots[0].fx_type = FxType::Saturation;
    proj.mixer.tracks[4].fx_slots[0].saturation.drive = 2.6;
    proj.mixer.tracks[4].fx_slots[1].fx_type = FxType::Bitcrusher;
    proj.mixer.tracks[4].fx_slots[1].bitcrusher.bits = 11.0;
    proj.mixer.tracks[4].fx_slots[1].bitcrusher.downsample = 2;
    proj.mixer.tracks[4].fx_slots[1].bitcrusher.mix = 0.28;
    proj.mixer.tracks[4].fx_slots[2].fx_type = FxType::Reverb;
    proj.mixer.tracks[4].fx_slots[2].reverb.room_size = 0.70;
    proj.mixer.tracks[4].fx_slots[2].reverb.mix = 0.36;
    proj.mixer.tracks[6].fx_slots[0].fx_type = FxType::Reverb;
    proj.mixer.tracks[6].fx_slots[0].reverb.mix = 0.44;
    proj.mixer.tracks[0].fx_slots[0].fx_type = FxType::Saturation;
    proj.mixer.tracks[0].fx_slots[0].saturation.drive = 1.6;

    add_auto_curve(
        &mut proj,
        4,
        0,
        44,
        AutomationTarget::MixerVolume { track_idx: 0 },
        "Tape Fade Out",
        &[(0.0, 0.60, 0.0), (40.0 / 44.0, 0.60, 0.2), (1.0, 0.06, 0.0)],
    );

    proj
}

/// 4. Dark Trap / 808 (140 BPM — 60 Bars ≈ 1:43 full banger)
fn build_dark_trap() -> ProjectState {
    let mut hihat = Channel::new_hihat("Trap Hat", 3);
    hihat.cut_group = 1;
    hihat.cut_by = 1;
    let sub808 = make_synth(
        "808 Glide",
        4,
        SynthWaveform::Sine,
        0.004,
        0.48,
        0.74,
        0.26,
        420.0,
        0.10,
        0.15,
        0.92,
        0.0,
    );
    let bell = make_synth(
        "Dark Bell",
        5,
        SynthWaveform::Square,
        0.005,
        0.24,
        0.20,
        0.28,
        1900.0,
        0.32,
        0.48,
        0.58,
        -0.14,
    );
    let pad = make_synth(
        "Dark Pad",
        6,
        SynthWaveform::Saw,
        0.08,
        0.40,
        0.60,
        0.45,
        980.0,
        0.18,
        0.20,
        0.46,
        0.10,
    );
    let flute = make_synth(
        "Ghost Flute",
        7,
        SynthWaveform::Triangle,
        0.025,
        0.26,
        0.45,
        0.32,
        2900.0,
        0.16,
        0.22,
        0.48,
        0.18,
    );
    let ch_count = 7;
    let mut proj = empty_project(
        140.0,
        0.06,
        vec![
            Channel::new_kick("Punch Kick", 1),
            Channel::new_snare("Crisp Snare", 2),
            hihat,
            sub808,
            bell,
            pad,
            flute,
        ],
    );

    let mut d_verse = Pattern::new("Verse Drums", ch_count, 16);
    for s in [0, 10] {
        d_verse.step_lanes[0].set_step(s, true);
    }
    d_verse.step_lanes[1].set_step(8, true);
    for s in [0, 2, 4, 6, 8, 10, 12, 14] {
        d_verse.step_lanes[2].set_step(s, true);
        d_verse.step_lanes[2].velocities[s] = 0.72;
    }

    let mut d_hook = Pattern::new("Hook Drums", ch_count, 16);
    for s in [0, 6, 10] {
        d_hook.step_lanes[0].set_step(s, true);
    }
    d_hook.step_lanes[1].set_step(8, true);
    for s in [0, 2, 3, 4, 6, 8, 10, 12, 13, 14, 15] {
        d_hook.step_lanes[2].set_step(s, true);
        d_hook.step_lanes[2].velocities[s] = if s >= 12 { 0.54 } else { 0.80 };
    }

    let mut bass_a = Pattern::new("808 Slide A", ch_count, 16);
    bass_a.piano_roll[3] = vec![
        n(36, 0, 180, 0.96),
        sl(48, 120, 48, 0.92),
        n(35, 192, 168, 0.94),
        sl(43, 300, 48, 0.90),
    ];
    let mut bass_b = Pattern::new("808 Slide B", ch_count, 16);
    bass_b.piano_roll[3] = vec![
        n(32, 0, 144, 0.96),
        sl(44, 96, 48, 0.92),
        n(31, 192, 168, 0.95),
        sl(36, 288, 60, 0.90),
    ];

    let mut bell_a = Pattern::new("Bell A", ch_count, 16);
    bell_a.piano_roll[4] = vec![
        n(60, 0, 48, 0.72),
        n(63, 48, 48, 0.68),
        n(67, 96, 48, 0.78),
        n(68, 144, 48, 0.74),
        n(67, 192, 72, 0.70),
        n(63, 264, 48, 0.65),
        n(59, 312, 60, 0.76),
    ];
    let mut bell_b = Pattern::new("Bell Hook", ch_count, 16);
    bell_b.piano_roll[4] = vec![
        n(72, 0, 36, 0.80),
        n(67, 48, 36, 0.70),
        n(75, 96, 48, 0.84),
        n(74, 168, 24, 0.72),
        n(72, 192, 60, 0.80),
        n(68, 264, 48, 0.74),
        n(67, 312, 60, 0.76),
    ];

    let mut pad_cm = Pattern::new("Pad Cm", ch_count, 16);
    for &m in &[48u8, 51, 55] {
        pad_cm.piano_roll[5].push(n(m, 0, TICKS_PER_BAR - 12, 0.45));
    }
    let mut pad_ab = Pattern::new("Pad Ab", ch_count, 16);
    for &m in &[44u8, 48, 51] {
        pad_ab.piano_roll[5].push(n(m, 0, TICKS_PER_BAR - 12, 0.45));
    }

    let mut flute_pat = Pattern::new("Ghost Flute", ch_count, 16);
    flute_pat.piano_roll[6] = vec![
        n(75, 48, 72, 0.64),
        n(72, 144, 48, 0.60),
        n(70, 216, 48, 0.58),
        n(67, 288, 72, 0.62),
    ];

    proj.patterns = vec![
        d_verse, d_hook, bass_a, bass_b, bell_a, bell_b, pad_cm, pad_ab, flute_pat,
    ];

    add_bars(&mut proj, 0, 8, 8, 0);
    add_bars(&mut proj, 0, 16, 12, 1);
    add_bars(&mut proj, 0, 32, 8, 0);
    add_bars(&mut proj, 0, 40, 12, 1);

    add_chord_prog(&mut proj, 1, 8, 20, &[2, 2, 3, 2]);
    add_chord_prog(&mut proj, 1, 32, 20, &[2, 3, 2, 3]);

    add_bars(&mut proj, 2, 0, 16, 4);
    add_bars(&mut proj, 2, 16, 12, 5);
    add_bars(&mut proj, 2, 28, 12, 4);
    add_bars(&mut proj, 2, 40, 12, 5);
    add_bars(&mut proj, 2, 52, 8, 4);

    add_chord_prog(&mut proj, 3, 0, 60, &[6, 6, 7, 7]);
    add_bars(&mut proj, 4, 16, 12, 8);
    add_bars(&mut proj, 4, 40, 12, 8);

    proj.playlist.add_marker(0, "Intro");
    proj.playlist.add_marker(8 * TICKS_PER_BAR, "Verse 1");
    proj.playlist.add_marker(16 * TICKS_PER_BAR, "Hook 1");
    proj.playlist.add_marker(28 * TICKS_PER_BAR, "Bridge");
    proj.playlist.add_marker(32 * TICKS_PER_BAR, "Verse 2");
    proj.playlist.add_marker(40 * TICKS_PER_BAR, "Hook 2");
    proj.playlist.add_marker(52 * TICKS_PER_BAR, "Outro");
    proj.playlist.loop_enabled = true;
    proj.playlist.loop_start_tick = 0;
    proj.playlist.loop_end_tick = 60 * TICKS_PER_BAR;

    proj.mixer.tracks[4].fx_slots[0].fx_type = FxType::Saturation;
    proj.mixer.tracks[4].fx_slots[0].saturation.drive = 2.8;
    proj.mixer.tracks[5].fx_slots[0].fx_type = FxType::StereoDelay;
    proj.mixer.tracks[5].fx_slots[0].delay.sync = DelaySync::Eighth;
    proj.mixer.tracks[5].fx_slots[0].delay.mix = 0.28;
    proj.mixer.tracks[5].fx_slots[1].fx_type = FxType::Reverb;
    proj.mixer.tracks[5].fx_slots[1].reverb.room_size = 0.76;
    proj.mixer.tracks[5].fx_slots[1].reverb.mix = 0.34;
    proj.mixer.tracks[6].fx_slots[0].fx_type = FxType::BiquadFilter;
    proj.mixer.tracks[6].fx_slots[0].filter.cutoff = 1100.0;
    proj.mixer.tracks[7].fx_slots[0].fx_type = FxType::Reverb;
    proj.mixer.tracks[7].fx_slots[0].reverb.mix = 0.44;

    add_auto_curve(
        &mut proj,
        5,
        28,
        4,
        AutomationTarget::FxFilterCutoff {
            track_idx: 6,
            slot_idx: 0,
        },
        "Bridge Lift",
        &[(0.0, 0.20, 0.0), (1.0, 0.85, 0.2)],
    );

    proj
}

/// 5. Liquid Drum & Bass (174 BPM — 80 Bars ≈ 1:50 full roller)
fn build_liquid_dnb() -> ProjectState {
    let sub = make_synth(
        "Rolling Sub",
        4,
        SynthWaveform::Sine,
        0.004,
        0.28,
        0.78,
        0.18,
        380.0,
        0.10,
        0.12,
        0.88,
        0.0,
    );
    let pad = make_synth(
        "Liquid Pad",
        5,
        SynthWaveform::Triangle,
        0.12,
        0.45,
        0.72,
        0.60,
        2400.0,
        0.18,
        0.22,
        0.52,
        -0.10,
    );
    let pluck = make_synth(
        "Dream Pluck",
        6,
        SynthWaveform::Sine,
        0.006,
        0.22,
        0.22,
        0.36,
        3400.0,
        0.18,
        0.28,
        0.54,
        0.18,
    );
    let ch_count = 6;
    let mut proj = empty_project(
        174.0,
        0.08,
        vec![
            Channel::new_kick("DnB Kick", 1),
            Channel::new_snare("Break Snare", 2),
            Channel::new_hihat("Ride Hat", 3),
            sub,
            pad,
            pluck,
        ],
    );

    let mut d_intro = Pattern::new("Intro Hats", ch_count, 16);
    for s in (0..16).step_by(2) {
        d_intro.step_lanes[2].set_step(s, true);
        d_intro.step_lanes[2].velocities[s] = 0.44;
    }
    let mut d_break = Pattern::new("Liquid Break", ch_count, 16);
    for s in [0, 10] {
        d_break.step_lanes[0].set_step(s, true);
    }
    for s in [4, 12] {
        d_break.step_lanes[1].set_step(s, true);
    }
    for s in (0..16).step_by(2) {
        d_break.step_lanes[2].set_step(s, true);
        d_break.step_lanes[2].velocities[s] = if s % 4 == 2 { 0.72 } else { 0.48 };
    }
    let mut d_fill = Pattern::new("Snare Build", ch_count, 16);
    for s in [0, 4, 8, 10, 12, 13, 14, 15] {
        d_fill.step_lanes[1].set_step(s, true);
        d_fill.step_lanes[1].velocities[s] = 0.4 + (s as f32 / 15.0) * 0.55;
    }

    let mut sub_a = Pattern::new("Rolling Sub A", ch_count, 16);
    sub_a.piano_roll[3] = vec![
        n(41, 0, 192, 0.90),
        sl(48, 120, 48, 0.84),
        n(38, 192, 192, 0.88),
        sl(45, 312, 48, 0.82),
    ];
    let mut sub_b = Pattern::new("Rolling Sub B", ch_count, 16);
    sub_b.piano_roll[3] = vec![
        n(46, 0, 192, 0.90),
        sl(50, 120, 48, 0.84),
        n(48, 192, 192, 0.88),
        sl(52, 312, 48, 0.82),
    ];

    let make_pad = |name: &str, ch: &[u8]| -> Pattern {
        let mut p = Pattern::new(name, ch_count, 16);
        for &m in ch {
            p.piano_roll[4].push(n(m, 0, TICKS_PER_BAR - 12, 0.46));
        }
        p
    };
    let p_f = make_pad("Fmaj7", &[53, 57, 60, 64]);
    let p_d = make_pad("Dm9", &[50, 53, 57, 64]);
    let p_bb = make_pad("Bbmaj7", &[46, 50, 53, 57]);
    let p_c = make_pad("C9", &[48, 52, 55, 62]);

    let mut pluck_a = Pattern::new("Dream Pluck A", ch_count, 16);
    pluck_a.piano_roll[5] = vec![
        n(72, 0, 48, 0.68),
        n(69, 96, 48, 0.64),
        n(64, 192, 72, 0.70),
        n(67, 288, 72, 0.62),
    ];
    let mut pluck_b = Pattern::new("Dream Pluck B", ch_count, 16);
    pluck_b.piano_roll[5] = vec![
        n(74, 0, 48, 0.70),
        n(72, 96, 48, 0.66),
        n(69, 192, 48, 0.64),
        n(72, 264, 72, 0.70),
    ];

    proj.patterns = vec![
        d_intro, d_break, d_fill, sub_a, sub_b, p_f, p_d, p_bb, p_c, pluck_a, pluck_b,
    ];

    // 80-bar arrangement
    add_bars(&mut proj, 0, 0, 12, 0);
    add_bars(&mut proj, 0, 12, 4, 2);
    add_bars(&mut proj, 0, 16, 16, 1);
    add_bars(&mut proj, 0, 40, 4, 2);
    add_bars(&mut proj, 0, 44, 24, 1);
    add_bars(&mut proj, 0, 68, 12, 0);

    add_chord_prog(&mut proj, 1, 16, 16, &[3, 3, 4, 4]);
    add_chord_prog(&mut proj, 1, 44, 24, &[3, 3, 4, 4]);

    add_chord_prog(&mut proj, 2, 0, 80, &[5, 6, 7, 8]);
    add_chord_prog(&mut proj, 3, 24, 16, &[9, 10]);
    add_chord_prog(&mut proj, 3, 44, 24, &[9, 10]);

    proj.playlist.add_marker(0, "Intro");
    proj.playlist.add_marker(12 * TICKS_PER_BAR, "Build");
    proj.playlist.add_marker(16 * TICKS_PER_BAR, "Drop A");
    proj.playlist.add_marker(32 * TICKS_PER_BAR, "Breakdown");
    proj.playlist.add_marker(40 * TICKS_PER_BAR, "Build 2");
    proj.playlist.add_marker(44 * TICKS_PER_BAR, "Drop B");
    proj.playlist.add_marker(68 * TICKS_PER_BAR, "Outro");
    proj.playlist.loop_enabled = true;
    proj.playlist.loop_start_tick = 0;
    proj.playlist.loop_end_tick = 80 * TICKS_PER_BAR;

    proj.mixer.tracks[5].fx_slots[0].fx_type = FxType::StereoDelay;
    proj.mixer.tracks[5].fx_slots[0].delay.sync = DelaySync::DottedEighth;
    proj.mixer.tracks[5].fx_slots[0].delay.feedback = 0.48;
    proj.mixer.tracks[5].fx_slots[0].delay.mix = 0.36;
    proj.mixer.tracks[5].fx_slots[1].fx_type = FxType::Reverb;
    proj.mixer.tracks[5].fx_slots[1].reverb.room_size = 0.82;
    proj.mixer.tracks[5].fx_slots[1].reverb.damping = 0.35;
    proj.mixer.tracks[5].fx_slots[1].reverb.mix = 0.48;
    proj.mixer.tracks[6].fx_slots[0].fx_type = FxType::Reverb;
    proj.mixer.tracks[6].fx_slots[0].reverb.room_size = 0.80;
    proj.mixer.tracks[6].fx_slots[0].reverb.mix = 0.40;
    proj.mixer.tracks[0].fx_slots[0].fx_type = FxType::Compressor;

    add_auto_curve(
        &mut proj,
        4,
        0,
        80,
        AutomationTarget::MixerVolume { track_idx: 5 },
        "Pad Outro",
        &[(0.0, 0.67, 0.0), (68.0 / 80.0, 0.67, 0.22), (1.0, 0.10, 0.0)],
    );

    proj
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_demo_projects_build_full_songs_cleanly() {
        for id in DemoId::ALL {
            let proj = id.build();
            assert!((proj.bpm - id.bpm() as f32).abs() < 0.1);
            assert!(proj.patterns.len() >= 9);
            assert!(proj.playlist.markers.len() >= 6);
            assert!(proj.playlist.loop_end_tick >= 44 * TICKS_PER_BAR);
            let has_auto = proj
                .playlist
                .clips
                .iter()
                .any(|c| matches!(c.kind, PlaylistClipKind::Automation { .. }));
            assert!(has_auto);
        }
        // Synthwave specifically must be ~2:51 (80 bars at 112 BPM ≈ 171s) with 10 rich channels
        let sw = DemoId::SynthwaveRetro.build();
        assert_eq!(sw.playlist.loop_end_tick, 80 * TICKS_PER_BAR);
        assert_eq!(sw.channels.len(), 10);

        // Full-FX offline verification across Intro, Verse 1, Chorus 1, Breakdown, Climax Solo & Loop Wrap!
        let sr = 44100.0_f32;
        let mut eng = crate::audio::engine::AudioEngineState::new_offline(sr);
        eng.apply_command(crate::audio::command::AudioCommand::SetBpm(sw.bpm));
        eng.apply_command(crate::audio::command::AudioCommand::SetPlayMode(
            PlayMode::Song,
        ));
        eng.apply_command(crate::audio::command::AudioCommand::SetChannelCount(
            sw.channels.len(),
        ));
        for (i, ch) in sw.channels.iter().enumerate() {
            eng.apply_command(crate::audio::command::AudioCommand::SetChannelConfig {
                channel_idx: i,
                config: crate::audio::command::AudioChannelConfig::from_channel(ch),
            });
        }
        for (i, pat) in sw.patterns.iter().enumerate() {
            eng.apply_command(
                crate::audio::command::AudioCommand::UpdatePatternSnapshot {
                    pattern_idx: i,
                    data: Box::new(crate::audio::command::AudioPatternData::from_pattern(pat)),
                },
            );
        }
        for (t_idx, track) in sw.mixer.tracks.iter().enumerate() {
            eng.apply_command(crate::audio::command::AudioCommand::SetMixerTrack {
                track_idx: t_idx,
                volume: track.volume,
                pan: track.pan,
                mute: track.mute,
                solo: track.solo,
            });
            eng.apply_command(crate::audio::command::AudioCommand::SetMixerRouting {
                track_idx: t_idx,
                sidechain_source: track.sidechain_source,
                sidechain_amount: track.sidechain_amount,
                send_target: track.send_target,
                send_amount: track.send_amount,
                send2_target: track.send2_target,
                send2_amount: track.send2_amount,
            });
            for (s_idx, slot) in track.fx_slots.iter().enumerate() {
                eng.apply_command(crate::audio::command::AudioCommand::SetFxProcessor {
                    track_idx: t_idx,
                    slot_idx: s_idx,
                    enabled: slot.enabled,
                    processor: Box::new(crate::dsp::FxProcessor::from_config(slot, sr)),
                });
            }
        }
        eng.apply_command(
            crate::audio::command::AudioCommand::UpdatePlaylistSnapshot {
                data: Box::new(crate::audio::command::AudioPlaylistData::from_playlist(
                    &sw.playlist,
                )),
            },
        );
        eng.apply_command(crate::audio::command::AudioCommand::Play);

        let mut measure_section = |bar: f64, blocks: usize| -> f32 {
            eng.apply_command(crate::audio::command::AudioCommand::SeekTick(
                bar * TICKS_PER_BAR as f64,
            ));
            let mut l = vec![0.0_f32; 512];
            let mut r = vec![0.0_f32; 512];
            let mut peak = 0.0_f32;
            for _ in 0..blocks {
                eng.process_block(&mut l, &mut r);
                for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                    assert!(sl.is_finite() && sr_s.is_finite());
                    peak = peak.max(sl.abs()).max(sr_s.abs());
                }
            }
            peak
        };

        let intro_peak = measure_section(0.0, 50);
        let verse_peak = measure_section(12.0, 50);
        let chorus1_peak = measure_section(32.0, 60);
        let breakdown_peak = measure_section(48.0, 60);
        let climax_peak = measure_section(68.0, 60);
        // Visit Outro fade, then seek back to Verse 1 to verify Master Volume recovers cleanly!
        let _outro_peak = measure_section(79.5, 40);
        let recovered_peak = measure_section(12.0, 50);

        assert!(intro_peak > 0.05, "Intro silent: {intro_peak}");
        assert!(verse_peak > 0.15, "Verse 1 weak: {verse_peak}");
        assert!(chorus1_peak > 0.25, "Chorus 1 weak: {chorus1_peak}");
        assert!(breakdown_peak > 0.05, "Breakdown silent: {breakdown_peak}");
        assert!(climax_peak > 0.25, "Climax solo weak: {climax_peak}");
        assert!(
            recovered_peak > 0.15,
            "Master volume did not recover after outro fade: {recovered_peak}"
        );
    }
}
