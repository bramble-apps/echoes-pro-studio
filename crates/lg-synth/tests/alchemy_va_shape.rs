//! The VA element's waveform (Sine / Square / Saw / Triangle) reaches the sound on every source.

use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::{Alchemy, VA_SHAPES};

const RATE: f32 = 48000.0;

/// Magnitude of the `h`th harmonic of `f0` in `x` (Hann-windowed DFT bin).
fn harm(x: &[f32], f0: f32, h: f32) -> f32 {
    let n = x.len();
    let w = std::f32::consts::TAU * f0 * h / RATE;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let win = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos();
        re += (*v * win * (w * i as f32).cos()) as f64;
        im += (*v * win * (w * i as f32).sin()) as f64;
    }
    (re * re + im * im).sqrt() as f32
}

/// Source `s` alone, one plain oscillator, the main filter off; returns (h2/h1, h3/h1).
fn play(s: u32, shape: usize) -> (f32, f32) {
    let mut a = Alchemy::new(RATE);
    for k in 0..4 {
        a.set(277 + k, if k == s { 1.0 } else { 0.0 });
    }
    a.set(301 + s, shape as f32);
    a.set(364, 0.0); // main filter 1 off
    a.set(9, 0.0); // Unison Osc (perform)
    a.set(10, 0.0);
    a.set(5, 0.0); // Delay+Reverb
    // the default patch's Perform mapping for source B at rest: no octave drop, Sym centred, no sync
    a.set(4, 0.4);
    a.set(11, 0.5);
    a.set(12, 0.0);
    a.note_on(57, 100); // 220 Hz
    let n = (0.6 * RATE) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for c in (0..n).step_by(256) {
        let e = (c + 256).min(n);
        a.render(&mut l[c..e], &mut r[c..e]);
    }
    let x: Vec<f32> = l[n / 3..].iter().zip(&r[n / 3..]).map(|(a, b)| a + b).collect();
    let h1 = harm(&x, 220.0, 1.0);
    assert!(h1 > 1e-3, "source {s} {} sounds", VA_SHAPES[shape]);
    (harm(&x, 220.0, 2.0) / h1, harm(&x, 220.0, 3.0) / h1)
}

#[test]
fn every_source_plays_its_waveform() {
    for s in 0..4 {
        let sine = play(s, 0);
        let square = play(s, 1);
        let saw = play(s, 2);
        let tri = play(s, 3);
        let name = ["A", "B", "C", "D"][s as usize];
        assert!(sine.0 < 0.05 && sine.1 < 0.05, "{name} Sine has no harmonics: {sine:?}");
        assert!(square.1 > 0.2 && square.0 < 0.15, "{name} Square: odd harmonics only: {square:?}");
        assert!(saw.0 > 0.3 && saw.1 > 0.2, "{name} Saw: every harmonic: {saw:?}");
        assert!(tri.1 > 0.05 && tri.1 < 0.2 && tri.0 < 0.05, "{name} Triangle: weak odd harmonics: {tri:?}");
    }
}

#[test]
fn lfo_phase_only_where_the_engine_runs_it() {
    let mut a = Alchemy::new(RATE);
    // LFO 16 has no modulation routed from it: the engine doesn't run it, the display shows no line
    assert_eq!(a.lfo_phase(15), None);
    a.note_on(60, 100);
    let (mut l, mut r) = (vec![0.0; 4096], vec![0.0; 4096]);
    a.render(&mut l, &mut r);
    assert_eq!(a.lfo_phase(15), None);
}
