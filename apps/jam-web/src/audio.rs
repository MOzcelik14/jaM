//! Sound through Web Audio: the browser pulls blocks from the same [`Renderer`] the desktop app
//! feeds to its audio device (`apps/jam/src/main.rs`).
//!
//! Browsers keep an `AudioContext` suspended until the user interacts with the page, so it is
//! resumed on the first pointer or key event.

use std::sync::{Arc, Mutex, PoisonError};

use jam_audio::{Callback, Renderer};
use wasm_bindgen::prelude::*;
use web_sys::{AudioContext, AudioProcessingEvent, Document};

/// Frames per callback: about 43 ms at 48 kHz, enough slack for a busy UI frame.
const BLOCK: u32 = 2048;

/// Starts pulling stereo audio from `renderer`. The nodes and callbacks live as long as the page.
pub fn start(document: &Document, renderer: Arc<Mutex<Renderer>>) -> Result<(), JsValue> {
    let context = AudioContext::new()?;
    // Nothing else holds the renderer as the page starts: the one thread there is is here.
    let held = || renderer.lock().unwrap_or_else(PoisonError::into_inner);
    let basis = held().basis();
    let staged = basis.retune(context.sample_rate());
    let replaced = held().install(staged);
    drop(replaced);
    // shortcut: ScriptProcessorNode runs on the page's thread, so a slow UI frame can click.
    // Upgrade to an AudioWorklet when wasm can run in one without hand-written JavaScript.
    let node = context.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(BLOCK, 0, 2)?;
    let mut stereo: Vec<f32> = Vec::with_capacity(BLOCK as usize * 2);
    let mut channel: Vec<f32> = Vec::with_capacity(BLOCK as usize);
    let mut callback = Callback::default();
    // The page's clock, in milliseconds: how the renderer learns its load (`std::time` has no clock here).
    let clock = web_sys::window().and_then(|w| w.performance());
    let on_audio = Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |event: AudioProcessingEvent| {
        let Ok(out) = event.output_buffer() else { return };
        stereo.clear();
        stereo.resize(out.length() as usize * 2, 0.0);
        // The UI and this callback share the browser's one thread, so the renderer is free; if it
        // ever isn't, the block is a fade to silence rather than a wait.
        callback.fill(&renderer, &mut stereo, || clock.as_ref().map_or(0.0, web_sys::Performance::now) / 1000.0);
        for c in 0..2 {
            channel.clear();
            channel.extend(stereo.iter().skip(c).step_by(2));
            // Fails only for a channel the buffer doesn't have; nothing to do about it here.
            let _ = out.copy_to_channel(&channel, c as i32);
        }
    });
    node.set_onaudioprocess(Some(on_audio.as_ref().unchecked_ref()));
    on_audio.forget();
    node.connect_with_audio_node(&context.destination())?;

    let resume = Closure::<dyn FnMut()>::new(move || {
        let _ = context.resume();
    });
    for event in ["pointerdown", "keydown"] {
        document.add_event_listener_with_callback(event, resume.as_ref().unchecked_ref())?;
    }
    resume.forget();
    Ok(())
}
