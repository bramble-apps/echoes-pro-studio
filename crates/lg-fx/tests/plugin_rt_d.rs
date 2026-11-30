//! Logic float blocks -> Studio's stand-ins -> float blocks, bit for bit, for the plug-ins of
//! mapping group D (Monster Fuzz .. Wham). The maps (tests/data/plugin-maps-d.tsv) come from the
//! Mac's verified parameter maps (R9, 2026-11-29, and 2026-11-10): each tied row is a control
//! nudged in Logic and the one float it moved; untied rows are the block's other floats as Logic
//! saved them (first 512 of a block). A round trip must give back every float Logic wrote: the
//! tied ones through the stand-in's parameter of that id, the others untouched.

pub struct Row {
    pub idx: i64,
    pub kind: String,
    pub param: String,
    pub start: Option<f32>,
    pub nudge: Option<f32>,
}

pub struct Map {
    pub name: String,
    pub block: usize,
    pub rows: Vec<Row>,
}

pub fn maps() -> Vec<Map> {
    let text = include_str!("data/plugin-maps-d.tsv");
    let mut out: Vec<Map> = Vec::new();
    for l in text.lines().skip(1) {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 6 {
            continue;
        }
        let idx: i64 = c[1].parse().unwrap();
        if idx == -1 {
            out.push(Map { name: c[0].to_string(), block: c[4].parse().unwrap_or(0), rows: Vec::new() });
            continue;
        }
        let f = |s: &str| s.parse::<f32>().ok();
        out.last_mut().unwrap().rows.push(Row { idx, kind: c[2].to_string(), param: c[3].to_string(), start: f(c[4]), nudge: f(c[5]) });
    }
    out
}

impl Map {
    /// The block as Logic saved it at the start of the mapping run.
    pub fn defaults(&self) -> Vec<f32> {
        let n = self.rows.iter().filter(|r| r.idx >= 0).map(|r| r.idx as usize + 1).max().unwrap_or(0).max(self.block);
        let mut v = vec![0.0f32; n];
        for r in self.rows.iter().filter(|r| r.idx >= 0) {
            if let Some(s) = r.start {
                v[r.idx as usize] = s;
            }
        }
        v
    }
    /// The parameters the map ties to one float each (a float two map rows claim, e.g. Phaser's
    /// Sweep Ceiling / LP Cutoff or Step FX's step values, is left out: not resolved).
    pub fn tied(&self) -> impl Iterator<Item = &Row> {
        let is = |r: &Row| r.idx >= 0 && matches!(r.kind.as_str(), "slider" | "toggle" | "pop-up" | "order");
        let all: Vec<i64> = self.rows.iter().filter(|r| is(r)).map(|r| r.idx).collect();
        self.rows.iter().filter(move |r| is(r) && all.iter().filter(|&&i| i == r.idx).count() == 1)
    }
}

/// What a save writes for the stand-in's state over Logic's block (lg-app's floats_of, then
/// lg-core's writeback, which keeps Logic's block length: Studio's own parameters from id 1000
/// are not part of Logic's block).
fn written(fx: &dyn lg_dsp::Effect, base: &[f32]) -> Vec<f32> {
    let mut f = base.to_vec();
    for p in fx.params() {
        if let Some(x) = f.get_mut(p.id as usize) {
            *x = fx.get(p.id);
        }
    }
    f
}

fn diff(a: &[f32], b: &[f32]) -> Vec<(usize, f32, f32)> {
    let n = a.len().max(b.len());
    (0..n).filter_map(|i| {
        let (x, y) = (a.get(i).copied().unwrap_or(f32::NAN), b.get(i).copied().unwrap_or(f32::NAN));
        (x.to_bits() != y.to_bits()).then_some((i, x, y))
    }).collect()
}

/// Plug-ins Studio has no stand-in for: their floats ride along untouched (lg-core keeps the
/// block as read and writes it only when it changed).
const PASS_THROUGH: &[&str] = &[];

/// Plug-ins with tied floats Studio leaves to Logic (kept as read, never written): why.
const PARTLY: &[(&str, &str)] = &[
    ("MultiMeter", "Analyzer Bands (24): its nudge moved 11.8 -> 4, not a band count"),
    ("Quantec Room Simulator", "Room Size (6): tied by order only, no value to learn its unit from"),
    ("Remix FX", "its block holds whole numbers bit for bit (8.8e-44 = 63); Studio's controls are its own"),
    ("Step FX", "normalised layout of 29101 floats; only the five processors' on switches are mapped"),
];

