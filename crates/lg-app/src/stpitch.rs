//! Chords and pitch in the Step Sequencer (Logic Pro 13): the menu bar's Pitch button opens the
//! Pitch Source, Key and Scale pop-ups. Pitch Source Off plays the pattern in its own key and
//! scale; Key Signature follows the project's key signature (the rows move with each key
//! change); Chord Track (and Region Chords) follow chords: the note rows become chord-degree
//! rows (Root, 2nd, 3rd … 7th), which play the matching tone of the chord under the playhead
//! (Root, 3rd and 5th play G-B-D over G major and E-G-B over E minor), and the Add Row pop-up
//! gets a Chord Degrees submenu. Drum Machine Designer kits have no Pitch button (their key
//! and scale are in the Step Sequencer inspector).
//!
//! Studio's regions carry no chords of their own, so Region Chords follows the Chord track too.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use lg_players::chords::{chord_at, Chord, ChordAt};

use crate::app::App;
use crate::stepinsp::{project_key, set_key, KEYS, SCALES};
use crate::stepseq::{Row, StepPattern};

pub const SOURCES: [&str; 4] = ["Off", "Key Signature", "Region Chords", "Chord Track"];
pub const DEGREES: [&str; 7] = ["Root", "2nd", "3rd", "4th", "5th", "6th", "7th"];

/// Whether the pattern follows chords (its note rows are chord degrees).
pub fn follows_chords(p: &StepPattern) -> bool {
    matches!(p.opts.pitch_source, 2 | 3)
}

/// The pattern's key: its own, else the project's.
pub fn key_of(p: &StepPattern, project: &str) -> (u8, usize) {
    p.opts.key.unwrap_or_else(|| project_key(project))
}

/// Semitones above the chord root for a degree (0 Root … 6 7th): the chord's own third, fifth
/// and seventh; the others from its major or minor scale.
pub fn degree_interval(d: u8, c: &Chord) -> i32 {
    let minor = c.is_minor();
    (match d {
        0 => 0,
        1 => 2,
        2 => c.third(),
        3 => 5,
        4 => c.fifth(),
        5 => if minor { 8 } else { 9 },
        _ => c.seventh().unwrap_or(if minor { 10 } else { 11 }),
    }) as i32
}

/// The note a degree has in a key (the row's pitch while it is a degree row), in the octave
/// whose key root is `oct_root`.
fn degree_pitch(d: u8, oct_root: i32, scale: usize) -> i32 {
    let s = SCALES.get(scale).map_or(&[0u8, 2, 4, 5, 7, 9, 11][..], |s| s.1);
    oct_root + *s.get(d as usize).unwrap_or(&s[s.len() - 1]) as i32
}

/// The key root below or at a degree row's pitch.
fn octave_root(row: &Row, d: u8, root: u8, scale: usize) -> i32 {
    let s = SCALES.get(scale).map_or(&[0u8, 2, 4, 5, 7, 9, 11][..], |s| s.1);
    let _ = root;
    row.pitch as i32 - *s.get(d as usize).unwrap_or(&0) as i32
}

/// Names the degree rows: the degree, with "+1", "+2" … above the lowest octave used.
pub fn name_degrees(p: &mut StepPattern, project: &str) {
    let (root, scale) = key_of(p, project);
    let lowest = p.rows.iter().filter_map(|r| r.degree.map(|d| octave_root(r, d, root, scale).div_euclid(12))).min().unwrap_or(0);
    for r in p.rows.iter_mut() {
        if let Some(d) = r.degree {
            let o = octave_root(r, d, root, scale).div_euclid(12) - lowest;
            r.name = if o > 0 { format!("{} +{o}", DEGREES[d as usize]) } else { DEGREES[d as usize].to_string() };
        }
    }
}

/// A new chord-degree row: degree `d` in the octave of the key root `oct_root`.
pub fn degree_row(d: u8, oct_root: i32, scale: usize) -> Row {
    let mut r = Row::new(DEGREES[d as usize % 7], degree_pitch(d, oct_root, scale).clamp(0, 127) as u8);
    r.degree = Some(d.min(6));
    r
}

