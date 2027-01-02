pub mod channel;
pub mod demos;
pub mod history;
pub mod midi_io;
pub mod mixer;
pub mod pattern;
pub mod playlist;
pub mod project;

pub use channel::{Channel, InstrumentKind, KickParams, SynthWaveform};
pub use mixer::{
    AmpSimParams, AutoFilterParams, AutoPanParams, BiquadFilterParams, BitcrusherParams,
    ChorusParams, CombFilterParams, CompressorParams, DeEsserParams, DelaySync, Eq3BandParams,
    ExciterParams, FilterMode, FlangerParams, FormantFilterParams, FreqShifterParams, FxSlotConfig,
    FxType, GrossBeatParams, HaasDelayParams, HardDistortionParams, LoFiVinylParams, MixerState,
    MultibandCompParams, NoiseGateParams, PhaserParams, PitchShifterParams, ReverbParams,
    RingModParams, SaturationParams, SoftClipperParams, StereoDelayParams, StereoPanParams,
    SubHarmonicParams, TiltEqParams, TransientShaperParams, VocoderParams, WaveshaperParams,
    WidenerParams,
};
pub use pattern::{Note, Pattern};
pub use playlist::{
    eval_automation_curve, AutomationPoint, AutomationTarget, Playlist, PlaylistClip,
    PlaylistClipKind, StretchMode,
};
pub use project::{PlayMode, ProjectState};

/// Ticks per quarter note (1 beat = 96 ticks, 1 bar = 384 ticks, 1/16 step = 24 ticks).
pub const PPQ: u32 = 96;
pub const TICKS_PER_STEP: u32 = PPQ / 4; // 24
pub const TICKS_PER_BAR: u32 = PPQ * 4; // 384

pub const MAX_CHANNELS: usize = 64;
pub const MAX_PATTERNS: usize = 64;
/// Number of insert mixer tracks (index 0 is Master, 1..=MAX_MIXER_TRACKS are Inserts).
pub const MAX_MIXER_TRACKS: usize = 32;
pub const TOTAL_MIXER_TRACKS: usize = MAX_MIXER_TRACKS + 1;
pub const FX_SLOTS_PER_TRACK: usize = 8;
pub const MAX_PLAYLIST_TRACKS: usize = 32;
pub const MAX_SAMPLES: usize = 256;
pub const MAX_VOICES: usize = 128;
pub const MAX_BLOCK_SIZE: usize = 4096;

pub const DEFAULT_BPM: f32 = 128.0;
pub const MIN_BPM: f32 = 40.0;
pub const MAX_BPM: f32 = 240.0;
