//! What a time or key signature carries besides its numbers (Logic's Time Signature and Key
//! Signature dialogs): Beat Grouping (which beats beam together), Print Composite Signature
//! (the grouping shown in the score, "2+2+3 / 8"), Hide Signature (not printed, dimmed in the
//! Score Editor), and for key signatures Disable bb, x (no double flats or sharps: a key
//! needing them is written as its enharmonic twin).
//!
//! Stored in `Global::time_opts` / `Global::key_opts` by bar (0 = the project's first one) so
//! they follow the signature they were set on; kept in the Studio sidecar (`extras_*`).

use crate::project::Project;

/// Options of the time signature that starts at `bar`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeOpt {
    pub bar: u32,
    /// Beats (of the note value) per group; empty: the signature's default.
    pub grouping: Vec<u8>,
    pub composite: bool,
    pub hidden: bool,
}

/// Options of the key signature that starts at `bar`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyOpt {
    pub bar: u32,
    /// Disable bb, x deselected: double flats and sharps are allowed in this key's signature.
    pub allow_double: bool,
}

/// Logic's default grouping of a time signature: 4/4 beams in two halves, 6/8 and 12/8 and 9/8
/// in threes, 7 as 2+2+3, 5 as 3+2, the rest beat by beat.
pub fn default_grouping(sig: (u8, u8)) -> Vec<u8> {
    let (n, d) = (sig.0.max(1), sig.1.max(1));
    match (n, d) {
        (4, _) => vec![2, 2],
        (5, _) => vec![3, 2],
        (7, _) => vec![2, 2, 3],
        (_, 8) | (_, 16) if n % 3 == 0 && n > 3 => vec![3; (n / 3) as usize],
        _ => vec![1; n as usize],
    }
}

/// The beats (of the note value, from the bar's start) where a grouping's groups begin, after
/// the first: [2, 2, 3] → [2, 4].
pub fn group_starts(g: &[u8]) -> Vec<u32> {
    let mut at = 0u32;
    let mut v = Vec::new();
    for &x in g.iter().take(g.len().saturating_sub(1)) {
        at += x as u32;
        v.push(at);
    }
    v
}

/// The beat groupings set by hand (composite meters: Beat Grouping in the time signature
/// dialog), by the bar their signature starts at: what the metronome's Group click follows.
pub fn click_groups(p: &Project) -> Vec<(u32, Vec<u8>)> {
    let mut v: Vec<(u32, Vec<u8>)> = p.global.time_opts.iter().filter(|o| !o.grouping.is_empty()).map(|o| (o.bar, o.grouping.clone())).collect();
    v.sort_by_key(|x| x.0);
    v
}

/// Whether beat `beat` of a bar (signature starting at bar `sig_bar`) starts a group of a
/// hand-set grouping; None when that signature has none (the metre's own rule applies).
pub fn group_line(groups: &[(u32, Vec<u8>)], sig_bar: u32, beat: u32) -> Option<bool> {
    let g = &groups.iter().find(|x| x.0 == sig_bar)?.1;
    Some(group_starts(g).contains(&beat))
}

/// "2+2+3" → [2, 2, 3] (any non-digit separates; zeros dropped).
pub fn parse_grouping(text: &str) -> Vec<u8> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|w| w.parse::<u8>().ok()).filter(|&g| g > 0).collect()
}

pub fn grouping_text(g: &[u8]) -> String {
    g.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("+")
}

/// The bar where the time signature in force at `bar` starts (0: the project's first).
pub fn sig_bar_at(p: &Project, bar: u32) -> u32 {
    p.global.signatures.iter().rev().find(|s| s.0 <= bar && s.0 > 0).map_or(0, |s| s.0)
}

/// The options stored for the signature at exactly `bar`.
pub fn time_opt(p: &Project, bar: u32) -> Option<&TimeOpt> {
    p.global.time_opts.iter().find(|o| o.bar == bar)
}

/// The grouping in force at `bar` (a stored one whose sum matches the signature's numerator,
/// else the default).
pub fn grouping_at(p: &Project, bar: u32) -> Vec<u8> {
    let sb = sig_bar_at(p, bar);
    let sig = crate::timeline::Map::of(p).sig_of_bar(bar);
    match time_opt(p, sb) {
        Some(o) if !o.grouping.is_empty() && o.grouping.iter().map(|&x| x as u32).sum::<u32>() == sig.0 as u32 => o.grouping.clone(),
        _ => default_grouping(sig),
    }
}

