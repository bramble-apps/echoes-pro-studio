//! Logic's saved state of Sampler, Quick Sampler, Drum Kit Designer, Sample Alchemy and Alchemy
//! (R10 samples: plugins/state-R10, one control changed per sample) <-> the Studio stand-ins.
//! Skipped where the research folder isn't present.

use std::collections::BTreeMap;
use std::path::PathBuf;

use lg_synth::logic_state::{ties, Kind, LogicState, HEADER};

fn dir(d: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var("HOME").ok()?).join("research-private/plugins/state-R10").join(d);
    p.is_dir().then_some(p)
}

fn chunk(d: &std::path::Path, stem: &str) -> Vec<u8> {
    let f = std::fs::read_dir(d).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| n.starts_with(stem) && n.contains("AuCU")).unwrap();
    std::fs::read(d.join(f)).unwrap()[HEADER..].to_vec()
}

/// The Studio values (by parameter id) a state reads as.
fn read(kind: Kind, state: &[u8]) -> (BTreeMap<u32, f32>, LogicState) {
    let m = std::cell::RefCell::new(BTreeMap::new());
    let ls = LogicState::load(kind, state, |id, v| { m.borrow_mut().insert(id, v); }, |id| m.borrow().get(&id).copied().unwrap_or(0.0));
    (m.into_inner(), ls)
}

/// Default -> Studio -> state is byte-identical; the sample's changed control reads as its displayed value; setting that value
/// in the default's Studio values writes only the sample's bytes.
fn check(d: &str, kind: Kind, cases: &[(&str, u32, f32)]) {
    let Some(dd) = dir(d) else { return };
    let def = chunk(&dd, "00-default");
    let (vals, ls) = read(kind, &def);
    assert_eq!(ls.save(&def, |id| vals.get(&id).copied().unwrap_or(f32::NAN)), def, "{d}: default round trip");
    for &(stem, id, want) in cases {
        let f = chunk(&dd, stem);
        let (fv, _) = read(kind, &f);
        assert!((fv[&id] - want).abs() < 1e-3 * want.abs().max(1.0), "{d} {stem}: id {id} reads {} want {want}", fv[&id]);
        // an edit of that one control, from the default
        let mut v2 = vals.clone();
        v2.insert(id, fv[&id]);
        let out = ls.save(&def, |i| v2.get(&i).copied().unwrap_or(f32::NAN));
        assert_eq!(out.len(), def.len());
        let diff: Vec<usize> = (0..def.len()).filter(|&i| out[i] != def[i]).collect();
        assert!(!diff.is_empty(), "{d} {stem}: nothing written");
        for &i in &diff {
            assert_eq!(out[i], f[i], "{d} {stem}: byte {i} (+{HEADER}) is not the sample's");
        }
        // and saving the sample as loaded keeps it byte for byte
        let (fv2, fls) = read(kind, &f);
        assert_eq!(fls.save(&f, |i| fv2.get(&i).copied().unwrap_or(f32::NAN)), f, "{d} {stem}: sample round trip");
    }
    assert!(!ties(kind).is_empty());
}

#[test]
fn sampler() {
    check("Sampler", Kind::Sampler, &[("01-", 0, 6.0), ("03-", 12, 0.0), ("06-", 13, 36.0), ("08-", 11, 20.0), ("11-", 10, 20.0)]);
}

#[test]
fn quick_sampler() {
    check("QuickSampler", Kind::Quick, &[("01-", 13, 6.0), ("02-", 1000, 20.0), ("03-", 1001, 20.0), ("06-", 12, 0.02)]);
}

#[test]
fn drum_kit_designer() {
    let mut c = vec![("14-", 400, 1.0)];
    for (k, (n, p)) in [(1, 0u32), (4, 1), (7, 5), (10, 8)].into_iter().enumerate() {
        let _ = k;
        c.push((Box::leak(format!("{n:02}-").into_boxed_str()) as &str, 410 + p, -0.2));
        c.push((Box::leak(format!("{:02}-", n + 2).into_boxed_str()) as &str, 430 + p, 12.0));
    }
    check("DrumKitDesigner", Kind::DrumKit, &c);
}

#[test]
fn sample_alchemy() {
    check("SampleAlchemy", Kind::SampleAlchemy, &[("03-", 122, 0.7923), ("05-", 121, -0.4), ("08-", 0, -10.076)]);
}

#[test]
fn alchemy() {
    check("Alchemy", Kind::Alchemy, &[("07-", 19, 0.7923), ("09-", 31, -0.4)]);
}

