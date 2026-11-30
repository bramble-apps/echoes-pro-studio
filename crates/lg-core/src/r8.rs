//! Batch R8: every edit checked against Logic's own after-file (sample-files N40-N75): the
//! chunks Logic changed for the edit must come out of Save as Logic wrote them, and nothing else
//! may change (undo chunks, save counters, selection and window state left out).
#![cfg(test)]

use crate::{chunks, project, save, Project};
use std::collections::BTreeMap;

pub(crate) fn sample_alt(name: &str, alt: &str) -> Option<Vec<u8>> {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata-private/sample-files");
    let main = std::path::PathBuf::from(std::env::var("HOME").ok()?).join("research-private/sample-files");
    [here, main].iter().map(|d| d.join(format!("{name}.logicx")).join("Alternatives").join(alt).join("ProjectData")).find(|p| p.exists()).and_then(|p| std::fs::read(p).ok())
}

pub(crate) fn sample(name: &str) -> Option<Vec<u8>> {
    sample_alt(name, "000")
}

pub(crate) type Key = (String, u32, usize);

/// Payloads by (tag, id, occurrence from 1), undo chunks left out; MSeq save counter zeroed.
pub(crate) fn keyed(d: &[u8]) -> BTreeMap<Key, Vec<u8>> {
    let mut seen: BTreeMap<(String, u32), usize> = BTreeMap::new();
    let mut m = BTreeMap::new();
    for c in chunks::walk(d).unwrap() {
        let tag = c.tag_str();
        let n = seen.entry((tag.clone(), c.id)).or_default();
        *n += 1;
        if tag == "USEl" || tag == "UStk" {
            continue;
        }
        let mut pl = c.payload.to_vec();
        if tag == "MSeq" && pl.len() > 8 {
            pl[8] = 0;
        }
        m.insert((tag, c.id, *n), pl);
    }
    m
}

pub(crate) fn k(tag: &str, id: u32, n: usize) -> Key {
    (tag.into(), id, n)
}

/// `ours` (Save's bytes from `base`) against Logic's `logic`: each chunk in `want` as Logic's
/// (after `mask`), every other chunk as `base`'s.
pub(crate) fn check(base: &[u8], logic: &[u8], ours: &[u8], want: &[Key], mask: impl Fn(&Key, &mut Vec<u8>)) {
    let (b, l, o) = (keyed(base), keyed(logic), keyed(ours));
    for key in want {
        let (mut x, mut y) = (o.get(key).cloned().unwrap_or_default(), l.get(key).cloned().unwrap_or_default());
        mask(key, &mut x);
        mask(key, &mut y);
        if key.0 == "EvSq" {
            // (the selection: bit 7 of each 16-byte unit's last byte)
            for v in [&mut x, &mut y] {
                for u in v.chunks_mut(16) {
                    if u.len() == 16 {
                        u[15] &= 0x7E;
                    }
                }
            }
        }
        if x != y {
            let first = x.iter().zip(&y).position(|(a, b)| a != b).unwrap_or(x.len().min(y.len()));
            let all: Vec<String> = (0..x.len().min(y.len())).filter(|&i| x[i] != y[i]).take(24).map(|i| format!("@0x{:x} {:02x}/{:02x}", i + 36, x[i], y[i])).collect();
            panic!("{key:?}: ours {} bytes, Logic's {}; ours/Logic's {all:?}; first difference at payload 0x{first:x} (chunk 0x{:x}): ours {:02x?} Logic {:02x?}", x.len(), y.len(), first + 36, &x[first.min(x.len())..(first + 12).min(x.len())], &y[first.min(y.len())..(first + 12).min(y.len())]);
        }
    }
    for (key, pl) in &o {
        if want.contains(key) || key.0 == "Song" {
            continue;
        }
        let sel = |v: &[u8]| -> Vec<u8> { let mut v = v.to_vec(); if key.0 == "EvSq" { for u in v.chunks_mut(16) { if u.len() == 16 { u[15] &= 0x7E } } } v };
        assert!(b.get(key).map(|x| sel(x)) == Some(sel(pl)), "{key:?} changed but Logic's edit doesn't touch it");
    }
    for key in b.keys() {
        assert!(o.contains_key(key) || want.contains(key), "{key:?} gone");
    }
}

