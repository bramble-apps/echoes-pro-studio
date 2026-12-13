//! Alchemist's partial renderers (alchemy_osc): the magic-circle oscillators against the sine
//! table, the inverse-FFT spectral element against the partial renderer — stability over long
//! notes, levels, pitch, clicks.

use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::Alchemy;
use lg_synth::alchemy_osc::{DspPaths, IPart, MPart, SpecIfft, magic_bank, set_dsp_paths};
use lg_synth::alchemy_partials::{A_NUM, NP, SP_MODE, id};
use lg_synth::alchemy_spec::{BINS, SpecData, bin_hz};
use std::sync::Arc;

const RATE: f32 = 48000.0;

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

fn max_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// Magnitude spectrum (Hann window, radix-2), bins of RATE / len.
fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len().next_power_of_two() / if x.len().is_power_of_two() { 1 } else { 2 };
    let mut re: Vec<f64> = (0..n).map(|i| x[i] as f64 * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())).collect();
    let mut im = vec![0.0f64; n];
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = (i as u32).reverse_bits() as usize >> (32 - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f64::consts::TAU / len as f64;
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (s + k, s + k + len / 2);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len *= 2;
    }
    (0..n / 2).map(|k| ((re[k] * re[k] + im[k] * im[k]).sqrt() * 4.0 / n as f64) as f32).collect()
}

/// The strongest frequency (parabolic peak) and its level.
fn peak(x: &[f32]) -> (f32, f32) {
    let s = spectrum(x);
    let n = s.len() * 2;
    let k = (2..s.len() - 1).max_by(|&a, &b| s[a].total_cmp(&s[b])).unwrap();
    let (a, b, c) = (s[k - 1].max(1e-12).ln(), s[k].max(1e-12).ln(), s[k + 1].max(1e-12).ln());
    let d = 0.5 * (a - c) / (a - 2.0 * b + c);
    ((k as f32 + d) * RATE / n as f32, s[k])
}

/// A clean voice: source A only, no effects, open filter, full sustain, no envelope attack.
fn clean() -> Alchemy {
    let mut a = Alchemy::new(RATE);
    a.set(277, 1.0);
    // source B and A's VA element off (on by default), no source or main filter, no delay / reverb
    for (p, v) in [(278u32, 0.0f32), (297, 0.0), (lg_synth::alchemy::SRC_FILT, 0.0), (364, 0.0), (5, 0.0), (13, 0.0), (15, 1.0), (16, 0.1), (19, 0.7)] {
        a.set(p, v);
    }
    a
}

fn play(paths: DspPaths, mut a: Alchemy, note: u8, secs: f32, script: &dyn Fn(&mut Alchemy, usize)) -> (Vec<f32>, Vec<f32>) {
    set_dsp_paths(paths);
    a.note_on(note, 100);
    let n = (secs * RATE) as usize / 64;
    let (mut l, mut r) = (Vec::with_capacity(n * 64), Vec::with_capacity(n * 64));
    let (mut bl, mut br) = ([0.0f32; 64], [0.0f32; 64]);
    for b in 0..n {
        script(&mut a, b);
        // render adds into its buffers
        bl.fill(0.0);
        br.fill(0.0);
        a.render(&mut bl, &mut br);
        l.extend_from_slice(&bl);
        r.extend_from_slice(&br);
    }
    set_dsp_paths(DspPaths::DEFAULT);
    (l, r)
}

fn additive() -> Alchemy {
    let mut a = clean();
    a.set(293, 1.0);
    a.set(35, 0.43); // the saw bank
    a
}

/// A spectrogram `secs` long with `f(bin)` as every column's level, left and right.
fn spectral(secs: f32, f: &dyn Fn(usize) -> f32, noise: bool) -> Alchemy {
    let mut a = clean();
    a.set(309, 1.0);
    a.set(id(0, SP_MODE), if noise { 1.0 } else { 0.0 });
    let mut d = SpecData::blank(secs);
    for c in 0..d.cols {
        for b in 0..BINS {
            d.l[c * BINS + b] = f(b);
            d.r[c * BINS + b] = f(b);
        }
    }
    with_data(a, d)
}

