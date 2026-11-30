//! Multi-output instances: sounds / zones routed off Main (1-2) play on their own outputs.
mod common;
use common::*;
use lg_dsp::{Instrument, Plugin};
use lg_synth::ultrabeat::{self as ub, vid, Init, Ultrabeat};

fn energy(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum()
}

fn ub_routed(multi: bool) -> (f32, Vec<f32>) {
    let mut u = Ultrabeat::new(RATE);
    for (id, x) in u.init_pairs(0, Init::Standard) {
        u.set(id, x);
    }
    u.set(vid(0, ub::OUTPUT), 2.0); // 5-6
    u.set_multi_output(multi);
    u.note_on(36, 110);
    let n = 4800;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let mut extra = vec![(vec![0.0; n], vec![0.0; n]); u.extra_outputs().len()];
    u.render_outs(&mut l, &mut r, &mut extra);
    (energy(&l) + energy(&r), extra.iter().map(|(a, b)| energy(a) + energy(b)).collect())
}

#[test]
fn ultrabeat_sound_on_its_output_leaves_main() {
    let (main, ex) = ub_routed(true);
    assert_eq!(ex.len(), 15);
    assert!(main < 1e-9, "removed from the main strip: {main}");
    assert!(ex[1] > 1e-3, "plays on 5-6");
    assert!(ex.iter().enumerate().all(|(k, e)| k == 1 || *e < 1e-9));
    // the stereo instance plays everything on Main
    let (main, ex) = ub_routed(false);
    assert!(main > 1e-3 && ex.iter().all(|e| *e < 1e-9));
}

#[test]
fn ultrabeat_mono_outputs_are_one_channel() {
    let mut u = Ultrabeat::new(RATE);
    for (id, x) in u.init_pairs(0, Init::Standard) {
        u.set(id, x);
    }
    u.set(vid(0, ub::OUTPUT), 8.0); // Mono 1
    u.set(vid(0, ub::MIX_PAN), 0.8);
    u.set_multi_output(true);
    u.note_on(36, 110);
    let n = 2400;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let mut extra = vec![(vec![0.0; n], vec![0.0; n]); 15];
    u.render_outs(&mut l, &mut r, &mut extra);
    let (a, b) = &extra[7];
    assert!(energy(a) > 1e-4);
    assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6));
}

#[test]
fn sampler_zone_output_routes_in_the_multi_output_instance() {
    use lg_synth::sampler::{SampleData, Sampler, Zone};
    use std::sync::Arc;
    let tone: Vec<f32> = (0..48000).map(|k| (k as f32 * 0.05).sin() * 0.5).collect();
    let data = Arc::new(SampleData { ch: vec![lg_synth::sampler::Pcm::F32(tone)], rate: RATE });
    let mut z = Zone::new(data);
    z.output = 3; // 7-8
    let run = |multi: bool| {
        let mut s = Sampler::new(vec![z.clone()], RATE);
        s.set_multi_output(multi);
        s.note_on(60, 100);
        let n = 4800;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        let mut extra = vec![(vec![0.0; n], vec![0.0; n]); s.extra_outputs().len()];
        s.render_outs(&mut l, &mut r, &mut extra);
        (energy(&l), extra.iter().map(|(a, _)| energy(a)).collect::<Vec<_>>())
    };
    let (main, ex) = run(true);
    assert_eq!(ex.len(), 15);
    assert!(main < 1e-9 && ex[2] > 1e-3, "{main} {:?}", ex);
    let (main, ex) = run(false);
    assert!(main > 1e-3 && ex.iter().all(|e| *e < 1e-9));
}