/// The Song chunk (Logic rewrites stamps and window state in it on every save): at the given
/// chunk offsets (header included) ours as Logic's, everywhere else ours as the base's.
pub(crate) fn song(base: &[u8], logic: &[u8], ours: &[u8], fields: &[std::ops::Range<usize>]) {
    let key = k("Song", 0xFFFF_FFFF, 1);
    let (b, l, o) = (&keyed(base)[&key], &keyed(logic)[&key], &keyed(ours)[&key]);
    assert_eq!(o.len(), l.len(), "Song length");
    for i in 0..o.len() {
        let at = i + 36;
        if fields.iter().any(|r| r.contains(&at)) {
            assert_eq!(o[i], l[i], "Song @0x{at:x} as Logic's");
        } else if b.len() == o.len() {
            assert_eq!(o[i], b[i], "Song @0x{at:x} changed (Logic's edit doesn't set it)");
        }
    }
}

pub(crate) fn no_mask(_: &Key, _: &mut Vec<u8>) {}

/// Base and Logic's file, the edit applied to the base, saved.
pub(crate) fn edited(base: &str, after: &str, f: impl FnOnce(&mut Project)) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>, save::Saved)> {
    let (b, l) = (sample(base)?, sample(after)?);
    let mut p = project::read_project_data(&b).unwrap();
    f(&mut p);
    let s = save::save(&p, &b).unwrap();
    let ours = s.data.clone();
    if let Ok(dir) = std::env::var("R8_DUMP") {
        let _ = std::fs::write(format!("{dir}/{after}.pd"), &ours);
    }
    Some((b, l, ours, s))
}

pub(crate) const BASE: &str = "N4x-baseline-E04-resaved";

/// The keys of the chunks Logic changed (for a test's first look).
#[allow(dead_code)]
pub(crate) fn logic_changed(base: &[u8], logic: &[u8]) -> Vec<Key> {
    let (b, l) = (keyed(base), keyed(logic));
    l.iter().filter(|(k, v)| b.get(*k) != Some(*v)).map(|(k, _)| k.clone()).chain(b.keys().filter(|k| !l.contains_key(*k)).cloned()).collect()
}

fn inst1(p: &mut Project) -> &mut crate::Track {
    &mut p.tracks[0]
}

#[test]
fn n55_pan_minus_30() {
    let Some((b, l, o, _)) = edited(BASE, "N55-track-pan-minus30", |p| inst1(p).pan = -30.0 / 63.0) else { return };
    check(&b, &l, &o, &[k("AuCO", 0x240000, 8)], no_mask);
}

#[test]
fn n56_mute() {
    let Some((b, l, o, _)) = edited(BASE, "N56-track-mute-on", |p| inst1(p).mute = true) else { return };
    check(&b, &l, &o, &[k("AuCO", 0x240000, 8)], no_mask);
}

#[test]
fn n53_rename_lead() {
    let Some((b, l, o, _)) = edited(BASE, "N53-track-renamed-Lead", |p| inst1(p).name = "Lead".into()) else { return };
    check(&b, &l, &o, &[k("Envi", 0x580000, 1)], no_mask);
}

#[test]
fn n57_solo() {
    let Some((b, l, o, _)) = edited(BASE, "N57-track-solo-on", |p| inst1(p).solo = true) else { return };
    let want: Vec<Key> = logic_changed(&b, &l).into_iter().filter(|k| k.0 == "AuCO" || k.0 == "AuCn").collect();
    check(&b, &l, &o, &want, |k, pl| if k.0 == "AuCO" && pl.len() > 0x74 - 36 { pl[0x74 - 36] = 0 });
}

