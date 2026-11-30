//! Pattern cells and Session Player cells in the Live Loops grid (Logic Pro 13: a software
//! instrument track's cells can be MIDI, pattern or Session Player cells; audio tracks hold
//! audio cells only).
//!
//! - The empty instrument cell's shortcut menu: Create Pattern Cell (a 1-bar cell with the default
//!   pattern template, or the kit's rows on a drum track) and Create Session Player Cell (the
//!   track's Session Player, or a Keyboard Player, over 4 bars).
//! - Convert ▸ Convert to Pattern Cell / Replace with Session Player Cell on a MIDI cell, and
//!   Convert ▸ Convert to MIDI Cell on a pattern or Session Player cell (its notes kept).
//! - A pattern region or Session Player region copied or dragged into the grid stays a pattern /
//!   Session Player cell.
//! - The Cell Editor shows a pattern cell in the Step Sequencer and a Session Player cell in the
//!   Session Player Editor: both edit the cell through an editor region that exists only while the
//!   editor draws (its notes are written back into the cell, one undo step per edit).
//! - The cells play their notes like MIDI cells (copy, move, trigger and queue as any cell) and
//!   are saved beside the project (live-loops-kinds).

use crate::app::App;
use crate::liveloops::State;
use crate::players::Player;

/// The commands this file runs (build.rs and tool/checklist.py read the list).
pub const COMMANDS: &[&str] = &["Create Pattern Cell", "Create Session Player Cell", "Convert to Pattern Cell", "Convert to MIDI Cell", "Replace with Session Player Cell"];

/// What a software instrument cell holds besides its notes.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Kind {
    #[default]
    Midi,
    /// A pattern (stepseq::to_text).
    Pattern(String),
    /// A Session Player (spx::to_line).
    Player(String),
}

impl Kind {
    pub fn label(&self) -> &'static str {
        match self {
            Kind::Midi => "MIDI Cell",
            Kind::Pattern(_) => "Pattern Cell",
            Kind::Player(_) => "Session Player Cell",
        }
    }
}

/// The editor region's name (never a real region's).
pub(crate) const PROXY: &str = "\u{1}cell-editor";

/// Removes editor regions left in the song (an undo step taken while one existed).
pub fn strip(app: &mut App) {
    if let Some(p) = app.project.as_mut() {
        for t in p.tracks.iter_mut() {
            t.regions.retain(|r| r.name != PROXY);
        }
    }
}

fn is_audio_track(app: &App, t: usize) -> bool {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Audio)
}