/// The real stand-ins (by_logic_name): a default state loads and saves back byte for byte; each
/// sample's control, set on the default's stand-in, saves as the sample's bytes.
#[test]
fn standins_round_trip() {
    use lg_synth::logic_state::{apply, kind_for, resave, standin_of};
    for (d, name, sample) in [("Sampler", "Sampler", "01-"), ("QuickSampler", "Quick Sampler", "01-"), ("DrumKitDesigner", "Drum Kit Designer", "03-"), ("SampleAlchemy", "Sample Alchemy", "03-"), ("Alchemy", "Alchemy", "07-")] {
        let Some(dd) = dir(d) else { continue };
        let kind = kind_for(name).unwrap();
        let def = chunk(&dd, "00-default");
        let mut ins = lg_synth::by_logic_name(standin_of(kind), 48000.0).unwrap();
        assert_eq!(resave(ins.as_mut(), kind, &def, &[]), def, "{d}: default round trip through the stand-in");
        let f = chunk(&dd, sample);
        let mut s = lg_synth::by_logic_name(standin_of(kind), 48000.0).unwrap();
        apply(s.as_mut(), kind, &f);
        let edits: Vec<(u32, f32)> = ties(kind).iter().map(|t| (t.id, s.get(t.id))).collect();
        let out = resave(ins.as_mut(), kind, &def, &edits);
        let (fv, _) = read(kind, &f);
        let (ov, _) = read(kind, &out);
        for t in ties(kind).iter().filter(|t| fv.contains_key(&t.id)) {
            assert!((fv[&t.id] - ov[&t.id]).abs() < 1e-3 * fv[&t.id].abs().max(1.0), "{d}: id {} saved {} want {}", t.id, ov[&t.id], fv[&t.id]);
        }
    }
}

/// A synthetic Alchemy text preset: sources B–D, main filter, master, AHDSR, LFO, arpeggiator
/// and the performance Controls reach Alchemist; a source whose granular sample isn't here
/// plays the VA oscillator (named wave); an edit rewrites only its own line.
#[test]
fn alchemy_text_preset() {
    use lg_synth::logic_state::{apply, resave};
    let mut text = String::from("\r\n<alchemypreset>\r\nName = Test\r\n<perform>\r\n_Contrl1 = 0.250\r\n_Contrl2 = 0.750\r\nPerVol = 0.794\r\n_Contrl1 = 0.250\r\n");
    for (s, on) in [(0, 1), (1, 1), (2, 0), (3, 0)] {
        let gr = if s == 1 { 1 } else { 0 };
        text += &format!("<source>\r\nSOn = {on}\r\nSFile = Alchemy/Samples/Missing/Nowhere {s}.wav\r\nSAdOn = 0\r\nSVAOn = {}\r\nSVAShpe = Alchemy/Libraries/WaveOsc/Basic/Square.raw\r\nSNsOn = 0\r\nSSpOn = 0\r\nSGrOn = {gr}\r\nSF1On = 1\r\nSAmp = 0.5000 0.0000 0\r\nSPan = 0.2500\r\nSTunCrs = 0.6000\r\nSTunFin = 0.7500\r\nSF1Cut = 0.3000\r\nSF1Res = 0.4000 0.0000 1\r\n  Type = 6\r\n", if s == 0 { 1 } else { 0 });
    }
    text += "<filters>\r\nF1On = 1\r\nF1Cut = 0.6000\r\n<master>\r\nNmVoices = 12\r\nPbUp = 7\r\nPbDown = -5\r\nAmp = 0.9000\r\nVolume = 0.5000\r\n<lfo>\r\nLfoRate = 0.5000\r\nLfoPhase = 0.2500\r\n<ahdsr>\r\nAhdSustn = 0.6000\r\nAhdRelse = 0.5000\r\n<arp>\r\nArpOct = 1.0000\r\nArpSustn = 0.3000\r\narpNumSteps = 8\r\n";
    let mut st = vec![0u8; 210];
    st.extend_from_slice(text.as_bytes());
    let mut a = lg_synth::by_logic_name("Alchemy", 48000.0).unwrap();
    apply(a.as_mut(), Kind::Alchemy, &st);
    let near = |id: u32, want: f32| assert!((a.get(id) - want).abs() < 1e-3, "id {id}: {} want {want}", a.get(id));
    near(1, 0.25);
    near(2, 0.75);
    near(20, 0.5); // Volume B
    near(24, -0.5); // Pan B
    near(28, 7.2); // Tune Coarse B
    near(32, 50.0); // Tune Fine B
    near(52, 0.3); // Filter 1 Cutoff B
    near(56, 0.0); // Filter 1 Res B: modulated, the stand-in's own
    near(85, 0.6);
    near(376, 12.0);
    near(391, 7.0);
    near(396, 5.0);
    near(94, 0.9);
    near(134, 0.6);
    near(121, 0.25);
    near(lg_synth::alchemy_arp::OCTAVE, 4.0);
    near(lg_synth::alchemy_arp::LENGTH, 0.3);
    near(lg_synth::alchemy_arp::pat(0, 0), 8.0);
    assert!((a.get(99) + 18.06).abs() < 0.01, "Output Vol {}", a.get(99));
    assert!(a.get(100) > 1.0 && a.get(100) < 40.0, "LFO 1 rate {}", a.get(100));
    // source A: its VA as saved; source B: granular sample missing -> VA, granular off; C/D off
    let sq = lg_synth::alchemy::VA_SHAPES.iter().position(|n| n.eq_ignore_ascii_case("square")).map(|i| i as f32);
    if let Some(sq) = sq {
        near(301, sq);
    }
    near(297, 1.0);
    near(298, 1.0);
    near(314, 0.0);
    near(277, 1.0);
    near(278, 1.0);
    near(279, 0.0);
    // saved as loaded: byte for byte (the fallback isn't an edit); one edit: only its line
    let mut b = lg_synth::by_logic_name("Alchemy", 48000.0).unwrap();
    assert_eq!(resave(b.as_mut(), Kind::Alchemy, &st, &[]), st);
    let out = resave(b.as_mut(), Kind::Alchemy, &st, &[(20, 0.25)]);
    let got = String::from_utf8_lossy(&out[210..]).into_owned();
    assert_eq!(got.matches("SAmp = 0.2500 0.0000 0").count(), 1);
    assert_eq!(got.matches("SAmp = 0.5000 0.0000 0").count(), 3);
    assert_eq!(out.len(), st.len());
}