#[test]
fn n40_tempo_97() {
    let Some((b, l, o, _)) = edited(BASE, "N40-tempo-97", |p| { p.tempo = 97.0; p.tempo_map = vec![(0, 97.0)] }) else { return };
    check(&b, &l, &o, &[k("EvSq", 0, 2)], no_mask);
    song(&b, &l, &o, &[0x92..0x96, 0xEA..0xEE, 0xFC..0xFD, 0x3A6..0x3AA]);
}

/// Version-1 UUIDs (minted per save: bytes 6-7 = 11 F1) zeroed.
pub(crate) fn uuid_mask(pl: &mut [u8]) {
    let mut j = 0;
    while j + 16 <= pl.len() {
        if pl[j + 6] == 0x11 && pl[j + 7] == 0xF1 {
            pl[j..j + 16].fill(0);
            j += 16;
        } else {
            j += 1;
        }
    }
}

#[test]
fn n54_colour() {
    let Some((b, l, o, _)) = edited(BASE, "N54-track-colour", |p| inst1(p).extra.color = Some(0x4B)) else { return };
    check(&b, &l, &o, &[k("Envi", 0x580000, 1)], no_mask);
}

/// The base with its first track's regions (notes, starts, lengths) as Logic's file reads them.
fn regions_from(after: &str) -> impl FnOnce(&mut Project) {
    let l = project::read_project_data(&sample(after).unwrap_or_default()).ok();
    move |p: &mut Project| {
        if let Some(l) = l {
            for (r, lr) in p.tracks[0].regions.iter_mut().zip(&l.tracks[0].regions) {
                r.notes = lr.notes.clone();
                r.start = lr.start;
                r.length = lr.length;
            }
        }
    }
}

const NOTES: u32 = 0x1C_0000;

fn notes_test(after: &str) {
    let Some((b, l, o, _)) = edited(BASE, after, regions_from(after)) else { return };
    // (N51's Fixed Velocity transform also zeroes the note's byte 10, which Studio keeps)
    check(&b, &l, &o, &[k("EvSq", NOTES, 1)], |_, pl| if after.starts_with("N51") { pl[10] = 0 });
}

#[test]
fn n49_note_added() {
    notes_test("N49-note-added");
}

#[test]
fn n50_note_pitch() {
    notes_test("N50-note-plus-1-semitone");
}

#[test]
fn n51_note_velocity() {
    notes_test("N51-note-velocity-64");
}

#[test]
fn n52_note_length() {
    notes_test("N52-note-length-doubled");
}

#[test]
fn n47_region_moved() {
    let after = "N47-region-moved-plus-1-bar";
    let Some((b, l, o, _)) = edited(BASE, after, regions_from(after)) else { return };
    check(&b, &l, &o, &[k("EvSq", 0x40000, 2), k("MSeq", NOTES, 1)], edit_counter);
}

#[test]
fn n48_region_shortened() {
    let after = "N48-region-end-shortened";
    let Some((b, l, o, _)) = edited(BASE, after, regions_from(after)) else { return };
    check(&b, &l, &o, &[k("EvSq", 0x40000, 2), k("MSeq", NOTES, 1)], edit_counter);
}

/// Logic's per-region edit count (placement byte 13, MSeq @0xC3): Studio doesn't count edits.
pub(crate) fn edit_counter(k: &Key, pl: &mut Vec<u8>) {
    if k.0 == "EvSq" {
        for u in pl.chunks_mut(16) {
            if u.len() == 16 && u[0] == 0x20 {
                u[13] = 0;
            }
        }
    } else if k.0 == "MSeq" && pl.len() > 0xC3 - 36 {
        pl[0xC3 - 36] = 0;
    }
}