/// Sets the pitch source: following chords turns the note rows in the pattern's scale into
/// chord-degree rows; leaving them turns degree rows back into note rows.
pub fn set_source(p: &mut StepPattern, src: u8, project: &str) {
    let was = follows_chords(p);
    p.opts.pitch_source = src.min(3);
    let (root, scale) = key_of(p, project);
    let now = follows_chords(p);
    if now && !was {
        let s = SCALES.get(scale).map_or(&[0u8, 2, 4, 5, 7, 9, 11][..], |s| s.1);
        for r in p.rows.iter_mut().filter(|r| r.degree.is_none()) {
            let pc = (r.pitch as i32 - root as i32).rem_euclid(12) as u8;
            if let Some(d) = s.iter().position(|&x| x == pc).filter(|&d| d < 7) {
                r.degree = Some(d as u8);
            }
        }
        name_degrees(p, project);
    } else if was && !now {
        for r in p.rows.iter_mut() {
            if r.degree.take().is_some() {
                r.name = crate::app::note_name(r.pitch);
            }
        }
    }
}

/// What the rows play at each position: the chords (song ticks), key shifts and where the
/// pattern region starts.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    pub start: u32,
    pub chords: Vec<ChordAt>,
    /// (song tick, semitones from the pattern's key to the key signature there).
    pub shifts: Vec<(u32, i32)>,
}

/// The context for a pattern region at `start`, `len` ticks long.
pub fn context(app: &App, p: &StepPattern, start: u32, len: u32) -> Ctx {
    let mut c = Ctx { start, ..Default::default() };
    let Some(pr) = app.project.as_ref() else { return c };
    match p.opts.pitch_source {
        1 => {
            let (root, _) = key_of(p, &pr.key);
            let bar = app.bar_ticks().max(1);
            let map = lg_core::timeline::Map::of(pr);
            let (b0, b1) = (map.bar_of(start).0, map.bar_of(start + len).0);
            let mut last = None;
            for b in b0..=b1 {
                let to = project_key(&lg_core::timeline::key_at(pr, b)).0;
                let sh = lg_core::timeline::shift_between(root as i8, to as i8) as i32;
                if last != Some(sh) {
                    // (the bar's downbeat, from the first bar's)
                    c.shifts.push((start / bar * bar + (b - b0) * bar, sh));
                    last = Some(sh);
                }
            }
        }
        2 | 3 => c.chords = crate::players::chords(app, start + len),
        _ => {}
    }
    c
}

/// `context` for the pattern region (t, r): a pattern following Region Chords plays over the
/// region's own chords when it has them (a pattern loop's), else the Chord track's.
pub fn context_for(app: &App, p: &StepPattern, t: usize, r: usize, start: u32, len: u32) -> Ctx {
    if p.opts.pitch_source == 2 && app.spx.region_chords.get(&(t, r)).is_some_and(|c| c.0 && !c.1.trim().is_empty()) {
        return Ctx { start, chords: crate::spx::region_chords(app, t, r), shifts: Vec::new() };
    }
    context(app, p, start, len)
}

/// The pitch a row plays at `at` ticks into the pattern (before the step's Note and Octave).
pub fn base_pitch(p: &StepPattern, row: &Row, at: u32, c: &Ctx, project: &str) -> i32 {
    let song = c.start + at;
    match (row.degree, p.opts.pitch_source) {
        (Some(d), 2 | 3) => {
            let (root, scale) = key_of(p, project);
            let Some(ch) = chord_at(&c.chords, song) else { return row.pitch as i32 };
            let k = octave_root(row, d, root, scale);
            k + (ch.root as i32 - root as i32).rem_euclid(12) + degree_interval(d, &ch)
        }
        (_, 1) => row.pitch as i32 + c.shifts.iter().rev().find(|s| s.0 <= song).or(c.shifts.first()).map_or(0, |s| s.1),
        _ => row.pitch as i32,
    }
}

