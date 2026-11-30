//! What the Time Signature and Key Signature dialogs offer besides their numbers: Print
//! Composite Signature and Hide Signature, and for a key change Transpose Chords (Chord Track,
//! Region Chords) and Disable bb, x (core: lg-core/src/sigopts.rs). Also the Score's use of the
//! signature map (a signature change starts its own engraving segment with its own beat
//! grouping) and the Score header's composite / hidden time signature.

use crate::app::App;
use lg_core::sigopts;
use lg_core::timeline::{self, Map};
use lg_core::Project;

pub const COMMANDS: &[&str] = &[];

/// The extra choices of a signature dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub composite: bool,
    pub hidden: bool,
    /// Key Signature dialog: Transpose Chords ▸ Chord Track / Region Chords (both on by default).
    pub chord_track: bool,
    pub region_chords: bool,
    /// Disable bb, x (on by default).
    pub disable_bbx: bool,
}

impl Default for Extra {
    fn default() -> Self {
        Extra { composite: false, hidden: false, chord_track: true, region_chords: true, disable_bbx: true }
    }
}

impl Extra {
    /// The options already stored for the signature at `bar` (a new one: the defaults).
    pub fn of(p: Option<&Project>, bar: u32, key: bool) -> Extra {
        let mut x = Extra::default();
        let Some(p) = p else { return x };
        if key {
            x.disable_bbx = !sigopts::key_opt(p, bar).is_some_and(|o| o.allow_double);
        } else if let Some(o) = sigopts::time_opt(p, bar) {
            x.composite = o.composite;
            x.hidden = o.hidden;
        }
        x
    }

    /// The dialog's extra rows (below the usual fields).
    pub fn rows(&mut self, ui: &mut egui::Ui, key: bool) {
        let label = |ui: &mut egui::Ui, t: &str| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(t));
        };
        if key {
            label(ui, "Transpose Chords:");
            ui.vertical(|ui| {
                ui.checkbox(&mut self.chord_track, "Chord Track");
                ui.checkbox(&mut self.region_chords, "Region Chords");
            });
            ui.end_row();
            label(ui, "");
            ui.checkbox(&mut self.disable_bbx, "Disable bb, x");
            ui.end_row();
        } else {
            label(ui, "");
            ui.checkbox(&mut self.composite, "Print Composite Signature");
            ui.end_row();
            label(ui, "");
            ui.checkbox(&mut self.hidden, "Hide Signature");
            ui.end_row();
        }
    }
}

/// The Beat Grouping text the dialog starts with: the signature's grouping at `bar`.
pub fn grouping_text_for(p: Option<&Project>, bar: u32) -> String {
    p.map_or_else(String::new, |p| sigopts::grouping_text(&sigopts::grouping_at(p, bar)))
}

/// OK in the Time Signature dialog: the signature with its Beat Grouping, composite and hidden.
pub fn set_time(p: &mut Project, bar: u32, sig: (u8, u8), grouping: &str, x: &Extra) {
    timeline::set_signature(p, bar, sig);
    sigopts::set_time_opt(p, bar, sigopts::parse_grouping(grouping), x.composite, x.hidden);
}

/// What a key change moved: the semitones, from which tick to which, the chords on the Chord
/// track changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyMove {
    pub shift: i8,
    pub from: u32,
    pub to: u32,
    pub chords: usize,
}

/// OK in the Key Signature dialog: the key at `bar` (Disable bb, x applied), and unless it is the
/// project's first key, the Chord track's chords from there to the next key change moved by the
/// change (Transpose Chords ▸ Chord Track).
pub fn set_key(p: &mut Project, bar: u32, key: &str, x: &Extra) -> KeyMove {
    let old = if bar == 0 { p.key.clone() } else { timeline::key_at(p, bar - 1) };
    let key = if x.disable_bbx { sigopts::disable_double(key) } else { key.to_string() };
    sigopts::set_key_opt(p, bar, !x.disable_bbx);
    timeline::set_key(p, bar, &key);
    if bar == 0 {
        return KeyMove::default();
    }
    let shift = sigopts::change_shift(&old, &key);
    let m = Map::of(p);
    let from = m.bar_start(bar);
    let to = p.global.keys.iter().find(|k| k.0 > bar).map_or(u32::MAX, |k| m.bar_start(k.0));
    let mut mv = KeyMove { shift, from, to, chords: 0 };
    if shift != 0 && x.chord_track {
        for c in p.global.chords.iter_mut().filter(|c| c.0 >= from && c.0 < to) {
            c.2 = crate::keyextra::transpose_chords(&c.2, shift as i32);
            mv.chords += 1;
        }
    }
    mv
}