/// Logic's new regions in `after` (beyond the base's), made in the base as Studio makes them:
/// a split's second half a copy of the first (origin), a new empty region from nothing.
fn new_regions_from(after: &str, split: bool) -> impl FnOnce(&mut Project) {
    let l = project::read_project_data(&sample(after).unwrap_or_default()).ok();
    move |p: &mut Project| {
        let Some(l) = l else { return };
        let n = p.tracks[0].regions.len();
        for (r, lr) in p.tracks[0].regions.iter_mut().zip(&l.tracks[0].regions) {
            r.notes = lr.notes.clone();
            r.length = lr.length;
        }
        for lr in &l.tracks[0].regions[n..] {
            let mut r = lr.clone();
            r.origin = if split { p.tracks[0].regions[0].source } else { None };
            r.source = None;
            p.tracks[0].regions.push(r);
        }
    }
}

#[test]
fn n45_new_empty_region() {
    let after = "N45-new-empty-midi-region";
    let Some((b, l, o, _)) = edited(BASE, after, new_regions_from(after, false)) else { return };
    let want: Vec<Key> = logic_changed(&b, &l).into_iter().filter(|k| ["EvSq", "MSeq", "Trak"].contains(&k.0.as_str()) && k.1 == 0x200000 || *k == self::k("EvSq", 0x40000, 2)).collect();
    // (@0x152: four bytes Logic stamps a new region with)
    check(&b, &l, &o, &want, |k, pl| {
        edit_counter(k, pl);
        if k.0 == "MSeq" && pl.len() > 0x156 - 36 {
            pl[0x152 - 36..0x156 - 36].fill(0);
        }
    });
}

#[test]
fn n46_split() {
    let after = "N46-region-split";
    let Some((b, mut l, o, _)) = edited(BASE, after, new_regions_from(after, true)) else { return };
    // (Logic gave the right half 0x240000, 0x200000 having gone to an undo copy; Studio takes
    // the lowest free id, 0x200000: Logic's renumbered here to compare)
    let at: Vec<usize> = chunks::walk(&l).unwrap().iter().filter(|c| c.id == 0x240000 && (c.is("MSeq") || c.is("Trak") || c.is("EvSq"))).map(|c| c.start).collect();
    for s in at {
        l[s + 8..s + 12].copy_from_slice(&0x200000u32.to_le_bytes());
    }
    let pl = chunks::walk(&l).unwrap().iter().filter(|c| c.is("EvSq") && c.id == 0x40000).nth(1).map(|c| c.start + 36).unwrap();
    for u in (pl..pl + 176).step_by(16) {
        if l[u] == 0x24 && l[u + 7] == 0x88 {
            l[u] = 0x20;
        }
    }
    let want: Vec<Key> = logic_changed(&b, &l).into_iter().filter(|k| ["EvSq", "MSeq", "Trak"].contains(&k.0.as_str()) && (k.1 == 0x1C0000 || k.1 == 0x200000) || *k == self::k("EvSq", 0x40000, 2)).collect();
    // (the right half's MSeq @0x48 / @0x4C: 1680 and 2432 in Logic's, not decoded; Studio keeps
    // the left's)
    check(&b, &l, &o, &want, |k, pl| {
        edit_counter(k, pl);
        if k == &self::k("MSeq", 0x200000, 1) {
            pl[0x48 - 36..0x50 - 36].fill(0);
            if pl[0xF0 - 36] == 0x24 {
                pl[0xF0 - 36] = 0x20;
            }
        }
    });
}

/// Song bytes: wherever ours differs from the base, as Logic's.
pub(crate) fn song_loose(base: &[u8], logic: &[u8], ours: &[u8]) {
    let key = k("Song", 0xFFFF_FFFF, 1);
    let (b, l, o) = (&keyed(base)[&key], &keyed(logic)[&key], &keyed(ours)[&key]);
    if o.len() != b.len() {
        assert_eq!(o.len(), l.len(), "Song length");
        return;
    }
    for i in 0..o.len() {
        if o[i] != b[i] {
            assert_eq!(o[i], l.get(i).copied().unwrap_or(0), "Song @0x{:x} written, not as Logic's", i + 36);
        }
    }
}