/// The menu bar's Pitch pop-up: Pitch Source, Key and Scale. Returns the undo name of a change.
pub fn popup(ui: &mut egui::Ui, p: &mut StepPattern, project: &str) -> Option<&'static str> {
    let mut changed = None;
    ui.set_min_width(240.0);
    egui::Grid::new("ss-pitch").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
        ui.label("Pitch Source:");
        let cur = p.opts.pitch_source.min(3) as usize;
        egui::ComboBox::from_id_salt("ss-psrc").selected_text(SOURCES[cur]).width(140.0).show_ui(ui, |ui| {
            for (i, s) in SOURCES.iter().enumerate() {
                if ui.selectable_label(i == cur, *s).clicked() && i != cur {
                    set_source(p, i as u8, project);
                    changed = Some("Pitch Source");
                }
            }
        });
        ui.end_row();
        // Key and Scale: the pattern's own (Pitch Source Off); the others follow the project
        let own = p.opts.pitch_source == 0;
        let k = key_of(p, project);
        ui.add_enabled_ui(own, |ui| ui.label("Key:"));
        ui.add_enabled_ui(own, |ui| {
            egui::ComboBox::from_id_salt("ss-pkey").selected_text(KEYS[k.0 as usize % 12]).width(140.0).show_ui(ui, |ui| {
                for (i, n) in KEYS.iter().enumerate() {
                    if ui.selectable_label(i == k.0 as usize, *n).clicked() && i != k.0 as usize {
                        set_key(p, k, (i as u8, k.1));
                        changed = Some("Pattern Key");
                    }
                }
            });
        });
        ui.end_row();
        ui.add_enabled_ui(own, |ui| ui.label("Scale:"));
        ui.add_enabled_ui(own, |ui| {
            egui::ComboBox::from_id_salt("ss-pscale").selected_text(SCALES.get(k.1).map_or("", |s| s.0)).width(140.0).show_ui(ui, |ui| {
                for (i, s) in SCALES.iter().enumerate() {
                    if ui.selectable_label(i == k.1, s.0).clicked() && i != k.1 {
                        set_key(p, k, (k.0, i));
                        changed = Some("Pattern Scale");
                    }
                }
            });
        });
        ui.end_row();
    });
    changed
}

/// The Add Row pop-up's Chord Degrees submenu (while following chords): by octave, the seven
/// degrees. Returns the new row.
pub fn add_menu(ui: &mut egui::Ui, p: &StepPattern, project: &str) -> Option<Row> {
    let (root, scale) = key_of(p, project);
    let mut out = None;
    ui.add_enabled_ui(follows_chords(p), |ui| {
        ui.menu_button_fit("Chord Degrees", |ui| {
            for oct in 1..=6i32 {
                let k = oct * 12 + root as i32;
                ui.menu_button_fit(format!("Octave {}", crate::app::note_name(k.clamp(0, 127) as u8)), |ui| {
                    for d in 0..7u8 {
                        if ui.button(DEGREES[d as usize]).clicked() {
                            out = Some(degree_row(d, k, scale));
                            ui.close();
                        }
                    }
                });
            }
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_of(chords: &[(u32, &str)]) -> Ctx {
        Ctx { start: 0, chords: chords.iter().map(|(p, c)| ChordAt::new(*p, Chord::parse(c).unwrap())).collect(), shifts: Vec::new() }
    }

    #[test]
    fn degrees_follow_the_chord() {
        let mut p = StepPattern::with_rows(vec![(55, "G2".into())]);
        p.rows.clear();
        for d in [0u8, 2, 4] {
            p.rows.push(degree_row(d, 48, 0));
        }
        p.opts.pitch_source = 3;
        let c = ctx_of(&[(0, "G"), (3840, "Em")]);
        let at = |t: u32| p.rows.iter().map(|r| base_pitch(&p, r, t, &c, "C major")).collect::<Vec<_>>();
        // G-B-D over G major, E-G-B over E minor
        assert_eq!(at(0), [55, 59, 62]);
        assert_eq!(at(3840), [52, 55, 59]);
    }

    #[test]
    fn following_chords_makes_degree_rows_and_back() {
        let mut p = StepPattern::melodic();
        set_source(&mut p, 3, "C major");
        assert!(p.rows.iter().all(|r| r.degree.is_some()));
        assert_eq!(p.rows.last().unwrap().name, "Root");
        assert_eq!(p.rows[0].name, "Root +1");
        set_source(&mut p, 0, "C major");
        assert!(p.rows.iter().all(|r| r.degree.is_none()));
        assert_eq!(p.rows.last().unwrap().name, crate::app::note_name(p.rows.last().unwrap().pitch));
    }

    #[test]
    fn key_signature_shifts_rows() {
        let mut p = StepPattern::melodic();
        p.opts.pitch_source = 1;
        let c = Ctx { start: 0, chords: Vec::new(), shifts: vec![(0, 0), (3840, 2)] };
        let r = &p.rows[0];
        assert_eq!(base_pitch(&p, r, 0, &c, "C major"), r.pitch as i32);
        assert_eq!(base_pitch(&p, r, 3840, &c, "C major"), r.pitch as i32 + 2);
    }
}