/// Transpose Chords ▸ Region Chords: Session Player and pattern regions starting in the moved
/// span have their region chords moved by the key change.
pub fn transpose_region_chords(app: &mut App, mv: KeyMove) -> usize {
    if mv.shift == 0 {
        return 0;
    }
    let Some(p) = app.project.as_ref() else { return 0 };
    let hit: Vec<(usize, usize)> = app.spx.region_chords.keys().copied().filter(|&(t, r)| p.tracks.get(t).and_then(|t| t.regions.get(r)).is_some_and(|rg| rg.start >= mv.from && rg.start < mv.to)).collect();
    for k in &hit {
        if let Some(e) = app.spx.region_chords.get_mut(k) {
            e.1 = crate::keyextra::transpose_chords(&e.1, mv.shift as i32);
        }
    }
    hit.len()
}

/// The key to write, and whether the Disable bb, x choice was needed.
pub fn key_shown(p: &Project, bar: u32) -> String {
    sigopts::shown_key(p, bar, &timeline::key_at(p, bar))
}

// ---- the control bar's LCD -------------------------------------------------------------------

/// The signature and key the LCD shows: those in force at the playhead.
pub fn lcd_values(app: &App) -> ((u8, u8), String) {
    let Some(p) = app.project.as_ref() else { return ((4, 4), "C major".to_string()) };
    let m = Map::of(p);
    let (bar, _, sig) = m.bar_of(app.position().max(0.0) as u32);
    (sig, timeline::key_at(p, bar))
}

/// The LCD's time signature pop-up: changes the last time signature left of the playhead.
pub fn lcd_set_signature(app: &mut App, sig: (u8, u8)) {
    let at = app.position().max(0.0) as u32;
    if let Some(p) = app.project.as_mut() {
        let bar = Map::of(p).bar_of(at).0;
        timeline::set_signature(p, sigopts::sig_bar_at(p, bar), sig);
    }
}

/// The LCD's key pop-up: with key changes in the project it adds a key change at the playhead
/// (the chords after it transposed as in the Key Signature dialog); else it sets the project key.
pub fn lcd_set_key(app: &mut App, key: &str) {
    let at = app.position().max(0.0) as u32;
    let mut mv = None;
    if let Some(p) = app.project.as_mut() {
        let bar = if p.global.keys.is_empty() { 0 } else { Map::of(p).bar_of(at).0 };
        mv = Some(set_key(p, bar, key, &Extra::default()));
    }
    if let Some(mv) = mv {
        transpose_region_chords(app, mv);
    }
}

// ---- the Score -------------------------------------------------------------------------------