/// Stores the dialog's options for the signature at `bar`; all-default options are dropped.
pub fn set_time_opt(p: &mut Project, bar: u32, grouping: Vec<u8>, composite: bool, hidden: bool) {
    p.global.time_opts.retain(|o| o.bar != bar);
    let sig = crate::timeline::Map::of(p).sig_of_bar(bar);
    let grouping = if grouping == default_grouping(sig) || grouping.iter().map(|&x| x as u32).sum::<u32>() != sig.0 as u32 { Vec::new() } else { grouping };
    if !grouping.is_empty() || composite || hidden {
        p.global.time_opts.push(TimeOpt { bar, grouping, composite, hidden });
        p.global.time_opts.sort_by_key(|o| o.bar);
    }
}

/// The signature's options move along with it (Signature track drag).
pub fn move_time_opt(p: &mut Project, from: u32, to: u32) {
    for o in p.global.time_opts.iter_mut().filter(|o| o.bar == from) {
        o.bar = to;
    }
}

pub fn remove_time_opt(p: &mut Project, bar: u32) {
    p.global.time_opts.retain(|o| o.bar != bar);
}

/// Hide Signature: the signature at `bar` is not printed.
pub fn hidden_at(p: &Project, bar: u32) -> bool {
    time_opt(p, sig_bar_at(p, bar)).is_some_and(|o| o.hidden)
}

/// Print Composite Signature text for the signature at `bar` ("2+2+3" over the note value),
/// or None when it isn't on.
pub fn composite_at(p: &Project, bar: u32) -> Option<(String, u8)> {
    let sb = sig_bar_at(p, bar);
    time_opt(p, sb).filter(|o| o.composite)?;
    Some((grouping_text(&grouping_at(p, bar)), crate::timeline::Map::of(p).sig_of_bar(bar).1))
}

// ---- key signatures --------------------------------------------------------------------------

/// Sharps (positive) or flats (negative) of a key name, unbounded: "G# major" is 8.
pub fn fifths_of(name: &str) -> Option<i32> {
    let mut c = name.trim().chars();
    let base = match c.next()?.to_ascii_uppercase() {
        'C' => 0,
        'G' => 1,
        'D' => 2,
        'A' => 3,
        'E' => 4,
        'B' => 5,
        'F' => -1,
        _ => return None,
    };
    let rest: String = c.collect();
    let acc = match rest.chars().next() {
        Some('#') | Some('♯') => 7,
        Some('b') | Some('♭') => -7,
        _ => 0,
    };
    Some(base + acc - if rest.to_ascii_lowercase().contains("min") { 3 } else { 0 })
}

/// A key name for `fifths` (−7..=7), in Studio's spelling ("Db major", "G# minor").
pub fn name_of(fifths: i32, minor: bool) -> String {
    const MAJ: [&str; 15] = ["Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#"];
    const MIN: [&str; 15] = ["Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#"];
    let k = (fifths.clamp(-7, 7) + 7) as usize;
    format!("{} {}", if minor { MIN[k] } else { MAJ[k] }, if minor { "minor" } else { "major" })
}

/// Whether the key's signature needs double flats or sharps (more than seven of either).
pub fn needs_double(name: &str) -> bool {
    fifths_of(name).is_some_and(|f| f.abs() > 7)
}

/// With Disable bb, x on: a key needing double accidentals becomes its enharmonic twin
/// (G# major → Ab major); other keys stay.
pub fn disable_double(name: &str) -> String {
    let Some(f) = fifths_of(name) else { return name.to_string() };
    if f.abs() <= 7 {
        return name.to_string();
    }
    let minor = name.to_ascii_lowercase().contains("min");
    name_of(if f > 0 { f - 12 } else { f + 12 }, minor)
}

pub fn key_opt(p: &Project, bar: u32) -> Option<&KeyOpt> {
    p.global.key_opts.iter().find(|o| o.bar == bar)
}

/// The key as the signature shows it: Disable bb, x (the default) writes the twin; with it
/// off the key stays as named.
pub fn shown_key(p: &Project, bar: u32, name: &str) -> String {
    if key_opt(p, bar).is_some_and(|o| o.allow_double) { name.to_string() } else { disable_double(name) }
}

pub fn set_key_opt(p: &mut Project, bar: u32, allow_double: bool) {
    p.global.key_opts.retain(|o| o.bar != bar);
    if allow_double {
        p.global.key_opts.push(KeyOpt { bar, allow_double });
        p.global.key_opts.sort_by_key(|o| o.bar);
    }
}

/// The semitones the music moves when the key changes from `old` to `new` (the nearer way,
/// −6..=5): what Transpose Chords applies to the chords from the change on.
pub fn change_shift(old: &str, new: &str) -> i8 {
    match (crate::timeline::root_of(old), crate::timeline::root_of(new)) {
        (Some(a), Some(b)) => crate::timeline::shift_between(a, b),
        _ => 0,
    }
}