fn with_data(mut a: Alchemy, d: SpecData) -> Alchemy {
    let mut doc = lg_synth::alchemy_zones::ZoneDoc::default();
    doc.src[0].spec = Some(Arc::new(d));
    a.set_zones(Arc::new(doc));
    a
}

fn none(_: &mut Alchemy, _: usize) {}

// ---------------------------------------------------------------------------------------------
// the oscillator bank on its own

#[test]
fn magic_circle_holds_phase_and_level_for_a_minute() {
    for hz in [20.0f32, 1000.0, 0.449 * RATE] {
        let inc = hz / RATE;
        let mut ph = [0.0f32; NP];
        ph[3] = 0.3;
        let parts = [MPart { k: 3, inc, l0: 0.5, l1: 0.5, r0: 0.5, r1: 0.5 }];
        let blocks = (60.0 * RATE) as usize / 64;
        let (mut e_first, mut e_last, mut a_first, mut a_last) = (0.0f32, 0.0f32, 0.0f64, 0.0f64);
        // the table loop as it was (a step added every sample), for comparison
        let (mut tph, mut t_last) = (0.3f32, 0.0f32);
        for b in 0..blocks {
            let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
            magic_bank(64, &parts, &mut ph, &mut l, &mut r);
            for i in 0..64 {
                assert!(l[i].is_finite() && l[i] == r[i]);
                let t = (b * 64 + i) as f64;
                let want = 0.5 * (std::f64::consts::TAU * (0.3 + inc as f64 * t)).sin();
                if b >= blocks - 750 {
                    t_last = t_last.max((0.5 * lg_synth::dsp::sin_cycles(tph) as f64 - want).abs() as f32);
                }
                let q = tph + inc;
                tph = if q >= 1.0 { q - 1.0 } else { q };
                let err = (l[i] as f64 - want).abs() as f32;
                if b < 750 {
                    e_first = e_first.max(err);
                    a_first += (l[i] as f64).powi(2);
                } else if b >= blocks - 750 {
                    e_last = e_last.max(err);
                    a_last += (l[i] as f64).powi(2);
                }
            }
        }
        // within the table's own accuracy, and no worse after a minute (no drift); the table loop's
        // phase wanders further from exact with its per-sample rounding
        println!("{hz} Hz: magic circle error {e_first} first second, {e_last} after a minute; table loop {t_last}");
        assert!(e_first < 2e-4 && e_last < 2e-3 && e_last <= t_last.max(2e-4), "{hz} Hz: error {e_first} first second, {e_last} last, table {t_last}");
        // the level (RMS over a second) the same at the start and after a minute
        let (a_first, a_last) = ((a_first / 48000.0).sqrt(), (a_last / 48000.0).sqrt());
        let want = 0.5 / 2f64.sqrt();
        assert!((a_first / want - 1.0).abs() < 1e-3 && (a_last / a_first - 1.0).abs() < 1e-4, "{hz} Hz: RMS {a_first} -> {a_last}");
    }
}

#[test]
fn magic_circle_glides_and_ramps_without_clicks() {
    // vibrato ±1 semitone at 6 Hz on 2 kHz, the step changed every block; a level jump 0 → 1
    let mut ph = [0.0f32; NP];
    let mut out = Vec::new();
    let mut lvl = 0.0;
    for b in 0..1500 {
        let t = b as f32 * 64.0 / RATE;
        let hz = 2000.0 * 2f32.powf((std::f32::consts::TAU * 6.0 * t).sin() / 12.0);
        let to = if b < 200 { 0.0 } else { 1.0 };
        let parts = [MPart { k: 0, inc: hz / RATE, l0: lvl, l1: to, r0: lvl, r1: to }];
        lvl = to;
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        magic_bank(64, &parts, &mut ph, &mut l, &mut r);
        out.extend_from_slice(&l);
    }
    // a sine's largest step is 2π f / rate; the 0 → 1 ramp adds 1/64 at most
    let bound = std::f32::consts::TAU * 2000.0 * 2f32.powf(1.0 / 12.0) / RATE + 1.0 / 64.0;
    assert!(max_step(&out) <= bound * 1.01, "step {} bound {bound}", max_step(&out));
    let peak = out[out.len() - 4800..].iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!((peak - 1.0).abs() < 1e-3, "{peak}");
}

