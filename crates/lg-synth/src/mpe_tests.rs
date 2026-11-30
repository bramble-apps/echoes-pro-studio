//! A synthetic MPE performance through every instrument (lg_dsp::mpe, poly.rs): each note's
//! pitch follows only its own member channel's bend, pressure and CC 74 shape only their own
//! note, and plain (non-MPE) playback is as before.

use lg_dsp::Instrument;

const RATE: f32 = 48_000.0;

/// The instruments and how they take MPE: Logic's MIDI Mono Mode (true) or a zone set up by
/// the MPE Configuration Message (false).
const ALL: &[(&str, bool)] = &[
    ("ES2", true),
    ("EFM1", true),
    ("Retro Synth", true),
    ("Vintage Clav", true),
    ("Alchemy", true),
    ("Sculpture", true),
    ("ES1", false),
    // (ES M is monophonic, as Logic's: one note at a time, so it is left out of the chords)
    ("ES P", false),
    ("ES E", false),
    ("Vintage Electric Piano", false),
    ("Piano", false),
    ("Guitar", false),
    ("Bass", false),
    ("Strings", false),
    ("Studio Piano", false),
    ("Vintage Mellotron", false),
    ("Analog Basic", false),
    ("Studio Strings", false),
    ("Studio Horns", false),
];

fn make(name: &str) -> Box<dyn Instrument> {
    crate::synthesized_by_logic_name(name, RATE).or_else(|| crate::by_logic_name(name, RATE)).unwrap_or_else(|| panic!("no instrument {name}"))
}

/// MPE on: MIDI Mono Mode On (common base channel 1), else a Lower zone of 15 members (RPN 6).
fn mpe_on(ins: &mut dyn Instrument, mono: bool) {
    if mono {
        let ps = ins.params();
        let id = ps.iter().find(|p| p.name == "MIDI Mono Mode (MPE)").or_else(|| ps.iter().find(|p| p.name == "MIDI Mono Mode")).map(|p| p.id).expect("MIDI Mono Mode");
        ins.set(id, 1.0);
    } else {
        // (as the engine does: the MCM on its way, and the zones it set up)
        for (c, cc, v) in lg_dsp::mpe::mcm(0, 15) {
            ins.controller_ch(c, cc, v);
        }
        let mut z = lg_dsp::mpe::Zones::default();
        z.configure(0, 15);
        ins.mpe_zones(z);
    }
}

fn run(ins: &mut dyn Instrument, secs: f32) -> Vec<f32> {
    let n = (secs * RATE) as usize;
    let mut out = Vec::with_capacity(n);
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    while out.len() < n {
        l.fill(0.0);
        r.fill(0.0);
        ins.render(&mut l, &mut r);
        out.extend(l.iter().zip(&r).map(|(a, b)| a + b));
    }
    out.truncate(n);
    out
}

/// `run` with a side-chain input (EVOC 20 PolySynth's voices go through its vocoder).
fn run_sc(ins: &mut dyn Instrument, secs: f32) -> Vec<f32> {
    let n = (secs * RATE) as usize;
    let mut out = Vec::with_capacity(n);
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    let mut seed = 0x1234_5678u32;
    let mut sc = vec![0.0f32; 64];
    while out.len() < n {
        for x in sc.iter_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *x = (seed >> 9) as f32 / (1u32 << 23) as f32 - 1.0;
        }
        ins.side_chain(&sc, &sc);
        l.fill(0.0);
        r.fill(0.0);
        ins.render(&mut l, &mut r);
        out.extend(l.iter().zip(&r).map(|(a, b)| a + b));
    }
    out.truncate(n);
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// The strongest frequency between `lo` and `hi` Hz (a Hann-windowed DFT on a 0.25 Hz grid).
fn peak(x: &[f32], lo: f32, hi: f32) -> f32 {
    let n = x.len();
    let w: Vec<f32> = x.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
    let mut best = (lo, 0.0f32);
    let mut f = lo;
    while f <= hi {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        let k = std::f64::consts::TAU * f as f64 / RATE as f64;
        for (i, v) in w.iter().enumerate() {
            let a = k * i as f64;
            re += *v as f64 * a.cos();
            im += *v as f64 * a.sin();
        }
        let m = (re * re + im * im) as f32;
        if m > best.1 {
            best = (f, m);
        }
        f += 0.25;
    }
    best.0
}