// ---- the sidecar -----------------------------------------------------------------------------

pub fn extras_text(p: &Project) -> String {
    let mut out = String::new();
    for o in &p.global.time_opts {
        out += &format!("topt\t{}\t{}\t{}\t{}\n", o.bar, grouping_text(&o.grouping), o.composite as u8, o.hidden as u8);
    }
    if p.global.legacy_pitch {
        out += "legacy\t1\n";
    }
    for o in &p.global.key_opts {
        out += &format!("kopt\t{}\t{}\n", o.bar, o.allow_double as u8);
    }
    out
}

pub fn apply_extras(p: &mut Project, line: &str) -> bool {
    let w: Vec<&str> = line.split('\t').collect();
    match w.as_slice() {
        ["topt", b, g, c, h] => {
            if let Ok(bar) = b.parse() {
                p.global.time_opts.push(TimeOpt { bar, grouping: parse_grouping(g), composite: *c == "1", hidden: *h == "1" });
            }
            true
        }
        ["legacy", v] => {
            p.global.legacy_pitch = *v == "1";
            true
        }
        ["kopt", b, a] => {
            if let Ok(bar) = b.parse() {
                p.global.key_opts.push(KeyOpt { bar, allow_double: *a == "1" });
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn composite_meter_click_groups() {
        use super::*;
        assert_eq!(group_starts(&[2, 2, 3]), vec![2, 4]);
        let groups = vec![(4, vec![3, 2, 2])];
        assert_eq!(group_line(&groups, 4, 3), Some(true));
        assert_eq!(group_line(&groups, 4, 2), Some(false));
        assert_eq!(group_line(&groups, 0, 3), None);
    }

    use super::*;

    fn proj() -> Project {
        Project { tempo: 120.0, signature: (4, 4), key: "C major".into(), tempo_map: vec![(0, 120.0)], ..Default::default() }
    }

    #[test]
    fn grouping_defaults_and_storage() {
        assert_eq!(default_grouping((4, 4)), vec![2, 2]);
        assert_eq!(default_grouping((7, 8)), vec![2, 2, 3]);
        assert_eq!(default_grouping((6, 8)), vec![3, 3]);
        assert_eq!(parse_grouping("2 + 3"), vec![2, 3]);
        let mut p = proj();
        set_time_opt(&mut p, 0, vec![1, 1, 1, 1], false, false);
        assert_eq!(grouping_at(&p, 3), vec![1, 1, 1, 1]);
        // the default is not stored; a sum that doesn't fit the numerator is ignored
        set_time_opt(&mut p, 0, vec![2, 2], false, false);
        assert!(p.global.time_opts.is_empty());
        set_time_opt(&mut p, 0, vec![3, 3], false, false);
        assert_eq!(grouping_at(&p, 0), vec![2, 2]);
    }

    #[test]
    fn composite_hidden_follow_their_signature() {
        let mut p = proj();
        crate::timeline::set_signature(&mut p, 4, (7, 8));
        set_time_opt(&mut p, 4, vec![3, 2, 2], true, true);
        assert_eq!(composite_at(&p, 2), None);
        assert_eq!(composite_at(&p, 6), Some(("3+2+2".into(), 8)));
        assert!(hidden_at(&p, 9) && !hidden_at(&p, 1));
        crate::timeline::move_signature(&mut p, 4, 6);
        assert!(hidden_at(&p, 6) && !hidden_at(&p, 5));
        let text = extras_text(&p);
        let mut q = proj();
        for l in text.lines() {
            assert!(apply_extras(&mut q, l));
        }
        assert_eq!(q.global.time_opts, p.global.time_opts);
    }

    #[test]
    fn double_accidentals() {
        assert_eq!(fifths_of("G# major"), Some(8));
        assert_eq!(fifths_of("Db major"), Some(-5));
        assert_eq!(fifths_of("D# minor"), Some(6));
        assert!(needs_double("G# major") && needs_double("D# major") && !needs_double("F# major"));
        assert_eq!(disable_double("G# major"), "Ab major");
        assert_eq!(disable_double("A# minor"), "A# minor");
        assert_eq!(disable_double("D# major"), "Eb major");
        let mut p = proj();
        assert_eq!(shown_key(&p, 4, "G# major"), "Ab major");
        set_key_opt(&mut p, 4, true);
        assert_eq!(shown_key(&p, 4, "G# major"), "G# major");
        assert_eq!(change_shift("C major", "D major"), 2);
        assert_eq!(change_shift("C major", "G major"), -5);
    }
}