#[test]
fn ifft_bank_plays_a_steady_sine_at_its_level() {
    // one partial at a frequency between FFT bins, 0.5 left / 0.25 right
    let mut s = SpecIfft::default();
    s.reset(1);
    let mut ph = [0.0f32; NP];
    let inc = 1234.5 / RATE;
    let parts = [IPart { k: 0, inc, l: 0.5, r: 0.25, noise: false }];
    let (mut ol, mut or) = (Vec::new(), Vec::new());
    for _ in 0..(RATE as usize * 60 / 64) {
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        s.render(RATE, 64, &parts, &ph, false, &mut l, &mut r);
        let q = ph[0] + (inc * 64.0).fract();
        ph[0] = q - q.floor();
        ol.extend_from_slice(&l);
        or.extend_from_slice(&r);
    }
    assert!(ol.iter().all(|x| x.is_finite()));
    // from the first sample at full level (pre-roll), and the same a minute later
    let first = rms(&ol[..4800]);
    let last = rms(&ol[ol.len() - 4800..]);
    let want = 0.5 / 2f32.sqrt();
    assert!(db(first / want).abs() < 0.05 && db(last / want).abs() < 0.05, "{first} {last} want {want}");
    assert!(db(rms(&or[..4800]) / (want * 0.5)).abs() < 0.05);
    assert!(ol[..64].iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.3, "starts at full level");
    // it is the sine: compare with the exact one (phase from the same phase slot)
    let err = ol[..48000].iter().enumerate().map(|(i, x)| (x - 0.5 * (std::f32::consts::TAU * inc * i as f32).sin()).abs()).fold(0.0f32, f32::max);
    assert!(err < 1e-3, "max error {err}");
    let (hz, _) = peak(&ol[ol.len() - 65536..]);
    assert!((hz - 1234.5).abs() < 0.2, "{hz}");
}

// ---------------------------------------------------------------------------------------------
// Alchemist voices, old against new

#[test]
fn additive_voice_matches_the_table_renderer() {
    let new = play(DspPaths::DEFAULT, additive(), 48, 2.0, &none).0;
    let old = play(DspPaths::OLD, additive(), 48, 2.0, &none).0;
    let (a, b) = (&old[9600..], &new[9600..]);
    assert!(db(rms(b) / rms(a)).abs() < 0.05, "level {} dB", db(rms(b) / rms(a)));
    // the same partials and phases: the difference is rounding, far below the signal (the table
    // loop adds its step every sample, so its phases wander a little further from exact with time)
    let d = |a: &[f32], b: &[f32]| {
        let diff: Vec<f32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
        db(rms(&diff) / rms(a))
    };
    let (early, late) = (d(&a[..4800], &b[..4800]), d(a, b));
    assert!(early < -60.0 && late < -45.0, "difference {early} dB (first 0.1 s), {late} dB (2 s)");
    let (pa, pb) = (peak(&a[..65536]), peak(&b[..65536]));
    assert!((pa.0 - pb.0).abs() < 0.05 && (pa.0 - 130.81).abs() < 0.5, "{pa:?} {pb:?}");
}

#[test]
fn additive_voice_is_stable_over_a_minute_with_vibrato() {
    let mut a = additive();
    a.set(id(0, A_NUM), 64.0);
    // the bend wiggled every block (±0.7 semitone, a cycle every 625 blocks = 40000 samples)
    let wob = |a: &mut Alchemy, b: usize| a.pitch_bend(((std::f32::consts::TAU * b as f32 / 625.0).sin() * 3000.0) as i16);
    let l = play(DspPaths::DEFAULT, a, 48, 60.0, &wob).0;
    assert!(l.iter().all(|x| x.is_finite()));
    // whole vibrato cycles early and late: the same level unless something drifts
    let early = rms(&l[40000 * 3..40000 * 6]);
    let late = rms(&l[40000 * 66..40000 * 69]);
    assert!(db(late / early).abs() < 0.2, "{early} -> {late}");
}