/// Runs `f` with the cell `key` as region `r` of its track (start at bar 1, its notes), then writes
/// the region's notes, pattern or player back into the cell. Returns whether the cell changed.
fn with_proxy(app: &mut App, key: (usize, usize), f: impl FnOnce(&mut App, usize)) -> bool {
    strip(app);
    let t = key.0;
    let Some(cell) = app.live_loops.cells.get(&key).cloned() else { return false };
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return false };
    tr.regions.push(lg_core::Region { name: PROXY.into(), start: 0, length: cell.length.max(1), notes: cell.notes.clone(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
    let r = tr.regions.len() - 1;
    let ctx = app.ctx.clone();
    match &cell.kind {
        Kind::Pattern(text) => {
            if let Some(p) = crate::stepseq::from_text(text) {
                crate::stepseq::restore(app, &ctx, t, r, p);
            }
        }
        Kind::Player(line) => {
            if let Some((_, p)) = crate::spx::from_line(line) {
                app.players.insert((t, r), p);
            }
        }
        Kind::Midi => {}
    }
    let prev = app.selected_region;
    app.selected_region = Some((t, r));
    f(app, r);
    app.selected_region = prev;
    // back into the cell
    let pattern = crate::stepseq::take_pattern(&ctx, t, r);
    let player = app.players.remove(&(t, r));
    app.spx.region_chords.remove(&(t, r));
    app.spx.follow_track.remove(&(t, r));
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return false };
    let Some(pos) = tr.regions.iter().rposition(|x| x.name == PROXY) else { return false };
    let rg = tr.regions.remove(pos);
    let mut new = cell.clone();
    new.notes = rg.notes.iter().filter(|n| n.pos < rg.length).copied().collect();
    new.length = rg.length.max(1);
    new.kind = match (&cell.kind, pattern, player) {
        (Kind::Pattern(_), Some(p), _) => Kind::Pattern(crate::stepseq::to_text(&p)),
        (Kind::Player(_), _, Some(p)) => Kind::Player(crate::spx::to_line("", &p)),
        (k, ..) => k.clone(),
    };
    let changed = new != cell;
    if changed {
        app.live_loops.cells.insert(key, new);
    }
    app.load_engine();
    changed
}

/// The pattern's notes (or the player's performance) made again for the cell.
pub(crate) fn render(app: &mut App, key: (usize, usize)) {
    let ctx = app.ctx.clone();
    let t = key.0;
    with_proxy(app, key, |app, r| {
        if crate::stepseq::is_pattern(&ctx, t, r) {
            crate::stepseq::rerender(app, &ctx, t, r);
        } else if app.players.contains_key(&(t, r)) {
            crate::players::regenerate(app, t, r);
        }
    });
}

/// The track's Session Player (its first player region's), or a Keyboard Player.
fn track_player(app: &App, t: usize) -> Player {
    let mut v: Vec<(&(usize, usize), &Player)> = app.players.iter().filter(|(k, _)| k.0 == t).collect();
    v.sort_by_key(|(k, _)| k.1);
    v.first().map(|(_, p)| (*p).clone()).unwrap_or_else(|| Player::Keys(Default::default()))
}

fn player_kind(p: &Player) -> Kind {
    Kind::Player(crate::spx::to_line("", p))
}

/// A cell's menu command (Create Pattern Cell …). `cell`: the cell clicked.
pub fn command(app: &mut App, name: &str, cell: Option<(usize, usize)>) -> bool {
    if !COMMANDS.contains(&name) {
        return false;
    }
    let Some(k) = cell.or_else(|| app.live_loops.selected.iter().next().copied()) else { return true };
    if is_audio_track(app, k.0) {
        // (pattern and Session Player cells are for software instrument tracks; an audio track
        // gets a pattern region instead, to automate its parameters: pattaudio.rs)
        app.tell(crate::pattaudio::CELL_NOTICE);
        return true;
    }
    let bar = app.bar_ticks();
    match name {
        "Create Pattern Cell" | "Create Session Player Cell" => {
            if app.live_loops.cells.contains_key(&k) {
                return true;
            }
            let track_name = app.project.as_ref().and_then(|p| p.tracks.get(k.0)).map(|t| t.name.clone()).unwrap_or_default();
            let mut c = crate::celldefaults::new_cell(app, k.0, track_name);
            if name == "Create Pattern Cell" {
                c.kind = Kind::Pattern(crate::stepseq::to_text(&crate::stepseq::fresh_pattern(app, k.0)));
                c.length = bar;
            } else {
                let p = track_player(app, k.0);
                c.name = p.region_name();
                c.kind = player_kind(&p);
                c.length = 4 * bar;
            }
            c.notes.clear();
            let s = &mut app.live_loops;
            s.cells.insert(k, c);
            s.scenes = s.scenes.max(k.1 + 1);
            s.selected = [k].into();
            render(app, k);
        }
        "Convert to MIDI Cell" => {
            if let Some(c) = app.live_loops.cells.get_mut(&k) {
                c.kind = Kind::Midi;
            }
        }
        "Convert to Pattern Cell" => {
            let drums = crate::stepseq::kit_for(&app.instrument_choice.get(&k.0).cloned().unwrap_or_default(), &app.project.as_ref().and_then(|p| p.tracks.get(k.0)).map(|t| t.name.clone()).unwrap_or_default()).is_some();
            let Some(c) = app.live_loops.cells.get_mut(&k) else { return true };
            if c.audio.is_some() || c.kind != Kind::Midi {
                return true;
            }
            let p = crate::stepseq::StepPattern::from_notes(&c.notes, c.length, drums);
            c.kind = Kind::Pattern(crate::stepseq::to_text(&p));
            render(app, k);
        }
        "Replace with Session Player Cell" => {
            let p = track_player(app, k.0);
            let Some(c) = app.live_loops.cells.get_mut(&k) else { return true };
            if c.audio.is_some() {
                return true;
            }
            c.name = p.region_name();
            c.kind = player_kind(&p);
            render(app, k);
        }
        _ => return false,
    }
    app.dirty = true;
    true
}

/// Cell `key` as a pattern cell playing `p` (a pattern loop dropped on it, patloops.rs).
pub fn set_pattern_cell(app: &mut App, key: (usize, usize), name: String, length: u32, p: &crate::stepseq::StepPattern) {
    let mut c = app.live_loops.cells.get(&key).cloned().unwrap_or_else(|| crate::celldefaults::new_cell(app, key.0, name.clone()));
    if c.audio.is_some() {
        return;
    }
    c.name = name;
    c.length = length.max(1);
    c.notes.clear();
    c.kind = Kind::Pattern(crate::stepseq::to_text(p));
    let s = &mut app.live_loops;
    s.cells.insert(key, c);
    s.scenes = s.scenes.max(key.1 + 1);
    s.selected = [key].into();
    render(app, key);
    app.dirty = true;
}

/// The Convert submenu's first item: Convert to MIDI Cell on a pattern or Session Player cell
/// (Logic's), Convert to Pattern Cell on a MIDI cell.
pub fn convert_label(app: &App, cell: Option<(usize, usize)>, label: &str) -> String {
    let kind = cell.and_then(|k| app.live_loops.cells.get(&k)).map(|c| c.kind.clone()).unwrap_or_default();
    match (label, kind) {
        ("Convert to Pattern Cell", Kind::Pattern(_) | Kind::Player(_)) => "Convert to MIDI Cell".into(),
        _ => label.to_string(),
    }
}

/// A region copied into a cell: a pattern region gives a pattern cell, a Session Player region a
/// Session Player cell.
pub fn from_region(app: &mut App, t: usize, r: usize, to: (usize, usize)) {
    let ctx = app.ctx.clone();
    let kind = if crate::stepseq::is_pattern(&ctx, t, r) {
        crate::stepseq::patterns_text(&ctx).into_iter().find(|(k, _)| *k == (t, r)).map(|(_, text)| Kind::Pattern(text))
    } else {
        app.players.get(&(t, r)).map(player_kind)
    };
    if let (Some(kind), Some(c)) = (kind, app.live_loops.cells.get_mut(&to)) {
        if c.audio.is_none() {
            c.kind = kind;
        }
    }
}

/// The Cell Editor for a pattern cell (the Step Sequencer) or a Session Player cell (the Session
/// Player Editor). False for other cells (celledit.rs draws them).
pub fn show(app: &mut App, ui: &mut egui::Ui, area: egui::Rect, key: (usize, usize)) -> bool {
    let kind = app.live_loops.cells.get(&key).map(|c| c.kind.clone()).unwrap_or_default();
    if kind == Kind::Midi {
        return false;
    }
    let t = key.0;
    crate::cellinsp::undoable(app, "Edit Cell", |app| {
        with_proxy(app, key, |app, r| {
            if matches!(kind, Kind::Pattern(_)) {
                crate::stepseq::show(app, ui, area);
            } else {
                crate::players::show(app, ui, area, t, r);
            }
        })
    });
    true
}

// ---- saving ---------------------------------------------------------------------------------

fn path_for(project: &std::path::Path) -> Option<std::path::PathBuf> {
    let side = crate::hosting::sidecar_path(project)?;
    Some(side.parent()?.parent()?.join("live-loops-kinds").join(side.file_name()?))
}

pub fn text(s: &State) -> String {
    let mut out = String::from("# Bramble Studio: Live Loops pattern and Session Player cells (track, scene, kind, data)\n");
    for ((t, sc), c) in &s.cells {
        match &c.kind {
            Kind::Midi => {}
            Kind::Pattern(p) => out += &format!("pattern\t{t}\t{sc}\t{}\n", p.replace('\\', "\\\\").replace('\n', "\\n")),
            Kind::Player(p) => out += &format!("player\t{t}\t{sc}\t{}\n", p.replace('\\', "\\\\").replace('\n', "\\n")),
        }
        // (Studio's cell automation and several-region cells: cellauto.rs, cellparts.rs)
        if !c.auto.is_empty() {
            out += &format!("auto\t{t}\t{sc}\t{}\n", crate::cellparts::auto_text(&c.auto).replace('\\', "\\\\").replace('\n', "\\n"));
        }
        if !c.events.is_empty() {
            out += &format!("events\t{t}\t{sc}\t{}\n", crate::cellparts::events_text(&c.events));
        }
        if !c.parts.is_empty() {
            out += &format!("parts\t{t}\t{sc}\t{}\n", c.parts.iter().map(crate::cellparts::part_text).collect::<Vec<_>>().join("\u{1e}").replace('\\', "\\\\").replace('\n', "\\n"));
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn apply(s: &mut State, text: &str) {
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let w: Vec<&str> = l.splitn(4, '\t').collect();
        let [kind, t, sc, data] = w.as_slice() else { continue };
        let (Ok(t), Ok(sc)) = (t.parse::<usize>(), sc.parse::<usize>()) else { continue };
        let data = unescape(data);
        if let Some(c) = s.cells.get_mut(&(t, sc)) {
            match *kind {
                "pattern" => c.kind = Kind::Pattern(data),
                "player" => c.kind = Kind::Player(data),
                "auto" => c.auto = crate::cellparts::auto_parse(&data),
                "events" => c.events = crate::cellparts::events_parse(&data),
                "parts" => c.parts = data.split('\u{1e}').filter_map(crate::cellparts::part_parse).collect(),
                _ => {}
            }
        }
    }
}

pub fn save(app: &App) {
    let Some(path) = app.file.as_ref().and_then(|f| path_for(&f.0)) else { return };
    let t = text(&app.live_loops);
    if t.lines().all(|l| l.starts_with('#')) {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, t);
}

pub fn load(app: &App, s: &mut State) {
    let Some(path) = app.file.as_ref().and_then(|f| path_for(&f.0)) else { return };
    if let Ok(t) = std::fs::read_to_string(path) {
        apply(s, &t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liveloops::Cell;

    #[test]
    fn kinds_round_trip_through_the_side_file() {
        let mut s = State::default();
        let pat = crate::stepseq::StepPattern::melodic();
        s.cells.insert((0, 0), Cell { kind: Kind::Pattern(crate::stepseq::to_text(&pat)), ..Default::default() });
        s.cells.insert((0, 1), Cell { kind: player_kind(&Player::Keys(Default::default())), ..Default::default() });
        let mut multi = Cell::default();
        multi.auto.volume = vec![(0, 0.5), (960, 1.0)];
        multi.parts = vec![crate::cellparts::Part { start: 0, length: 960, name: "A\\b".into(), ..Default::default() }, crate::cellparts::Part { start: 1920, length: 480, name: "B".into(), audio: Some("x.wav".into()), ..Default::default() }];
        s.cells.insert((1, 0), multi);
        let t = text(&s);
        let mut back = State::default();
        for k in s.cells.keys() {
            back.cells.insert(*k, Cell::default());
        }
        apply(&mut back, &t);
        assert_eq!(back.cells, s.cells);
        let Kind::Pattern(p) = &back.cells[&(0, 0)].kind else { panic!() };
        assert!(crate::stepseq::from_text(p).is_some());
        let Kind::Player(l) = &back.cells[&(0, 1)].kind else { panic!() };
        assert!(matches!(crate::spx::from_line(l), Some((_, Player::Keys(_)))));
    }

    fn inst_track(app: &App) -> usize {
        app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind != lg_core::TrackKind::Audio).unwrap()
    }

    #[test]
    fn pattern_cells_are_made_played_and_converted() {
        let mut app = crate::tm::test_app();
        let t = inst_track(&app);
        let regions = app.project.as_ref().unwrap().tracks[t].regions.len();
        let k = (t, 5);
        assert!(command(&mut app, "Create Pattern Cell", Some(k)));
        let c = app.live_loops.cells[&k].clone();
        assert!(matches!(c.kind, Kind::Pattern(_)));
        assert_eq!(c.length, app.bar_ticks());
        // the editor region is gone again
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions.len(), regions);
        assert_eq!(convert_label(&app, Some(k), "Convert to Pattern Cell"), "Convert to MIDI Cell");
        // a step on: the cell's notes come from the pattern
        let Kind::Pattern(text) = &c.kind else { unreachable!() };
        let mut p = crate::stepseq::from_text(text).unwrap();
        p.rows[0].steps[0].on = true;
        app.live_loops.cells.get_mut(&k).unwrap().kind = Kind::Pattern(crate::stepseq::to_text(&p));
        render(&mut app, k);
        assert!(!app.live_loops.cells[&k].notes.is_empty());
        let notes = app.live_loops.cells[&k].notes.clone();
        command(&mut app, "Convert to MIDI Cell", Some(k));
        assert_eq!(app.live_loops.cells[&k].kind, Kind::Midi);
        assert_eq!(app.live_loops.cells[&k].notes, notes);
        assert_eq!(convert_label(&app, Some(k), "Convert to Pattern Cell"), "Convert to Pattern Cell");
        // and back
        command(&mut app, "Convert to Pattern Cell", Some(k));
        assert!(matches!(app.live_loops.cells[&k].kind, Kind::Pattern(_)));
    }

    #[test]
    fn session_player_cells_play_a_performance() {
        let mut app = crate::tm::test_app();
        let t = inst_track(&app);
        let k = (t, 6);
        assert!(command(&mut app, "Create Session Player Cell", Some(k)));
        let c = &app.live_loops.cells[&k];
        assert!(matches!(c.kind, Kind::Player(_)));
        assert_eq!(c.length, 4 * app.bar_ticks());
        assert!(!c.notes.is_empty());
        assert!(c.name.contains("Keyboard Player"));
        assert!(!app.players.keys().any(|pk| pk.0 == t && pk.1 >= app.project.as_ref().unwrap().tracks[t].regions.len()));
    }

    #[test]
    fn audio_tracks_get_no_pattern_cells() {
        let mut app = crate::tm::test_app();
        let Some(t) = app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind == lg_core::TrackKind::Audio) else { return };
        command(&mut app, "Create Pattern Cell", Some((t, 0)));
        assert!(!app.live_loops.cells.contains_key(&(t, 0)));
    }
}
