//! Pattern loops (Logic Pro 13: Apple Loops holding a Step Sequencer pattern, its patch and its
//! pattern / row / step settings).
//!
//! - Add to Browser on a pattern region or a pattern cell saves a pattern loop in Your Loops: the
//!   MIDI file (its notes) as for any MIDI loop, the pattern beside it (`<loop>.pattern`,
//!   stepseq::to_text) and the track's patch in its attributes (`patch=`).
//! - The Browser lists it as a Pattern Loop (the All Filters Type card's Pattern Loop filter).
//! - Added to the Tracks area it becomes a pattern region (opens in the Step Sequencer): on a
//!   track that has regions it plays that track's instrument; on an empty track, or below the last
//!   track (a new track), its saved patch is loaded. Drum patterns get no pitch source; melodic
//!   patterns follow the key signature, moved to the project key.
//! - Dropped on a software instrument track's Live Loops cell it becomes a pattern cell.

use std::path::{Path, PathBuf};

use crate::app::App;
use crate::stepseq::StepPattern;

pub fn pattern_path(loop_file: &Path) -> PathBuf {
    let mut s = loop_file.as_os_str().to_owned();
    s.push(".pattern");
    PathBuf::from(s)
}

/// The pattern loop's pattern (None: not a pattern loop).
pub fn pattern_of(loop_file: &Path) -> Option<StepPattern> {
    crate::stepseq::from_text(&std::fs::read_to_string(pattern_path(loop_file)).ok()?)
}

/// The patch saved with the loop (its `.tags` attributes' `patch=`).
fn patch_of(loop_file: &Path) -> Option<String> {
    let mut s = loop_file.as_os_str().to_owned();
    s.push(".tags");
    let t = std::fs::read_to_string(PathBuf::from(s)).ok()?;
    t.lines().find_map(|l| l.strip_prefix("patch=")).filter(|p| !p.is_empty()).map(str::to_string)
}

/// The region chords a pattern loop was saved with (its `.tags` file's `chords=` line).
fn chords_of(loop_file: &Path) -> Option<String> {
    let mut s = loop_file.as_os_str().to_owned();
    s.push(".tags");
    let t = std::fs::read_to_string(PathBuf::from(s)).ok()?;
    t.lines().find_map(|l| l.strip_prefix("chords=")).map(str::trim).filter(|c| !c.is_empty()).map(str::to_string)
}

/// A loaded pattern's pitch source as Logic sets it: none for drum patterns, the key signature
/// (moved to the project key) for melodic and harmonic ones.
pub fn prepare(p: &mut StepPattern, project_key: &str) {
    if is_drums(p) {
        p.opts.pitch_source = 0;
    } else {
        // (a pattern without a key of its own already follows the project's)
        crate::stepseq::use_project_key(p, project_key);
        p.opts.pitch_source = 1;
    }
}

/// A drum pattern: its note rows are kit pieces (named by piece, not by note).
pub fn is_drums(p: &StepPattern) -> bool {
    let mut rows = p.rows.iter().filter(|r| !crate::stepseq::is_auto_row(r)).peekable();
    rows.peek().is_some() && rows.all(|r| r.name != crate::app::note_name(r.pitch))
}

/// Add to Browser wrote `loop_file` (and its `.tags`) for region (t, r) or cell `cell`: a
/// pattern region / pattern cell also gets its pattern and the track's patch.
pub fn after_add(app: &App, loop_file: &Path, region: Option<(usize, usize)>, cell: Option<(usize, usize)>) {
    let ctx = app.ctx.clone();
    let (text, t) = if let Some((t, r)) = region {
        if !crate::stepseq::is_pattern(&ctx, t, r) {
            return;
        }
        let Some(text) = crate::stepseq::patterns_text(&ctx).into_iter().find(|(k, _)| *k == (t, r)).map(|x| x.1) else { return };
        (text, t)
    } else if let Some(k) = cell {
        match app.live_loops.cells.get(&k).map(|c| &c.kind) {
            Some(crate::cellkinds::Kind::Pattern(text)) => (text.clone(), k.0),
            _ => return,
        }
    } else {
        return;
    };
    if std::fs::write(pattern_path(loop_file), text).is_err() {
        return;
    }
    let mut tags = loop_file.as_os_str().to_owned();
    tags.push(".tags");
    let tags = PathBuf::from(tags);
    let mut side = std::fs::read_to_string(&tags).unwrap_or_default();
    side += &format!("pattern=1\npatch={}\n", app.instrument_for(t).unwrap_or_default());
    // (a pattern region following its region chords takes them with it)
    if let Some((true, chords)) = region.and_then(|k| app.spx.region_chords.get(&k)) {
        if !chords.trim().is_empty() {
            side += &format!("chords={}\n", chords.replace('\n', " "));
        }
    }
    let _ = std::fs::write(tags, side);
}