#[test]
fn spectral_single_bin_is_a_sine_at_the_bin_frequency() {
    let lit = |b: usize| if b == 11 { 1.0 } else { 0.0 };
    for (note, want) in [(60u8, bin_hz(11)), (72, bin_hz(11) * 2.0)] {
        let new = play(DspPaths::DEFAULT, spectral(3.0, &lit, false), note, 2.5, &none).0;
        let old = play(DspPaths::OLD, spectral(3.0, &lit, false), note, 2.5, &none).0;
        let pn = peak(&new[24000..24000 + 65536]);
        assert!((pn.0 - want).abs() < 0.3, "new {pn:?} want {want}");
        // the old renderer's breath noise can top its sine: read it at the bin frequency
        let so = spectrum(&old[24000..24000 + 65536]);
        let k = (want / RATE * 65536.0).round() as usize;
        let po = (0.0, so[k - 3..=k + 3].iter().fold(0.0f32, |m, v| m.max(*v)));
        // the sine's level matches the partial renderer's (which also adds breath noise)
        assert!(db(pn.1 / po.1).abs() < 0.3, "new {} old {}", pn.1, po.1);
        // and it is pure: nothing else above -60 dB
        let s = spectrum(&new[24000..24000 + 65536]);
        let k = (want / RATE * 65536.0).round() as usize;
        let rest = s.iter().enumerate().filter(|(i, _)| (*i as isize - k as isize).abs() > 8).map(|(_, v)| *v).fold(0.0, f32::max);
        assert!(db(rest / pn.1) < -60.0, "spurious {} dB", db(rest / pn.1));
    }
}

#[test]
fn spectral_white_frame_in_noise_mode_is_flat_noise() {
    let all = |_: usize| 0.5;
    let new = play(DspPaths::DEFAULT, spectral(3.0, &all, true), 60, 2.5, &none).0;
    let old = play(DspPaths::OLD, spectral(3.0, &all, true), 60, 2.5, &none).0;
    let (a, b) = (&old[24000..], &new[24000..]);
    assert!(db(rms(b) / rms(a)).abs() < 1.0, "level new {} old {}", rms(b), rms(a));
    // Welch average, third-octave-ish bands from 200 Hz to 10 kHz: within ±3 dB of the median
    let mut acc = vec![0.0f32; 2048];
    let mut cnt = 0;
    for w in b.chunks_exact(4096) {
        for (x, y) in acc.iter_mut().zip(spectrum(w)) {
            *x += y * y;
        }
        cnt += 1;
    }
    let mut bands = Vec::new();
    let mut lo = 200.0f32;
    while lo < 10000.0 {
        let hi = lo * 1.26;
        let (k0, k1) = ((lo / RATE * 4096.0) as usize, (hi / RATE * 4096.0) as usize + 1);
        bands.push(10.0 * (acc[k0..k1].iter().sum::<f32>() / (k1 - k0) as f32 / cnt as f32).log10());
        lo = hi;
    }
    let mut sorted = bands.clone();
    sorted.sort_by(f32::total_cmp);
    let med = sorted[sorted.len() / 2];
    assert!(bands.iter().all(|x| (x - med).abs() < 3.0), "bands {bands:?}");
}

#[test]
fn spectral_ifft_is_stable_over_a_minute() {
    let slope = |b: usize| (0.95 - b as f32 / 400.0).max(0.0);
    let l = play(DspPaths::DEFAULT, spectral(61.0, &slope, false), 60, 60.0, &none).0;
    assert!(l.iter().all(|x| x.is_finite()));
    let early = rms(&l[48000..48000 * 2]);
    let late = rms(&l[48000 * 58..48000 * 59]);
    assert!(db(late / early).abs() < 0.2, "{early} -> {late}");
}

