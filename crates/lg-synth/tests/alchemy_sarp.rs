//! Alchemy's per-source arpeggiators (A–D), Playhead / ArpMod A–D sources.

use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::Alchemy;
use lg_synth::alchemy_arp::*;

const RATE: f32 = 48000.0;

fn render(a: &mut Alchemy, secs: f32) {
    let n = (secs * RATE) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for c in (0..n).step_by(256) {
        let e = (c + 256).min(n);
        a.render(&mut l[c..e], &mut r[c..e]);
    }
}

fn setup() -> Alchemy {
    let mut a = Alchemy::new(RATE);
    a.set(ARP_SEL, 1.0);
    a.set(sel_id(1, MODE), 1.0);
    a.set(sel_id(1, RATE_ID), 7.0);
    a
}
const RATE_ID: u32 = RATE_PARAM;
const RATE_PARAM: u32 = ARP + 1;

#[test]
fn source_a_arpeggiates_others_play_keys() {
    let mut a = setup();
    a.set(376, 8.0);
    a.note_on(60, 100);
    a.note_on(64, 100);
    render(&mut a, 0.3);
    let v = a.voice_origins();
    assert!(v.iter().any(|&(_, o, m)| o == 0 && m == 0b1110), "B–D play the keys directly: {v:?}");
    assert!(v.iter().any(|&(_, o, m)| o == 1 && m == 0b0001), "A plays the arpeggio: {v:?}");
    // letting go of the keys silences both
    a.note_off(60);
    a.note_off(64);
    render(&mut a, 0.2);
    assert!(a.voice_origins().iter().all(|&(_, o, _)| o != 0), "keys released");
}

#[test]
fn two_arpeggiators_are_independent() {
    let mut a = setup();
    a.set(376, 8.0);
    a.set(sel_id(2, MODE), 2.0); // B: Down
    a.set(sel_id(2, RATE_ID), 5.0);
    assert_eq!(a.get(sel_id(1, RATE_ID)), 7.0);
    assert_eq!(a.get(sel_id(2, RATE_ID)), 5.0);
    a.note_on(60, 100);
    render(&mut a, 0.3);
    let v = a.voice_origins();
    assert!(v.iter().any(|&(_, o, m)| o == 1 && m == 1));
    assert!(v.iter().any(|&(_, o, m)| o == 2 && m == 2));
    assert!(v.iter().any(|&(_, o, m)| o == 0 && m == 0b1100), "C and D play directly: {v:?}");
}

#[test]
fn needs_two_voices() {
    let mut a = setup();
    a.set(376, 1.0);
    a.note_on(60, 100);
    render(&mut a, 0.3);
    let v = a.voice_origins();
    assert!(v.iter().all(|&(_, o, m)| o == 0 && m == 15), "Num 1: no per-source arpeggiation: {v:?}");
}

#[test]
fn latch_turns_it_on() {
    let mut a = Alchemy::new(RATE);
    a.set(LATCH, 1.0);
    assert_eq!(a.get(MODE), 1.0);
    a.set(ARP_SEL, 3.0);
    a.set(sel_id(3, LATCH), 2.0);
    assert_eq!(a.get(sel_id(3, MODE)), 1.0);
}

#[test]
fn playhead_and_arpmod_sources_per_arpeggiator() {
    let n = lg_synth::alchemy_mod::NOTE_SOURCES;
    for k in ["Playhead A", "Playhead D", "ArpMod A1", "ArpMod D2"] {
        assert!(n.contains(&k), "{k}");
    }
}