/// One plug-in's round trips: (what was checked, problems).
fn check(name: &str) -> (String, Vec<String>) {
    let m = maps().into_iter().find(|m| m.name == name).unwrap_or_else(|| panic!("{name} not in the maps"));
    let mut bad = Vec::new();
    let Some(fx) = lg_fx::by_logic_name(&m.name, 48000.0) else {
        if !PASS_THROUGH.contains(&m.name.as_str()) {
            bad.push(format!("{}: no stand-in and not listed as pass-through", m.name));
        }
        return (format!("{}: no stand-in (pass-through)", m.name), bad);
    };
    let ids: Vec<u32> = fx.params().iter().map(|p| p.id).collect();
    let base = m.defaults();
    let tied: Vec<&Row> = m.tied().collect();
    for id in &ids {
        if *id as usize >= base.len() && *id < 1000 {
            bad.push(format!("{}: parameter id {id} past Logic's block ({} floats)", m.name, base.len()));
        }
        // (our own ids must sit past Logic's block, or a save would write them over its floats)
        if *id >= 1000 && (*id as usize) < base.len() && !tied.iter().any(|r| r.idx == *id as i64) {
            bad.push(format!("{}: own id {id} inside Logic's block ({} floats)", m.name, base.len()));
        }
    }
    let unmapped: Vec<String> = tied.iter().filter(|r| !ids.contains(&(r.idx as u32))).map(|r| format!("{}={}", r.idx, r.param)).collect();
    if !unmapped.is_empty() && !PARTLY.iter().any(|(n, _)| *n == m.name) {
        bad.push(format!("{}: tied floats with no stand-in parameter: {}", m.name, unmapped.join(", ")));
    }
    let mut cases = vec![("default".to_string(), base.clone())];
    for r in &tied {
        if let Some(v) = r.nudge {
            let mut b = base.clone();
            b[r.idx as usize] = v;
            cases.push((format!("{} {}={v}", r.idx, r.param), b));
        }
    }
    for (what, b) in &cases {
        let mut f = lg_fx::by_logic_name(&m.name, 48000.0).unwrap();
        f.load_floats(b);
        let d = diff(b, &written(f.as_ref(), b));
        if !d.is_empty() {
            bad.push(format!("{} [{what}]: {:?}", m.name, &d[..d.len().min(6)]));
        }
    }
    (format!("{}: {}/{} tied mapped, {} round trips", m.name, tied.len() - unmapped.len(), tied.len(), cases.len()), bad)
}

fn assert_round_trips(name: &str) {
    let (report, bad) = check(name);
    eprintln!("{report}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

macro_rules! round_trip {
    ($($f:ident => $n:expr),* $(,)?) => {
        $(#[test] fn $f() { assert_round_trips($n); })*
        /// Every plug-in of the group is covered by a test above.
        const COVERED: &[&str] = &[$($n),*];
    };
}

round_trip! {
    monster_fuzz => "Monster Fuzz", multimeter => "MultiMeter", multipressor => "Multipressor", noise_gate => "Noise Gate",
    octafuzz => "OctaFuzz", overdrive => "Overdrive", phase_distortion => "Phase Distortion", phase_tripper => "Phase Tripper",
    phaser => "Phaser", phat_fx => "Phat FX", phaze_2 => "Phaze 2", pitch_correction => "Pitch Correction",
    pitch_shifter => "Pitch Shifter", quantec => "Quantec Room Simulator", rawk => "Rawk! Distortion", remix_fx => "Remix FX",
    retro_chorus => "Retro Chorus", ringshifter => "Ringshifter", robo_flanger => "Robo Flanger", roswell_ringer => "Roswell Ringer",
    roto_phase => "Roto Phase", rotor_cabinet => "Rotor Cabinet", sample_delay => "Sample Delay", scanner_vibrato => "Scanner Vibrato",
    silververb => "SilverVerb", single_band_eq => "Single Band EQ", space_designer => "Space Designer", spectral_gate => "Spectral Gate",
    spin_box => "Spin Box", spreader => "Spreader", spring_box => "Spring Box", squash_compressor => "Squash Compressor",
    step_fx => "Step FX", stereo_delay => "Stereo Delay", stereo_spread => "Stereo Spread", subbass => "SubBass",
    tape_delay => "Tape Delay", test_oscillator => "Test Oscillator", the_vibe => "The Vibe", tie_dye_delay => "Tie Dye Delay",
    total_tremolo => "Total Tremolo", trem_o_tone => "Trem-O-Tone", tremolo => "Tremolo", tru_tape_delay => "Tru-Tape Delay",
    tube_burner => "Tube Burner", tuner => "Tuner", vintage_console_eq => "Vintage Console EQ", vintage_drive => "Vintage Drive",
    vintage_graphic_eq => "Vintage Graphic EQ", vintage_tube_eq => "Vintage Tube EQ", vocal_transformer => "Vocal Transformer", wham => "Wham",
}

#[test]
fn every_mapped_plug_in_has_a_test() {
    for m in maps() {
        assert!(COVERED.contains(&m.name.as_str()), "{}", m.name);
    }
    assert_eq!(COVERED.len(), 52);
}

/// The tied / total summary (`cargo test -- --ignored summary --nocapture`).
#[test]
#[ignore]
fn summary() {
    for n in COVERED {
        let (r, bad) = check(n);
        eprintln!("{r}{}", if bad.is_empty() { String::new() } else { format!("  ({} problems)", bad.len()) });
    }
}

/// The stand-ins' parameters beside the maps (`cargo test -- --ignored dump_params`).
#[test]
#[ignore]
fn dump_params() {
    for m in maps() {
        eprintln!("== {} (block {})", m.name, m.block);
        let Some(fx) = lg_fx::by_logic_name(&m.name, 48000.0) else { continue };
        for p in fx.params().iter().filter(|p| p.id < 1000) {
            let r: Vec<String> = m.rows.iter().filter(|r| r.idx == p.id as i64).map(|r| format!("{}:{}:{:?}->{:?}", r.kind, r.param, r.start, r.nudge)).collect();
            eprintln!("  {:4} {:28} [{} .. {}] def {} {:?} | {}", p.id, p.name, p.min, p.max, p.default, p.unit, r.join("; "));
        }
        for r in m.tied().filter(|r| !fx.params().iter().any(|p| p.id as i64 == r.idx)) {
            eprintln!("  MISSING {:4} {} {:?}->{:?} ({})", r.idx, r.param, r.start, r.nudge, r.kind);
        }
    }
}