#[test]
fn spectral_ifft_note_on_off_and_bend_jump_are_click_free() {
    let lit = |b: usize| if b == 23 { 1.0 } else { 0.0 };
    // a whole-tone bend jump at 0.5 s, note off at 1 s
    let script = |a: &mut Alchemy, b: usize| {
        if b == 375 {
            a.pitch_bend(8191);
        }
        if b == 750 {
            a.note_off(60);
        }
    };
    let new = play(DspPaths::DEFAULT, spectral(3.0, &lit, false), 60, 1.5, &script).0;
    let pk = new[12000..24000].iter().fold(0.0f32, |m, x| m.max(x.abs()));
    // the largest step a sine this loud can take at the bent pitch, with a little room
    let hz = bin_hz(23) * 2f32.powf(2.0 / 12.0);
    let bound = std::f32::consts::TAU * hz / RATE * pk * 1.15;
    assert!(max_step(&new) <= bound, "step {} bound {bound}", max_step(&new));
    // after the bend the pitch is a whole tone up
    let (f, _) = peak(&new[26000..26000 + 8192]);
    assert!((f - hz).abs() < 6.0, "{f} want {hz}");
}

#[test]
fn spectral_ifft_keeps_mask_and_stereo() {
    // left only → plays left
    let mut d = SpecData::blank(2.0);
    for c in 0..d.cols {
        d.l[c * BINS + 30] = 1.0;
    }
    let (l, r) = play(DspPaths::DEFAULT, with_data(spectral(2.0, &|_| 0.0, false), d.clone()), 60, 1.0, &none);
    assert!(rms(&l[12000..]) > 0.01 && db(rms(&r[12000..]) / rms(&l[12000..])) < -40.0, "{} {}", rms(&l[12000..]), rms(&r[12000..]));
    // Mask mode on (covered): silent
    d.set_mask_mode(true);
    let (l, _) = play(DspPaths::DEFAULT, with_data(spectral(2.0, &|_| 0.0, false), d), 60, 1.0, &none);
    assert!(rms(&l[12000..]) < 1e-5, "{}", rms(&l[12000..]));
}







#[test]
fn spectral_analysed_tone_plays_at_its_own_pitch() {
    // a 440 Hz tone analysed (root A4): its bin's centre is 473.7 Hz; the analysed phases put it
    // back at 440 Hz when played by inverse FFT
    let x: Vec<f32> = (0..44100 * 3).map(|i| (std::f32::consts::TAU * 440.0 * i as f32 / 44100.0).sin() * 0.5).collect();
    let d = SpecData::analyze(&x, None, 44100.0, 69);
    let new = play(DspPaths::DEFAULT, with_data(spectral(3.0, &|_| 0.0, false), d.clone()), 69, 2.0, &none).0;
    let old = play(DspPaths::OLD, with_data(spectral(3.0, &|_| 0.0, false), d.clone()), 69, 2.0, &none).0;
    let (fnew, _) = peak(&new[24000..24000 + 65536]);
    let (fold, _) = peak(&old[24000..24000 + 65536]);
    println!("analysed 440 Hz: new {fnew} Hz, old {fold} Hz");
    assert!((fnew - 440.0).abs() < 1.0, "new {fnew}");
    assert!((fold - bin_hz(5)).abs() < 2.0, "old plays the bin centre: {fold}");
    // an octave up, still in tune
    let up = play(DspPaths::DEFAULT, with_data(spectral(3.0, &|_| 0.0, false), d), 81, 2.0, &none).0;
    let (fup, _) = peak(&up[24000..24000 + 65536]);
    assert!((fup - 880.0).abs() < 2.0, "{fup}");
}

#[test]
fn spectral_analysed_noise_plays_as_noise() {
    // white noise analysed: its bins' frequencies wander, so they play with random phases (no
    // comb of steady sines at the bin centres)
    let mut seed = 99u32;
    let x: Vec<f32> = (0..44100 * 3)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * 0.3
        })
        .collect();
    let d = SpecData::analyze(&x, None, 44100.0, 60);
    let new = play(DspPaths::DEFAULT, with_data(spectral(3.0, &|_| 0.0, false), d), 60, 2.0, &none).0;
    // peakiness of the long-term spectrum between 1 and 8 kHz: noise is smooth, a comb of 86 Hz
    // spaced steady sines has deep valleys between its teeth
    let s = spectrum(&new[24000..24000 + 65536]);
    let (k0, k1) = ((1000.0 / RATE * 65536.0) as usize, (8000.0 / RATE * 65536.0) as usize);
    let band = &s[k0..k1];
    let mean = band.iter().map(|v| v * v).sum::<f32>() / band.len() as f32;
    let mut sorted: Vec<f32> = band.iter().map(|v| v * v).collect();
    sorted.sort_by(f32::total_cmp);
    let low = sorted[sorted.len() / 10];
    // exponential (noise-like) power: the 10th percentile is about 0.1 of the mean
    println!("analysed noise: 10th percentile {} of the mean", low / mean);
    assert!(low / mean > 0.03, "valleys {} of the mean: a comb, not noise", low / mean);
}




