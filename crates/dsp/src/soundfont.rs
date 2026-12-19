//! A SoundFont as its player needs it: the pool of samples and, for every preset, the regions a
//! note can sound. `jam-audiofile` reads `.sf2` files into this and the audio engine plays
//! it; nothing here knows the file format.

use std::sync::Arc;

use crate::{Adsr, AudioBuffer};

/// One stretch of the sample pool, as a preset plays it over a range of keys and velocities.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// The lowest and highest key, and the lowest and highest velocity (0..=127), that sound it.
    pub keys: (u8, u8),
    pub velocities: (u8, u8),
    /// The pool frames it plays, end exclusive, and the frames it loops over while the note is held.
    pub span: (usize, usize),
    pub looped: Option<(usize, usize)>,
    /// The rate the sample was recorded at, in Hz.
    pub sample_rate: u32,
    /// The (fractional) key that plays the sample at that rate.
    pub root: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// Linear gain, at most 1.
    pub gain: f32,
    pub envelope: Adsr,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    pub name: String,
    pub bank: u16,
    pub program: u16,
    pub regions: Vec<Region>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundFont {
    pub name: String,
    /// Every sample of the file end to end, mono; the regions say which frames are whose.
    pub pool: Arc<AudioBuffer>,
    /// Ordered by bank, then program.
    pub presets: Vec<Preset>,
}

impl SoundFont {
    /// The preset at `index`; past the end it is the last one.
    pub fn preset(&self, index: usize) -> Option<&Preset> {
        self.presets.get(index.min(self.presets.len().saturating_sub(1)))
    }

    /// What preset `index` sounds for a key struck at a velocity (both 0..=127).
    pub fn regions(&self, index: usize, key: u8, velocity: u8) -> impl Iterator<Item = &Region> {
        let within = |(low, high): (u8, u8), x: u8| (low..=high).contains(&x);
        self.preset(index).into_iter().flat_map(|p| &p.regions).filter(move |r| within(r.keys, key) && within(r.velocities, velocity))
    }
}