/// Drum Kit Designer's pieces on the kit that stands in for it (the matched sampled kit when
/// the sound library is installed, else the Studio Drum Kit): Tune and Gain per piece.
#[test]
fn drum_kit_pieces() {
    use lg_synth::logic_state::apply;
    let Some(dd) = dir("DrumKitDesigner") else { return };
    for (stem, id, want) in [("01-", 410, -0.2f32), ("03-", 430, 12.0), ("06-", 431, 12.0), ("09-", 435, 12.0), ("12-", 438, 12.0)] {
        let f = chunk(&dd, stem);
        let mut k = lg_synth::by_logic_name("Drum Kit Designer", 48000.0).unwrap();
        apply(k.as_mut(), Kind::DrumKit, &f);
        assert!((k.get(id) - want).abs() < 1e-3, "{stem}: id {id} = {}", k.get(id));
        assert!(k.params().iter().any(|p| p.id == id));
    }
    // a patch kit stand-in (sampled or modelled) takes the same pieces
    if let Some(mut k) = lg_synth::for_patch("SoCal", 48000.0) {
        apply(k.as_mut(), Kind::DrumKit, &chunk(&dd, "03-"));
        assert!((k.get(430) - 12.0).abs() < 1e-3 || !k.params().iter().any(|p| p.id == 430));
    }
}

/// A piece's Gain is heard: the kick 24 dB down plays about 24 dB quieter.
#[test]
fn drum_kit_piece_gain_heard() {
    let energy = |gain: f32| {
        let mut k = lg_synth::by_logic_name("Drum Kit Designer", 48000.0).unwrap();
        k.set(430, gain);
        k.note_on(36, 110);
        let (mut l, mut r) = (vec![0.0f32; 9600], vec![0.0f32; 9600]);
        k.render(&mut l, &mut r);
        l.iter().map(|x| x * x).sum::<f32>()
    };
    let (a, b) = (energy(0.0), energy(-24.0));
    assert!(a > 0.0);
    let db = 10.0 * (b / a).log10();
    assert!((db + 24.0).abs() < 3.0, "kick at -24 dB plays {db:.1} dB");
}

/// Sampler / Quick Sampler whose samples aren't here play a matched Bramble sound on Studio's
/// Sampler: the Sampler's state applies as is, Quick Sampler's volume and tune through their
/// Sampler counterparts, and saving changes nothing unedited.
#[test]
fn sampler_on_matched_sound() {
    use lg_dsp::Plugin;
    use lg_synth::logic_state::{apply, resave};
    let Some(mut s) = lg_synth::sampled::SampledInstrument::load("piano-grand", 48000.0) else { return };
    if let Some(dd) = dir("Sampler") {
        let def = chunk(&dd, "00-default");
        apply(&mut s, Kind::Sampler, &def);
        assert!((s.get(6) - 20000.0).abs() < 1.0, "cutoff {}", s.get(6));
        let f = chunk(&dd, "08-");
        apply(&mut s, Kind::Sampler, &f);
        assert!((s.get(11) - 20.0).abs() < 1e-3);
    }
    if let Some(dd) = dir("QuickSampler") {
        let mut q = lg_synth::sampled::SampledInstrument::load("piano-grand", 48000.0).unwrap();
        let f = chunk(&dd, "02-");
        apply(&mut q, Kind::Quick, &f);
        assert!((q.get(10) - 20.0).abs() < 1e-3, "transpose {}", q.get(10));
        assert_eq!(resave(&mut q, Kind::Quick, &f, &[]), f);
        let def = chunk(&dd, "00-default");
        let out = resave(&mut q, Kind::Quick, &def, &[(10, 20.0)]);
        // (the samples carry leftovers of other controls: compare the written bytes only)
        let diff: Vec<usize> = (0..def.len()).filter(|&i| out[i] != def[i]).collect();
        assert!(!diff.is_empty());
        for i in diff {
            assert_eq!(out[i], f[i], "Coarse +20 on the Sampler: byte {i} is not Logic's");
        }
    }
}