/// Bars where the signature (or its Beat Grouping) changes, as ticks, after the first.
pub fn score_cuts(p: &Project, m: &Map) -> Vec<u32> {
    let mut v: Vec<u32> = p.global.signatures.iter().filter(|s| s.0 > 0).map(|s| m.bar_start(s.0)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The Score's key changes: its own (tick, fifths) and the project's key signature changes (from
/// the global keys list, Disable bb, x applied), by tick; the Score's own wins at the same tick.
pub fn score_keys(p: &Project) -> Vec<(u32, i8)> {
    let m = Map::of(p);
    let mut v: Vec<(u32, i8)> = p.global.keys.iter().filter(|k| k.0 > 0).filter_map(|k| {
        let name = sigopts::shown_key(p, k.0, &k.1);
        Some((m.bar_start(k.0), sigopts::fifths_of(&name)?.clamp(-7, 7) as i8))
    }).collect();
    for k in &p.score.keys {
        v.retain(|x| x.0 != k.0);
        v.push(*k);
    }
    v.sort_by_key(|k| k.0);
    v
}

/// The signature and Beat Grouping the Score engraves from `tick` on.
pub fn score_sig(p: &Project, m: &Map, tick: u32) -> ((u8, u8), Vec<u8>) {
    let (bar, _, sig) = m.bar_of(tick);
    let g = sigopts::grouping_at(p, bar);
    // (the default grouping is the notation's own beaming: left empty)
    let g = if g == sigopts::default_grouping(sig) { Vec::new() } else { g };
    (sig, g)
}

/// The Score header's time signature: the composite text over the note value ("2+2+3" / 8) when
/// Print Composite Signature is on; hidden: not printed (`printing`), else dimmed.
pub fn header_time(p: &Project, bar: u32) -> HeaderTime {
    match (sigopts::composite_at(p, bar), sigopts::hidden_at(p, bar)) {
        (c, hidden) => HeaderTime { composite: c, hidden },
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderTime {
    pub composite: Option<(String, u8)>,
    pub hidden: bool,
}

impl HeaderTime {
    /// Whether the signature is drawn at all (hidden ones are not printed).
    pub fn drawn(&self, printing: bool) -> bool {
        !(self.hidden && printing)
    }
    /// Its colour: dimmed in the editor when hidden.
    pub fn color(&self, ink: egui::Color32) -> egui::Color32 {
        if self.hidden { ink.gamma_multiply(0.35) } else { ink }
    }
}

// ---- the sidecar -----------------------------------------------------------------------------

pub fn extras_text(p: &Project) -> String {
    sigopts::extras_text(p)
}

pub fn apply_extras(p: &mut Project, l: &str) -> bool {
    sigopts::apply_extras(p, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj() -> Project {
        Project { tempo: 120.0, signature: (4, 4), key: "C major".into(), tempo_map: vec![(0, 120.0)], ..Default::default() }
    }

    #[test]
    fn key_change_transposes_the_chord_track_by_default() {
        let mut p = proj();
        p.global.chords = vec![(0, 3840, "C".into()), (3840 * 4, 3840, "F".into()), (3840 * 8, 3840, "G".into())];
        let mv = set_key(&mut p, 4, "D major", &Extra::default());
        assert_eq!(mv.shift, 2);
        let names: Vec<&str> = p.global.chords.iter().map(|c| c.2.as_str()).collect();
        assert_eq!(names, ["C", "G", "A"]);
        // the checkbox off: the chords stay
        let mut q = proj();
        q.global.chords = vec![(3840 * 4, 3840, "F".into())];
        set_key(&mut q, 4, "D major", &Extra { chord_track: false, ..Default::default() });
        assert_eq!(q.global.chords[0].2, "F");
        // up to the next key change only
        let mut r = proj();
        r.global.keys.push((8, "E major".into()));
        r.global.chords = vec![(3840 * 4, 3840, "F".into()), (3840 * 8, 3840, "G".into())];
        set_key(&mut r, 4, "D major", &Extra::default());
        assert_eq!(r.global.chords[0].2, "G");
        assert_eq!(r.global.chords[1].2, "G");
    }

    #[test]
    fn disable_bb_x_picks_the_twin() {
        let mut p = proj();
        set_key(&mut p, 4, "G# major", &Extra::default());
        assert_eq!(timeline::key_at(&p, 4), "Ab major");
        set_key(&mut p, 8, "G# major", &Extra { disable_bbx: false, ..Default::default() });
        assert_eq!(timeline::key_at(&p, 8), "G# major");
        assert!(!Extra::of(Some(&p), 8, true).disable_bbx);
        assert!(Extra::of(Some(&p), 4, true).disable_bbx);
    }

    #[test]
    fn score_takes_the_global_key_changes() {
        let mut p = proj();
        timeline::set_key(&mut p, 2, "D major");
        p.score.keys.push((3840 * 4, -1));
        assert_eq!(score_keys(&p), vec![(7680, 2), (15360, -1)]);
    }

    #[test]
    fn score_follows_the_signature_map() {
        let mut p = proj();
        set_time(&mut p, 2, (7, 8), "3+2+2", &Extra::default());
        let m = Map::of(&p);
        assert_eq!(score_cuts(&p, &m), vec![3840 * 2]);
        assert_eq!(score_sig(&p, &m, 0), ((4, 4), vec![]));
        assert_eq!(score_sig(&p, &m, 3840 * 2), ((7, 8), vec![3, 2, 2]));
        set_time(&mut p, 0, (4, 4), "1+1+1+1", &Extra { composite: true, hidden: true, ..Default::default() });
        let h = header_time(&p, 0);
        assert_eq!(h.composite, Some(("1+1+1+1".into(), 4)));
        assert!(!h.drawn(true) && h.drawn(false));
    }

    fn app() -> App {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        app.set_project(crate::demo::song(), true);
        app
    }

    #[test]
    fn the_lcd_changes_the_signature_and_key_at_the_playhead() {
        let mut a = app();
        if let Some(p) = a.project.as_mut() {
            timeline::set_signature(p, 4, (3, 4));
            timeline::set_key(p, 4, "D major");
        }
        // bar 6 (0-based 5): the signature left of the playhead is the one at bar 4
        let at = Map::of(a.project.as_ref().unwrap()).bar_start(5);
        a.locate(at as f64);
        assert_eq!(lcd_values(&a), ((3, 4), "D major".to_string()));
        lcd_set_signature(&mut a, (6, 8));
        lcd_set_key(&mut a, "E major");
        let p = a.project.as_ref().unwrap();
        assert_eq!(p.global.signatures, vec![(4, 6, 8)]);
        assert_eq!(p.signature, (4, 4));
        // with key changes present the pop-up adds a change at the playhead bar
        assert_eq!(p.global.keys, vec![(4, "D major".to_string()), (5, "E major".to_string())]);
        assert_eq!(p.key, "C major");
    }

    #[test]
    fn region_chords_follow_a_key_change() {
        let mut a = app();
        let bar = a.bar_ticks();
        if let Some(rg) = a.project.as_mut().and_then(|p| p.tracks.get_mut(0)?.regions.get_mut(0)) {
            rg.start = 4 * bar;
        }
        a.spx.region_chords.insert((0, 0), (true, "C F G".into()));
        let mv = a.project.as_mut().map(|p| set_key(p, 4, "D major", &Extra::default())).unwrap();
        assert_eq!(transpose_region_chords(&mut a, mv), 1);
        assert_eq!(a.spx.region_chords[&(0, 0)].1, "D G A");
    }

    #[test]
    fn a_player_regions_pitch_source_and_chords_menu_are_one_choice() {
        let mut a = app();
        a.spx.region_chords.insert((0, 0), (true, "C F".into()));
        if let Some(x) = a.project.as_mut().and_then(|p| p.tracks.get_mut(0)?.regions.get_mut(0)) {
            x.props.pitch_source = crate::pitchsrc::CHORD_TRACK;
        }
        crate::pitchsrc::link_to_chords(&mut a, 0, 0);
        assert!(!a.spx.region_chords[&(0, 0)].0);
        crate::pitchsrc::link_from_chords(&mut a, 0, 0, true);
        assert_eq!(a.project.as_ref().unwrap().tracks[0].regions[0].props.pitch_source, crate::pitchsrc::REGION_CHORDS);
    }

    #[test]
    fn global_tracks_are_configured_per_window() {
        let mut a = app();
        let before = crate::globals::rows(&a);
        // the Piano Roll has the key focus: the command acts on its window only
        a.bottom = crate::app::Bottom::PianoRoll;
        a.gt.roll_shown = true;
        a.kf.area = crate::focus::Area::Editor;
        assert_eq!(crate::globals::active_window(&a), crate::globals::WIN_ROLL);
        crate::globals::with_window(&mut a, crate::globals::WIN_ROLL, |a| a.global_tracks = true);
        assert!(crate::globals::command(&mut a, "Show/Hide Chord Track"));
        // the Tracks area keeps its own: nothing changed there
        assert_eq!(crate::globals::rows(&a), before);
        assert!(!a.global_tracks);
        let rows = crate::globals::with_window(&mut a, crate::globals::WIN_ROLL, |a| crate::globals::rows(a));
        assert_ne!(rows, before);
        let h = crate::globals::strip_height(&mut a, crate::globals::WIN_ROLL);
        assert!(h > 0.0);
    }

    #[test]
    fn pasting_signatures_asks_for_the_bar() {
        let mut a = app();
        if let Some(p) = a.project.as_mut() {
            timeline::set_signature(p, 2, (3, 4));
        }
        a.gc.sig_clip = vec![(0, 5, 4)];
        crate::globalclip::ask_signature_paste(&mut a);
        assert!(a.gc.ask.is_some());
        assert!(a.project.as_ref().unwrap().global.signatures.iter().all(|s| s.1 != 5), "nothing is pasted before OK");
    }
}
