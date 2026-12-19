use super::*;
use jam_project::Note;

/// A note on the first beat at 120 BPM and 8 kHz: a bar is 16000 frames, a beat 4000.
fn renderer(lead_in: LeadIn) -> Renderer {
    let mut p = Project { tempo: 120.0, ..Project::default() };
    let id = p.channels[0].id;
    p.patterns[0].notes.insert(id, vec![Note::default()]);
    let mut r = Renderer::new(Arc::new(p), Arc::new(SampleBank::new()), 8000.0);
    r.lead_in = lead_in;
    r.play();
    r
}

fn energy(block: &[f32], from: usize, to: usize) -> f32 {
    block[from * 2..to * 2].iter().map(|s| s * s).sum()
}

#[test]
fn the_count_in_clicks_one_bar_on_the_beats_before_the_song_moves() {
    let mut r = renderer(LeadIn::Count);
    // Blocks that do not divide the bar: the count ends 1000 frames into the sixth.
    let mut block = vec![0.0f32; 6000];
    let mut count = Vec::new();
    for _ in 0..5 {
        r.render(&mut block);
        assert_eq!((r.pos_ticks(), r.leading(), r.peaks[0]), (0.0, LeadIn::Count, [0.0, 0.0]), "the playhead waits and nothing of the song sounds");
        count.extend_from_slice(&block);
    }
    for beat in 0..4 {
        assert!(energy(&count, beat * 4000, beat * 4000 + 200) > 0.5, "click on beat {beat}");
        assert!(energy(&count, beat * 4000 + 2000, beat * 4000 + 3000) < 1e-6, "silence after beat {beat}");
    }
    r.render(&mut block);
    // 2000 frames of the song at 0.024 ticks a frame, begun by its note; no fifth click.
    assert!((r.pos_ticks() - 48.0).abs() < 1e-6 && r.leading() == LeadIn::None, "{}", r.pos_ticks());
    assert!(energy(&block, 0, 1000) < 1e-6 && energy(&block, 1000, 1400) > 0.05 && r.peaks[0][0] > 0.0);
}

#[test]
fn a_song_waiting_for_input_starts_when_it_comes_and_only_then() {
    let mut r = renderer(LeadIn::Input);
    let mut block = vec![0.0f32; 8000];
    for _ in 0..3 {
        r.render(&mut block);
        assert!(r.playing && r.pos_ticks() == 0.0 && r.leading() == LeadIn::Input && block.iter().all(|s| *s == 0.0));
    }
    r.go();
    r.render(&mut block);
    assert!((r.pos_ticks() - 96.0).abs() < 1e-6 && r.leading() == LeadIn::None && energy(&block, 0, 400) > 0.05);

    // Input does not cut a count short, Stop ends a lead-in, and without one Play plays.
    let mut r = renderer(LeadIn::Count);
    r.go();
    assert_eq!(r.leading(), LeadIn::Count);
    r.stop();
    assert_eq!(r.leading(), LeadIn::None);
    r.lead_in = LeadIn::None;
    r.play();
    r.render(&mut block);
    assert!(r.pos_ticks() > 0.0);
}