/// The chunks Logic changed for an edit, less its per-save noise (plug-in units' state, the
/// strips' selection byte, the window title sequence, editor views in Envi, the Song).
pub(crate) fn edit_chunks(b: &[u8], l: &[u8]) -> Vec<Key> {
    logic_changed(b, l).into_iter().filter(|k| !["AuCU", "AuCO", "Envi", "Song", "AuCn"].contains(&k.0.as_str()) && *k != self::k("MSeq", 0x40000, 2)).collect()
}

fn global_test(base: &str, after: &str, f: impl Fn(&mut Project, &Project)) {
    global_test_in(base, after, f, |_| true)
}

fn global_test_in(base: &str, after: &str, f: impl Fn(&mut Project, &Project), keep: impl Fn(&Key) -> bool) {
    let Some(l) = sample(after) else { return };
    let lp = project::read_project_data(&l).unwrap();
    let Some((b, l, o, s)) = edited(base, after, |p| f(p, &lp)) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let want: Vec<Key> = edit_chunks(&b, &l).into_iter().filter(|k| keep(k)).collect();
    check(&b, &l, &o, &want, edit_counter);
    song_loose(&b, &l, &o);
}

#[test]
fn n41_tempo_change_bar5() {
    // (Logic also left an empty "Untitled" sequence 0x3C0000 behind: not part of the edit)
    global_test_in(BASE, "N41-tempo-change-bar5", |p, l| {
        p.tempo_map = l.tempo_map.clone();
        p.global.tempo_curves = l.global.tempo_curves.clone();
    }, |k| k.1 == 0);
}

#[test]
fn n42_signature_bar3() {
    // (Logic's N42 also emptied the top folder's list, its region gone: not part of the edit)
    global_test_in(BASE, "N42-signature-change-bar3", |p, l| p.global.signatures = l.global.signatures.clone(), |k| k.1 == 0);
}

#[test]
fn n43_marker_added() {
    global_test(BASE, "N43-marker-added-bar4", |p, l| p.markers = l.markers.clone());
}

#[test]
fn n44_marker_renamed() {
    global_test("N43-marker-added-bar4", "N44-marker-renamed-Chorus", |p, l| p.markers = l.markers.clone());
}


fn plugin_test(base: &str, after: &str, plugin: &str, slot_of: Option<usize>) {
    let Some(l) = sample(after) else { return };
    let lp = project::read_project_data(&l).unwrap();
    let Some((b, l, o, s)) = edited(base, after, |p| {
        for (t, lt) in p.tracks.iter_mut().zip(&lp.tracks) {
            for (u, lu) in t.plugins.iter_mut().zip(&lt.plugins) {
                if u.name == plugin && lu.name == plugin {
                    u.params = lu.params.clone();
                }
            }
        }
    }) else { return };
    let _ = slot_of;
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let (bk, lk) = (keyed(&b), keyed(&l));
    // the unit whose length changed (the edited one; the others only renew their UUIDs)
    let want: Vec<Key> = lk.iter().filter(|(k, v)| k.0 == "AuCU" && bk.get(*k).is_some_and(|x| x.len() != v.len())).map(|(k, _)| k.clone()).collect();
    assert_eq!(want.len(), 1, "{want:?}");
    check(&b, &l, &o, &want, |_, pl| uuid_mask(pl));
}

#[test]
fn n73_eq_gain_plus() {
    plugin_test(BASE, "N73-eq-band1-gain-plus6", "Channel EQ", None);
}

#[test]
fn n73b_eq_gain_minus() {
    plugin_test(BASE, "N73b-eq-band1-gain-minus6", "Channel EQ", None);
}

#[test]
fn n74_compressor_threshold() {
    plugin_test("N7x-baseline-E13-resaved", "N74-compressor-threshold-minus30", "Compressor", None);
}

