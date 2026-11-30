//! Region Pitch Source beyond Off / Key Signature / Chord Track (globals.rs has those):
//! - Region Chords: the region follows the chords it contains (a Session Player or pattern
//!   region's region chords, or chords a loop was added with); none: the notes stay.
//! - Project Key (projects from earlier Logic versions only): the region matches the project
//!   key and ignores later key changes.
//! - Session Player regions: the Pitch Source (Region Chords / Chord Track) and the Chords menu
//!   (Follow Region Chords / Follow Global Chord Track) are one choice; changing either changes
//!   the other.

use crate::app::App;
use lg_core::project::RegionProps;

pub const COMMANDS: &[&str] = &[];

pub const REGION_CHORDS: u8 = 2;
pub const CHORD_TRACK: u8 = 3;
pub const PROJECT_KEY: u8 = 4;

/// The Pitch Source pop-up's items: Project Key only in a project from an earlier version.
pub fn sources(legacy: bool) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = crate::globals::PITCH_SOURCES.to_vec();
    if legacy {
        v.push("Project Key");
    }
    v
}

/// The Pitch Source pop-up's items with their values, by region kind: a Session Player region
/// Region Chords (its default) and Chord Track; a pattern region Off (default), Region Chords
/// and Chord Track; other MIDI regions every source.
pub fn options(kind: Kind, legacy: bool) -> Vec<(&'static str, u8)> {
    match kind {
        Kind::Player => vec![("Region Chords", REGION_CHORDS), ("Chord Track", CHORD_TRACK)],
        Kind::Pattern => vec![("Off", 0), ("Region Chords", REGION_CHORDS), ("Chord Track", CHORD_TRACK)],
        Kind::Midi => sources(legacy).into_iter().enumerate().map(|(i, n)| (n, i as u8)).collect(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Player,
    Pattern,
    Midi,
}

/// Which list region (t, r) gets.
pub fn kind_of(app: &App, ctx: &egui::Context, t: usize, r: usize) -> Kind {
    if app.players.contains_key(&(t, r)) {
        Kind::Player
    } else if crate::stepseq::is_pattern(ctx, t, r) {
        Kind::Pattern
    } else {
        Kind::Midi
    }
}

pub fn legacy(app: &App) -> bool {
    app.project.as_ref().is_some_and(|p| p.global.legacy_pitch)
}

/// What the region's Pitch Source adds to a note at `tick` (region `r` of track `t`).
pub fn shift(app: &App, props: &RegionProps, t: usize, r: usize, tick: u32) -> i16 {
    match props.pitch_source {
        REGION_CHORDS => region_chord_shift(app, t, r, tick),
        // (matches the project key, so later key changes don't move it)
        PROJECT_KEY => 0,
        _ => crate::globals::pitch_source_shift(app, props, tick),
    }
}

/// The distance from the project key to the chord the region's own chords have at `tick`.
pub fn region_chord_shift(app: &App, t: usize, r: usize, tick: u32) -> i16 {
    let Some(p) = app.project.as_ref() else { return 0 };
    let has_own = matches!(app.spx.region_chords.get(&(t, r)), Some((true, text)) if !text.trim().is_empty());
    if !has_own {
        return 0;
    }
    let list = crate::spx::region_chords(app, t, r);
    let Some(c) = lg_players::chords::chord_at(&list, tick) else { return 0 };
    match lg_core::timeline::root_of(&p.key) {
        Some(a) => lg_core::timeline::shift_between(a, c.root as i8) as i16,
        None => 0,
    }
}

fn is_player_region(app: &App, t: usize, r: usize) -> bool {
    app.spx.region_chords.contains_key(&(t, r)) || app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Drummer && tr.regions.get(r).is_some())
}

/// The Pitch Source of a player region was set: its Chords menu follows (Region Chords: Follow
/// Region Chords; Chord Track: Follow Global Chord Track).
pub fn link_to_chords(app: &mut App, t: usize, r: usize) {
    if !is_player_region(app, t, r) {
        return;
    }
    let ps = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map_or(0, |x| x.props.pitch_source);
    match ps {
        REGION_CHORDS => {
            if !app.spx.region_chords.contains_key(&(t, r)) {
                crate::spx::init_region_chords(app, t, r);
            }
            if let Some(e) = app.spx.region_chords.get_mut(&(t, r)) {
                e.0 = true;
            }
        }
        CHORD_TRACK => {
            if let Some(e) = app.spx.region_chords.get_mut(&(t, r)) {
                e.0 = false;
            }
        }
        _ => {}
    }
}

/// The Chords menu of a player region was changed: its Pitch Source follows.
pub fn link_from_chords(app: &mut App, t: usize, r: usize, follows_region: bool) {
    if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        x.props.pitch_source = if follows_region { REGION_CHORDS } else { CHORD_TRACK };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_key_only_in_older_projects() {
        assert_eq!(sources(false).len(), 4);
        assert_eq!(sources(true).last(), Some(&"Project Key"));
    }

    #[test]
    fn pitch_source_items_by_region_kind() {
        assert_eq!(options(Kind::Player, false).iter().map(|x| x.0).collect::<Vec<_>>(), vec!["Region Chords", "Chord Track"]);
        assert_eq!(options(Kind::Pattern, false).iter().map(|x| x.1).collect::<Vec<_>>(), vec![0, REGION_CHORDS, CHORD_TRACK]);
        assert_eq!(options(Kind::Midi, true).len(), 5);
    }
}
