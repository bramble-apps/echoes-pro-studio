//! CPU check for the most-used effects: one stereo instance at 48 kHz, 128-sample blocks, fed a
//! busy test signal (chords plus noise bursts) so dynamics, delays and reverbs all work.
use lg_dsp::Effect;

pub const EFFECTS: &[&str] = &[
    "ChromaVerb",
    "Space Designer",
    "SilverVerb",
    "EnVerb",
    "Compressor",
    "Channel EQ",
    "Stereo Delay",
    "Tape Delay",
    "Chorus",
    "Ensemble",
    "Phaser",
    "Flanger",
    "Limiter",
    "Amp Designer",
    "Delay Designer",
];

/// A repeatable stereo test signal: a few sines with a gating envelope plus noise bursts.
pub fn signal(rate: f32, len: usize) -> (Vec<f32>, Vec<f32>) {
    let mut seed = 0x1234_5678u32;
    let mut l = Vec::with_capacity(len);
    let mut r = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f32 / rate;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let n = (seed >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0;
        let beat = (t * 2.0).fract();
        let env = (-beat * 6.0).exp();
        let tone = (t * 220.0 * std::f32::consts::TAU).sin() * 0.3
            + (t * 277.2 * std::f32::consts::TAU).sin() * 0.2
            + (t * 329.6 * std::f32::consts::TAU).sin() * 0.2;
        let burst = if (t * 4.0).fract() < 0.05 { n * 0.6 } else { 0.0 };
        l.push(tone * env + burst);
        r.push(tone * env * 0.8 - burst * 0.5);
    }
    (l, r)
}

fn main() {
    let rate = 48000.0;
    let secs: f32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let (sl, sr) = signal(rate, (rate * secs) as usize);
    let mut b = [0.0f32; 128];
    let mut c = [0.0f32; 128];
    // `fxbench NAME` runs only the effects whose name holds NAME (for profiling one)
    let only = std::env::args().nth(1).unwrap_or_default();
    for name in EFFECTS.iter().filter(|n| n.contains(only.as_str())) {
        let Some(mut fx): Option<Box<dyn Effect>> = lg_fx::by_logic_name(name, rate) else {
            println!("{name:<32} (not found)");
            continue;
        };
        let t = std::time::Instant::now();
        for (l, r) in sl.chunks_exact(128).zip(sr.chunks_exact(128)) {
            b.copy_from_slice(l);
            c.copy_from_slice(r);
            fx.process(&mut b, &mut c);
        }
        let used = t.elapsed().as_secs_f64() / secs as f64;
        println!("{name:<32} 1 instance: {:>6.2}% of one core in real time", used * 100.0);
    }
}
