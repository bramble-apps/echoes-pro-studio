//! Alchemy's per-source master voice section (A–D own Num, Trigger Mode, Glide).

use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::{voices as vv, Alchemy};

const RATE: f32 = 48000.0;

fn render(a: &mut Alchemy, secs: f32) {
    let n = (secs * RATE) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for c in (0..n).step_by(256) {
        let e = (c + 256).min(n);
        a.render(&mut l[c..e], &mut r[c..e]);
    }
}

#[test]
fn source_num_silences_oldest() {
    let mut a = Alchemy::new(RATE);
    a.set(vv::OWN, 1.0);
    a.set(vv::NUM, 1.0);
    a.note_on(60, 100);
    render(&mut a, 0.05);
    a.note_on(64, 100);
    render(&mut a, 0.05);
    let s = a.source_states();
    let old = s.iter().find(|v| v.0 == 60).unwrap();
    let new = s.iter().find(|v| v.0 == 64).unwrap();
    assert_eq!(old.2 & 1, 1, "source A's Num 1: the older voice's A goes silent");
    assert_eq!(new.2 & 1, 0);
    assert_eq!(old.2 & 2, 0, "source B isn't limited");
}

#[test]
fn source_glide_is_its_own() {
    let mut a = Alchemy::new(RATE);
    a.set(371, 0.0); // Always
    a.set(98, 0.0); // no global glide
    a.set(vv::OWN + 1, 1.0);
    a.set(vv::GLIDE + 1, 0.5); // source B glides
    a.note_on(60, 100);
    render(&mut a, 0.1);
    a.note_off(60);
    render(&mut a, 0.01);
    a.note_on(72, 100);
    render(&mut a, 0.05);
    let s = a.source_states();
    let v = s.iter().find(|v| v.0 == 72).unwrap();
    assert_eq!(v.1[0], 72.0, "source A has no glide");
    assert!(v.1[1] > 60.0 && v.1[1] < 72.0, "source B glides: {}", v.1[1]);
}

#[test]
fn master_all_voice_params_map() {
    assert_eq!(vv::pid(0, 98), 98);
    assert_eq!(vv::pid(3, 371), vv::TRIG + 2);
}

fn rms_of(shape: f32) -> (f32, Vec<f32>) {
    let mut a = Alchemy::new(RATE);
    for k in 0..4 {
        a.set(277 + k, if k == 0 { 1.0 } else { 0.0 });
    }
    a.set(301, shape);
    a.set(364, 0.0);
    a.note_on(57, 100);
    let n = (0.3 * RATE) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for c in (0..n).step_by(256) {
        let e = (c + 256).min(n);
        a.render(&mut l[c..e], &mut r[c..e]);
    }
    let x: Vec<f32> = l[n / 2..].to_vec();
    ((x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt(), x)
}

#[test]
fn wave_menu_shapes_sound_and_differ() {
    use lg_synth::alchemy::VA_SHAPES;
    assert!(VA_SHAPES.len() >= 24);
    let (saw_rms, saw) = rms_of(2.0);
    for k in [4usize, 8, 12, 20, 26, 31] {
        let (rms, x) = rms_of(k as f32);
        assert!(rms > 1e-3, "{} sounds", VA_SHAPES[k]);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 4.0));
        let diff: f32 = x.iter().zip(&saw).map(|(a, b)| (a - b).abs()).sum::<f32>() / x.len() as f32;
        assert!(diff > 0.01 * saw_rms, "{} differs from the saw", VA_SHAPES[k]);
    }
}

#[test]
fn poly_pressure_and_mono_mode_controls_are_per_voice() {
    let mut a = Alchemy::new(RATE);
    a.note_on(60, 100);
    a.note_on(64, 100);
    render(&mut a, 0.02);
    a.poly_pressure(0, 64, 127);
    let v = a.voice_controls();
    let k60 = v.iter().find(|x| x.0 == 60).unwrap();
    let k64 = v.iter().find(|x| x.0 == 64).unwrap();
    assert!(k60.1.is_nan(), "the other key isn't touched");
    assert!((k64.1 - 1.0).abs() < 1e-6);
    // MIDI Mono Mode (base channel 1): channel 3's pressure and mod wheel reach only its voice
    let mut b = Alchemy::new(RATE);
    b.set(lg_synth::alchemy::MONO_MODE, 1.0);
    b.note_on_ch(2, 60, 100);
    b.note_on_ch(3, 67, 100);
    render(&mut b, 0.02);
    b.pressure_ch(3, 64);
    b.controller_ch(3, 1, 127);
    let v = b.voice_controls();
    let a60 = v.iter().find(|x| x.0 == 60).unwrap();
    let a67 = v.iter().find(|x| x.0 == 67).unwrap();
    assert!(a60.1.is_nan() && a60.2.is_nan());
    assert!((a67.1 - 64.0 / 127.0).abs() < 1e-5 && (a67.2 - 1.0).abs() < 1e-6);
}
