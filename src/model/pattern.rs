use super::{TICKS_PER_BAR, TICKS_PER_STEP};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub midi_note: u8,
    pub start_tick: u32,
    pub duration_ticks: u32,
    pub velocity: f32,
    #[serde(default)]
    pub slide: bool,
}

impl Note {
    pub fn end_tick(&self) -> u32 {
        self.start_tick.saturating_add(self.duration_ticks.max(1))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChannelStepLane {
    pub steps: Vec<bool>,
    pub velocities: Vec<f32>,
}

impl ChannelStepLane {
    pub fn new(step_count: usize) -> Self {
        Self {
            steps: vec![false; step_count],
            velocities: vec![0.82; step_count],
        }
    }

    pub fn resize(&mut self, step_count: usize) {
        self.steps.resize(step_count, false);
        self.velocities.resize(step_count, 0.82);
    }

    pub fn set_step(&mut self, idx: usize, active: bool) {
        if idx < self.steps.len() {
            self.steps[idx] = active;
        }
    }

    pub fn is_active(&self, idx: usize) -> bool {
        self.steps.get(idx).copied().unwrap_or(false)
    }

    #[allow(dead_code)]
    pub fn velocity_at(&self, idx: usize) -> f32 {
        self.velocities.get(idx).copied().unwrap_or(0.82)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub step_count: usize,
    pub step_lanes: Vec<ChannelStepLane>,
    pub piano_roll: Vec<Vec<Note>>,
}

impl Pattern {
    pub fn new(name: impl Into<String>, channel_count: usize, step_count: usize) -> Self {
        let count = if step_count >= 32 { 32 } else { 16 };
        Self {
            name: name.into(),
            step_count: count,
            step_lanes: (0..channel_count)
                .map(|_| ChannelStepLane::new(count))
                .collect(),
            piano_roll: (0..channel_count).map(|_| Vec::new()).collect(),
        }
    }

    pub fn set_step_count(&mut self, step_count: usize) {
        let count = if step_count >= 32 { 32 } else { 16 };
        self.step_count = count;
        for lane in &mut self.step_lanes {
            lane.resize(count);
        }
    }

    pub fn add_channel(&mut self) {
        self.step_lanes.push(ChannelStepLane::new(self.step_count));
        self.piano_roll.push(Vec::new());
    }

    pub fn remove_channel(&mut self, idx: usize) {
        if idx < self.step_lanes.len() {
            self.step_lanes.remove(idx);
        }
        if idx < self.piano_roll.len() {
            self.piano_roll.remove(idx);
        }
    }

    pub fn ensure_channel_count(&mut self, channel_count: usize) {
        while self.step_lanes.len() < channel_count {
            self.step_lanes.push(ChannelStepLane::new(self.step_count));
        }
        self.step_lanes.truncate(channel_count);
        while self.piano_roll.len() < channel_count {
            self.piano_roll.push(Vec::new());
        }
        self.piano_roll.truncate(channel_count);
        for lane in &mut self.step_lanes {
            lane.resize(self.step_count);
        }
    }

    /// Pattern length in ticks: at least `step_count * TICKS_PER_STEP`, rounded up
    /// to whole bars when piano roll notes extend beyond the step grid.
    pub fn length_ticks(&self) -> u32 {
        let grid_len = (self.step_count as u32) * TICKS_PER_STEP;
        let max_note_end = self
            .piano_roll
            .iter()
            .flat_map(|notes| notes.iter())
            .map(|n| n.end_tick())
            .max()
            .unwrap_or(0);
        if max_note_end <= grid_len {
            grid_len.max(TICKS_PER_BAR)
        } else {
            let bars = max_note_end.div_ceil(TICKS_PER_BAR).max(1);
            bars * TICKS_PER_BAR
        }
    }
}
