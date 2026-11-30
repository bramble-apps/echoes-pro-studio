//! CPU check: 32 simultaneous voices per instrument at 48 kHz, 128-sample blocks.
use lg_dsp::Instrument;
fn main() {
    let rate = 48000.0;
    let mut list: Vec<(String, Box<dyn Instrument>)> = Vec::new();
    for n in [
        "Vintage Electric Piano",
        "Vintage B3 Organ",
        "Vintage Clav",
        "Retro Synth",
        "Piano",
        "Drum Kit Designer",
        "Bass",
        "Strings",
        "Guitar",
        "ES2",
        "Alchemy",
        "Sculpture",
        "Vintage Mellotron",
        "Drum Machine Designer",
    ] {
        list.push((n.into(), lg_synth::by_logic_name(n, rate).unwrap()));
    }
    let mut r4 = lg_synth::by_logic_name("Retro Synth", rate).unwrap();
    r4.set(1, 4.0);
    r4.set(19, 2.0);
    list.push(("Retro Synth (table, unison 4)".into(), r4));
    for (flag, name) in [
        (293u32, "Alchemy additive"),
        (309, "Alchemy spectral"),
        (313, "Alchemy granular"),
    ] {
        let mut a = lg_synth::alchemy::Alchemy::new(rate);
        lg_dsp::Plugin::set(&mut a, flag, 1.0);
        lg_dsp::Plugin::set(&mut a, 278, 1.0);
        lg_dsp::Plugin::set(&mut a, 376, 32.0);
        list.push((name.into(), Box::new(a)));
    }
    let dir = std::env::temp_dir().join("lg-synth-bench");
    let sfz = lg_synth::sampler::write_test_instrument(&dir).unwrap();
    list.push((
        "Sampler (SFZ)".into(),
        Box::new(lg_synth::sampler::Sampler::from_sfz(&sfz, rate).unwrap()),
    ));
    // `bench NAME` runs only the instruments whose name holds NAME (for profiling one)
    let only = std::env::args().nth(1).unwrap_or_default();
    let secs: f64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let mut b = [0.0f32; 128];
    let mut c = [0.0f32; 128];
    for (name, inst) in list.iter_mut().filter(|(n, _)| n.contains(only.as_str())) {
        inst.controller(64, 127);
        for i in 0..32u8 {
            inst.note_on(36 + i * 2 % 60, 100);
        }
        let blocks = (secs * rate as f64 / 128.0) as usize;
        let t = std::time::Instant::now();
        for _ in 0..blocks {
            inst.render(&mut b, &mut c);
        }
        let used = t.elapsed().as_secs_f64() / secs;
        println!(
            "{name:<32} 32 voices: {:>5.1}% of one core in real time",
            used * 100.0
        );
    }
}
