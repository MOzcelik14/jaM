//! What the demo songs cost to play, for people to read: nothing here runs in CI. Run it in a
//! release build: `cargo test --release -p jam-engine bench -- --ignored --nocapture`.
//! The audio crate has the same for a song with everything in it, each instrument and each effect
//! (`crates/audio/src/bench.rs`); this is that table for the songs, which it cannot reach.

use std::sync::Arc;
use std::time::Instant;

use jam_audio::{PlayMode, Renderer, SampleBank};

/// Each demo song looped for eight seconds at every rate and block size: milliseconds of one core
/// per second of audio, the best of three passes, and the worst block of that pass.
#[test]
#[ignore = "a benchmark: run it in a release build, see the module's first lines"]
fn bench_demo_songs() {
    const SECS: usize = 8;
    println!("\n## The demo songs: ms of CPU per second of audio (worst block, ms)");
    let grid = || [44100u32, 48000, 96000].into_iter().flat_map(|sr| [64usize, 256, 1024].map(|block| (sr, block)));
    println!("{:<14}{}", "", grid().map(|(sr, block)| format!("{:>16}", format!("{}k/{block}", sr / 1000))).collect::<String>());
    let mut noise = 0.0f64;
    for demo in crate::songs::DEMOS {
        let project = Arc::new((demo.build)());
        let cells = grid().map(|(sr, block)| {
            let mut r = Renderer::new(project.clone(), Arc::new(SampleBank::new()), sr as f32);
            r.mode = PlayMode::Song;
            r.play();
            let mut buf = vec![0.0f32; block * 2];
            let blocks = SECS * sr as usize / block;
            let pass = |r: &mut Renderer, buf: &mut [f32]| {
                let (mut total, mut worst) = (0.0f64, 0.0f64);
                for _ in 0..blocks {
                    let start = Instant::now();
                    r.render(buf);
                    let took = start.elapsed().as_secs_f64();
                    (total, worst) = (total + took, worst.max(took));
                }
                (total * 1000.0 / SECS as f64, worst * 1000.0)
            };
            let passes = [pass(&mut r, &mut buf), pass(&mut r, &mut buf), pass(&mut r, &mut buf)];
            let best = passes.iter().fold((f64::INFINITY, f64::INFINITY), |best, p| (best.0.min(p.0), best.1.min(p.1)));
            noise = noise.max(passes.iter().fold(0.0, |slowest: f64, p| slowest.max(p.0)) / best.0.max(1e-9) - 1.0);
            format!("{:>16}", format!("{:.2} ({:.3})", best.0, best.1))
        });
        println!("{:<14}{}", demo.id, cells.collect::<String>());
    }
    println!("noise between passes: worst {:.1}%", noise * 100.0);
}
