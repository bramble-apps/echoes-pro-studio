//! Batch R8, second pass: Logic's new global objects (N68 arrangement marker, N69 chord), new
//! aux (N70) and deleted tracks (N72, N03), checked as r8.rs does.
#![cfg(test)]

use crate::r8::{check, edit_chunks, edit_counter, edited, keyed, k, sample, Key, BASE};
use crate::{chunks, project};

/// The Song's UUID tables as (type, id) lists (newglobal.rs).
fn song_tables(d: &[u8]) -> (Vec<(u32, u32)>, Vec<(u32, u32)>) {
    let s = keyed(d)[&k("Song", 0xFFFF_FFFF, 1)].clone();
    let rd = |o: usize| u32::from_le_bytes(s[o..o + 4].try_into().unwrap());
    let mut o = 0xEA8 - 36;
    let mut a = Vec::new();
    while rd(o) != 0x23 {
        a.push((rd(o), rd(o + 4)));
        o += 24;
    }
    o += 24;
    let mut b = Vec::new();
    while rd(o) != 0x23 {
        b.push((rd(o), rd(o + 4)));
        o += 16;
    }
    (a, b)
}

/// Every chunk Logic changed (less its per-save noise), as Logic's after `mask`; the Song's
/// tables with Logic's records and its length.
fn logic_test(base: &str, after: &str, f: impl FnOnce(&mut project::Project, &project::Project), keep: impl Fn(&Key) -> bool, mask: impl Fn(&Key, &mut Vec<u8>)) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let l = sample(after)?;
    let lp = project::read_project_data(&l).unwrap();
    let (b, l, o, s) = edited(base, after, |p| f(p, &lp))?;
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let want: Vec<Key> = edit_chunks(&b, &l).into_iter().filter(|k| keep(k)).collect();
    check(&b, &l, &o, &want, |k, pl| {
        edit_counter(k, pl);
        mask(k, pl);
    });
    assert_eq!(song_tables(&o), song_tables(&l), "Song records");
    assert_eq!(keyed(&o)[&k("Song", 0xFFFF_FFFF, 1)].len(), keyed(&l)[&k("Song", 0xFFFF_FFFF, 1)].len(), "Song length");
    Some((b, l, o))
}

/// The u32 9 bytes before a new sequence MSeq's end (not known; newglobal.rs).
fn mseq_tail(k: &Key, pl: &mut Vec<u8>) {
    if k.0 == "MSeq" && pl.len() > 9 {
        let n = pl.len();
        pl[n - 9..n - 5].fill(0);
    }
}

#[test]
fn n68_first_arrangement_marker() {
    let Some((_, l, o)) = logic_test(BASE, "N68-arrangement-marker-added", |p, l| {
        assert_eq!(l.arrangement, vec![(0, 23040, "Intro".to_string())]);
        p.arrangement = l.arrangement.clone();
    }, |k| k.1 != 0x40000 || k.0 != "MSeq", mseq_tail) else { return };
    let back = project::read_project_data(&o).unwrap();
    assert_eq!(back.arrangement, project::read_project_data(&l).unwrap().arrangement);
    let tags = |d: &[u8]| chunks::walk(d).unwrap().iter().filter(|c| crate::writeback::not_undo(c)).map(|c| (c.tag_str(), c.id, c.index)).collect::<Vec<_>>();
    assert!(tags(&o) == tags(&l), "chunk order");
}

#[test]
fn n43_marker_song_records() {
    let Some(l) = sample("N43-marker-added-bar4") else { return };
    let lp = project::read_project_data(&l).unwrap();
    let Some((_, l, o, _)) = edited(BASE, "N43-marker-added-bar4", |p| p.markers = lp.markers.clone()) else { return };
    assert_eq!(song_tables(&o), song_tables(&l));
}