/// A MIDI loop placed as region (t, r): a pattern loop's pattern put on it (and its patch loaded
/// when the track had no other regions).
pub fn placed(app: &mut App, t: usize, r: usize, loop_file: &Path) {
    let Some(mut p) = pattern_of(loop_file) else { return };
    let key = app.project.as_ref().map_or_else(|| "C major".to_string(), |p| p.key.clone());
    prepare(&mut p, &key);
    // (a pattern loop with region chords: its pattern follows them, stpitch.rs)
    if let Some(chords) = chords_of(loop_file).filter(|_| !is_drums(&p)) {
        p.opts.pitch_source = 2;
        app.spx.region_chords.insert((t, r), (true, chords));
    }
    let only = app.project.as_ref().and_then(|pr| pr.tracks.get(t)).is_some_and(|tr| tr.regions.len() == 1);
    if only && let Some(patch) = patch_of(loop_file) {
        let name = app.project.as_ref().and_then(|pr| pr.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
        app.instrument_choice.insert(t, patch.clone());
        app.set_program(t, crate::app::program_for(&patch, lg_core::TrackKind::Instrument), &name);
    }
    let ctx = app.ctx.clone();
    crate::stepseq::set_pattern(app, &ctx, t, r, p);
}

/// A loop dropped on cell `key`: a pattern loop on a software instrument track's cell becomes a
/// pattern cell. True when it took the drop.
pub fn to_cell(app: &mut App, key: (usize, usize), loop_file: &Path) -> bool {
    let Some(mut p) = pattern_of(loop_file) else { return false };
    let audio = app.project.as_ref().and_then(|pr| pr.tracks.get(key.0)).is_none_or(|tr| tr.kind == lg_core::TrackKind::Audio);
    if audio {
        app.tell("Pattern loops go into cells of software instrument tracks");
        return true;
    }
    let key_sig = app.project.as_ref().map_or_else(|| "C major".to_string(), |p| p.key.clone());
    prepare(&mut p, &key_sig);
    let name = loop_file.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
    let bar = app.bar_ticks();
    let len = p.musical_len().unwrap_or(bar).max(1);
    crate::cellinsp::undoable(app, "Add Pattern Loop", |app| {
        crate::cellkinds::set_pattern_cell(app, key, name, len, &p);
        true
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drum_patterns_have_no_pitch_source_melodic_follow_the_key() {
        let mut d = StepPattern::drums();
        d.opts.pitch_source = 1;
        prepare(&mut d, "D major");
        assert_eq!(d.opts.pitch_source, 0);
        let mut m = StepPattern::melodic();
        m.opts.key = Some((0, 0));
        let before = m.rows[0].pitch;
        prepare(&mut m, "D major");
        assert_eq!(m.opts.pitch_source, 1);
        assert_eq!(m.opts.key.map(|k| k.0), Some(2));
        assert_eq!(m.rows[0].pitch, before + 2);
    }

    #[test]
    fn pattern_loops_round_trip_and_place_as_pattern_regions() {
        let dir = std::env::temp_dir().join(format!("lg-patloops-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("Beat.mid");
        let mut p = StepPattern::drums();
        p.rows[0].steps[0].on = true;
        std::fs::write(pattern_path(&f), crate::stepseq::to_text(&p)).unwrap();
        std::fs::write(dir.join("Beat.mid.tags"), "type=loop\npattern=1\npatch=Studio Kit\n").unwrap();
        assert_eq!(pattern_of(&f).map(|x| x.rows.len()), Some(p.rows.len()));
        assert_eq!(patch_of(&f).as_deref(), Some("Studio Kit"));
        // placed on an instrument track's new region: a pattern region with the pattern's notes
        let mut app = crate::tm::test_app();
        let t = app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind != lg_core::TrackKind::Audio).unwrap();
        let tr = &mut app.project.as_mut().unwrap().tracks[t];
        tr.regions.push(lg_core::Region { name: "Beat".into(), start: 0, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        let r = tr.regions.len() - 1;
        placed(&mut app, t, r, &f);
        let ctx = app.ctx.clone();
        assert!(crate::stepseq::is_pattern(&ctx, t, r));
        assert!(!app.project.as_ref().unwrap().tracks[t].regions[r].notes.is_empty());
        // into a cell: a pattern cell
        assert!(to_cell(&mut app, (t, 7), &f));
        assert!(matches!(app.live_loops.cells[&(t, 7)].kind, crate::cellkinds::Kind::Pattern(_)));
        assert!(!app.live_loops.cells[&(t, 7)].notes.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pattern_follows_the_region_chords_it_has() {
        let mut app = crate::tm::test_app();
        let mut p = StepPattern::melodic();
        p.opts.pitch_source = 2;
        let (t, r) = (0, 0);
        assert!(app.project.as_ref().unwrap().tracks[t].regions.len() > r);
        let chord_track = crate::stpitch::context_for(&app, &p, t, r, 0, 3840).chords;
        app.spx.region_chords.insert((t, r), (true, "F".into()));
        let own = crate::stpitch::context_for(&app, &p, t, r, 0, 3840).chords;
        assert!(!own.is_empty());
        assert_eq!(own[0].chord.root, 5, "F");
        assert_ne!(chord_track.first().map(|c| c.chord.root), Some(5));
        // not following region chords: the Chord track's
        p.opts.pitch_source = 3;
        assert_eq!(crate::stpitch::context_for(&app, &p, t, r, 0, 3840).chords.first().map(|c| c.chord.root), chord_track.first().map(|c| c.chord.root));
    }
}