#[test]
fn n75_chromaverb_wet() {
    plugin_test("N7x-baseline-E13-resaved", "N75-chromaverb-wet-30", "ChromaVerb", None);
}

#[test]
fn n71_input_2() {
    let Some((b, l, o, _)) = edited("N02-new-audio-track", "N71-audio-input-2", |p| p.tracks[1].extra.input = Some((1, 1))) else { return };
    check(&b, &l, &o, &[k("AuCO", 0x240000, 1)], no_mask);
}

const E09: &str = "N6x-baseline-E09-resaved";

/// N63: the style's text and the region's new name as Logic's (the regenerated notes and the
/// generator memento are Logic's own pattern, not written).
#[test]
fn n63_session_player_style() {
    let Some((b, l, o, s)) = edited(E09, "N63-session-player-style-changed", |p| {
        let t = p.tracks.iter_mut().find(|t| t.kind == crate::TrackKind::Drummer).unwrap();
        assert_eq!(t.extra.drummer_style.as_deref(), Some("Acoustic Drummer - Pop Rock"));
        t.extra.drummer_style = Some("Acoustic Drummer - Retro Rock".into());
        t.regions[0].name = "Drummer - Retro Rock".into();
    }) else { return };
    assert!(s.left_out.is_empty(), "{:?}", s.left_out);
    let (lk, ok) = (keyed(&l), keyed(&o));
    let g = k("GenM", 0, 1);
    assert_eq!(ok[&g], lk[&g]);
    let m = k("MSeq", 0x280000, 1);
    assert_eq!(crate::chunks::short_string(&ok[&m], 16), crate::chunks::short_string(&lk[&m], 16));
    let _ = b;
}

/// N65: the region's staff style Treble -> Bass (Styl 0x2C) as Logic's; the rest of what Logic
/// changed is the Score editor having been opened (its view state), not written.
#[test]
fn n65_staff_style_bass() {
    let Some(l) = sample("N65-score-staff-style-bass") else { return };
    let live: Vec<_> = crate::chunks::walk(&l).unwrap();
    let refs: Vec<&crate::chunks::Chunk> = live.iter().collect();
    let bass = crate::morewrites::staff_styles(&refs).into_iter().find(|s| s.1 == "Bass").unwrap().0;
    assert_eq!(bass, 0x2C);
    let Some((b, l, o, _)) = edited(BASE, "N65-score-staff-style-bass", |p| p.tracks[0].regions[0].ext.staff_style = Some(bass)) else { return };
    let key = k("MSeq", NOTES, 1);
    let (ok, lk) = (keyed(&o), keyed(&l));
    assert_eq!(&ok[&key][0x8E - 36..0x92 - 36], &lk[&key][0x8E - 36..0x92 - 36]);
    check(&b, &l, &o, &[key.clone()], |_, pl| {
        // (Logic's score-open state and edit count in the same MSeq)
        for at in [0xBE, 0xBF, 0xC0, 0xC3, 0x141] {
            pl[at - 36] = 0;
        }
    });
    assert_eq!(project::read_project_data(&o).unwrap().tracks[0].regions[0].ext.staff_style, Some(0x2C));
}

/// N66: a Score text "Hello" on the region as Logic's 0x70 record.
#[test]
fn n66_score_text() {
    let Some(l) = sample("N66-score-text-added") else { return };
    let lp = project::read_project_data(&l).unwrap();
    assert_eq!(lp.tracks[0].regions[0].ext.score_texts.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["Hello"]);
    let texts = lp.tracks[0].regions[0].ext.score_texts.clone();
    let Some((b, l, o, _)) = edited(BASE, "N66-score-text-added", |p| p.tracks[0].regions[0].ext.score_texts = texts) else { return };
    check(&b, &l, &o, &[k("EvSq", NOTES, 1)], no_mask);
}
