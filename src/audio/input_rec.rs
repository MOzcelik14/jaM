use crate::audio::command::SampleData;
use crate::dsp::sanitize;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Producer, Split};
use ringbuf::{HeapCons, HeapRb};

const REC_RING_CAP: usize = 65536;

/// Lock-free live microphone / line-in audio recorder backed by `cpal` input stream.
/// Hard real-time safe: the input callback only pushes sanitized `f32` samples into
/// a pre-allocated SPSC ring buffer (zero allocations, zero locks, zero I/O).
pub struct LiveInputRecorder {
    stream: Option<Stream>,
    rx: Option<HeapCons<f32>>,
    captured_l: Vec<f32>,
    captured_r: Vec<f32>,
    pub sample_rate: u32,
    pub channels: usize,
    pub active: bool,
}

impl LiveInputRecorder {
    pub fn new() -> Self {
        Self {
            stream: None,
            rx: None,
            captured_l: Vec::new(),
            captured_r: Vec::new(),
            sample_rate: 48000,
            channels: 1,
            active: false,
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.stop_discard();
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "No audio input device found".to_string())?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("Input config error: {e}"))?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let sr = config.sample_rate.0.max(8000);
        let ch = (config.channels as usize).max(1);

        let (mut prod, cons) = HeapRb::<f32>::new(REC_RING_CAP).split();
        let err_fn = |_err| {};

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let frames = data.len() / ch;
                    for f in 0..frames {
                        let l = sanitize(data[f * ch]);
                        let r = if ch >= 2 {
                            sanitize(data[f * ch + 1])
                        } else {
                            l
                        };
                        let _ = prod.try_push(l);
                        let _ = prod.try_push(r);
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let frames = data.len() / ch;
                    for f in 0..frames {
                        let l = sanitize(data[f * ch] as f32 / i16::MAX as f32);
                        let r = if ch >= 2 {
                            sanitize(data[f * ch + 1] as f32 / i16::MAX as f32)
                        } else {
                            l
                        };
                        let _ = prod.try_push(l);
                        let _ = prod.try_push(r);
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let frames = data.len() / ch;
                    for f in 0..frames {
                        let l = sanitize((data[f * ch] as f32 / u16::MAX as f32) * 2.0 - 1.0);
                        let r = if ch >= 2 {
                            sanitize((data[f * ch + 1] as f32 / u16::MAX as f32) * 2.0 - 1.0)
                        } else {
                            l
                        };
                        let _ = prod.try_push(l);
                        let _ = prod.try_push(r);
                    }
                },
                err_fn,
                None,
            ),
            other => return Err(format!("Unsupported input format: {other:?}")),
        }
        .map_err(|e| format!("Failed to open input stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Failed to start input stream: {e}"))?;

        self.captured_l.clear();
        self.captured_r.clear();
        self.stream = Some(stream);
        self.rx = Some(cons);
        self.sample_rate = sr;
        self.channels = ch;
        self.active = true;
        Ok(())
    }

    /// Drains newly captured stereo samples on the UI thread.
    pub fn poll(&mut self) {
        if !self.active {
            return;
        }
        let Some(rx) = self.rx.as_mut() else { return };
        while let Some(l) = rx.try_pop() {
            let r = rx.try_pop().unwrap_or(l);
            self.captured_l.push(l);
            self.captured_r.push(r);
        }
    }

    /// Stops recording and returns the captured stereo audio as a `SampleData`.
    pub fn stop_take(&mut self, name: String) -> Option<SampleData> {
        self.poll();
        self.stream = None;
        self.rx = None;
        self.active = false;
        if self.captured_l.len() < 128 {
            self.captured_l.clear();
            self.captured_r.clear();
            return None;
        }
        let samples_l = std::mem::take(&mut self.captured_l);
        let samples_r = std::mem::take(&mut self.captured_r);
        Some(SampleData {
            name,
            sample_rate: self.sample_rate,
            samples_l,
            samples_r,
        })
    }

    pub fn stop_discard(&mut self) {
        self.stream = None;
        self.rx = None;
        self.active = false;
        self.captured_l.clear();
        self.captured_r.clear();
    }
}

impl Default for LiveInputRecorder {
    fn default() -> Self {
        Self::new()
    }
}