fn hz(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

/// +1 semitone on a member channel at the default ±48 range.
const BEND_1: i16 = (8192 / 48) as i16;

#[test]
fn each_note_follows_only_its_own_member_channel_bend() {
    let mut report = Vec::new();
    let mut bad = Vec::new();
    for &(name, mono) in ALL {
        let mut ins = make(name);
        mpe_on(&mut *ins, mono);
        // two notes on member channels 2 and 3; only channel 2 bends up a semitone
        // (Studio Strings' parts start above E2: its low note is G3)
        let lo = if name == "Studio Strings" { 55u8 } else { 40 };
        ins.note_on_ch(1, lo, 100);
        ins.note_on_ch(2, 70, 100);
        ins.pitch_bend_ch(1, BEND_1);
        let _ = run(&mut *ins, 0.25);
        let x = run(&mut *ins, 0.4);
        if rms(&x) < 1e-4 {
            report.push(format!("{name}: silent"));
            continue;
        }
        let want = hz(lo as f32 + 1.0);
        let a = peak(&x, want * 0.9, want * 1.08);
        let b = peak(&x, 450.0, 515.0);
        report.push(format!("{name}: bent {a:.1} Hz (want {want:.1}), other {b:.1} Hz (want {:.1})", hz(70.0)));
        if (a / want - 1.0).abs() > 0.025 || (b / hz(70.0) - 1.0).abs() > 0.025 {
            bad.push(name);
        }
    }
    eprintln!("{}", report.join("\n"));
    assert!(bad.is_empty(), "glide wrong for {bad:?}");
}

#[test]
fn pressure_and_slide_shape_their_own_note_only() {
    let mut bad = Vec::new();
    for &(name, mono) in ALL {
        // C: one note on channel 3, nothing else
        let render = |expr_on: Option<u8>| {
            let mut ins = make(name);
            mpe_on(&mut *ins, mono);
            ins.note_on_ch(2, 64, 100);
            let _ = run(&mut *ins, 0.1);
            if let Some(c) = expr_on {
                ins.pressure_ch(c, 127);
                ins.controller_ch(c, 74, 127);
            }
            run(&mut *ins, 0.4)
        };
        let plain = render(None);
        if rms(&plain) < 1e-4 {
            continue;
        }
        // B: pressure and CC 74 on another member channel (no note there): no change
        let other = render(Some(1));
        let d = rms(&other.iter().zip(&plain).map(|(a, b)| a - b).collect::<Vec<_>>()) / rms(&plain);
        if d >= 0.05 {
            bad.push(format!("{name}: bleed {d:.3}"));
        }
        // D: on the note's own channel: the note changes (Sculpture as Logic's: only through a
        // Ctrl A / B or aftertouch routing, none by default)
        if name == "Sculpture" {
            continue;
        }
        let own = render(Some(2));
        let d = rms(&own.iter().zip(&plain).map(|(a, b)| a - b).collect::<Vec<_>>()) / rms(&plain);
        if d <= 0.01 {
            bad.push(format!("{name}: own did nothing {d:.4}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn without_mpe_playback_is_unchanged() {
    for &(name, mono) in ALL {
        let phrase = |zone: bool| {
            let mut ins = make(name);
            if zone && !mono {
                mpe_on(&mut *ins, false);
            }
            ins.note_on(60, 100);
            ins.note_on(64, 90);
            ins.pitch_bend(2000);
            ins.pressure(80);
            ins.controller(74, 100);
            let x = run(&mut *ins, 0.3);
            ins.note_off(60);
            ins.note_off(64);
            [x, run(&mut *ins, 0.2)].concat()
        };
        let a = phrase(false);
        let b = phrase(true);
        let (ra, rb) = (rms(&a), rms(&b));
        if ra < 1e-4 {
            continue;
        }
        assert!((ra / rb - 1.0).abs() < 0.03, "{name}: channel-less playback changed with a zone set up ({ra} vs {rb})");
    }
}

#[test]
fn rpn6_turns_poly_expression_on_and_rpn0_sets_the_range() {
    let mut ins = make("ES1");
    mpe_on(&mut *ins, false);
    // RPN 0 on a member channel: ±24 for every member
    for (cc, v) in [(101u8, 0u8), (100, 0), (6, 24), (38, 0)] {
        ins.controller_ch(4, cc, v);
    }
    ins.note_on_ch(4, 40, 100);
    // +1 semitone at ±24
    ins.pitch_bend_ch(4, 8192 / 24);
    let _ = run(&mut *ins, 0.25);
    let x = run(&mut *ins, 0.4);
    let a = peak(&x, 75.0, 95.0);
    assert!((a / hz(41.0) - 1.0).abs() < 0.02, "{a}");
}

/// Drum instruments: a hit bends and is pressed on its own member channel only.
const DRUMS: &[&str] = &["Drum Kit Designer", "Drum Machine Designer", "Drum Synth", "Ultrabeat", "Klopfgeist"];

#[test]
fn drum_hits_bend_and_press_on_their_own_channel() {
    let mut bad = Vec::new();
    for &name in DRUMS {
        let render = |bend_on: Option<u8>| {
            let mut ins = make(name);
            mpe_on(&mut *ins, false);
            if let Some(c) = bend_on {
                ins.pitch_bend_ch(c, 8192 / 4);
                ins.pressure_ch(c, 127);
            }
            // a hit on channel 3 (key 38: a snare / its pad)
            ins.note_on_ch(2, 38, 110);
            run(&mut *ins, 0.3)
        };
        let plain = render(None);
        if rms(&plain) < 1e-4 {
            eprintln!("{name}: silent (no kit loaded)");
            continue;
        }
        let diff = |x: &[f32]| rms(&x.iter().zip(&plain).map(|(a, b)| a - b).collect::<Vec<_>>()) / rms(&plain);
        let other = diff(&render(Some(1)));
        let own = diff(&render(Some(2)));
        eprintln!("{name}: other channel {other:.3}, own channel {own:.3}");
        // (noise in some hits: a tolerance)
        if other > 0.05 || own < 0.05 {
            bad.push(format!("{name}: other {other:.3} own {own:.3}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn studio_bass_bends_a_string_on_its_member_channel() {
    let mut ins = make("Studio Bass");
    mpe_on(&mut *ins, false);
    ins.note_on_ch(1, 40, 100);
    ins.pitch_bend_ch(1, BEND_1);
    let _ = run(&mut *ins, 0.25);
    let x = run(&mut *ins, 0.4);
    if rms(&x) > 1e-4 {
        let a = peak(&x, 75.0, 95.0);
        assert!((a / hz(41.0) - 1.0).abs() < 0.025, "{a}");
    }
}

#[test]
fn a_fast_lift_shortens_the_release() {
    for name in ["Strings", "ES1", "ES P"] {
        let tail = |lift: Option<u8>| {
            let mut ins = make(name);
            ins.note_on(60, 100);
            let _ = run(&mut *ins, 0.3);
            if let Some(v) = lift {
                ins.release_velocity(60, v);
            }
            ins.note_off(60);
            rms(&run(&mut *ins, 0.3))
        };
        let (plain, slow, fast) = (tail(None), tail(Some(40)), tail(Some(127)));
        eprintln!("{name}: release tail {plain:.5}, slow lift {slow:.5}, fast lift {fast:.5}");
        if plain < 1e-5 {
            continue;
        }
        assert!((slow / plain - 1.0).abs() < 0.03, "{name}: a slow lift changed the release ({slow} vs {plain})");
        assert!(fast < plain * 0.9, "{name}: a fast lift didn't shorten the release ({fast} vs {plain})");
    }
}


/// Instruments given slide (CC 74 per note) and lift (release velocity) in round 27c.
const SLIDE: &[&str] = &["Analog Basic", "Digital Basic", "Studio Bass", "EVOC 20 PolySynth", "Sample Alchemy", "Drum Kit Designer", "Drum Machine Designer", "Drum Synth", "Ultrabeat", "Klopfgeist"];
const LIFT: &[&str] = &["Analog Pad", "Studio Bass", "Sculpture", "Sample Alchemy", "Ultrabeat", "Klopfgeist"];

fn zone(ins: &mut dyn Instrument) {
    let mono = ins.params().iter().any(|p| p.name == "MIDI Mono Mode" || p.name == "MIDI Mono Mode (MPE)") && !ins.takes_mpe();
    mpe_on(ins, mono);
}

fn rel_diff(a: &[f32], b: &[f32]) -> f32 {
    rms(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>()) / rms(b).max(1e-9)
}

#[test]
fn slide_changes_its_own_note_and_nothing_else() {
    let mut bad = Vec::new();
    for &name in SLIDE {
        let pitch = if name.contains("Drum") || name == "Ultrabeat" { 38 } else { 57 };
        let render = |cc74: Option<(u8, u8)>| {
            let mut ins = make(name);
            zone(&mut *ins);
            if let Some((c, v)) = cc74 {
                ins.controller_ch(c, 74, v);
            }
            ins.note_on_ch(2, pitch, 110);
            if name.starts_with("EVOC") { run_sc(&mut *ins, 0.4) } else { run(&mut *ins, 0.4) }
        };
        let plain = render(None);
        if rms(&plain) < 1e-4 {
            eprintln!("{name}: silent here (no samples loaded)");
            continue;
        }
        let other = render(Some((1, 5)));
        let dark = rel_diff(&render(Some((2, 5))), &plain);
        let bright = rel_diff(&render(Some((2, 122))), &plain);
        let neutral = rel_diff(&render(Some((2, 64))), &plain);
        eprintln!("{name}: slide dark {dark:.3} bright {bright:.3} neutral {neutral:.4}");
        if other != plain {
            bad.push(format!("{name}: another channel's CC 74 changed the note"));
        }
        if dark < 0.02 || bright < 0.02 || neutral > 0.02 {
            bad.push(format!("{name}: dark {dark:.3} bright {bright:.3} neutral {neutral:.4}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn lift_shortens_the_release_where_there_is_one() {
    let mut bad = Vec::new();
    for &name in LIFT {
        let pitch = if name == "Ultrabeat" { 38 } else { 57 };
        let tail = |lift: Option<u8>| {
            let mut ins = make(name);
            zone(&mut *ins);
            ins.note_on_ch(2, pitch, 110);
            // (Klopfgeist's click is short: let go while it rings)
            let _ = run(&mut *ins, if name == "Klopfgeist" { 0.02 } else { 0.3 });
            if let Some(v) = lift {
                ins.release_velocity_ch(2, pitch, v);
            }
            ins.note_off_ch(2, pitch);
            run(&mut *ins, 0.4)
        };
        let plain = tail(None);
        if rms(&plain) < 1e-3 {
            eprintln!("{name}: no tail after the key-up here ({:.5})", rms(&plain));
            continue;
        }
        let slow = tail(Some(40));
        let fast = tail(Some(127));
        eprintln!("{name}: release tail {:.5}, fast lift {:.5}", rms(&plain), rms(&fast));
        if slow != plain {
            bad.push(format!("{name}: a release velocity of 40 changed the release"));
        }
        if rms(&fast) > rms(&plain) * 0.8 {
            bad.push(format!("{name}: fast lift {:.5} vs {:.5}", rms(&fast), rms(&plain)));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn non_mpe_output_is_bit_identical() {
    let mut bad = Vec::new();
    let names: Vec<&str> = ALL.iter().map(|x| x.0).chain(SLIDE.iter().copied()).chain(LIFT.iter().copied()).chain(DRUMS.iter().copied()).collect();
    for name in names {
        let phrase = |zones: bool| {
            let mut ins = make(name);
            if zones {
                let mut z = lg_dsp::mpe::Zones::default();
                z.configure(0, 15);
                ins.mpe_zones(z);
            }
            ins.note_on(60, 100);
            ins.note_on(64, 90);
            ins.pitch_bend(1500);
            ins.pressure(70);
            ins.controller(74, 100);
            let x = run(&mut *ins, 0.25);
            ins.note_off(60);
            ins.note_off(64);
            [x, run(&mut *ins, 0.25)].concat()
        };
        let a = phrase(false);
        let again = phrase(false);
        if a != again {
            // (an instrument with its own random seed per instance: compared by level)
            let b = phrase(true);
            if (rms(&a) / rms(&b).max(1e-9) - 1.0).abs() > 0.03 {
                bad.push(format!("{name}: level changed"));
            }
            continue;
        }
        if phrase(true) != a {
            bad.push(name.to_string());
        }
    }
    assert!(bad.is_empty(), "not bit-identical without MPE: {bad:?}");
}
