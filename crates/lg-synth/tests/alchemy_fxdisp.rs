//! Effect knobs moved by modulation, the Convolution Reverb's IR level envelope.

use lg_synth::alchemy_fx as fx;
use lg_synth::alchemy_mod::Overlay;

#[test]
fn modulation_reaches_effect_knobs_and_returns() {
    let mut r = fx::Racks::new(48000.0);
    let base = |i: u32| if i == fx::id(0, 0, 0) { 17.0 } else { 0.25 };
    r.read(&base, 0, 0);
    let mut ov = Overlay::default();
    ov.n = 1;
    ov.ids[0] = fx::id(0, 0, 2 + 3);
    ov.add[0] = 0.5;
    r.modulate(&base, &ov);
    assert!((r.vals[0][3] - 0.75).abs() < 1e-6, "{}", r.vals[0][3]);
    assert!((r.vals[0][4] - 0.25).abs() < 1e-6);
    // the modulation stops: the knob goes back
    r.modulate(&base, &Overlay::default());
    assert!((r.vals[0][3] - 0.25).abs() < 1e-6);
}

#[test]
fn ir_envelope_round_trip() {
    // the default knob slots (0.5) are a flat envelope
    let flat = [0.5f32; fx::KNOBS];
    let p = fx::ir_env_points(&flat);
    assert_eq!(p.len(), 2);
    assert_eq!(fx::ir_env_at(&p, 0.3), 1.0);
    // a fade out with a middle point
    let pts = vec![(0.0, 1.0), (0.4, 0.8), (1.0, 0.0)];
    let st = fx::ir_env_store(&pts);
    let mut v = [0.5f32; fx::KNOBS];
    v[fx::IR_ENV..fx::IR_ENV + 8].copy_from_slice(&st);
    let q = fx::ir_env_points(&v);
    assert_eq!(q.len(), 3);
    assert!((q[1].0 - 0.4).abs() < 1e-3 && (q[1].1 - 0.8).abs() < 1e-3);
    assert!((fx::ir_env_at(&q, 0.7) - 0.4).abs() < 0.02);
    assert!(fx::ir_env_at(&q, 1.0) < 0.01);
}

#[test]
fn ir_bins_peak_is_one() {
    let b = fx::ir_bins(4, 64);
    assert_eq!(b.len(), 64);
    assert!((b.iter().cloned().fold(0.0, f32::max) - 1.0).abs() < 1e-6);
}

#[test]
fn waveshaper_curve_linear_by_default() {
    let mut q = [0.0f32; fx::KNOBS];
    q[5] = 1.0;
    q[6] = -1.0;
    q[7] = 0.5;
    q[8] = 0.0;
    q[9] = 1.0;
    assert!((fx::shaper_curve(&q, true, 0.5) - 0.5).abs() < 1e-5);
    q[10] = 0.8;
    assert!(fx::shaper_curve(&q, true, -0.5) > -0.5, "a bend moves the curve");
}
