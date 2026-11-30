//! Alchemy's additive data (alchemy_add) played by the voice: resynthesised audio at its root
//! key, the play position following Speed and the loop mode.

use std::sync::Arc;

use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::Alchemy;
use lg_synth::alchemy_add::{AddData, Pt};
use lg_synth::alchemy_zones::{self as z, ZoneDoc};

const RATE: f32 = 48000.0;

fn render(a: &mut Alchemy, secs: f32) -> Vec<f32> {
    let n = (secs * RATE) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for c in (0..n).step_by(256) {
        let e = (c + 256).min(n);
        a.render(&mut l[c..e], &mut r[c..e]);
    }
    l
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn freq(x: &[f32]) -> f32 {
    let c = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    c as f32 / (x.len() as f32 / RATE)
}

/// Source A plays only its additive element, with the data.
fn additive(d: AddData, speed: f32, mode: f32) -> Alchemy {
    let mut a = Alchemy::new(RATE);
    a.set(277, 1.0);
    a.set(297, 0.0);
    a.set(293, 1.0);
    a.set(278, 0.0);
    a.set(85, 1.0);
    a.set(39, speed);
    a.set(z::LOOP_MODE, mode);
    a.set(lg_synth::alchemy_partials::id(0, lg_synth::alchemy_partials::U1), 0.0);
    let mut doc = ZoneDoc::default();
    doc.src[0].add = Some(Arc::new(d));
    a.set_zones(Arc::new(doc));
    a
}

#[test]
fn resynthesis_plays_at_root() {
    let x: Vec<f32> = (0..48000).map(|i| (i as f32 * 330.0 / RATE * std::f32::consts::TAU).sin() * 0.5).collect();
    let d = AddData::analyze(&x, None, RATE, 330.0, 64, 600);
    let mut a = additive(d, 0.2, 1.0);
    a.note_on(64, 100);
    let y = render(&mut a, 0.6);
    let f = freq(&y[9600..]);
    assert!((f - 330.0).abs() < 10.0, "{f}");
    // a fifth up transposes
    a.note_off(64);
    render(&mut a, 1.0);
    a.note_on(71, 100);
    let y = render(&mut a, 0.6);
    let f = freq(&y[9600..]);
    assert!((f - 330.0 * 1.4983).abs() < 15.0, "{f}");
}

#[test]
fn play_position_follows_speed_and_loop() {
    // partial 1 loud for the first half second, silent after
    let mut d = AddData::scratch();
    d.partials[0] = vec![
        Pt { t: 0.0, amp: 0.0, ..Default::default() },
        Pt { t: 0.02, amp: 1.0, ..Default::default() },
        Pt { t: 0.5, amp: 1.0, ..Default::default() },
        Pt { t: 0.52, amp: 0.0, ..Default::default() },
        Pt { t: 2.0, amp: 0.0, ..Default::default() },
    ];
    // Speed 100 %, None: silent after half a second
    let mut a = additive(d.clone(), 0.2, 0.0);
    a.note_on(60, 100);
    let y = render(&mut a, 1.0);
    assert!(rms(&y[4800..19200]) > 0.01 && rms(&y[33600..]) < rms(&y[4800..19200]) * 0.05);
    // Speed 0: held at Position (the start), so it stays silent
    let mut a = additive(d.clone(), 0.0, 0.0);
    a.note_on(60, 100);
    let y = render(&mut a, 0.5);
    assert!(rms(&y[4800..]) < 1e-3);
    // Continuous with a loop over the loud part keeps sounding
    let mut a = additive(d, 0.2, 1.0);
    a.set(z::LOOP_START, 0.05);
    a.set(z::LOOP_END, 0.2);
    a.note_on(60, 100);
    let y = render(&mut a, 1.5);
    assert!(rms(&y[48000..]) > 0.01);
}

#[test]
fn additive_and_spectral_play_together() {
    let x: Vec<f32> = (0..48000).map(|i| (i as f32 * 220.0 / RATE * std::f32::consts::TAU).sin() * 0.5).collect();
    let d = AddData::analyze(&x, None, RATE, 220.0, 57, 600);
    let level = |add: bool| {
        let mut a = additive(d.clone(), 0.2, 1.0);
        a.set(293, if add { 1.0 } else { 0.0 });
        a.set(309, 1.0);
        a.note_on(57, 100);
        rms(&render(&mut a, 0.5)[4800..])
    };
    let (spec, both) = (level(false), level(true));
    assert!(spec > 1e-3 && both > spec * 1.3, "{spec} {both}");
}

#[test]
fn modulated_position_leads_play_time() {
    // loud only in the second half: Position at 0.75 with Speed 0 sounds; at 0 it doesn't
    let mut d = AddData::scratch();
    d.partials[0] = vec![
        Pt { t: 0.0, amp: 0.0, ..Default::default() },
        Pt { t: 0.99, amp: 0.0, ..Default::default() },
        Pt { t: 1.0, amp: 1.0, ..Default::default() },
        Pt { t: 1.98, amp: 1.0, ..Default::default() },
        Pt { t: 2.0, amp: 0.0, ..Default::default() },
    ];
    let mut a = additive(d, 0.0, 0.0);
    a.note_on(60, 100);
    let quiet = rms(&render(&mut a, 0.2)[2400..]);
    a.set(35, 0.75);
    let loud = rms(&render(&mut a, 0.2)[2400..]);
    assert!(quiet < 1e-3 && loud > 0.01, "{quiet} {loud}");
}