/// Odd region names are padded to an even length (N69's "MIDI Region": length 2880 at 0x7E).
#[test]
fn odd_region_name_padding() {
    let Some(l) = sample("N69-chord-added") else { return };
    let pl = keyed(&l)[&k("MSeq", 0x200000, 1)].clone();
    assert_eq!(crate::morewrites::mseq_u32(&pl, 0x80), Some(2880));
    let base = sample(BASE).unwrap();
    let m = keyed(&base)[&k("MSeq", 0x1c0000, 1)].clone();
    let renamed = crate::morewrites::set_mseq_name(&m, "Scratch").unwrap();
    assert_eq!(renamed.len(), m.len() - 6);
    assert_eq!(crate::morewrites::mseq_u32(&renamed, 0x80), crate::morewrites::mseq_u32(&m, 0x80));
    assert_eq!(crate::morewrites::set_mseq_name(&renamed, "Deluxe Classic").unwrap(), m);
}

/// N72: an empty instrument track deleted (N01's track 2) as Logic did: every chunk Logic
/// changed as Logic's (less the Click strip's and Envi 0's save noise), the Song's selection.
#[test]
fn n72_delete_track() {
    let Some((b, l, o, s)) = edited("N01-new-instrument-track", "N72-delete-instrument-track", |p| {
        p.tracks.remove(1);
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let mut want: Vec<Key> = crate::r8::logic_changed(&b, &l).into_iter().filter(|k| !["AuCU", "Song", "AuCn"].contains(&k.0.as_str()) && *k != k_("Envi", 0) && !(k.0 == "MSeq" && k.1 == 0x40000)).collect();
    // (the Click strip: Logic's save noise, as N01b; the units' UUIDs are renewed on every save)
    want.retain(|k| k.0 != "AuCO" || k.2 == 2);
    let (ok, lk) = (keyed(&o), keyed(&l));
    for key in &want {
        let (x, y) = (ok.get(key).cloned().unwrap_or_default(), lk.get(key).cloned().unwrap_or_default());
        let d: Vec<String> = (0..x.len().min(y.len())).filter(|&i| x[i] != y[i]).take(20).map(|i| format!("@0x{:x} {:02x}/{:02x}", i + 36, x[i], y[i])).collect();
        assert!(x == y, "{key:?} not as Logic's: ours {} Logic {} bytes, ours/Logic's {d:?}", x.len(), y.len());
    }
    // and everything else as Logic's file (its save noise left out)
    let noise = |key: &Key| ["AuCU", "Song", "AuCn"].contains(&key.0.as_str()) || *key == k_("Envi", 0) || (key.0 == "MSeq" && key.1 == 0x40000) || (key.0 == "AuCO" && key.2 != 2);
    let bad: Vec<&Key> = ok.keys().chain(lk.keys()).filter(|key| !noise(key) && ok.get(*key) != lk.get(*key)).collect();
    assert!(bad.is_empty(), "not as Logic's: {bad:?}");
    let song = k("Song", 0xFFFF_FFFF, 1);
    for at in [0x82usize, 0xF6, 0xFA] {
        assert_eq!(ok[&song][at - 36..at - 32], lk[&song][at - 36..at - 32], "Song @0x{at:x}");
    }
    // the track list MSeq: its row count field (the project name differs)
    let m = |d: &std::collections::BTreeMap<Key, Vec<u8>>| { let p = &d[&k("MSeq", 0x40000, 2)]; let n = u16::from_le_bytes([p[16], p[17]]) as usize; p[18 + n + (n & 1)..].to_vec() };
    assert_eq!(m(&ok), m(&lk));
    let units = |d: &std::collections::BTreeMap<Key, Vec<u8>>| d.keys().filter(|k| k.0 == "AuCU").count();
    assert_eq!(units(&ok), units(&lk));
    assert_eq!(project::read_project_data(&o).unwrap().tracks.len(), 1);
}

fn k_(tag: &str, id: u32) -> Key {
    k(tag, id, 1)
}

/// N63: the region's generator memento names the new character and its preset as Logic's (the
/// regenerated parameter values aside); its MSeq's length after the renamed name as Logic's.
#[test]
fn n63_region_memento_and_length() {
    let Some((_, l, o, _)) = edited("N6x-baseline-E09-resaved", "N63-session-player-style-changed", |p| {
        let t = p.tracks.iter_mut().find(|t| t.kind == crate::TrackKind::Drummer).unwrap();
        t.extra.drummer_style = Some("Acoustic Drummer - Retro Rock".into());
        t.regions[0].name = "Drummer - Retro Rock".into();
    }) else { return };
    let (ok, lk) = (keyed(&o), keyed(&l));
    let names = |pl: &[u8]| { let t = String::from_utf8_lossy(&pl[0x24..]).into_owned(); ["Retro Rock", "Pop Rock", "AM Gold", "Half-pipe"].map(|w| t.matches(w).count()) };
    let g = k("GenM", 0xc0000, 1);
    assert_eq!(names(&ok[&g]), names(&lk[&g]));
    let m = k("MSeq", 0x280000, 1);
    assert_eq!(crate::morewrites::mseq_u32(&ok[&m], 0x80), crate::morewrites::mseq_u32(&lk[&m], 0x80));
    assert_eq!(ok[&m].len(), lk[&m].len());
}

/// N03 (W09): the Drummer track deleted from E09 with its region: the deletion's chunks as
/// Logic's (E09 is an older save: Logic's first-save rewrites of other chunks left out).
#[test]
fn n03_delete_drummer() {
    let Some((_, l, o, s)) = edited("E09-drummer-region", "N03-delete-drummer-track", |p| {
        let d = p.tracks.iter().position(|t| t.kind == crate::TrackKind::Drummer).unwrap();
        p.tracks.remove(d);
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let (ok, lk) = (keyed(&o), keyed(&l));
    for key in [k("EvSq", 0x40000, 2), k("EvSq", 0x80000, 1), k("GenM", 0, 1), k("Trak", 0x40000, 2), k("Trak", 0x40000, 3), k("MSeq", 0x240000, 1)] {
        let m = |v: Option<&Vec<u8>>| { let mut v = v.cloned().unwrap_or_default(); edit_counter(&key, &mut v); if key.0 == "EvSq" { for u in v.chunks_mut(16) { if u.len() == 16 { u[15] &= 0x7E } } } v };
        assert!(m(ok.get(&key)) == m(lk.get(&key)), "{key:?} not as Logic's");
    }
    for key in [k("MSeq", 0x280000, 1), k("EvSq", 0x280000, 1), k("GenM", 0x80000, 1), k("GenM", 0xc0000, 1), k("Envi", 0x600000, 1)] {
        assert!(!ok.contains_key(&key), "{key:?} still there");
    }
    let tag_count = |d: &std::collections::BTreeMap<Key, Vec<u8>>, t: &str| d.keys().filter(|k| k.0 == t && k.1 != 0x4000000).count();
    for t in ["AuCU", "Envi", "Trak", "MSeq", "EvSq", "GenM", "AuCO"] {
        // (Logic's first Logic 13 save of E09 adds two units anyway: E09 -> N6x)
        let first_save = if t == "AuCU" { 2 } else { 0 };
        assert_eq!(tag_count(&ok, t) + first_save, tag_count(&lk, t), "{t} count");
    }
    let strip = |d: &std::collections::BTreeMap<Key, Vec<u8>>| d.iter().filter(|(k, v)| k.0 == "AuCO" && v.len() == 201).map(|(_, v)| v[..0x3c - 36].to_vec()).collect::<Vec<_>>();
    assert_eq!(strip(&ok).len(), strip(&lk).len());
}

/// Both payloads with the 16 bytes zeroed wherever Logic's (`l`) has a version-1 UUID (fresh on
/// every save), the same spots in ours.
fn no_uuids2(o: &mut [u8], l: &mut [u8]) {
    let mut spots = Vec::new();
    let mut k = 0;
    while k + 16 <= l.len() {
        let w = &l[k..k + 16];
        if w[6] & 0xF0 == 0x10 && w[8] & 0xC0 == 0x80 && w.iter().filter(|b| **b != 0).count() >= 10 {
            spots.push(k);
            k += 16;
        } else {
            k += 1;
        }
    }
    for k in spots {
        l[k..k + 16].fill(0);
        if k + 16 <= o.len() {
            o[k..k + 16].fill(0);
        }
    }
}

/// Logic's version-1 UUIDs zeroed (fresh on every save).
#[allow(dead_code)]
fn no_uuids(pl: &mut [u8]) {
    let mut o = 0;
    while o + 16 <= pl.len() {
        let w = &pl[o..o + 16];
        if w[6] & 0xF0 == 0x10 && w[7] != 0 && w[8] & 0xC0 == 0x80 && w.iter().filter(|b| **b != 0).count() >= 7 {
            pl[o..o + 16].fill(0);
            o += 16;
        } else {
            o += 1;
        }
    }
}

/// N70: Inst 1's first send to Bus 2, with the aux Logic makes for it: every chunk Logic
/// changed as Logic's (UUIDs aside; the Click strip's save noise and the project name left out),
/// the UUIDs tied together as Logic's, the Song's tables as Logic's.
#[test]
fn n70_send_new_aux() {
    let Some((b, l, o, s)) = edited(BASE, "N70-send-to-bus2-new-aux", |p| {
        let from = p.mixer.strips.iter().position(|s| s.kind == crate::mixer::StripKind::Instrument && s.number == 0).unwrap();
        p.mixer.sends.push(crate::mixer::Send { from, bus: 1, level_db: 0.0, pre: false });
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let (ok, lk, bk) = (keyed(&o), keyed(&l), keyed(&b));
    let click = k("AuCO", 0x240000, 9);
    let noise = |key: &Key| key.0 == "Song" || *key == click || *key == k("MSeq", 0x40000, 2);
    let mut bad = Vec::new();
    for key in ok.keys().chain(lk.keys()) {
        if noise(key) {
            continue;
        }
        let m = |v: Option<&Vec<u8>>| { let mut v = v.cloned().unwrap_or_default(); edit_counter(key, &mut v); v };
        let (mut x, mut y) = (m(ok.get(key)), m(lk.get(key)));
        no_uuids2(&mut x, &mut y);
        if x != y {
            let d: Vec<String> = (0..x.len().min(y.len())).filter(|&i| x[i] != y[i]).take(12).map(|i| format!("@0x{:x} {:02x}/{:02x}", i + 36, x[i], y[i])).collect();
            bad.push(format!("{key:?} ours {} Logic {} {d:?}", x.len(), y.len()));
        }
    }
    assert!(bad.is_empty(), "not as Logic's:\n{}", bad.join("\n"));
    // the click strip as the base's
    assert_eq!(ok[&click], bk[&click]);
    // UUIDs: the aux's own in its Envi, the bus's in the send and the aux, the send's new
    let aux = &ok[&k("AuCO", 0x240000, 6)];
    let bus = &ok[&k("AuCO", 0x240000, 13)];
    let send = &ok[&k("AuCU", 0x240000, 1)];
    let envi = &ok[&k("Envi", 0x5c0000, 1)];
    assert_eq!(aux[0xBD - 36..0xCD - 36], envi[envi.len() - 16..]);
    assert_eq!(bus[0xBD - 36..0xCD - 36], send[0x3C..0x4C]);
    assert_eq!(bus[0xBD - 36..0xCD - 36], aux[0xDD - 36..0xED - 36]);
    assert_eq!(song_tables(&o), song_tables(&l), "Song records");
    assert_eq!(ok[&k("Song", 0xFFFF_FFFF, 1)].len(), lk[&k("Song", 0xFFFF_FFFF, 1)].len());
    let back = project::read_project_data(&o).unwrap();
    let lp = project::read_project_data(&l).unwrap();
    assert_eq!(back.mixer.sends.len(), 1);
    assert_eq!(format!("{:?}", back.mixer.sends), format!("{:?}", lp.mixer.sends));
    assert_eq!(back.mixer.strips.iter().map(|s| (s.kind, s.number, s.name.clone(), s.input_bus)).collect::<Vec<_>>(), lp.mixer.strips.iter().map(|s| (s.kind, s.number, s.name.clone(), s.input_bus)).collect::<Vec<_>>());
}

/// N62: the Drummer's preset Half-pipe -> Echo Park: GenM id 0 as Logic's; the region's memento
/// as Logic's but for what Logic's regeneration writes (humanizeEndStatus, previousRegionInfo);
/// the notes kept.
#[test]
fn n62_drummer_preset() {
    let Some((b, l, o, s)) = edited("N6x-baseline-E09-resaved", "N62-drummer-preset-changed", |p| {
        let t = p.tracks.iter_mut().find(|t| t.kind == crate::TrackKind::Drummer).unwrap();
        assert_eq!(t.extra.drummer_preset.as_deref(), Some("Half-pipe"));
        t.extra.drummer_preset = Some("Echo Park".into());
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let (ok, lk, bk) = (keyed(&o), keyed(&l), keyed(&b));
    assert_eq!(ok[&k("GenM", 0, 1)], lk[&k("GenM", 0, 1)]);
    let g = k("GenM", 0xc0000, 1);
    let blank = |pl: &[u8]| {
        let mut t = crate::morewrites::genm_text(pl).unwrap().to_string();
        for key in ["humanizeEndStatus", "previousRegionInfo"] {
            let a = t.find(&format!("\"{key}\":\"")).unwrap() + key.len() + 4;
            let e = a + t[a..].find('"').unwrap();
            t.replace_range(a..e, "");
        }
        t
    };
    assert_eq!(blank(&ok[&g]), blank(&lk[&g]));
    // the notes as the base's
    assert_eq!(ok[&k("EvSq", 0x280000, 1)], bk[&k("EvSq", 0x280000, 1)]);
    let back = project::read_project_data(&o).unwrap();
    assert_eq!(back.tracks.iter().find(|t| t.kind == crate::TrackKind::Drummer).unwrap().extra.drummer_preset.as_deref(), Some("Echo Park"));
}

/// The region MSeq's unknown tail u32; every MSeq's byte 9 (the save counter's high byte: byte 8
/// rolled over in N69c).
fn chord_mask(key: &Key, pl: &mut Vec<u8>) {
    mseq_tail(key, pl);
    if key.0 == "MSeq" && pl.len() > 9 {
        pl[9] = 0;
    }
}

fn chord_test(after: &str, want: &[(u32, u32, &str)]) {
    let Some(l) = sample(after) else { return };
    let lp = project::read_project_data(&l).unwrap();
    assert_eq!(lp.global.chords.iter().map(|(t, n, s)| (*t, *n, s.as_str())).collect::<Vec<_>>(), want, "read");
    let Some((_, l, o)) = logic_test(BASE, after, |p, l| p.global.chords = l.global.chords.clone(), |x| !(x.0 == "EvSq" && x.1 == 0x1c0000) && *x != k("EvSq", 0x40000, 2) && *x != k("EvSq", 0, 1), chord_mask) else { return };
    let _ = l;
    assert_eq!(project::read_project_data(&o).unwrap().global.chords, lp.global.chords);
}

#[test]
fn n69_first_chord() {
    chord_test("N69-chord-added", &[(0, 2880, "C")]);
}

#[test]
fn n69b_two_chords_with_bass() {
    chord_test("N69b-chords-Fsm7-over-A-bar2-G-bar4", &[(2880, 5760, "F#m7/A"), (8640, 2880, "G")]);
}

#[test]
fn n69c_flat_chords() {
    chord_test("N69c-chords-Bbmaj7-over-D-bar2-Eb-bar4-Ab-over-C-bar5", &[(2880, 5760, "Bbmaj7/D"), (8640, 2880, "Eb"), (11520, 2880, "Ab/C")]);
}

/// Chords edited in a project that has some (N69c's three, one region each): a renamed chord, a
/// moved and lengthened one, a deleted one, a new one; read back as edited, nothing left out,
/// the deleted chord's region no longer placed.
#[test]
fn chords_edit_move_delete_add() {
    let Some(b) = sample("N69c-chords-Bbmaj7-over-D-bar2-Eb-bar4-Ab-over-C-bar5") else { return };
    let mut p = project::read_project_data(&b).unwrap();
    assert_eq!(p.global.chords.len(), 3);
    let want = vec![(8640, 2880, "Fm".to_string()), (14400, 5760, "Ab/C".to_string()), (23040, 1920, "G7".to_string())];
    p.global.chords = want.clone();
    let s = crate::save::save(&p, &b).unwrap();
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let back = project::read_project_data(&s.data).unwrap();
    assert_eq!(back.global.chords, want);
    // saved again unchanged: the same bytes
    let again = crate::save::save(&back, &s.data).unwrap();
    assert_eq!(again.data, s.data);
    // all deleted
    let mut q = back.clone();
    q.global.chords.clear();
    let z = crate::save::save(&q, &s.data).unwrap();
    assert!(project::read_project_data(&z.data).unwrap().global.chords.is_empty());
}

/// The E-files' Session Player chords (several in one region): one renamed, one deleted, the
/// last one lengthened with its region's end.
#[test]
fn chords_edit_in_shared_region() {
    let Some(d) = sample("E12-flex-on") else { return };
    let mut p = project::read_project_data(&d).unwrap();
    let mut want = p.global.chords.clone();
    want[0].2 = "Am".into();
    let gone = want.remove(1);
    // (the chord before the deleted one now runs to the next)
    want[0].1 += gone.1;
    let n = want.len();
    want[n - 1].1 += 960;
    p.global.chords = want.clone();
    let s = crate::save::save(&p, &d).unwrap();
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    assert_eq!(project::read_project_data(&s.data).unwrap().global.chords, want);
}

#[test]
fn chord_names() {
    assert_eq!(crate::chordtrack::parse("Bbmaj7/D"), Some((10, 0x891, Some(2))));
    assert_eq!(crate::chordtrack::parse("Em"), Some((4, 0x089, None)));
    assert_eq!(crate::chordtrack::parse("F#m7/A"), Some((6, 0x489, Some(9))));
    assert_eq!(crate::chordtrack::parse("Cxyz"), None);
    // (the scales Logic chose in N69 / N69b, key C)
    assert_eq!(crate::chordtrack::scale_for(0, 0x091, 0, 2), 0xAB5);
    assert_eq!(crate::chordtrack::scale_for(7, 0x091, 0, 2), 0x6B5);
    assert_eq!(crate::chordtrack::scale_for(6, 0x489, 0, 3), 0x5AB);
}

#[test]
fn e12_session_player_chords_read() {
    let Some(d) = sample("E12-flex-on") else { return };
    let p = project::read_project_data(&d).unwrap();
    assert_eq!(p.global.chords.len(), 8);
    assert_eq!(p.global.chords[0], (0, 2880, "C".to_string()));
    assert_eq!(p.global.chords[1].2, "Dm");
}

/// N64 (alternative 001): an empty MIDI cell made in row 0, scene 2: every chunk Logic changed
/// as Logic's (UUIDs aside; the project name, the track list MSeq's grid-view bytes, the Click
/// strip's units and Envi 0x1d00000's float left out: save noise), the Song's two records filled.
#[test]
fn n64_new_midi_cell() {
    let (Some(b), Some(l)) = (crate::r8::sample_alt("N64a-baseline-E23-resaved", "001"), crate::r8::sample_alt("N64-live-loops-cell-added", "001")) else { return };
    let o = crate::liveloops::write(&b, &[crate::liveloops::Edit::NewMidi { row: 0, scene: 2 }]).unwrap();
    let (ok, lk) = (keyed(&o), keyed(&l));
    let noise = |key: &Key| key.0 == "Song" || key.0 == "AuCU" || key.0 == "MSeq" && key.1 == 0x40000 || key.0 == "Envi" && key.1 == 0x1d00000 || key.0 == "EvSq" && key.1 == 0x40000;
    let mut bad = Vec::new();
    for key in ok.keys().chain(lk.keys()) {
        if noise(key) {
            continue;
        }
        let m = |v: Option<&Vec<u8>>| { let mut v = v.cloned().unwrap_or_default(); mseq_tail(key, &mut v); v };
        let (mut x, mut y) = (m(ok.get(key)), m(lk.get(key)));
        no_uuids2(&mut x, &mut y);
        if x != y {
            bad.push(format!("{key:?}"));
        }
    }
    assert!(bad.is_empty(), "not as Logic's: {bad:?}");
    let tags = |d: &[u8]| chunks::walk(d).unwrap().iter().filter(|c| crate::writeback::not_undo(c) && c.tag_str() != "USEl").map(|c| (c.tag_str(), c.id)).collect::<Vec<_>>();
    assert!(tags(&o) == tags(&l), "chunk order");
    // the Song: Logic's records filled, nothing added
    let recs = |d: &[u8]| { let s = &keyed(d)[&k("Song", 0xFFFF_FFFF, 1)]; let mut v = Vec::new(); let mut o = 0xEA8 - 36; while u32::from_le_bytes(s[o..o + 4].try_into().unwrap()) != 0x23 { let z = s[o + 8..o + 24].iter().all(|x| *x == 0); v.push((u32::from_le_bytes(s[o..o + 4].try_into().unwrap()), u32::from_le_bytes(s[o + 4..o + 8].try_into().unwrap()), z)); o += 24; } v };
    assert_eq!(recs(&o), recs(&l));
    let g = crate::liveloops::read(&o, (4, 4)).unwrap();
    assert!(g.cells.iter().any(|c| (c.row, c.scene, c.clip, c.seq) == (0, 2, 0xC, 0x34)));
}

/// N67: Smart Knob 7 ('Stereo', a plug-in parameter) re-mapped to Volume: both archives decode to
/// Logic's (object for object), the strip's AuCO as Logic's; nothing else changed.
#[test]
fn n67_smart_control_to_volume() {
    use crate::smartmap::SmartTarget;
    let Some((b, l, o, s)) = edited(BASE, "N67-smart-control-remapped", |p| {
        let t = &mut p.tracks[0];
        let k = t.extra.smart_controls.iter_mut().find(|x| x.0 == 6).unwrap();
        assert_eq!(k.1, SmartTarget::PlugIn { slot: 0, param: 7 });
        k.1 = SmartTarget::Volume;
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let (ok, lk, bk) = (keyed(&o), keyed(&l), keyed(&b));
    let plist = |pl: &[u8]| { let n = u32::from_le_bytes(pl[16..20].try_into().unwrap()) as usize; plist::Value::from_reader(std::io::Cursor::new(&pl[20..20 + n])).unwrap() };
    for occ in [4, 5] {
        let key = k("AuCU", 0x240000, occ);
        assert_eq!(plist(&ok[&key]), plist(&lk[&key]), "{key:?}");
        assert_eq!(ok[&key][..16], lk[&key][..16]);
    }
    let strip = k("AuCO", 0x240000, 8);
    assert_eq!(ok[&strip], lk[&strip]);
    let changed: Vec<&Key> = ok.keys().filter(|key| key.0 != "Song" && bk.get(*key) != ok.get(*key)).collect();
    assert_eq!(changed.len(), 3, "{changed:?}");
    let back = project::read_project_data(&o).unwrap();
    assert!(back.tracks[0].extra.smart_controls.contains(&(6, SmartTarget::Volume)));
    assert_eq!(back.tracks[0].extra.smart_controls, project::read_project_data(&l).unwrap().tracks[0].extra.smart_controls);
}

/// Smart Controls re-mapped to other targets (UNTESTED against Logic: the archive's structure
/// only): a plug-in parameter the archive has no integer for, a channel parameter (Pan), an
/// Audio FX slot; each reads back as written, the other knobs keep theirs, the archive stays a
/// valid keyed archive (every UID in range), and the label unit resets the knob's label.
#[test]
fn smart_controls_remap_any_target() {
    use crate::smartmap::{SmartTarget, PAN};
    let mut want = Vec::new();
    let Some((_, _, o, s)) = edited(BASE, BASE, |p| {
        let t = &mut p.tracks[0];
        let set = |t: &mut crate::Track, k: u64, to: SmartTarget| t.extra.smart_controls.iter_mut().find(|x| x.0 == k).unwrap().1 = to;
        set(t, 0, SmartTarget::PlugIn { slot: 0, param: 41 });
        set(t, 1, SmartTarget::Channel(PAN));
        set(t, 2, SmartTarget::PlugIn { slot: 1, param: 3 });
        want = t.extra.smart_controls.clone();
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let back = project::read_project_data(&o).unwrap();
    assert_eq!(back.tracks[0].extra.smart_controls, want);
    // every UID points inside $objects, in both archives of the channel
    let ok = keyed(&o);
    let mut seen = 0;
    for (key, pl) in ok.iter().filter(|(key, _)| key.0 == "AuCU") {
        if pl.len() < 28 || &pl[20..28] != b"bplist00" {
            continue;
        }
        let n = u32::from_le_bytes(pl[16..20].try_into().unwrap()) as usize;
        let v = plist::Value::from_reader(std::io::Cursor::new(&pl[20..20 + n])).unwrap();
        let len = v.as_dictionary().unwrap()["$objects"].as_array().unwrap().len();
        fn max_uid(v: &plist::Value) -> u64 {
            match v {
                plist::Value::Uid(u) => u.get(),
                plist::Value::Array(a) => a.iter().map(max_uid).max().unwrap_or(0),
                plist::Value::Dictionary(d) => d.values().map(max_uid).max().unwrap_or(0),
                _ => 0,
            }
        }
        assert!((max_uid(&v) as usize) < len, "{key:?}");
        seen += 1;
    }
    assert!(seen >= 2);
    // the label lookup: the baseline's one label and the three re-mapped knobs' (empty)
    let labels = ok.iter().filter(|(key, _)| key.0 == "AuCU").find_map(|(_, pl)| {
        let n = u32::from_le_bytes(pl.get(16..20)?.try_into().ok()?) as usize;
        let v = plist::Value::from_reader(std::io::Cursor::new(pl.get(20..20 + n)?)).ok()?;
        let objs = v.as_dictionary()?.get("$objects")?.as_array()?.clone();
        let at = objs.iter().position(|o| o.as_string() == Some("kLgControlLabelLookupKey"))?;
        let top = objs.iter().find(|o| o.as_dictionary().is_some_and(|d| d.get("NS.keys").and_then(|k| k.as_array()).is_some_and(|k| k.iter().any(|x| x.as_uid().map(|u| u.get() as usize) == Some(at)))))?.as_dictionary()?;
        let keys = top.get("NS.keys")?.as_array()?;
        let i = keys.iter().position(|x| x.as_uid().map(|u| u.get() as usize) == Some(at))?;
        let lookup = objs.get(top.get("NS.objects")?.as_array()?.get(i)?.as_uid()?.get() as usize)?.as_dictionary()?;
        Some(lookup.get("NS.keys")?.as_array()?.len())
    });
    assert_eq!(labels, Some(4));
}

/// Re-mapping Logic's own N67 Volume knob back to its plug-in parameter: the mapping object is
/// the baseline's again (class, slot, parameter), less its saved value.
#[test]
fn smart_controls_volume_back_to_plugin() {
    use crate::smartmap::{remap, SmartTarget};
    let (Some(b), Some(l)) = (sample(BASE), sample("N67-smart-control-remapped")) else { return };
    let arch = |d: &[u8]| -> Option<plist::Value> {
        keyed(d).into_iter().filter(|(key, _)| key.0 == "AuCU" && key.1 == 0x240000).find_map(|(_, pl)| {
            let n = u32::from_le_bytes(pl.get(16..20)?.try_into().ok()?) as usize;
            let v = plist::Value::from_reader(std::io::Cursor::new(pl.get(20..20 + n)?)).ok()?;
            let s = format!("{v:?}");
            (s.contains("parameterIndex_1") && s.contains("MAPlugInParameterMapping")).then_some(v)
        })
    };
    let (bv, lv) = (arch(&b).unwrap(), arch(&l).unwrap());
    let back = remap(&lv, 6, &SmartTarget::PlugIn { slot: 0, param: 7 }, Some(1.0)).unwrap();
    let mapping = |v: &plist::Value| {
        let objs = v.as_dictionary().unwrap()["$objects"].as_array().unwrap().clone();
        let top = v.as_dictionary().unwrap()["$top"].as_dictionary().unwrap()["dictionary"].as_uid().unwrap().get() as usize;
        let d = objs[top].as_dictionary().unwrap();
        let keys = d["NS.keys"].as_array().unwrap();
        let k6 = keys.iter().position(|x| objs[x.as_uid().unwrap().get() as usize].as_unsigned_integer() == Some(6)).unwrap();
        let arr = objs[d["NS.objects"].as_array().unwrap()[k6].as_uid().unwrap().get() as usize].as_dictionary().unwrap()["NS.objects"].as_array().unwrap().clone();
        let m = objs[arr[0].as_uid().unwrap().get() as usize].as_dictionary().unwrap().clone();
        let r = |k: &str| m.get(k).and_then(|x| x.as_uid()).map(|u| objs[u.get() as usize].clone());
        let class = r("$class").unwrap().as_dictionary().unwrap()["$classname"].clone();
        let mut keys: Vec<String> = m.keys().cloned().collect();
        keys.sort();
        (class, r("slot"), r("parameterIndex_1"), keys, m.get("kSavedValueDoubleKey").cloned())
    };
    assert_eq!(mapping(&back), mapping(&bv));
}
