//! Alchemist partial-engine timing: 600 additive partials × 8 voices × 10 s at 48 kHz (and the
//! spectral element with a full 256-bin spectrogram), 64-sample blocks.
//! `cargo run --release -p lg-synth --example alch_dsp_bench [secs] [table|magic] [partials|ifft]`
use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::Alchemy;
use lg_synth::alchemy_partials::{A_NUM, id};
use std::sync::Arc;

fn additive(rate: f32) -> Alchemy {
    let mut a = Alchemy::new(rate);
    a.set(277, 1.0); // source A on
    a.set(293, 1.0); // additive
    a.set(35, 0.43); // position: the saw bank (every partial sounding)
    a.set(id(0, A_NUM), 600.0);
    a.set(376, 8.0);
    a
}

fn spectral(rate: f32) -> Alchemy {
    let mut a = Alchemy::new(rate);
    a.set(277, 1.0);
    a.set(309, 1.0); // spectral
    a.set(376, 8.0);
    // a 10 s spectrogram with every bin sounding, falling slope, gently moving
    let mut d = lg_synth::alchemy_spec::SpecData::blank(10.0);
    for c in 0..d.cols {
        for b in 0..lg_synth::alchemy_spec::BINS {
            let v = (0.95 - b as f32 / 400.0 + 0.05 * ((c as f32 * 0.05 + b as f32 * 0.3).sin())).clamp(0.0, 1.0);
            d.l[c * 256 + b] = v;
            d.r[c * 256 + b] = v;
        }
    }
    let mut doc = lg_synth::alchemy_zones::ZoneDoc::default();
    doc.src[0].spec = Some(Arc::new(d));
    a.set_zones(Arc::new(doc));
    a
}

fn time(mut a: Alchemy, notes: &[u8], secs: f64, rate: f32) -> f64 {
    for &n in notes {
        a.note_on(n, 100);
    }
    let mut l = [0.0f32; 64];
    let mut r = [0.0f32; 64];
    let blocks = (secs * rate as f64 / 64.0) as usize;
    let t = std::time::Instant::now();
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        // render adds into its buffers
        l.fill(0.0);
        r.fill(0.0);
        a.render(&mut l, &mut r);
        peak = peak.max(l.iter().fold(0.0f32, |m, x| m.max(x.abs())));
    }
    let el = t.elapsed().as_secs_f64();
    assert!(peak.is_finite() && peak > 0.0, "silent or broken: {peak}");
    el
}

fn main() {
    let rate = 48000.0;
    let args: Vec<String> = std::env::args().collect();
    let secs: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10.0);
    // 8 low notes (20.6–30.9 Hz): all 600 partials stay under 0.45 × the sample rate
    let low: Vec<u8> = (16..24).collect();
    let mid: Vec<u8> = (48..56).collect();
    use lg_synth::alchemy_osc::{DspPaths, set_dsp_paths};
    let reps: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    let (mut at, mut am, mut so, mut si) = (vec![], vec![], vec![], vec![]);
    for rep in 0..reps {
        set_dsp_paths(DspPaths::OLD);
        at.push(time(additive(rate), &low, secs, rate));
        so.push(time(spectral(rate), &mid, secs, rate));
        set_dsp_paths(DspPaths::DEFAULT);
        am.push(time(additive(rate), &low, secs, rate));
        si.push(time(spectral(rate), &mid, secs, rate));
        println!("run {rep}: additive table {:.3} s, magic {:.3} s; spectral partials {:.3} s, ifft {:.3} s", at[rep], am[rep], so[rep], si[rep]);
    }
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (at, am, so, si) = (med(&mut at), med(&mut am), med(&mut so), med(&mut si));
    println!("median over {reps} runs, {secs} s of audio each (8 voices, 48 kHz):");
    println!("  additive 600 partials: table {at:.3} s ({:.1} % of real time) -> magic circle {am:.3} s ({:.1} %): {:.2}x", at / secs * 100.0, am / secs * 100.0, at / am);
    println!("  spectral 255 bins: partials {so:.3} s ({:.1} %) -> inverse FFT {si:.3} s ({:.1} %): {:.2}x", so / secs * 100.0, si / secs * 100.0, so / si);
}
