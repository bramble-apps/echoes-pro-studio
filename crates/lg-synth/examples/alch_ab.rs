//! A/B renders of Alchemist's partial renderers: each patch played with the old renderers (sine
//! table, spectral partials + noise) and the new ones (magic circle, inverse FFT), 48 kHz 24-bit.
//! `cargo run --release -p lg-synth --example alch_ab -- OUT_DIR`
use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::Alchemy;
use lg_synth::alchemy_osc::{DspPaths, set_dsp_paths};
use lg_synth::alchemy_partials::{A_NUM, SP_MODE, id};
use lg_synth::alchemy_spec::{BINS, Brush, Chan, Op, SpecData};
use std::sync::Arc;

const RATE: f32 = 48000.0;

fn patch(kind: &str) -> Alchemy {
    let mut a = Alchemy::new(RATE);
    for (p, v) in lg_synth::patches::alchemy(kind).settings {
        a.set(p, v);
    }
    a
}

fn with_spec(mut a: Alchemy, d: SpecData) -> Alchemy {
    let mut doc = lg_synth::alchemy_zones::ZoneDoc::default();
    doc.src[0].spec = Some(Arc::new(d));
    a.set_zones(Arc::new(doc));
    a
}

/// A sung "ah" at 220 Hz (vibrato, breath), analysed into a spectrogram (as an import would).
fn sung() -> SpecData {
    let n = (3.0 * 44100.0) as usize;
    let mut x = vec![0.0f32; n];
    let mut ph = 0.0f64;
    let mut seed = 12345u32;
    let mut lp = 0.0f32;
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / 44100.0;
        let f0 = 220.0 * (1.0 + 0.012 * (std::f64::consts::TAU * 5.2 * t).sin() * (t / 0.6).min(1.0));
        ph += f0 / 44100.0;
        let mut s = 0.0;
        for k in 1..60 {
            let f = f0 * k as f64;
            if f > 20000.0 {
                break;
            }
            let g = |c: f64, w: f64| (-((f - c) / w).powi(2)).exp();
            let a = (g(750.0, 120.0) + 0.6 * g(1150.0, 140.0) + 0.25 * g(2900.0, 250.0) + 0.02) / (k as f64).sqrt();
            s += a * (std::f64::consts::TAU * ph * k as f64).sin();
        }
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        lp += ((seed as f32 / u32::MAX as f32 * 2.0 - 1.0) - lp) * 0.3;
        let env = (t / 0.08).min(1.0) * (((3.0 - t) / 0.3).min(1.0)).max(0.0);
        *v = (s as f32 * 0.25 + lp * 0.02) * env as f32;
    }
    SpecData::analyze(&x, None, 44100.0, 57)
}

/// A painted canvas: three steady lines, a blurred noise band, transient strikes.
fn painted() -> SpecData {
    let mut d = SpecData::blank(4.0);
    d.root = 60;
    let cols = d.cols as f32;
    let line = Brush::shape(2, 64.0);
    for (b, lvl) in [(3.0f32, 0.95f32), (6.0, 0.85), (9.0, 0.8), (14.0, 0.7)] {
        let mut c = 0.0;
        while c < cols {
            d.stamp(Chan::Both, c, b, &line, Op::Normal, lvl);
            c += 64.0;
        }
    }
    let blob = Brush::shape(0, 12.0);
    d.stroke(Chan::Both, (20.0, 70.0), (cols - 20.0, 110.0), &blob, Op::Add, 0.6);
    let tr = Brush::shape(4, 20.0);
    let mut c = 10.0;
    while c < cols {
        d.stamp(Chan::Left, c, 60.0, &tr, Op::Add, 0.7);
        d.stamp(Chan::Right, c + 40.0, 60.0, &tr, Op::Add, 0.7);
        c += 86.0;
    }
    d
}