#[test]
fn perform_envelope_knobs_move_ahdsr_1() {
    use lg_synth::alchemy_mod::*;
    use lg_synth::alchemy::envlink::*;
    let mut a = Alchemy::new(RATE);
    // AHDSR 1 → Master Vol, as Initialize Preset has it
    a.set(route(0, RT_TARGET), 94.0);
    a.set(route(0, RT_SRC), code(K_AHD, 0));
    a.set(route(0, RT_ON), 1.0);
    a.set(route(0, RT_DEPTH), 1.0);
    a.set(13, 0.5);
    let want = knob_to_stage(0, 0.5);
    assert!((a.get(stage_param(0)) - want).abs() < 1e-5, "Attack knob sets AHDSR 1 attack");
    a.set(14, 0.3);
    assert!((a.get(stage_param(1)) - knob_to_stage(1, 0.3)).abs() < 1e-5);
    a.set(15, 0.25);
    assert!((a.get(stage_param(2)) - 0.25).abs() < 1e-5);
    a.set(16, 0.9);
    assert!((a.get(stage_param(3)) - knob_to_stage(3, 0.9)).abs() < 1e-5);
    // and back
    a.set(stage_param(0), 1.0);
    assert!((a.get(13) - stage_to_knob(0, 1.0)).abs() < 1e-5);
    // an assigned knob leaves AHDSR 1 alone
    a.set(route(1, RT_TARGET), 85.0);
    a.set(route(1, RT_SRC), code(K_PERF, 12));
    a.set(route(1, RT_ON), 1.0);
    a.set(route(1, RT_DEPTH), 0.5);
    assert!(!a.env_linked(0));
    let before = a.get(stage_param(0));
    a.set(13, 0.9);
    assert_eq!(a.get(stage_param(0)), before);
}

fn rms(a: &mut Alchemy) -> f32 {
    let n = (0.5 * RATE) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    a.note_on(60, 100);
    for c in (0..n).step_by(256) {
        let e = (c + 256).min(n);
        a.render(&mut l[c..e], &mut r[c..e]);
    }
    (l.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt()
}

#[test]
fn granular_and_va_sound_together() {
    let src = |va: f32, gran: f32, add: f32| {
        let mut a = Alchemy::new(RATE);
        a.set(lg_synth::alchemy::LIMITER, 0.0);
        for s in 278..281 {
            a.set(s, 0.0);
        }
        a.set(277, 1.0);
        a.set(297, va);
        a.set(313, gran);
        a.set(293, add);
        a.set(309, 0.0);
        a.set(5, 0.0);
        let smp: Vec<f32> = (0..48000).map(|i| (i as f32 * 0.0549).sin() * 0.8 + (i as f32 * 0.41).sin() * 0.2).collect();
        a.set_granular_sample(smp, RATE, 261.6);
        rms(&mut a)
    };
    let sum_ok = |parts: &[f32], both: f32| {
        let want = parts.iter().map(|x| x * x).sum::<f32>();
        // uncorrelated parts add in power
        (both * both - want).abs() < want * 0.45 && both * both > parts.iter().map(|x| x * x).fold(0.0, f32::max) * 1.005
    };
    let (va, gran, both) = (src(1.0, 0.0, 0.0), src(0.0, 1.0, 0.0), src(1.0, 1.0, 0.0));
    assert!(va > 1e-4 && gran > 1e-4, "{va} {gran}");
    assert!(sum_ok(&[va, gran], both), "Granular with VA: both are heard ({va}, {gran}, {both})");
    // additive with VA: the sum differs from either alone (the waves add, not just one plays)
    let wave = |va: f32, gran: f32, add: f32| {
        let mut a = Alchemy::new(RATE);
        a.set(lg_synth::alchemy::LIMITER, 0.0);
        for s in 278..281 {
            a.set(s, 0.0);
        }
        a.set(277, 1.0);
        a.set(297, va);
        a.set(313, gran);
        a.set(293, add);
        a.set(309, 0.0);
        a.set(5, 0.0);
        a.note_on(60, 100);
        let n = 24000;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for c in (0..n).step_by(256) {
            let e = (c + 256).min(n);
            a.render(&mut l[c..e], &mut r[c..e]);
        }
        l
    };
    let diff = |x: &[f32], y: &[f32]| (x.iter().zip(y).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / x.len() as f32).sqrt();
    let (wa, wv, wb) = (wave(0.0, 0.0, 1.0), wave(1.0, 0.0, 0.0), wave(1.0, 0.0, 1.0));
    assert!(diff(&wb, &wa) > 0.02 && diff(&wb, &wv) > 0.02, "additive + VA is neither alone: {} {}", diff(&wb, &wa), diff(&wb, &wv));
    let (wg, wga) = (wave(0.0, 1.0, 0.0), wave(0.0, 1.0, 1.0));
    assert!(diff(&wga, &wg) > 0.02 && diff(&wga, &wa) > 0.005, "granular + additive is neither alone");
}
