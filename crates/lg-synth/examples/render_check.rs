//! Sound check for speed work: renders every instrument (and the most-used effects) offline with a
//! fixed note pattern. `render_check dump DIR` writes the renders; `render_check compare A B`
//! prints the max and RMS difference of each render between two dumps.
use lg_dsp::{Effect, Instrument};
use std::path::Path;

const RATE: f32 = 48000.0;
const FX: &[&str] = &[
    "ChromaVerb", "Space Designer", "SilverVerb", "EnVerb", "Compressor", "Channel EQ", "Stereo Delay",
    "Tape Delay", "Chorus", "Ensemble", "Phaser", "Flanger", "Limiter", "Amp Designer", "Delay Designer",
];

fn instruments() -> Vec<(String, Box<dyn Instrument>)> {
    let mut list: Vec<(String, Box<dyn Instrument>)> = Vec::new();
    for n in [
        "Vintage Electric Piano", "Vintage B3 Organ", "Vintage Clav", "Retro Synth", "Piano",
        "Drum Kit Designer", "Bass", "Strings", "Guitar", "ES2", "Alchemy", "Sculpture",
        "Vintage Mellotron", "Drum Machine Designer",
    ] {
        list.push((n.into(), lg_synth::by_logic_name(n, RATE).unwrap()));
    }
    let mut r4 = lg_synth::by_logic_name("Retro Synth", RATE).unwrap();
    r4.set(1, 4.0);
    r4.set(19, 2.0);
    list.push(("Retro Synth (table, unison 4)".into(), r4));
    for (flag, name) in [(293u32, "Alchemy additive"), (309, "Alchemy spectral"), (313, "Alchemy granular")] {
        let mut a = lg_synth::alchemy::Alchemy::new(RATE);
        lg_dsp::Plugin::set(&mut a, flag, 1.0);
        lg_dsp::Plugin::set(&mut a, 278, 1.0);
        lg_dsp::Plugin::set(&mut a, 376, 32.0);
        list.push((name.into(), Box::new(a)));
    }
    let dir = std::env::temp_dir().join("lg-synth-bench");
    let sfz = lg_synth::sampler::write_test_instrument(&dir).unwrap();
    list.push(("Sampler (SFZ)".into(), Box::new(lg_synth::sampler::Sampler::from_sfz(&sfz, RATE).unwrap())));
    list
}

/// 3.5 s: a chord, half let go, a second chord, a run of short notes, all let go, the tails.
fn play(inst: &mut dyn Instrument) -> Vec<f32> {
    let blocks = (3.5 * RATE / 128.0) as usize;
    let at = |s: f32| (s * RATE / 128.0) as usize;
    let mut out = Vec::with_capacity(blocks * 256);
    let (mut b, mut c) = ([0.0f32; 128], [0.0f32; 128]);
    let first = [36u8, 48, 55, 60, 64, 67, 72, 79];
    let second = [41u8, 53, 57, 60, 65, 69, 77, 84];
    for k in 0..blocks {
        if k == 0 {
            first.iter().for_each(|&p| inst.note_on(p, 100));
        }
        if k == at(0.8) {
            first[..4].iter().for_each(|&p| inst.note_off(p));
            inst.pitch_bend(3000);
        }
        if k == at(1.0) {
            second.iter().for_each(|&p| inst.note_on(p, 80));
            inst.pitch_bend(0);
            inst.controller(1, 90);
        }
        for (j, p) in (62u8..74).enumerate() {
            if k == at(1.6 + j as f32 * 0.07) {
                inst.note_on(p, 60 + j as u8 * 5);
            }
            if k == at(1.65 + j as f32 * 0.07) {
                inst.note_off(p);
            }
        }
        if k == at(2.5) {
            first.iter().chain(&second).for_each(|&p| inst.note_off(p));
        }
        inst.render(&mut b, &mut c);
        for i in 0..128 {
            out.push(b[i]);
            out.push(c[i]);
        }
    }
    out
}

fn signal(len: usize) -> (Vec<f32>, Vec<f32>) {
    let mut seed = 0x1234_5678u32;
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for i in 0..len {
        let t = i as f32 / RATE;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let n = (seed >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0;
        let env = (-(t * 2.0).fract() * 6.0).exp();
        let tone = (t * 220.0 * std::f32::consts::TAU).sin() * 0.3
            + (t * 277.2 * std::f32::consts::TAU).sin() * 0.2
            + (t * 329.6 * std::f32::consts::TAU).sin() * 0.2;
        let burst = if (t * 4.0).fract() < 0.05 { n * 0.6 } else { 0.0 };
        let gate = if t < 2.5 { 1.0 } else { 0.0 };
        l.push((tone * env + burst) * gate);
        r.push((tone * env * 0.8 - burst * 0.5) * gate);
    }
    (l, r)
}

fn fx_render(fx: &mut dyn Effect) -> Vec<f32> {
    let (sl, sr) = signal((3.5 * RATE) as usize / 128 * 128);
    let mut out = Vec::new();
    let (mut b, mut c) = ([0.0f32; 128], [0.0f32; 128]);
    for (l, r) in sl.chunks_exact(128).zip(sr.chunks_exact(128)) {
        b.copy_from_slice(l);
        c.copy_from_slice(r);
        fx.process(&mut b, &mut c);
        for i in 0..128 {
            out.push(b[i]);
            out.push(c[i]);
        }
    }
    out
}

fn file(name: &str) -> String {
    name.replace([' ', '(', ')', ','], "_") + ".f32"
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("dump") => {
            let dir = Path::new(&args[2]);
            std::fs::create_dir_all(dir).unwrap();
            let mut names = Vec::new();
            for (name, mut inst) in instruments() {
                let v = play(inst.as_mut());
                let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
                std::fs::write(dir.join(file(&name)), bytes).unwrap();
                names.push(name);
            }
            for name in FX {
                let mut fx = lg_fx::by_logic_name(name, RATE).unwrap();
                let v = fx_render(fx.as_mut());
                let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
                let name = format!("fx {name}");
                std::fs::write(dir.join(file(&name)), bytes).unwrap();
                names.push(name);
            }
            std::fs::write(dir.join("names.txt"), names.join("\n")).unwrap();
        }
        Some("compare") => {
            let (a, b) = (Path::new(&args[2]), Path::new(&args[3]));
            let read = |d: &Path, n: &str| -> Vec<f32> {
                std::fs::read(d.join(file(n))).unwrap().chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()
            };
            for name in std::fs::read_to_string(a.join("names.txt")).unwrap().lines() {
                let (x, y) = (read(a, name), read(b, name));
                let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                let rms = (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
                let max = x.iter().zip(&y).fold(0.0f32, |m, (p, q)| m.max((p - q).abs()));
                let drms = (x.iter().zip(&y).map(|(p, q)| ((p - q) as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
                let db = if drms > 0.0 { 20.0 * (drms / rms.max(1e-12)).log10() } else { f64::NEG_INFINITY };
                println!("{name:<32} peak {peak:>7.4}  max diff {max:>10.3e}  rms diff {drms:>10.3e}  ({db:>7.1} dB vs signal)");
            }
        }
        _ => eprintln!("render_check dump DIR | compare A B"),
    }
}