fn clean_spectral(d: SpecData, noise: bool) -> Alchemy {
    let mut a = Alchemy::new(RATE);
    for (p, v) in [(277u32, 1.0f32), (309, 1.0), (5, 0.25), (85, 0.85), (13, 0.05), (15, 0.9), (16, 0.4)] {
        a.set(p, v);
    }
    a.set(id(0, SP_MODE), if noise { 1.0 } else { 0.0 });
    // the data at its own speed, looping (Continuous)
    a.set(39, 0.2);
    a.set(lg_synth::alchemy_zones::LOOP_MODE, 1.0);
    with_spec(a, d)
}

/// 7 s: a chord for 3 s, then one note with a bend wobble, then the tail.
fn phrase(a: &mut Alchemy, chord: &[u8], solo: u8) -> (Vec<f32>, Vec<f32>) {
    let blocks = (7.0 * RATE / 64.0) as usize;
    let at = |s: f32| (s * RATE / 64.0) as usize;
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let (mut bl, mut br) = ([0.0f32; 64], [0.0f32; 64]);
    for k in 0..blocks {
        if k == 0 {
            chord.iter().for_each(|&p| a.note_on(p, 100));
        }
        if k == at(3.0) {
            chord.iter().for_each(|&p| a.note_off(p));
        }
        if k == at(3.4) {
            a.note_on(solo, 100);
        }
        if k > at(4.4) && k < at(5.8) {
            let t = (k - at(4.4)) as f32 * 64.0 / RATE;
            a.pitch_bend(((std::f32::consts::TAU * 5.0 * t).sin() * 2500.0) as i16);
        }
        if k == at(5.8) {
            a.pitch_bend(0);
        }
        if k == at(6.0) {
            a.note_off(solo);
        }
        // render adds into its buffers
        bl.fill(0.0);
        br.fill(0.0);
        a.render(&mut bl, &mut br);
        l.extend_from_slice(&bl);
        r.extend_from_slice(&br);
    }
    (l, r)
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "review/alchemist".into()));
    std::fs::create_dir_all(&out).unwrap();
    type Make = Box<dyn Fn() -> Alchemy>;
    let list: Vec<(&str, Make, Vec<u8>, u8)> = vec![
        ("01_pad_additive", Box::new(|| patch("pad")), vec![48, 55, 60, 64], 60),
        ("02_pluck_additive", Box::new(|| patch("pluck")), vec![48, 55, 60, 64], 72),
        (
            "03_additive_600_partials",
            Box::new(|| {
                let mut a = patch("pad");
                a.set(id(0, A_NUM), 600.0);
                a.set(35, 0.43);
                a
            }),
            vec![28, 35, 40],
            40,
        ),
        ("04_vocal_pad_additive_plus_spectral", Box::new(|| patch("vocal pad")), vec![48, 55, 60, 64], 60),
        ("05_drone_granular_plus_spectral", Box::new(|| patch("drone")), vec![36, 43], 48),
        ("06_spectral_sung_ah_analysed", Box::new(|| clean_spectral(sung(), false)), vec![50, 57, 62], 57),
        ("07_spectral_painted_pitch_mode", Box::new(|| clean_spectral(painted(), false)), vec![48, 55, 60], 60),
        ("08_spectral_painted_noise_mode", Box::new(|| clean_spectral(painted(), true)), vec![48, 55, 60], 60),
        (
            "09_spectral_white_frame_noise_mode",
            Box::new(|| {
                let mut d = SpecData::blank(8.0);
                d.l.iter_mut().chain(d.r.iter_mut()).for_each(|v| *v = 0.8);
                clean_spectral(d, true)
            }),
            vec![60],
            60,
        ),
    ];
    for (name, make, chord, solo) in &list {
        for (tag, paths) in [("old", DspPaths::OLD), ("new", DspPaths::DEFAULT)] {
            set_dsp_paths(paths);
            let mut a = make();
            let (l, r) = phrase(&mut a, chord, *solo);
            let path = out.join(format!("{name}_{tag}.wav"));
            lg_synth::wav::write_wav_24(&path, RATE as u32, &l, &r).unwrap();
            let pk = l.iter().chain(&r).fold(0.0f32, |m, x| m.max(x.abs()));
            println!("{} peak {pk:.3}", path.display());
        }
    }
    let _ = BINS;
}