/// Tonality of 1–3 kHz, frame by frame (2048-sample frames, hop 512): (mean spectral flatness in
/// dB — lower is more tonal; mean peak-to-median in dB — higher is more tonal).
fn tonality(x: &[f32]) -> (f32, f32) {
    let (k0, k1) = ((1000.0 / RATE * 2048.0) as usize, (3000.0 / RATE * 2048.0) as usize);
    let (mut flat, mut ptf, mut n) = (0.0f32, 0.0f32, 0);
    for s in (0..x.len().saturating_sub(2048)).step_by(512) {
        let sp = spectrum(&x[s..s + 2048]);
        let p: Vec<f32> = sp[k0..k1].iter().map(|v| v * v + 1e-20).collect();
        if p.iter().sum::<f32>() < 1e-12 {
            continue;
        }
        let geo = (p.iter().map(|v| v.ln()).sum::<f32>() / p.len() as f32).exp();
        let ari = p.iter().sum::<f32>() / p.len() as f32;
        let mut sorted = p.clone();
        sorted.sort_by(f32::total_cmp);
        flat += 10.0 * (geo / ari).log10();
        ptf += 10.0 * (sorted[sorted.len() - 1] / sorted[sorted.len() / 2]).log10();
        n += 1;
    }
    (flat / n.max(1) as f32, ptf / n.max(1) as f32)
}

fn vibrato_tone() -> Vec<f32> {
    // 220 Hz, 6 Hz vibrato ±1 semitone, harmonics up to 4 kHz (1/h), at 44.1 kHz
    let sr = 44100.0f64;
    let mut ph = 0.0f64;
    (0..(sr * 3.0) as usize)
        .map(|i| {
            let t = i as f64 / sr;
            ph += 220.0 * 2f64.powf((std::f64::consts::TAU * 6.0 * t).sin() / 12.0) / sr;
            let s: f64 = (1..=18).map(|h| (std::f64::consts::TAU * ph * h as f64).sin() / h as f64).sum();
            (s * 0.3) as f32
        })
        .collect()
}

#[test]
fn spectral_vibrato_harmonics_stay_tonal() {
    let d = SpecData::analyze(&vibrato_tone(), None, 44100.0, 57);
    let run = |paths: DspPaths| {
        let mut a = with_data(spectral(3.0, &|_| 0.0, false), d.clone());
        // the data at its own speed, looping
        a.set(39, 0.2);
        a.set(lg_synth::alchemy_zones::LOOP_MODE, 1.0);
        play(paths, a, 57, 2.5, &none).0
    };
    let (new, old) = (run(DspPaths::DEFAULT), run(DspPaths::OLD));
    let src: Vec<f32> = vibrato_tone().iter().step_by(1).cloned().collect();
    let (tn, to, ts) = (tonality(&new[12000..]), tonality(&old[12000..]), tonality(&src[12000..]));
    println!("vibrato 1-3 kHz flatness / peak-to-median dB: new {tn:?}, old {to:?}, source (44.1 kHz) {ts:?}");
    // the harmonics stay narrow lines: clearly more tonal than the old partial renderer (whose
    // bins sit at their centres and beat); the first inverse-FFT version, which called wobbling
    // bins noise, measured -3.8 dB flatness / 11.9 dB peak-to-median here (old -6.0 / 16.2)
    assert!(tn.0 <= to.0 - 1.0 && tn.1 >= to.1 + 1.0, "new {tn:?} old {to:?}");
    assert!(db(rms(&new[12000..]) / rms(&old[12000..])).abs() < 1.0);
}



