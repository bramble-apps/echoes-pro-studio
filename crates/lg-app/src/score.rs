//! The Score editor (Logic Pro 13's Score tab): MIDI regions as notation in Linear, Wrapped and
//! Page view, on the track's staff style (Treble, Bass, Piano, Alto, Tenor, Drums, transposing
//! instruments, 8va / 8vb), in the project's key (and the key changes inserted here) and time
//! signature. Notes are quantised for display (the Quantize, Interpretation and Syncopation
//! parameters), with rests filled in, ties, chords on one stem, beams and flags, triplets,
//! ledger lines, accidentals by key, and voice separation (two voices on a staff, or one staff
//! each with Explode Polyphony). Engraving decisions are lg-notation's.
//!
//! Editing as Logic's: a click selects a note (Shift adds), a drag moves it diatonically and in
//! time, a double-click inserts the Part box's symbol (a note of its value, an articulation,
//! a dynamic, a slur or hairpin, a clef change, text, a lyric or a chord symbol), Delete
//! removes the selection. A Part box symbol clicked with notes selected is attached to them.
//! Per-note attributes, staff styles and symbols live in the project (lg-core score), so every
//! edit is one Undo step. The key commands are scorecmd.rs's.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::epaint::{PathShape, PathStroke};
use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke};
use lg_core::events::Note;
use lg_core::score::{NoteAttr, Symbol, SymbolKind, ARTICULATIONS};
use lg_notation as nt;

use crate::app::App;
use crate::look;
use crate::scoreinsp::Dialog;

const TABS_H: f32 = 40.0;
/// 40 pt, as Logic's other local bars (the Piano Roll's).
const LOCAL_H: f32 = 40.0;
const RULER_H: f32 = 26.0;
const HEAD_W: f32 = 120.0;

/// Which editor the editor area shows (Logic's tabs; pattern regions always open the Step
/// Sequencer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorTab {
    #[default]
    PianoRoll,
    Score,
    StepSequencer,
    /// A MIDI region's Smart Tempo Editor (stmidi.rs).
    SmartTempo,
}

fn tab_id() -> egui::Id {
    egui::Id::unique("lg-editor-tab")
}

/// The editor to show for the selected region.
pub fn editor_tab(app: &App, ctx: &egui::Context) -> EditorTab {
    if let Some((t, r)) = app.selected_region {
        if crate::stepseq::is_pattern(ctx, t, r) {
            return EditorTab::StepSequencer;
        }
    }
    match ctx.data(|d| d.get_temp::<EditorTab>(tab_id())).unwrap_or_default() {
        EditorTab::StepSequencer => EditorTab::PianoRoll,
        t => t,
    }
}

pub fn set_editor_tab(ctx: &egui::Context, tab: EditorTab) {
    ctx.data_mut(|d| d.insert_temp(tab_id(), tab));
}

/// The key-command area for the editor under the pointer (keymap.rs).
pub fn focus(app: &App, ctx: &egui::Context) -> crate::keymap::Focus {
    use crate::keymap::Focus;
    // (the pointer over a Score window: its keys, scorewin.rs)
    if crate::scorewin::hovered(ctx).is_some() {
        return Focus::Score;
    }
    if crate::audioedit::is_audio_region(app) {
        return Focus::PianoRoll;
    }
    let players = app.selected_region.is_some_and(|x| app.players.contains_key(&x));
    match editor_tab(app, ctx) {
        EditorTab::Score if !players => Focus::Score,
        EditorTab::StepSequencer => Focus::StepSeq,
        _ => Focus::PianoRoll,
    }
}

/// Logic's editor tabs, Piano Roll | Score | Smart Tempo, in one capsule; a click switches.
pub fn tabs(app: &mut App, ui: &mut egui::Ui, area: Rect, current: EditorTab) {
    crate::edpane::tabs(app, ui, area, current);
}

/// View ▸ View Mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Linear,
    Wrapped,
    Page,
}

/// View ▸ Colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colors {
    #[default]
    Normal,
    Pitch,
    Velocity,
    Voice,
    BlackWhite,
}

/// A Part box symbol (group, item).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Note(usize),
    Rest(usize),
    Artic(usize),
    Dynamic(usize),
    /// Slur up, slur down, crescendo, decrescendo.
    Line(usize),
    Clef(usize),
    /// Text, lyric, chord symbol, then the automatic texts (REGION, INSTR, SONG, DATE).
    Text(usize),
    /// A note head (lg-core NOTE_HEADS).
    Head(usize),
    /// Sustain pedal down (Ped) or up (✱).
    Pedal(usize),
    /// Bar lines, repeats, endings, segno and coda (lg-core BarKind::ALL).
    Bar(usize),
    /// Trills, ornaments, arpeggio, tremolo, trill accidentals (lg-core ORNAMENTS).
    Ornament(usize),
    /// A key signature (fifths + 7).
    Key(usize),
    /// A time signature (TIMES).
    Time(usize),
    /// Line Break, Page Break, No Line Break, No Page Break.
    Break(usize),
    /// Tablature Markings: Up Strum, Down Strum, Palm Mute, Let Ring, Slap.
    Tab(usize),
    /// The N-tuplet (with the triplets in the Notes group): opens the Tuplet window.
    NTuplet,
}

/// The Part box's symbol groups, in its group buttons' order: (name, number of symbols).
pub const GROUP_NAMES: [&str; 15] = ["Notes", "Pedal", "Clefs", "Dynamics", "Note Heads", "Accents", "Slurs and Crescendi", "Key Signatures", "Time Signatures", "Bars and Repeats", "Trills", "Rests", "Text", "Layout", "Tablature Markings"];

impl Part {
    /// (group, item) and the groups' sizes, for Next / Previous Part Box Symbol and Group.
    pub const GROUPS: [usize; 15] = [9, 2, 5, DYNAMICS.len(), 12, 10, 4, 15, 11, 13, 13, MULTI_REST + 1, 8, 4, 10];
    pub fn index(self) -> (usize, usize) {
        match self {
            Part::Note(i) => (0, i),
            Part::NTuplet => (0, VALUES.len()),
            Part::Pedal(i) => (1, i),
            Part::Clef(i) => (2, i),
            Part::Dynamic(i) => (3, i),
            Part::Head(i) => (4, i),
            Part::Artic(i) => (5, i),
            Part::Line(i) => (6, i),
            Part::Key(i) => (7, i),
            Part::Time(i) => (8, i),
            Part::Bar(i) => (9, i),
            Part::Ornament(i) => (10, i),
            Part::Rest(i) => (11, i),
            Part::Text(i) => (12, i),
            Part::Break(i) => (13, i),
            Part::Tab(i) => (14, i),
        }
    }
    pub fn from_index(g: usize, i: usize) -> Part {
        let g = g % Part::GROUPS.len();
        let i = i.min(Part::GROUPS[g] - 1);
        match g {
            0 if i >= VALUES.len() => Part::NTuplet,
            0 => Part::Note(i),
            1 => Part::Pedal(i),
            2 => Part::Clef(i),
            3 => Part::Dynamic(i),
            4 => Part::Head(i),
            5 => Part::Artic(i),
            6 => Part::Line(i),
            7 => Part::Key(i),
            8 => Part::Time(i),
            9 => Part::Bar(i),
            10 => Part::Ornament(i),
            11 => Part::Rest(i),
            12 => Part::Text(i),
            13 => Part::Break(i),
            _ => Part::Tab(i),
        }
    }
    /// The symbol's name (help tags, undo).
    pub fn name(self) -> String {
        match self {
            Part::Note(i) => format!("{} Note", VALUES[i].0),
            Part::Rest(MULTI_REST) => "Multiple Rest".to_string(),
            Part::Rest(i) => format!("{} Rest", VALUES[i].0),
            Part::Artic(i) => ARTICULATIONS[PART_ARTICS[i]].to_string(),
            Part::Dynamic(i) => DYNAMICS[i].to_string(),
            Part::Line(i) => LINES[i].to_string(),
            Part::Clef(i) => format!("{} Clef", CLEFS[i]),
            Part::Text(i) => TEXTS[i].to_string(),
            Part::Head(i) => format!("Note Head: {}", lg_core::score::NOTE_HEADS[i]),
            Part::Pedal(i) => if i == 0 { "Sustain Pedal Down".into() } else { "Sustain Pedal Up".into() },
            Part::Bar(i) => lg_core::score::BarKind::ALL[i].name().to_string(),
            Part::Ornament(i) => lg_core::score::ORNAMENTS[i].to_string(),
            Part::Key(i) => key_name(i as i8 - 7),
            Part::Time(i) => format!("Time Signature {}", TIMES[i]),
            Part::Break(i) => lg_core::score::Break::ALL[i].name().to_string(),
            Part::Tab(i) => crate::scoreext::TAB_PARTS[i].1.to_string(),
            Part::NTuplet => "N-tuplet".to_string(),
        }
    }
}

/// The Rests group's last symbol: the multiple bar rest (after the six rest values).
pub const MULTI_REST: usize = 6;

/// A track's multiple bar rests: (first bar, bars covered, church style, symbol index); Auto
/// Length ones run to the bar of the next note (else `end_bar`).
pub fn multi_rests(app: &App, t: usize, bar_t: u32, end_bar: u32) -> Vec<(u32, u32, bool, usize)> {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return Vec::new() };
    let Some(ts) = app.project.as_ref().and_then(|p| p.score.track(tr.extra.id)) else { return Vec::new() };
    let bar_t = bar_t.max(1);
    ts.symbols
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == SymbolKind::MultiRest)
        .map(|(i, s)| {
            let m = lg_core::score::MultiRestText::parse(&s.text);
            let start = s.tick / bar_t;
            let next = tr.regions.iter().filter(|r| r.audio.is_none()).flat_map(|r| r.notes.iter().map(|n| n.pos)).filter(|&p| p >= start * bar_t).min().map(|p| p / bar_t);
            (start, m.span(start, next, end_bar.max(start + 1)), m.church, i)
        })
        .collect()
}

/// Bars a multiple rest covers in every shown track: drawn as one (all but the first, None
/// width), the first one widened.
fn merged_bars(spans: &[Vec<(u32, u32, bool, usize)>]) -> std::collections::HashSet<u32> {
    let covered = |v: &Vec<(u32, u32, bool, usize)>| -> std::collections::HashSet<u32> { v.iter().flat_map(|m| m.0 + 1..m.0 + m.1).collect() };
    let mut it = spans.iter();
    let Some(first) = it.next() else { return Default::default() };
    let mut out = covered(first);
    for v in it {
        let c = covered(v);
        out.retain(|b| c.contains(b));
    }
    out
}

/// The Part box's time signatures; the last is the undefined one (asks for its values).
pub const TIMES: [&str; 11] = ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "9/8", "12/8", "2/2", "3/8", "A/B"];

/// The Part box's articulations (indices into lg-core's ARTICULATIONS).
pub const PART_ARTICS: [usize; 10] = [2, 3, 4, 5, 6, 7, 0, 8, 9, 10];
pub const CLEFS: [&str; 5] = ["Treble", "Bass", "Alto", "Tenor", "Percussion"];
pub const LINES: [&str; 4] = ["Slur Up", "Slur Down", "Crescendo", "Decrescendo"];
pub const TEXTS: [&str; 8] = ["Text", "Lyric", "Chord", "REGION", "INSTR", "SONG", "DATE", "Chord Grid"];

/// The Score's own view settings (kept in egui's memory; edits to the music are in the project).
#[derive(Clone, Debug)]
pub struct State {
    pub part: Part,
    pub dotted: bool,
    pub triplet: bool,
    /// Staff space in points, bar width (linear), scroll (bars, points).
    pub space: f32,
    pub bar_w: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// The Catch button (on by default): while playing the score keeps the playhead in view.
    pub catch: bool,
    drag: Option<DragState>,
    pub view: View,
    pub colors: Colors,
    pub explode_poly: bool,
    pub explode_folders: bool,
    pub names: bool,
    pub rulers: bool,
    /// Page Display Options: Show Margins (onscreen only), Show Pages in Pairs.
    pub margins_shown: bool,
    pub pairs: bool,
    /// Duration bars: 0 off, 1 selected notes, 2 all notes.
    pub duration_bars: u8,
    pub guides: bool,
    /// View ▸ Guides: 0 Off, 1 Dragged Objects, 2 Selected Objects, 3 All Objects; and the
    /// mode Toggle Guide Line Display goes back to from All Objects.
    pub guide_mode: u8,
    pub guide_last: u8,
    pub snap: bool,
    pub diatonic: bool,
    /// Tracks shown by a score set (track ids); None: the selected track.
    pub score_set: Option<Vec<u64>>,
    /// The project's score set shown (index into Score::sets; None: All Instruments / the
    /// display level).
    pub set: Option<usize>,
    /// Text being typed for a symbol: (track, tick, kind, staff, text, where).
    pub typing: Option<(usize, u32, SymbolKind, u8, String, Pos2)>,
    /// Go to Page… being typed.
    pub goto: Option<String>,
    /// The Score Project Settings window (its tab), the Staff Style window.
    pub settings: Option<usize>,
    pub styles_window: bool,
    /// Settings: bar numbers at line starts, key signature on every line, chord symbol size,
    /// (the MIDI Meaning of dynamics and articulations is a project setting: scoremeaning.rs).
    pub bar_numbers: bool,
    pub key_every_line: bool,
    pub chord_size: f32,
    /// The selected text symbol (track id, index) and global bar symbol (index), for the Event
    /// inspector and Delete.
    pub sel_symbol: Option<(u64, usize)>,
    /// More symbols selected with Shift-click (scoremulti.rs).
    pub sel_more: Vec<(u64, usize)>,
    pub sel_bar: Option<usize>,
    /// A selected pedal marking: (track, region, event).
    pub sel_pedal: Option<(usize, usize, usize)>,
    bar_drag_len: bool,
    /// Pages in the Page view (for Go to Page), and the page to bring into view.
    pub pages: usize,
    pub goto_page: Option<usize>,
    /// The Tool menus: the left-click and the Command-click tool (indices into `TOOLS`).
    pub tool: usize,
    pub tool2: usize,
    /// Drawing for print / PDF (onscreen-only items left out).
    pub printing: bool,
    /// The Link button: 0 off, 1 Same Level (purple), 2 Content (yellow).
    pub link: u8,
    /// Page Setup: paper (scorepdf PAPERS) and orientation.
    pub paper: u8,
    pub landscape: bool,
    /// A print / PDF / Camera job waiting for its frame, and the view to go back to.
    pub print_job: Option<(crate::scorepdf::Job, View)>,
    /// A Camera tool drag in progress (from).
    camera_from: Option<Pos2>,
    /// Link off: the region shown regardless of the selection.
    pub pinned: Option<(usize, usize)>,
    /// The tracks kept on show after a click on the background deselected their regions
    /// (so the Region and Event inspectors edit the defaults for new regions).
    pub held: Option<Vec<usize>>,
    /// A Command-click on an empty staff area: the Create MIDI Region menu (track, tick, where).
    pub create_at: Option<(usize, u32, Pos2)>,
    /// A Part box note dropped with Option held: inserted as an independent note.
    pub indep_drop: bool,
    /// The display level: every software instrument track (the top level), else the selected
    /// region's track; the Display Level button asks to go up a level.
    pub all_level: bool,
    pub level_up: bool,
    /// The display headroom above the score, in staff spaces (dragged at the top edge).
    pub headroom: f32,
    /// The Score's global tracks (View ▸ Show Global Tracks) and which show (bits: marker,
    /// signature, tempo; Configure Global Tracks), apart from the Tracks area's.
    pub globals: bool,
    pub global_kinds: u8,
    pub globals_config: bool,
    /// The height (Vertical Pos) of the verse being entered with Tab.
    pub lyric_dy: Option<i16>,
}

/// The Score Editor's tools (Tool menus).
pub const TOOLS: [&str; 11] = ["Pointer", "Pencil", "Eraser", "Text", "Layout", "Zoom", "Voice Separation", "Solo", "Camera", "Resize", "Velocity"];
/// The Velocity tool (`TOOLS` index): a drag up or down on a note changes the selected notes' velocity.
pub const VELOCITY: usize = 10;
/// The Tool menus' order (Resize after Layout, as Logic lists it).
pub const TOOL_ORDER: [usize; 11] = [0, 1, 2, 3, 4, 9, 10, 5, 6, 7, 8];

impl State {
    /// The tool a click uses now (Command held: the Command-click tool).
    pub fn tool_now(&self, cmd: bool) -> usize {
        if cmd { self.tool2 } else { self.tool }
    }
}

impl Default for State {
    fn default() -> Self {
        State {
            part: Part::Note(2),
            dotted: false,
            triplet: false,
            space: 8.0,
            bar_w: 300.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            catch: true,
            drag: None,
            view: View::Linear,
            colors: Colors::Normal,
            explode_poly: false,
            explode_folders: false,
            names: false,
            rulers: false,
            margins_shown: false,
            pairs: false,
            duration_bars: 0,
            guides: true,
            guide_mode: 1,
            guide_last: 1,
            snap: true,
            diatonic: false,
            score_set: None,
            set: None,
            typing: None,
            goto: None,
            settings: None,
            styles_window: false,
            bar_numbers: true,
            key_every_line: true,
            chord_size: 1.0,
            pages: 1,
            goto_page: None,
            sel_symbol: None,
            sel_more: Vec::new(),
            sel_bar: None,
            sel_pedal: None,
            bar_drag_len: false,
            tool: 0,
            tool2: 1,
            printing: false,
            link: 2,
            paper: 0,
            landscape: false,
            print_job: None,
            camera_from: None,
            pinned: None,
            held: None,
            create_at: None,
            indep_drop: false,
            all_level: false,
            level_up: false,
            headroom: 0.0,
            globals: false,
            global_kinds: 0b111,
            globals_config: false,
            lyric_dy: None,
        }
    }
}

/// Selects every MIDI region shown of track `t` and of the shown tracks on its channel strip.
fn select_instrument(app: &mut App, shown: &[usize], t: usize) {
    let Some(p) = app.project.as_ref() else { return };
    let strip = |k: usize| crate::tm::strip_owner(app, k);
    let mine = strip(t);
    let regions: Vec<(usize, usize)> = shown
        .iter()
        .filter(|&&k| k == t || strip(k) == mine)
        .flat_map(|&k| p.tracks.get(k).into_iter().flat_map(move |tr| tr.regions.iter().enumerate().filter(|(_, r)| r.audio.is_none()).map(move |(ri, _)| (k, ri))))
        .collect();
    let Some(&first) = regions.first() else { return };
    app.selected_regions = regions;
    app.selected_region = Some(first);
    app.selected_track = Some(t);
    app.selected_notes.clear();
}

/// Where page `k` goes: its row and left edge (in pairs: odd pages left, even right, as a book
/// opens, page 1 alone on the right).
fn page_slot(k: usize, paired: bool, x0: f32, music: Rect, page_w: f32, gap: f32) -> (usize, f32) {
    if !paired {
        return (k, x0);
    }
    let left = music.min.x + ((music.width() - 2.0 * page_w - gap) / 2.0).max(12.0);
    let n = k + 1; // page number
    (n / 2, if n % 2 == 0 { left } else { left + page_w + gap })
}

/// The notes a rubber band takes: those of the first region it touches, in order.
fn band_select(heads: &[(usize, usize, usize, Rect)], band: Rect) -> Option<((usize, usize), Vec<usize>)> {
    let first = heads.iter().find(|h| band.intersects(h.3))?;
    let region = (first.0, first.1);
    let mut notes: Vec<usize> = heads.iter().filter(|h| (h.0, h.1) == region && band.intersects(h.3)).map(|h| h.2).collect();
    notes.sort_unstable();
    notes.dedup();
    Some((region, notes))
}

#[derive(Clone, Debug)]
struct DragState {
    region: (usize, usize),
    orig: Vec<Note>,
    from: Pos2,
    moved: bool,
}

fn state_id() -> egui::Id {
    egui::Id::unique("lg-score-state")
}

/// Reads and changes the Score's view state.
pub fn with_state<R>(ctx: &egui::Context, f: impl FnOnce(&mut State) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(state_id())))
}

pub fn state(ctx: &egui::Context) -> State {
    ctx.data(|d| d.get_temp::<State>(state_id())).unwrap_or_default()
}

/// Part box note values: (label, base).
pub const VALUES: [(&str, u8); 8] = [("1/1", 1), ("1/2", 2), ("1/4", 4), ("1/8", 8), ("1/16", 16), ("1/32", 32), ("1/64", 64), ("1/128", 128)];
/// Dynamics (Logic's MIDI Meaning defaults give each a velocity).
/// The Part box dynamics: ppp-fff, then the accent dynamics (sforzando, forte-piano, rinforzando ...).
pub const DYNAMICS: [&str; 16] = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "sf", "sfz", "sffz", "sfp", "fp", "fz", "rf", "rfz"];

/// Paper and ink (Logic's Score is light in dark mode too).
const PAPER: Color32 = Color32::from_rgb(0xbf, 0xbf, 0xb8);
const REGION_PAPER: Color32 = Color32::from_rgb(0xfe, 0xff, 0xf3);
const PAGE: Color32 = Color32::from_rgb(0xff, 0xff, 0xfb);
const INK: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);

/// A staff on screen: clef, its bottom line's y.
#[derive(Clone, Copy)]
struct Staff {
    bottom: f32,
}

/// A staff row of the score: which track, which staff of its style, which voice (Explode
/// Polyphony), and the style.
#[derive(Clone)]
struct Row {
    t: usize,
    id: u64,
    staff: usize,
    voice: Option<u8>,
    style: nt::StaffStyle,
    /// The style's definition (Staff Style window): staffs, voices, range.
    def: std::sync::Arc<lg_core::staffstyle::StaffStyleDef>,
    name: String,
    /// The score set's short name ("" = made from the name), bracket and bar line joins to the
    /// next instrument.
    short: String,
    bracket: bool,
    barline: bool,
    /// Bar line to the next instrument at each line's start only.
    barline_start: bool,
    /// The first row of a two-staff (grand staff) track.
    brace: bool,
    /// Offset of the staff's bottom line from the line's top.
    off: f32,
}

impl Row {
    /// The staff's size (Staff Style window Size) as a factor.
    fn size(&self) -> f32 {
        self.def.staffs.get(self.staff).map_or(1.0, |s| s.size.clamp(25, 250) as f32 / 100.0)
    }
}

/// One engraved stretch: a region's notes on a row between key and clef changes.
struct Seg {
    row: usize,
    rix: usize,
    voice: nt::Voice,
    from: u32,
    hide_rests: bool,
    /// The staff style's voice it draws (rests, tuplets, beams, colour, heads).
    vdef: lg_core::staffstyle::VoiceDef,
}

/// Layout ▸ Bar Start / End Spacing in pixels.
fn bar_pad(sp: f32) -> (f32, f32) {
    crate::scoreext::with(|e| (e.bar_start * sp, e.bar_end * sp))
}

/// A line (system) on screen: bars b0..b1, where each bar starts (xs has one more for the
/// end), the y of its top, where the music's header starts.
/// The Score's zoom for a rectangle `band_w` wide in a view `view_w` wide (1–8×).
pub fn zoom_factor(view_w: f32, band_w: f32) -> f32 {
    (view_w / band_w.max(1.0)).clamp(1.0, 8.0)
}

/// Catch in the wrapped and page views: how far to scroll so the playhead's line (`top`..`bot`)
/// shows in `view`; None when it already does (or Catch doesn't apply).
fn catch_scroll(on: bool, top: f32, bot: f32, view: egui::Rangef) -> Option<f32> {
    if !on || (top >= view.min && bot <= view.max) {
        return None;
    }
    Some(top - view.min - 8.0)
}

#[derive(Clone)]
struct Line {
    b0: u32,
    b1: u32,
    xs: Vec<f32>,
    top: f32,
    x_start: f32,
    first: bool,
    /// The first line of its page (Page view; the first line otherwise).
    page_first: bool,
    /// Layout ▸ Bar Start / End Spacing: room before a bar's first and after its last note.
    pad: (f32, f32),
}

impl Line {
    /// Where a tick is on screen (notes sit between the bar's start and end spacing).
    fn x_of(&self, tick: f32, bar_t: f32) -> f32 {
        let b = (tick / bar_t).floor();
        let k = (b as i64 - self.b0 as i64).clamp(0, self.xs.len() as i64 - 2) as usize;
        let frac = tick / bar_t - (self.b0 as f32 + k as f32);
        let (a, z) = self.span(k);
        a + (z - a) * frac
    }
    /// A bar line's place (the bar's start, without the spacing before the first note).
    fn bar_x(&self, tick: f32, bar_t: f32) -> f32 {
        let b = (tick / bar_t).floor();
        let k = (b as i64 - self.b0 as i64).clamp(0, self.xs.len() as i64 - 2) as usize;
        let frac = tick / bar_t - (self.b0 as f32 + k as f32);
        self.xs[k] + (self.xs[k + 1] - self.xs[k]) * frac
    }
    /// Bar k's note area: its start moved right by Bar Start Spacing, its end left by Bar End
    /// Spacing (never more than the bar's width allows).
    fn span(&self, k: usize) -> (f32, f32) {
        let w = self.xs[k + 1] - self.xs[k];
        let (s, e) = self.pad;
        let room = (w * 0.8).max(0.0);
        let sc = if s + e > room && s + e > 0.0 { room / (s + e) } else { 1.0 };
        (self.xs[k] + s * sc, self.xs[k + 1] - e * sc)
    }
    fn tick_of(&self, x: f32, bar_t: f32) -> f32 {
        let k = self.xs.windows(2).position(|w| x < w[1]).unwrap_or(self.xs.len().saturating_sub(2));
        let (a, z) = self.span(k);
        let w = (z - a).max(1.0);
        (self.b0 as f32 + k as f32 + (x - a) / w) * bar_t
    }
}

/// The clef a row uses from `tick`: the last clef change at or before it, else the style's.
/// Whether a staff of a style is a Drum.N or no clef.N staff.
fn is_drum_clef(def: &lg_core::staffstyle::StaffStyleDef, staff: usize) -> bool {
    def.staffs.get(staff).is_some_and(|sd| sd.clef_name().starts_with("Drum.") || sd.clef_name().starts_with("no clef."))
}

/// A no clef.N staff: no clef is drawn.
fn no_clef(row: &Row) -> bool {
    row.def.staffs.get(row.staff).is_some_and(|sd| sd.clef_name().starts_with("no clef."))
}

fn n_lines_of(def: &lg_core::staffstyle::StaffStyleDef, staff: usize) -> u8 {
    def.staffs.get(staff).map_or(5, |sd| sd.lines())
}

fn clef_at(app: &App, row: &Row, tick: u32) -> (nt::Clef, i8) {
    let base = match row.def.staffs.get(row.staff) {
        Some(sd) => {
            let (c, o) = crate::scorestyle::nt_clef(sd.clef_name());
            (c, o.clamp(-2, 2))
        }
        None => (row.style.clefs[row.staff.min(row.style.clefs.len() - 1)], row.style.octave),
    };
    let Some(ts) = app.project.as_ref().and_then(|p| p.score.track(row.id)) else { return base };
    ts.symbols.iter().filter(|s| s.kind == SymbolKind::Clef && s.staff as usize == row.staff && s.tick <= tick).max_by_key(|s| s.tick).map_or(base, |s| (clef_named(&s.text), 0))
}

pub fn clef_named(name: &str) -> nt::Clef {
    match name {
        "Bass" => nt::Clef::Bass,
        "Alto" => nt::Clef::Alto,
        "Tenor" => nt::Clef::Tenor,
        "Percussion" => nt::Clef::Percussion,
        _ => nt::Clef::Treble,
    }
}

/// A staff style by name: the project's own, else Logic's.
pub fn style_named(app: &App, name: &str) -> Option<nt::StaffStyle> {
    let own = app.project.as_ref().is_some_and(|p| p.score.staff_styles.iter().any(|d| d.name == name));
    if !own {
        if let Some(s) = nt::StaffStyle::by_name(name) {
            return Some(s);
        }
    }
    crate::scorestyle::def_named(app, name).map(|d| crate::scorestyle::to_nt(&d))
}

/// A region's own staff style (Region inspector Style with the region selected), if it has
/// one: the style and its definition.
pub fn region_style(app: &App, id: u64, start: u32) -> Option<(nt::StaffStyle, lg_core::staffstyle::StaffStyleDef)> {
    let name = app.project.as_ref()?.score.track(id)?.region_styles.get(&start)?.clone();
    let s = style_named(app, &name)?;
    Some((s, crate::scorestyle::def_named(app, s.name).unwrap_or_else(|| crate::scorestyle::builtin_def(s))))
}

/// The staff style a track uses (its own, or Logic's automatic choice by range).
pub fn style_of(app: &App, t: usize) -> nt::StaffStyle {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return nt::StaffStyle::ALL[0] };
    if let Some(name) = app.project.as_ref().and_then(|p| p.score.track(tr.extra.id)).map(|ts| ts.style.clone()).filter(|n| !n.is_empty()) {
        if let Some(s) = style_named(app, &name) {
            return s;
        }
    }
    let pitches: Vec<u8> = tr.regions.iter().flat_map(|r| r.notes.iter().map(|n| n.pitch)).collect();
    let lname = tr.name.to_lowercase();
    if tr.kind == lg_core::TrackKind::Drummer || ["drum", "kit", "beat", "perc"].iter().any(|w| lname.contains(w)) {
        return nt::StaffStyle::by_name("# Drums").unwrap_or(nt::StaffStyle::ALL[0]);
    }
    let piano = ["piano", "keys", "grand", "steinway", "rhodes", "clav", "organ", "harpsichord"].iter().any(|w| lname.contains(w));
    nt::StaffStyle::auto(&pitches, piano)
}

/// The definition of the style a track uses.
pub fn def_of(app: &App, t: usize) -> lg_core::staffstyle::StaffStyleDef {
    let s = style_of(app, t);
    crate::scorestyle::def_named(app, s.name).unwrap_or_else(|| crate::scorestyle::builtin_def(s))
}

/// The display Quantize a track reads with.
pub(crate) fn quant_of(app: &App, id: u64) -> (usize, bool, bool) {
    let ts = app.project.as_ref().and_then(|p| p.score.track(id));
    // (a region with no parameters of its own: the Insert Defaults)
    let Some(t) = ts else { return crate::scoreattr::defaults_quant(app) };
    let q = nt::Quant::CHOICES.iter().position(|c| c.0 == t.quantize).unwrap_or(9);
    (q, !t.no_interpretation, t.syncopation)
}

/// The tracks the Score shows: the score set, every MIDI track (Explode Folders), or the
/// selected region's track.
/// A track's user rests on a staff (Part box rests, kept as score symbols).
pub fn user_rests(app: &App, id: u64, staff: usize) -> Vec<nt::UserRest> {
    let Some(ts) = app.project.as_ref().and_then(|p| p.score.track(id)) else { return Vec::new() };
    ts.symbols.iter().filter(|s| s.kind == SymbolKind::Rest && s.staff as usize == staff).filter_map(|s| Some(nt::UserRest { pos: s.tick, value: rest_value(&s.text)? })).collect()
}

/// A user rest symbol's value ("8 1": a dotted eighth).
pub fn rest_value(text: &str) -> Option<nt::Value> {
    let mut w = text.split_whitespace();
    let base: u8 = w.next()?.parse().ok().filter(|b: &u8| b.is_power_of_two() && *b <= 128)?;
    let dots: u8 = w.next().and_then(|d| d.parse().ok()).unwrap_or(0).min(2);
    Some(nt::Value { base, dots })
}

/// The region's Max. Dots (Score inspector), 1 by default.
pub fn max_dots_of(app: &App, id: u64) -> u8 {
    app.project.as_ref().and_then(|p| p.score.track(id)).map_or_else(|| crate::scoreattr::defaults().max_dots, |t| if t.max_dots == 0 { 1 } else { t.max_dots - 1 })
}

fn shown_tracks(app: &App, st: &State) -> Vec<usize> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let hide_muted = crate::scoreset::fmt(&app.proj).hide_muted_tracks;
    let midi = |t: &lg_core::Track| t.kind != lg_core::TrackKind::Audio && t.regions.iter().any(|r| r.audio.is_none()) && !(hide_muted && t.mute);
    // (a project score set: its instruments in its own order)
    if let Some(set) = st.set.and_then(|k| p.score.sets.get(k)) {
        return set.entries.iter().filter_map(|e| p.tracks.iter().position(|t| t.extra.id == e.track)).filter(|&i| midi(&p.tracks[i])).collect();
    }
    if let Some(set) = &st.score_set {
        let v: Vec<usize> = p.tracks.iter().enumerate().filter(|(_, t)| set.contains(&t.extra.id) && midi(t)).map(|(i, _)| i).collect();
        if !v.is_empty() {
            return v;
        }
    }
    if st.explode_folders || st.all_level {
        return p.tracks.iter().enumerate().filter(|(_, t)| midi(t)).map(|(i, _)| i).collect();
    }
    // (regions of several tracks selected: those tracks, in track order)
    if st.pinned.is_none() {
        let mut sel: Vec<usize> = app.selected_regions.iter().map(|x| x.0).filter(|&t| p.tracks.get(t).is_some_and(|tr| midi(tr))).collect();
        sel.sort_unstable();
        sel.dedup();
        if sel.len() > 1 {
            return sel;
        }
    }
    if st.pinned.is_none() && app.selected_region.is_none() && app.selected_regions.is_empty() {
        if let Some(h) = st.held.as_ref().filter(|h| h.iter().all(|&t| p.tracks.get(t).is_some_and(|tr| midi(tr)))) {
            return h.clone();
        }
    }
    st.pinned.or(app.selected_region).map(|(t, _)| vec![t]).filter(|v| v.iter().all(|&t| p.tracks.get(t).is_some_and(|tr| !(hide_muted && tr.mute)))).unwrap_or_default()
}

/// The rows for the shown tracks, with their vertical offsets (in staff spaces × sp).
fn rows_for(app: &App, st: &State, tracks: &[usize], sp: f32) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut off = 4.0 * sp;
    let mut prev_below = 0.0;
    for (k, &t) in tracks.iter().enumerate() {
        let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { continue };
        let style = style_of(app, t);
        let def = std::sync::Arc::new(def_of(app, t));
        // (space above and below each staff, Staff Style window, in half spaces)
        let above = |s: usize| def.staffs.get(s).map_or(0.0, |x| x.above as f32) * sp / 2.0;
        let below = |s: usize| def.staffs.get(s).map_or(0.0, |x| x.below as f32) * sp / 2.0;
        if k > 0 {
            off += 12.0 * sp + prev_below + above(0);
        } else {
            off += above(0);
        }
        let n = style.clefs.len();
        prev_below = below(n.saturating_sub(1));
        for s in 0..n {
            let voices: &[Option<u8>] = if st.explode_poly { &[Some(0), Some(1)] } else { &[None] };
            for (vk, &v) in voices.iter().enumerate() {
                if s > 0 && vk == 0 {
                    off += 10.0 * sp + below(s - 1) + above(s);
                } else if vk > 0 {
                    off += 10.0 * sp;
                }
                let entry = st.set.and_then(|k| app.project.as_ref()?.score.sets.get(k)?.entry(tr.extra.id).cloned()).unwrap_or_default();
                let name = if entry.full.is_empty() { tr.name.clone() } else { entry.full.clone() };
                rows.push(Row { t, id: tr.extra.id, staff: s, voice: v, style, def: def.clone(), name, short: entry.short.clone(), bracket: entry.bracket, barline: entry.barline, barline_start: entry.barline_start, brace: n > 1 && s == 0 && vk == 0, off });
            }
        }
    }
    rows
}

/// The notes of a region a row shows, as lg-notation reads them (written pitch, attributes),
/// split into voices: (notes, voice of each).
fn row_notes(app: &App, row: &Row, region: &lg_core::Region) -> Vec<(nt::NoteIn, u8)> {
    let score = app.project.as_ref().map(|p| &p.score);
    let hide_muted = crate::scoreset::fmt(&app.proj).hide_muted_notes;
    // (a mapped style: only keys in a drum group show)
    let drums = row.def.mapped.then(|| crate::scoredrums::rows_for(app, row.t));
    // (and a note's drum group picks its voice, where the style lists the group)
    let voice_of = |pitch: u8, chan: u8| drums.as_ref().and_then(|d| row.def.group_voice(&d.get(pitch as usize)?.group)).map_or_else(|| row.def.voice_for(pitch, chan), |g| g.0);
    let mine: Vec<nt::NoteIn> = region
        .notes
        .iter()
        .enumerate()
        .filter(|(_, n)| !(hide_muted && n.muted) && row.def.in_range(n.pitch) && row.def.takes(n.channel))
        .filter(|(_, n)| drums.as_ref().is_none_or(|d| crate::scoredrums::shown(d, n.pitch)))
        .filter(|(_, n)| {
            let a = score.map(|s| s.attr(row.id, n.pos, n.pitch)).unwrap_or_default();
            let staff = match a.staff {
                1 => 0,
                -1 => row.style.clefs.len() - 1,
                // the style's voices (split pitch, MIDI channel) put it on a staff
                _ => row.def.voices.get(voice_of(n.pitch, n.channel)).map_or(0, |v| v.staff as usize).min(row.def.staffs.len().saturating_sub(1)),
            };
            staff == row.staff
        })
        .map(|(i, n)| {
            let a = score.map(|s| s.attr(row.id, n.pos, n.pitch)).unwrap_or_default();
            // the voice's Stem, Tie and Beam where the note has no attribute of its own
            let v = row.def.voices.get(voice_of(n.pitch, n.channel)).cloned().unwrap_or_default();
            let stem = if a.stem != 0 { a.stem } else { [0, 1, -1, 2][v.stem.min(3) as usize] };
            let tie = if a.tie != 0 { a.tie } else { [0, 1, -1][v.tie.min(2) as usize] };
            let beam = if a.beam != 0 { a.beam } else if v.beam == 2 { -1 } else { 0 };
            nt::NoteIn { index: i, pitch: row.style.written(n.pitch), pos: n.pos, len: n.len, spell: a.spell, stem, beam, interp: a.interp, synco: a.synco, tie, acc: a.accidental, indep: a.independent }
        })
        .collect();
    // several voices on the staff in the style: each note in its own; else automatic separation
    let on_staff = row.def.voices_on(row.staff);
    if on_staff.len() > 1 {
        let chan: Vec<u8> = mine.iter().map(|x| region.notes.get(x.index).map_or(0, |n| n.channel)).collect();
        let voices: Vec<u8> = mine.iter().zip(chan).map(|(x, c)| {
            let vi = voice_of(region.notes.get(x.index).map_or(x.pitch, |n| n.pitch), c);
            (on_staff.iter().position(|&k| k == vi).unwrap_or(0) > 0) as u8
        }).collect();
        return mine.into_iter().zip(voices).collect();
    }
    let voices = nt::split_voices(&mine);
    mine.into_iter().zip(voices).collect()
}

fn engrave_rows(app: &App, rows: &[Row]) -> Vec<Seg> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    // (the signature map: each time signature change starts its own engraving segment)
    let tmap = lg_core::timeline::Map::of(p);
    let sig_cuts = crate::sigchange::score_cuts(p, &tmap);
    let bar_floor = |t: u32| tmap.bar_of(t).1;
    let bar_ceil = |t: u32| { let (_, s, g) = tmap.bar_of(t.saturating_sub(1)); s + lg_core::timeline::Map::bar_len(g) };
    let first_key = nt::Key::parse(&p.key);
    let skeys = crate::sigchange::score_keys(p);
    let mut out = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        let Some(track) = p.tracks.get(row.t) else { continue };
        let (q, interp, synco) = quant_of(app, row.id);
        // where keys and clefs change (bars)
        let mut cuts: Vec<u32> = skeys.iter().map(|k| bar_floor(k.0)).collect();
        cuts.extend(sig_cuts.iter().copied());
        if let Some(ts) = p.score.track(row.id) {
            cuts.extend(ts.symbols.iter().filter(|s| s.kind == SymbolKind::Clef && s.staff as usize == row.staff).map(|s| bar_floor(s.tick)));
        }
        cuts.sort_unstable();
        cuts.dedup();
        let hide_muted = crate::scoreset::fmt(&app.proj).hide_muted_regions;
        let alone = rows.iter().all(|r| r.t == row.t);
        for (rix, region) in track.regions.iter().enumerate() {
            if region.audio.is_some() || (hide_muted && region.muted) {
                continue;
            }
            // (Region inspector ▸ Score ▸ Hide: shown only at the region's own level)
            let hidden = p.score.track(row.id).is_some_and(|x| x.hidden.contains(&region.start));
            if crate::scoreattr::region_left_out(hidden, alone && app.selected_region == Some((row.t, rix))) {
                continue;
            }
            let from = bar_floor(region.start);
            let to = bar_ceil((region.start + region.length).max(from + 1)).max(bar_ceil(from + 1));
            // (a region with a staff style of its own: engraved in it on the track's staff)
            let own_row;
            let row = match region_style(app, row.id, region.start) {
                Some((style, def)) => {
                    own_row = Row { style, def: std::sync::Arc::new(def), ..row.clone() };
                    &own_row
                }
                None => row,
            };
            let notes = row_notes(app, row, region);
            let two = notes.iter().any(|x| x.1 == 1);
            let mut bounds = vec![from];
            bounds.extend(cuts.iter().copied().filter(|&c| c > from && c < to));
            bounds.push(to);
            for w in bounds.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (clef, _) = clef_at(app, row, a);
                let key = nt::Key { fifths: skeys.iter().filter(|k| k.0 <= a).last().map_or(first_key.fifths, |k| k.1) };
                // (a staff without its key signature: accidentals beside each note)
                let key = if row.def.staffs.get(row.staff).is_none_or(|sd| sd.key) { crate::scorelayout::written_key(row.style, key) } else { nt::Key::default() };
                let (sig, grouping) = crate::sigchange::score_sig(p, &tmap, a);
                let mut opts = nt::Options::new(sig, key, nt::Quant::CHOICES[q].1, a, b);
                opts.grouping = grouping;
                opts.interpretation = interp;
                opts.syncopation = synco;
                opts.max_dots = max_dots_of(app, row.id);
                opts.tuplets = crate::scoretuplet::specs(app, row.id);
                opts.rests = user_rests(app, row.id, row.staff);
                // (Project Settings ▸ Score ▸ Clefs & Signatures: Show grace note accidentals —
                // courtesy accidentals in the bar after an altered note)
                opts.courtesy = crate::scoreext::with(|e| e.grace_acc);
                if row.def.mapped {
                    opts.drum_map = Some(crate::scoredrums::places(&crate::scoredrums::rows_for(app, row.t), Some(&row.def)));
                } else if is_drum_clef(&row.def, row.staff) {
                    // (a Drum / no clef staff of an ordinary style: the top line as in a bass clef)
                    opts.drum_map = Some(crate::scoredrums::bass_places());
                }
                // (No Overlap works on monophonic staff styles only: a staff with two voices
                // keeps its notes' lengths)
                let poly = two || row.def.voices.iter().filter(|v| v.staff as usize == row.staff).count() > 1;
                opts.no_overlap = !poly && p.score.track(row.id).map_or_else(|| crate::scoreattr::defaults().no_overlap, |x| !x.overlap);
                let voices: Vec<u8> = match row.voice {
                    Some(v) => vec![v],
                    None if two => vec![0, 1],
                    None => vec![0],
                };
                for v in voices {
                    let mut sel: Vec<nt::NoteIn> = notes.iter().filter(|x| x.1 == v || (row.voice.is_none() && !two)).map(|x| x.0).filter(|n| n.pos + n.len > a && n.pos < b).collect();
                    if two && row.voice.is_none() {
                        for n in sel.iter_mut().filter(|n| n.stem == 0) {
                            n.stem = if v == 0 { 1 } else { -1 };
                        }
                    }
                        let on_staff = row.def.voices_on(row.staff);
                    let vk = on_staff.get(v as usize).or(on_staff.first()).copied().unwrap_or(0);
                    let vdef = row.def.voices.get(vk).cloned().unwrap_or_default();
                    out.push(Seg { row: ri, rix, voice: nt::engrave(&sel, clef, &opts), from: a, hide_rests: (v == 1 && row.voice.is_none()) || vdef.rest == 1, vdef });
                }
            }
        }
    }
    out
}

/// The shown score engraved for export (scorexml.rs): per staff (track, staff, clef, voices
/// with every region's items in time order).
pub(crate) fn engraved_staffs(app: &App, st: &State) -> Vec<(usize, usize, nt::Clef, Vec<nt::Voice>)> {
    let mut st = st.clone();
    st.explode_poly = false;
    let tracks = shown_tracks(app, &st);
    let rows = rows_for(app, &st, &tracks, 8.0);
    let segs = engrave_rows(app, &rows);
    let mut out = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        let mut voices: Vec<nt::Voice> = vec![nt::Voice::default(), nt::Voice::default()];
        let mut mine: Vec<&Seg> = segs.iter().filter(|s| s.row == ri).collect();
        mine.sort_by_key(|s| s.from);
        for seg in mine {
            let v = &mut voices[seg.hide_rests as usize];
            let base = v.items.len();
            let nb = v.beams.len();
            v.items.extend(seg.voice.items.iter().cloned().map(|mut it| {
                it.beam = it.beam.map(|b| b + nb);
                it
            }));
            v.beams.extend(seg.voice.beams.iter().cloned().map(|mut b| {
                b.items.iter_mut().for_each(|i| *i += base);
                b
            }));
            v.tuplets.extend(seg.voice.tuplets.iter().cloned().map(|mut t| {
                t.first += base;
                t.last += base;
                t
            }));
        }
        if voices[1].items.is_empty() {
            voices.pop();
        }
        out.push((row.t, row.staff, row.style.clefs[row.staff.min(row.style.clefs.len() - 1)], voices));
    }
    out
}

/// Where a staff position is on a staff whose bottom line is at `bottom`.
fn y_at(bottom: f32, pos: i32, sp: f32) -> f32 {
    bottom - pos as f32 * sp / 2.0
}

/// The colour of a note in the View ▸ Colors mode (and its own Color attribute), in the
/// project's Colors pane palette (scorecolors.rs).
fn note_color(pal: &crate::scorecolors::Palette, colors: Colors, n: &Note, voice: u8, attr: &NoteAttr) -> Color32 {
    match colors {
        Colors::BlackWhite => INK,
        Colors::Pitch => pal.of_pitch(n.pitch),
        Colors::Velocity => pal.of_velocity(n.velocity),
        // (Show Voice Assignment: each voice in a User Palette colour)
        Colors::Voice => pal.user[(voice as usize + 1) % 16],
        Colors::Normal => match attr.color {
            // (a note's own Pitch / Velocity Color, Color 0–15 from the User Palette)
            17 => note_color(pal, Colors::Pitch, n, voice, attr),
            18 => note_color(pal, Colors::Velocity, n, voice, attr),
            0 => INK,
            c => pal.user[(c as usize - 1) % 16],
        },
    }
}

/// The page rulers' unit in centimetres: 1, or 2.54 with Display distance values in inches.
pub fn ruler_unit_cm(v: &crate::settings::Values) -> f32 {
    if v.on("Score /  / Display distance values in inches") { 2.54 } else { 1.0 }
}

pub const SELECTION_COLOR: &str = "Score /  / Selection Color:";

/// Settings ▸ Score ▸ Selection Color: the colour selected Score objects take (Logic's green
/// until one is picked; Reset goes back to it).
pub fn selection_color(v: &crate::settings::Values) -> Color32 {
    let h = v.get(SELECTION_COLOR);
    u32::from_str_radix(h.trim_start_matches('#'), 16).ok().filter(|_| h.trim_start_matches('#').len() == 6).map_or(Color32::from_rgb(0x80, 0xb0, 0x66), |x| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8))
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let ruler_cm = ruler_unit_cm(&app.logic_settings);
    let pal = crate::scorecolors::Palette::from(&app.proj);
    let ctx = ui.ctx().clone();
    let mut st = state(&ctx);
    // a print / PDF / Camera job: this frame draws every page for it (scorepdf.rs)
    st.printing = st.print_job.is_some() && st.view == View::Page;
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let tabs_r = Rect::from_min_size(area.min, vec2(area.width(), TABS_H));
    tabs(app, ui, tabs_r, EditorTab::Score);
    // (opening the Score Editor with regions of several instruments selected makes a score set)
    {
        let (pass, seen) = (ctx.cumulative_pass_nr(), egui::Id::new("lg-score-last-pass"));
        let opened = ctx.data(|d| d.get_temp::<u64>(seen)).is_none_or(|l| pass > l + 1);
        ctx.data_mut(|d| d.insert_temp(seen, pass));
        if opened && st.set.is_none() && st.score_set.is_none() && st.pinned.is_none() && !st.explode_folders && !st.all_level {
            let mut sel: Vec<usize> = app.project.as_ref().map(|p| app.selected_regions.iter().map(|x| x.0).filter(|&t| p.tracks.get(t).is_some_and(|tr| tr.kind != lg_core::TrackKind::Audio && tr.regions.iter().any(|r| r.audio.is_none()))).collect()).unwrap_or_default();
            sel.sort_unstable();
            sel.dedup();
            let ids: Vec<u64> = app.project.as_ref().map(|p| sel.iter().map(|&t| p.tracks[t].extra.id).collect()).unwrap_or_default();
            if let Some(k) = crate::scoresetwin::auto_set(app, &ids) {
                st.set = Some(k);
            }
        }
    }
    if app.selected_region.is_some() || !app.selected_regions.is_empty() {
        st.held = None;
    }
    let tracks = shown_tracks(app, &st);
    // (the Symbol Font setting; the Score or Parts page layout for what shows)
    crate::scorefont::sync(&ctx, &app.proj.get(crate::scorefont::KEY));
    let set_parts = st.set.and_then(|k| app.project.as_ref()?.score.sets.get(k)).map(|s| s.part_layout);
    // (line / page breaks and local margins belong to the score set or the extracted part shown)
    if let Some(p) = app.project.as_mut() {
        let key = match (st.set.filter(|&k| k < p.score.sets.len()), &st.score_set) {
            (Some(k), _) => lg_core::setlayout::LayoutKey::Set(k),
            (None, Some(_)) if tracks.len() == 1 => p.tracks.get(tracks[0]).map_or(Default::default(), |t| lg_core::setlayout::LayoutKey::Part(t.extra.id)),
            _ => Default::default(),
        };
        if p.score.active_layout != key {
            p.score.active_layout = key;
        }
    }
    crate::scoreset::use_parts(crate::scoreset::parts_for(set_parts, if st.all_level || st.explode_folders { 2 } else { tracks.len() }));
    let Some(&first_t) = tracks.first() else {
        p.text(area.center(), Align2::CENTER_CENTER, "Select a MIDI region to see its score", look::regular(14.0), look::text_dim());
        return;
    };
    if app.selected_region.is_some_and(|(t, r)| app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_some_and(|r| r.audio.is_some())) {
        p.text(area.center(), Align2::CENTER_CENTER, "An audio region has no score", look::regular(14.0), look::text_dim());
        return;
    }
    let (sig, project_name) = app.project.as_ref().map(|p| (p.signature, p.name.clone())).unwrap_or(((4, 4), String::new()));
    let bar_t = lg_core::project::bar_ticks(sig) as f32;
    let cur_t = app.selected_region.map_or(first_t, |x| x.0);


    // the local menus: Layout / Edit / Functions / View
    let local = Rect::from_min_size(pos2(area.min.x, tabs_r.max.y), vec2(area.width(), LOCAL_H));
    p.rect_filled(local, 0.0, look::header_bg());
    let menus_end = ui.scope_builder(egui::UiBuilder::new().max_rect(local.shrink2(vec2(10.0, 2.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        crate::scorelevel::in_score_menu(true);
        crate::menus::local_bar(app, ui, &[("Layout", "score-Layout"), ("Edit", "score-Edit"), ("Functions", "score-Functions"), ("View", "score-View")]);
        crate::scorelevel::in_score_menu(false);
        ui.cursor().min.x
    }).inner;
    // the Link button, the Tool menus and the zoom slider
    // (MIDI In and MIDI Out first: scorebar.rs; Catch is with Link in scoretools.rs)
    let bar_x = crate::scorebar::buttons(app, ui, local, menus_end + 8.5);
    crate::scoretools::bar(ui, local, bar_x, &mut st);
    // (the Display Level button: up from a region's track to every instrument track)
    if std::mem::take(&mut st.level_up) {
        crate::scorelevel::up(app, &mut st);
    }
    // (Link off: the Score keeps the region it shows; on, it follows the selection)
    if st.link == 0 {
        if st.pinned.is_none() {
            st.pinned = app.selected_region;
        }
    } else {
        st.pinned = None;
    }
    // the Part box strip
    // (the Part box and the region's Score parameters are in the Score inspector: scoreinsp.rs)
    let part = Rect::from_min_size(pos2(area.min.x, local.max.y), vec2(area.width(), 0.0));
    let linear = st.view == View::Linear;
    // the Score project settings (scoreset.rs); the View menu's Instrument Names shows full
    // names beside the staffs as well
    let fmt = crate::scoreset::fmt(&app.proj);
    crate::scorelayout::set_opts(&app.proj);
    let lay = crate::scorelayout::with(|o| o.clone());
    // (Clefs & Signatures: Show naturals, key and clef warnings at line breaks)
    let cs_opts = crate::scorelayout::with(|o| (o.naturals, o.warn_key, o.warn_clef));
    // (the text styles page numbers, bar numbers and instrument names are drawn in)
    let el_styles = app.project.as_ref().map(|p| p.score.styles()).unwrap_or_default();
    crate::scorelayout::set_styles(&el_styles);
    let names_on = st.names || fmt.names;
    let names_beside = st.names || (fmt.names && !fmt.names_above);
    let head_w = if linear { HEAD_W + if names_on { 80.0 } else { 0.0 } } else { 0.0 };
    let ruler_h = if linear { RULER_H } else { 0.0 };
    let ruler = Rect::from_min_max(pos2(area.min.x + head_w, part.max.y), pos2(area.max.x, part.max.y + ruler_h));
    // (the automation lane, when shown, takes the bottom of the area)
    let auto_h = if crate::scoreattr::automation_shown(&ctx) && st.view == View::Linear && !st.printing { crate::scoreattr::AUTO_H } else { 0.0 };
    // (the Score's own global tracks, Linear view: markers, signatures, tempo)
    let glob_h = if linear && !st.printing { crate::scorelevel::globals_height(&st) } else { 0.0 };
    let glob = Rect::from_min_max(pos2(area.min.x, ruler.max.y), pos2(area.max.x, ruler.max.y + glob_h));
    let body = Rect::from_min_max(pos2(area.min.x, ruler.max.y + glob_h), pos2(area.max.x, area.max.y - auto_h));
    let head = Rect::from_min_max(body.min, pos2(area.min.x + head_w, body.max.y));
    let music = Rect::from_min_max(pos2(head.max.x, body.min.y), body.max);

    // scrolling and zoom (⌘ + wheel or a pinch zooms the staff, Shift + wheel scrolls in time)
    if ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| body.contains(h) || ruler.contains(h)) {
        let (scroll, zoom, cmd, shift) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command, i.modifiers.shift));
        if cmd && scroll.y != 0.0 {
            let f = 1.0 + scroll.y * 0.003;
            st.space = (st.space * f).clamp(3.0, 24.0);
            st.bar_w = (st.bar_w * f).clamp(80.0, 2400.0);
        } else if (zoom - 1.0).abs() > 0.001 {
            st.space = (st.space * zoom).clamp(3.0, 24.0);
            st.bar_w = (st.bar_w * zoom).clamp(80.0, 2400.0);
        } else if shift && linear {
            st.scroll_x = (st.scroll_x - scroll.y / st.bar_w).max(0.0);
        } else {
            if linear {
                st.scroll_x = (st.scroll_x - scroll.x / st.bar_w).max(0.0);
            }
            st.scroll_y = (st.scroll_y - scroll.y).clamp(-400.0, 100_000.0);
        }
    }
    // Catch: Linear view follows the playhead while playing (unless paged away from it)
    if linear && st.catch && app.playing() && !app.catch_off && st.bar_w > 0.0 {
        st.scroll_x = crate::scorebar::follow(st.scroll_x, music.width() / st.bar_w, app.position() as f32 / bar_t);
    }
    // the region in view when it isn't
    if let (true, Some((ti, ri))) = (linear, app.selected_region) {
        if let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(ti)?.regions.get(ri)) {
            let first_bar = (rg.start as f32 / bar_t).floor();
            if (first_bar < st.scroll_x || first_bar > st.scroll_x + music.width() / st.bar_w - 1.0) && !ctx.data(|d| d.get_temp::<(usize, usize)>(egui::Id::unique("lg-score-seen"))).is_some_and(|x| x == (ti, ri)) {
                st.scroll_x = (first_bar - 0.15).max(0.0);
            }
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("lg-score-seen"), (ti, ri)));
        }
    }
    // the Page view shows a whole page's width (zoom in from there)
    let set_scale = st.set.and_then(|k| app.project.as_ref()?.score.sets.get(k)).map_or(1.0, |s| s.scale.clamp(25, 250) as f32 / 100.0);
    let sp = if st.view == View::Page { st.space.min((music.width() - 24.0) / 120.0).max(3.0) } else { st.space } * set_scale;
    let rows = rows_for(app, &st, &tracks, sp);
    let block_h = rows.last().map_or(4.0 * sp, |r| r.off) + 4.0 * sp;
    let segs = engrave_rows(app, &rows);
    let key0 = app.project.as_ref().map_or(nt::Key::default(), |p| nt::Key::parse(&p.key));
    let score_keys = app.project.as_ref().map(crate::sigchange::score_keys).unwrap_or_default();
    let key_at = |tick: u32| nt::Key { fifths: score_keys.iter().filter(|k| k.0 <= tick).last().map_or(key0.fifths, |k| k.1) };

    // the bars the shown tracks cover
    let (bar_lo, bar_hi) = {
        let mut lo = u32::MAX;
        let mut hi = 0;
        if let Some(p) = app.project.as_ref() {
            for &t in &tracks {
                for r in p.tracks[t].regions.iter().filter(|r| r.audio.is_none()) {
                    lo = lo.min(r.start / bar_t as u32);
                    hi = hi.max((r.start + r.length).div_ceil(bar_t as u32));
                }
            }
        }
        if lo == u32::MAX { (0, 1) } else { (lo, hi.max(lo + 1)) }
    };

    // multiple rests: each shown track's, and the bars all of them cover
    let mut multi: std::collections::HashMap<usize, Vec<(u32, u32, bool, usize)>> = Default::default();
    for &t in &tracks {
        multi.insert(t, multi_rests(app, t, bar_t as u32, bar_hi));
    }
    let merged = if multi.values().any(|v| !v.is_empty()) { merged_bars(&tracks.iter().map(|t| multi[t].clone()).collect::<Vec<_>>()) } else { Default::default() };
    let multi_hidden = |t: usize, bar: u32| multi.get(&t).is_some_and(|v| v.iter().any(|m| bar >= m.0 && bar < m.0 + m.1));

    // paper
    let mp = ui.painter_at(music);
    let headp = ui.painter_at(head);
    mp.rect_filled(music, 0.0, PAPER);
    if linear {
        headp.rect_filled(head, 0.0, PAPER);
        p.vline(head.max.x, body.y_range(), Stroke::new(1.0, Color32::from_gray(0x30)));
    }
    // a line's header: clef, key, time signature
    let header_w = |key: nt::Key, time: bool| (3.6 + key.fifths.unsigned_abs() as f32 * 1.1 + if time { 2.8 } else { 0.6 }) * sp;
    // the lines (systems)
    let mut lines: Vec<Line> = Vec::new();
    let mut pages: Vec<Rect> = Vec::new();
    let mut layout_sys: Vec<crate::scorebreak::Sys> = Vec::new();
    match st.view {
        View::Linear => {
            let top = body.min.y + 5.0 * sp + st.headroom * sp + ((body.height() - block_h - 10.0 * sp - st.headroom * sp) / 2.0).max(0.0) - st.scroll_y;
            let (sx, bw) = (st.scroll_x, st.bar_w);
            let b0 = sx.floor().max(0.0) as u32;
            let n = (music.width() / bw).ceil() as u32 + 2;
            let xs = (0..=n).map(|k| music.min.x + ((b0 + k) as f32 - sx) * bw).collect();
            lines.push(Line { b0, b1: b0 + n, xs, top, x_start: music.min.x, first: true, page_first: true, pad: bar_pad(sp) });
        }
        View::Wrapped | View::Page => {
            // (Page Setup: the paper's proportions)
            let (pw, ph) = crate::scorepdf::paper(&st);
            let page_w = if st.landscape { 170.0 * sp } else { 120.0 * sp };
            let page_h = page_w * ph / pw;
            let names_w = if names_beside { 9.0 * sp } else { 0.0 };
            // (Global: the page margins; the wrapped view keeps a narrow edge)
            let margins = |pg: usize| if st.view == View::Page { let (l, r) = fmt.margins(pg); (l * sp + names_w, r * sp) } else { (2.0 * sp + names_w, 2.0 * sp) };
            let (ml, mr) = margins(0);
            let width = if st.view == View::Page { page_w - ml - mr } else { music.width() - ml - mr };
            let widths: Vec<f32> = (bar_lo..bar_hi)
                .map(|b| segs.iter().filter(|s| (s.from / bar_t as u32) <= b).map(|s| nt::bar_width(&s.voice, b - s.from / bar_t as u32, sp)).fold(12.0 * sp, f32::max))
                // (Global ▸ Constant / Proportional Spacing)
                .map(|w| crate::scorelayout::bar_width(w, bar_t / 960.0, sp, &lay))
                .collect();
            // (multiple rests in every shown track: their bars drawn as one, wide enough for it)
            let widths: Vec<f32> = widths.iter().enumerate().map(|(k, &w)| {
                let b = bar_lo + k as u32;
                if merged.contains(&b) { 0.0 } else if merged.contains(&(b + 1)) { w.max(16.0 * sp) } else { w }
            }).collect();
            let hw = header_w(key0, true);
            // (manual Line / Page Break and No Line Break symbols)
            let breaks = app.project.as_ref().map(|p| p.score.breaks_view().clone()).unwrap_or_default();
            let local = app.project.as_ref().map(|p| p.score.margins_view().clone()).unwrap_or_default();
            let local_at = |k: usize| if st.view == View::Page { local.get(&(bar_lo + k as u32)).copied().unwrap_or((0.0, 0.0)) } else { (0.0, 0.0) };
            let brk = |k: usize| match breaks.get(&(bar_lo + k as u32)) {
                Some(lg_core::score::Break::Line | lg_core::score::Break::Page) => 1,
                Some(lg_core::score::Break::NoLine) => -1,
                _ => 0,
            };
            let systems = crate::scorebreak::systems(&widths, &|k| (width - hw - (local_at(k).0 + local_at(k).1) * sp).max(20.0 * sp), fmt.max_bars, fmt.justify_last, &brk);
            let line_h = block_h + 7.0 * sp + fmt.line_dist * crate::scoreset::SP_PER_CM * sp;
            let x0 = if st.view == View::Page { music.min.x + ((music.width() - page_w) / 2.0).max(12.0) } else { music.min.x };
            let tops: Vec<(usize, f32)> = if st.view == View::Page {
                let cm = crate::scoreset::SP_PER_CM * sp;
                let page_brk = |l: usize| match systems.get(l).and_then(|x| breaks.get(&(bar_lo + x.0 as u32))) {
                    Some(lg_core::score::Break::Page) => 1,
                    Some(lg_core::score::Break::NoPage) => -1,
                    _ => 0,
                };
                nt::paginate_breaks(systems.len(), line_h, page_h, fmt.top * cm, fmt.bottom * cm, fmt.header * cm, &page_brk)
            } else {
                (0..systems.len()).map(|k| (0, 4.0 * sp + k as f32 * line_h)).collect()
            };
            let n_pages = tops.last().map_or(1, |t| t.0 + 1);
            st.pages = n_pages;
            // (Show Pages in Pairs: facing pages side by side when two fit)
            let gap = 2.0 * sp;
            let paired = st.pairs && music.width() >= 2.0 * page_w + gap + 24.0;
            if let Some(pg) = st.goto_page.take() {
                let row = if paired { pg.min(n_pages - 1) / 2 } else { pg.min(n_pages - 1) };
                st.scroll_y = (row as f32 * (page_h + 4.0 * sp)).max(0.0);
                // the playhead to the page's first bar, unless playing (then Catch goes off)
                if let Some(k) = tops.iter().position(|t| t.0 == pg.min(n_pages - 1)) {
                    let tick = (bar_lo + systems.get(k).map_or(0, |x| x.0) as u32) as f64 * bar_t as f64;
                    if app.playing() {
                        app.catch_off = true;
                    } else {
                        app.locate(tick);
                    }
                }
            }
            if st.view == View::Page {
                for k in 0..n_pages {
                    let (row, px) = page_slot(k, paired, x0, music, page_w, gap);
                    let r = Rect::from_min_size(pos2(px, music.min.y + 12.0 + row as f32 * (page_h + 4.0 * sp) - st.scroll_y), vec2(page_w, page_h));
                    pages.push(r);
                }
            }
            for (li, &(b, n, scale)) in systems.iter().enumerate() {
                let (pg, y) = tops[li];
                let base_y = if st.view == View::Page { pages[pg].min.y } else { music.min.y + st.headroom * sp - st.scroll_y };
                let (lo, ro) = local_at(b);
                let xs_start = if st.view == View::Page { pages[pg].min.x } else { x0 } + margins(pg).0 + lo * sp;
                let page_first = li == 0 || tops[li - 1].0 != pg;
                let key = key_at((bar_lo + b as u32) * bar_t as u32);
                let key_on = li == 0 || (st.key_every_line && fmt.keys.on(page_first, li == 0));
                let hw = header_w(if key_on { key } else { nt::Key::default() }, fmt.times.on(page_first, li == 0));
                let mut xs = vec![xs_start + hw];
                for k in 0..n {
                    let last = *xs.last().unwrap_or(&0.0);
                    xs.push(last + widths[b + k] * scale);
                }
                if st.view == View::Page {
                    let (page_x, base_l) = (pages[pg].min.x, pages[pg].min.x + margins(pg).0);
                    layout_sys.push(crate::scorebreak::Sys { b0: bar_lo + b as u32, b1: bar_lo + (b + n) as u32, xs: xs.clone(), top: base_y + y + 5.0 * sp, bottom: base_y + y + 5.0 * sp + block_h, base_l, base_r: pages[pg].max.x - margins(pg).1, page_x, hw, lo, ro });
                }
                lines.push(Line { b0: bar_lo + b as u32, b1: bar_lo + (b + n) as u32, xs, top: base_y + y + 5.0 * sp, x_start: xs_start, first: li == 0, page_first, pad: bar_pad(sp) });
            }
        }
    }
    // pages, their rulers and the title (a print frame: every page, from here on read back)
    let print_from = st.printing.then(|| ctx.graphics_mut(|g| g.entry(ui.layer_id()).next_idx().0));
    for (k, pr) in pages.iter().enumerate() {
        if !pr.intersects(music) && !st.printing {
            continue;
        }
        mp.rect_filled(pr.translate(vec2(2.0, 3.0)), 0.0, Color32::from_black_alpha(40));
        mp.rect_filled(*pr, 0.0, PAGE);
        if k == 0 {
            mp.text(pos2(pr.center().x, pr.min.y + 8.0 * sp), Align2::CENTER_CENTER, &project_name, look::semibold(3.0 * sp), INK);
        }
        // (Numbers & Names: the page number's side, top or bottom, distances, prefix)
        let set_name = st.set.and_then(|k| app.project.as_ref()?.score.sets.get(k)).map_or(if st.score_set.is_some() { "Score Set" } else { "All Instruments" }.to_string(), |s| s.name.clone());
        let set_name = set_name.as_str();
        if let Some(text) = fmt.page_text(k, &project_name, set_name, "Region") {
            let cm = crate::scoreset::SP_PER_CM * sp;
            let (hd, vd) = (fmt.page_hdist * cm, fmt.page_vdist * cm);
            let y = if fmt.page_top { pr.min.y + vd } else { pr.max.y - vd };
            let (x, al) = match fmt.page_side(k) {
                0 => (pr.min.x + hd, if fmt.page_top { Align2::LEFT_TOP } else { Align2::LEFT_BOTTOM }),
                1 => (pr.center().x, if fmt.page_top { Align2::CENTER_TOP } else { Align2::CENTER_BOTTOM }),
                _ => (pr.max.x - hd, if fmt.page_top { Align2::RIGHT_TOP } else { Align2::RIGHT_BOTTOM }),
            };
            mp.text(pos2(x, y), al, text, crate::scorelayout::element_font(&el_styles, "Page Numbers", 12.0, 1.6 * sp), INK);
        }
        if k == 0 && !st.printing {
            // the Header Space: a purple line above the first staff; drag it to change it
            let cm = crate::scoreset::SP_PER_CM * sp;
            crate::settings8::header_line(app, ui, &mp, *pr, fmt.top * cm, fmt.header, cm);
        }
        if st.margins_shown && !st.printing {
            // Show Margins: the page's margins, onscreen only
            let cm = crate::scoreset::SP_PER_CM * sp;
            let (l, r) = fmt.margins(k);
            let inner = Rect::from_min_max(pos2(pr.min.x + l * sp, pr.min.y + fmt.top * cm), pos2(pr.max.x - r * sp, pr.max.y - fmt.bottom * cm));
            mp.rect_stroke(inner, 0.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x30, 0x70, 0xe0, 150)), egui::StrokeKind::Middle);
        }
        if st.rulers {
            // centimetres (a staff space is 1.75 mm on a 21 cm page), or inches with Settings ▸
            // Score ▸ Display distance values in inches
            let cm = 10.0 / 1.75 * sp * ruler_cm;
            let top = Rect::from_min_size(pr.min - vec2(0.0, 2.2 * sp), vec2(pr.width(), 2.0 * sp));
            mp.rect_filled(top, 0.0, look::header_bg());
            let mut i = 0;
            while i as f32 * cm <= pr.width() {
                let x = pr.min.x + i as f32 * cm;
                mp.vline(x, top.max.y - sp..=top.max.y, Stroke::new(1.0, look::text_dim()));
                mp.text(pos2(x + 2.0, top.min.y + 1.0), Align2::LEFT_TOP, i.to_string(), look::regular(9.0), look::text_dim());
                i += 1;
            }
            let left = Rect::from_min_size(pr.min - vec2(2.2 * sp, 0.0), vec2(2.0 * sp, pr.height()));
            mp.rect_filled(left, 0.0, look::header_bg());
            let mut i = 0;
            while i as f32 * cm <= pr.height() {
                mp.hline(left.max.x - sp..=left.max.x, pr.min.y + i as f32 * cm, Stroke::new(1.0, look::text_dim()));
                i += 1;
            }
        }
    }

    // the ruler (linear)
    if linear {
        let rp = ui.painter_at(ruler);
        rp.rect_filled(ruler, 0.0, look::header_bg());
        rp.hline(ruler.x_range(), ruler.max.y - 0.5, Stroke::new(1.0, look::line()));
        let beats = sig.0.max(1) as i32;
        let l = &lines[0];
        for b in l.b0..l.b1 {
            for k in 0..beats {
                let x = l.x_of(b as f32 * bar_t + k as f32 * bar_t / beats as f32, bar_t);
                if k == 0 {
                    rp.vline(x, ruler.y_range(), Stroke::new(1.0, look::text_dim()));
                    rp.text(pos2(x + 4.0, ruler.min.y + 8.0), Align2::LEFT_CENTER, format!("{}", b + 1), look::semibold(12.0), look::text());
                } else {
                    rp.vline(x, ruler.max.y - 6.0..=ruler.max.y, Stroke::new(1.0, look::text_dim()));
                }
            }
        }
        let hp = ui.painter_at(Rect::from_min_max(pos2(area.min.x, part.max.y), pos2(head.max.x, ruler.max.y)));
        hp.rect_filled(Rect::from_min_max(pos2(area.min.x, part.max.y), pos2(head.max.x, ruler.max.y)), 0.0, look::header_bg());
    }

    // the background: clicks, double-clicks (insert), the right-click menu
    let bg = ui.interact(music, ui.scope_id().with("sc-bg"), Sense::click_and_drag());
    // the Tool menus' tools: Camera drags an area of the Page view to a PDF, Zoom toggles an
    // enlarged view, Pencil and Text insert with one click, Eraser deletes (notes, tuplets)
    let tool = st.tool_now(ui.input(|i| i.modifiers.command));
    if tool == 8 && st.view == View::Page {
        if bg.drag_started() {
            st.camera_from = bg.interact_pointer_pos();
        }
        if let (Some(a), Some(b)) = (st.camera_from, ui.input(|i| i.pointer.interact_pos())) {
            let r = Rect::from_two_pos(a, b);
            if !bg.drag_stopped() {
                mp.rect_stroke(r, 0.0, Stroke::new(1.0, look::accent()), egui::StrokeKind::Middle);
            }
            if bg.drag_stopped() {
                st.camera_from = None;
                // Settings ▸ Score ▸ Camera Tool ▸ Write To: Clipboard (an image) or PDF file
                if r.width() > 8.0 && r.height() > 8.0 && crate::scorepdf::camera_to_clipboard(&app.logic_settings) {
                    crate::scorepdf::camera_clipboard(&ctx, r.intersect(music));
                    app.tell("Copied the area to the Clipboard");
                } else if r.width() > 8.0 && r.height() > 8.0 {
                    if let Some(path) = crate::scorepdf::pdf_path(app, "Camera") {
                        st.print_job = Some((crate::scorepdf::Job::Camera(r, path), st.view));
                        ctx.request_repaint();
                    }
                }
            }
        }
    }
    if tool == 5 && bg.clicked() {
        st.space = if st.space < 12.0 { (st.space * 2.0).min(24.0) } else { (st.space / 2.0).max(3.0) };
        st.bar_w = (st.bar_w * if st.space >= 12.0 { 2.0 } else { 0.5 }).clamp(80.0, 2400.0);
    }
    crate::menus::context_menu(app, &bg, "score-background");

    let sel_color = if st.printing { INK } else { selection_color(&app.logic_settings) };
    let mut pressed: Option<(usize, usize, usize, bool)> = None;
    let score = app.project.as_ref().map(|p| p.score.clone()).unwrap_or_default();
    let project_tracks: Vec<lg_core::Track> = app.project.as_ref().map(|p| tracks.iter().map(|&t| p.tracks[t].clone()).collect()).unwrap_or_default();
    let track_of = |t: usize| -> Option<&lg_core::Track> { tracks.iter().position(|&x| x == t).and_then(|k| project_tracks.get(k)) };
    let dragging = st.drag.is_some();
    // (every head drawn, for a rubber-band selection: track, region, note, rect)
    let mut head_rects: Vec<(usize, usize, usize, Rect)> = Vec::new();
    // (lyric objects drawn: for a rubber band in Linear view)
    let mut lyric_rects: Vec<((u64, usize), Rect)> = Vec::new();
    // (instrument names drawn: a click selects the track's regions)
    let mut name_hits: Vec<(Rect, usize)> = Vec::new();
    let mut guide_x: Option<f32> = None;
    let mut symbol_clicked = false;
    // (a bar line or repeat sign clicked with the Eraser)
    let mut erase_bar = false;
    let repeated = score.repeated_bars(bar_t as u32);
    let mut bar_drag: Option<(usize, u32, bool)> = None;
    let mut bar_drag_done = false;
    let (sel_region_now, sel_notes_now) = (app.selected_region, app.selected_notes.clone());
    for (li, line) in lines.iter().enumerate() {
        let line_x1 = *line.xs.last().unwrap_or(&line.x_start);
        if !st.printing && (line.top - 8.0 * sp > music.max.y || line.top + block_h + 8.0 * sp < music.min.y) {
            continue;
        }
        let x_of = |tick: f32| line.x_of(tick, bar_t);
        let bar_x = |tick: f32| line.bar_x(tick, bar_t);
        // region paper (linear)
        if linear {
            for row_k in 0..rows.len() {
                if row_k > 0 && rows[row_k].t == rows[row_k - 1].t {
                    continue;
                }
                let row = &rows[row_k];
                let last = rows.iter().rposition(|r| r.t == row.t).unwrap_or(row_k);
                let Some(tr) = track_of(row.t) else { continue };
                for region in tr.regions.iter().filter(|r| r.audio.is_none()) {
                    // (Fill gaps: the paper runs on to the next region)
                    let starts: Vec<u32> = tr.regions.iter().filter(|r| r.audio.is_none()).map(|r| r.start).collect();
                    let end = crate::scoreext::paper_end(&starts, region.start, region.start + region.length);
                    let (rx0, rx1) = (bar_x(region.start as f32), bar_x(end as f32));
                    if rx1 < music.min.x || rx0 > music.max.x || (region.start as f32) >= line.b1 as f32 * bar_t {
                        continue;
                    }
                    mp.rect_filled(Rect::from_min_max(pos2(rx0, line.top + row.off - 9.0 * sp), pos2(rx1, line.top + rows[last].off + 5.0 * sp)), 4.0, REGION_PAPER);
                }
            }
        }
        // staves
        for (rk, row) in rows.iter().enumerate() {
            let bottom = line.top + row.off;
            let x_from = if linear { music.min.x } else { line.x_start };
            let sp = sp * row.size();
            // (the style's staff: Drum.N / no clef.N have N lines, centred on the five)
            // (a tablature clef: one line per string of its tuning set)
            let tab_set = row.def.staffs.get(row.staff).and_then(|sd| crate::scorelayout::tab_set(sd.clef_name()));
            let n_lines = match tab_set {
                Some(k) => lay.tunings[k].pitches.len() as u8,
                None => row.def.staffs.get(row.staff).map_or(5, |sd| sd.lines()),
            };
            let line_off = (5.0 - n_lines as f32) / 2.0;
            for l in 0..n_lines {
                let y = bottom - (l as f32 + line_off) * sp;
                mp.hline(x_from..=if linear { music.max.x } else { line_x1 }, y, Stroke::new(lay.staff * if l == 0 && tab_set.is_some() && lay.thick_bass { 2.0 } else { 1.0 }, INK));
                crate::settings9::selection_lines(app, &mp, row.t, y, lay.staff, &|t: f32| x_of(t), x_from, if linear { music.max.x } else { line_x1 });
            }
            let head_time = app.project.as_ref().map(|p| crate::sigchange::header_time(p, 0)).unwrap_or_default();
            let (clef, octave) = clef_at(app, row, line.b0 * bar_t as u32);
            let key_shown = row.def.staffs.get(row.staff).is_none_or(|sd| sd.key && !row.def.mapped);
            let key = if key_shown { crate::scorelayout::written_key(row.style, key_at(line.b0 * bar_t as u32)) } else { nt::Key::default() };
            if linear {
                // the header panel
                for l in 0..n_lines {
                    let l = l as f32 + line_off;
                    headp.hline(head.min.x + 8.0 + if names_on { 80.0 } else { 0.0 }..=head.max.x, bottom - l as f32 * sp, Stroke::new(lay.staff, INK));
                }
                let x = head.min.x + 14.0 + if names_on { 80.0 } else { 0.0 };
                let name = if st.names { Some(row.name.clone()) } else { fmt.name_for(&row.name, true) };
                if let (Some(name), true) = (name, rk == 0 || rows[rk - 1].t != row.t) {
                    let (nx, al) = if fmt.names_right && !st.names { (head.min.x + 84.0, Align2::RIGHT_CENTER) } else { (head.min.x + 6.0, Align2::LEFT_CENTER) };
                    let nr = headp.text(pos2(nx, bottom - 2.0 * sp), al, name, crate::scorelayout::element_font(&el_styles, "Instrument Names", 12.0, 12.0), INK);
                    name_hits.push((nr, row.t));
                }
                draw_header(&headp, x, bottom, sp, fmt.clefs != crate::scoreset::Show::Hide && !no_clef(row), clef, octave, if fmt.keys != crate::scoreset::Show::Hide { key } else { nt::Key::default() }, (fmt.times != crate::scoreset::Show::Hide).then_some(sig), &head_time, st.printing, rows.iter().filter(|r| r.t == row.t).count() > 1);
                // a click on the key or the time signature opens its window
                header_clicks(app, ui, Rect::from_min_max(pos2(x, bottom - 4.0 * sp), pos2(head.max.x, bottom)).intersect(head), x, sp, key_at(line.b0 * bar_t as u32), sig, (rk, true), row.t, None);
            } else {
                // (Clefs & Signatures: where clefs, keys and time signatures show)
                let key_on = line.first || (st.key_every_line && fmt.keys.on(line.page_first, line.first));
                let key_on = key_on && fmt.keys != crate::scoreset::Show::Hide;
                let time_on = fmt.times.on(line.page_first, line.first);
                draw_header(&mp, line.x_start + 0.4 * sp, bottom, sp, fmt.clefs.on(line.page_first, line.first) && !no_clef(row), clef, octave, if key_on { key } else { nt::Key::default() }, time_on.then_some(sig), &head_time, st.printing, rows.iter().filter(|r| r.t == row.t).count() > 1);
                header_clicks(app, ui, Rect::from_min_max(pos2(line.x_start, bottom - 4.0 * sp), pos2(line.xs[0], bottom)).intersect(music), line.x_start + 0.4 * sp, sp, key_at(line.b0 * bar_t as u32), sig, (li * 100 + rk, false), row.t, Some((row.staff as u8, line.b0 * bar_t as u32)));
            }
            // (drag a staff at its clef: the space above it; its low edge, only the bottom or a
            // single staff's: the space below, as the Staff Style window's values)
            if !linear && !st.printing && tool == 0 {
                let clef_r = Rect::from_min_max(pos2(line.x_start, bottom - 4.0 * sp), pos2(line.x_start + 3.4 * sp, bottom)).intersect(music);
                let below_r = (row.staff + 1 == row.def.staffs.len()).then(|| Rect::from_min_max(pos2(line.x_start, bottom), pos2(line.x_start + 3.4 * sp, bottom + 1.6 * sp)).intersect(music));
                crate::scorebreak::staff_space_drag(app, ui, ui.scope_id().with(("sc-space", li, rk)), clef_r, below_r, &row.def, row.staff, sp / row.size());
            }
            if !linear && (rk == 0 || rows[rk - 1].t != row.t) {
                let name = if st.names { line.first.then(|| row.name.clone()) } else { fmt.name_for(&row.name, line.first).map(|n| if !row.short.is_empty() && n != row.name { row.short.clone() } else { n }) };
                if let Some(name) = name {
                    if names_beside {
                        let nr = mp.text(pos2(line.x_start - 0.6 * sp, bottom - 2.0 * sp), Align2::RIGHT_CENTER, name, crate::scorelayout::element_font(&el_styles, "Instrument Names", 12.0, 1.5 * sp), INK);
                        name_hits.push((nr, row.t));
                    } else {
                        // (above the staff, at the left or the right of the line)
                        let x = if fmt.names_right { line_x1 } else { line.x_start };
                        let nr = mp.text(pos2(x, bottom - 4.0 * sp - 2.2 * sp), if fmt.names_right { Align2::RIGHT_BOTTOM } else { Align2::LEFT_BOTTOM }, name, crate::scorelayout::element_font(&el_styles, "Instrument Names", 12.0, 1.5 * sp), INK);
                        name_hits.push((nr, row.t));
                    }
                }
            }
            // (a single staff opens with a line unless Open single staffs; several are joined)
            if !linear && rk == 0 && !(fmt.open_single && rows.len() == 1) {
                let last = line.top + rows.last().map_or(row.off, |r| r.off);
                mp.vline(line.x_start, bottom - 4.0 * sp..=last, Stroke::new(1.0, INK));
            }
            // Clefs & Signatures ▸ Time Signature Display warnings at line breaks: the next
            // line's new time signature also at the end of this one (the staff carried on)
            if !linear && line.b1 < bar_hi && crate::scoreext::with(|e| e.meter_warn) {
                let next = app.project.as_ref().and_then(|p| p.global.signatures.iter().find(|s| s.0 == line.b1 && s.0 > 0).map(|s| ((s.1, s.2), crate::sigchange::header_time(p, line.b1))));
                if let Some((nsig, ht)) = next {
                    let x = line_x1 + 0.6 * sp;
                    for l in 0..5 {
                        mp.hline(line_x1..=x + 2.4 * sp, bottom - l as f32 * sp, Stroke::new(lay.staff, INK));
                    }
                    draw_header(&mp, x, bottom, sp, false, clef, octave, nt::Key::default(), Some(nsig), &ht, st.printing, false);
                }
            }
            // bar lines
            for b in line.b0..=line.b1 {
                let x = bar_x(b as f32 * bar_t);
                if x < music.min.x - 2.0 || x > music.max.x + 2.0 {
                    continue;
                }
                let has = track_of(row.t).is_some_and(|tr| tr.regions.iter().any(|r| r.audio.is_none() && (r.start as f32) < b as f32 * bar_t + 1.0 && (r.start + r.length) as f32 > (b as f32 - 1.0) * bar_t));
                let final_bar = !linear && b == line.b1 && line.b1 == bar_hi;
                // (Bars and Repeats symbols replace the bar line; a double repeat at a line
                // break ends the line and starts the next)
                let sym = score.bar_at(b * bar_t as u32).map(|x| x.kind);
                use lg_core::score::BarKind as BK;
                if !linear && b == line.b0 && matches!(sym, Some(BK::RepeatStart | BK::RepeatBoth)) {
                    draw_bar(&mp, BK::RepeatStart, x + 0.5 * sp, bottom, sp);
                } else if (!linear || has) && (b > line.b0 || !linear) && (linear || b > line.b0) && (!fmt.hide_bar_lines || final_bar || sym.is_some()) {
                    match sym {
                        Some(BK::RepeatBoth) if !linear && b == line.b1 => draw_bar(&mp, BK::RepeatEnd, x, bottom, sp),
                        Some(BK::RepeatStart) if !linear && b == line.b1 => {
                            mp.vline(x, bottom - 4.0 * sp..=bottom, Stroke::new(1.0, INK));
                        }
                        Some(k) => draw_bar(&mp, k, x, bottom, sp),
                        None => {
                            let w = if final_bar { 2.5 } else { 1.0 };
                            mp.vline(x, bottom - 4.0 * sp..=bottom, Stroke::new(w * lay.bar, INK));
                        }
                    }
                }
                // Control-click a bar line: line and page breaks there
                if rk == 0 && b > line.b0 && x > music.min.x && x < music.max.x {
                    let br = Rect::from_center_size(pos2(x, bottom - 2.0 * sp), vec2((0.8 * sp).max(5.0), 4.0 * sp));
                    let resp = ui.interact(br, ui.scope_id().with(("sc-barline", li, b)), Sense::click());
                    resp.context_menu_fit(|ui| crate::scoreinsp::bar_menu(app, ui, b));
                }
                // click the upper end of a bar line: it joins the staff above (again: disconnects)
                if let (Some(k), true) = (st.set, rk > 0 && !linear && tool == 0 && b > line.b0 && x > music.min.x && x < music.max.x) {
                    if rows[rk - 1].t != row.t {
                        let tr = Rect::from_center_size(pos2(x, bottom - 4.0 * sp), vec2((0.8 * sp).max(5.0), 1.6 * sp));
                        if ui.interact(tr, ui.scope_id().with(("sc-barline-top", li, b, rk)), Sense::click()).clicked() {
                            crate::scoresetwin::toggle_barline(app, k, rows[rk - 1].id);
                        }
                    }
                }
                // key changes at a bar inside the line
                // a clef change starting the next line: its warning clef before this line's end
                if b == line.b1 && !linear && cs_opts.2 && b < bar_hi {
                    let tk = b * bar_t as u32;
                    let change = track_of(row.t).and_then(|_| app.project.as_ref()?.score.track(row.id)).and_then(|ts| ts.symbols.iter().find(|s| s.kind == SymbolKind::Clef && s.staff as usize == row.staff && s.tick / bar_t as u32 == b).map(|s| s.text.clone()));
                    if let Some(c) = change.filter(|_| tk > 0) {
                        let (ch, l) = clef_glyph(clef_named(&c));
                        smufl(&mp, ch, pos2(x - 2.2 * sp, bottom - l * sp), sp * fmt.clef_change, INK, false);
                    }
                }
                // (Clefs & Signatures: Show naturals cancels the old key's signs first; Display
                // warnings at line breaks: a change starting the next line shown at this one's end)
                let warn = b == line.b1 && !linear && cs_opts.1 && b < bar_hi;
                if ((b > line.b0 && b < line.b1) || warn) && score_keys.iter().any(|k| k.0 / bar_t as u32 == b) && key_shown {
                    let kk = crate::scorelayout::written_key(row.style, key_at(b * bar_t as u32));
                    let old = crate::scorelayout::written_key(row.style, key_at((b * bar_t as u32).saturating_sub(1)));
                    let mut kx = x + 0.6 * sp;
                    if cs_opts.0 {
                        for (pos, _) in crate::scorelayout::cancelled(old, kk, clef) {
                            accidental(&mp, pos2(kx, y_at(bottom, pos, sp)), sp, 0, INK);
                            kx += 1.1 * sp;
                        }
                    }
                    for (pos, acc) in kk.signature_positions(clef) {
                        accidental(&mp, pos2(kx, y_at(bottom, pos, sp)), sp, acc, INK);
                        kx += 1.1 * sp;
                    }
                }
            }
            // bar numbers at line starts (wrapped and page)
            // (Numbers & Names: step, offset, start, position; the top staff only, or the bottom
            // one when placed below)
            let top_row = if fmt.bar_v < 0.0 { rk + 1 == rows.len() } else { rk == 0 };
            if st.bar_numbers && (!linear || !fmt.bar_hide_linear) && (top_row || !fmt.bar_top_only) {
                let size = if fmt.bar_follow { 1.3 * sp } else { 11.0 };
                for b in line.b0..line.b1 {
                    let double = fmt.bar_at_double && score.bars.iter().any(|x| x.tick == b * bar_t as u32 && matches!(x.kind, lg_core::score::BarKind::Double | lg_core::score::BarKind::RepeatStart | lg_core::score::BarKind::RepeatEnd | lg_core::score::BarKind::RepeatBoth));
                    let Some(n) = fmt.bar_number_at(b, b == line.b0 && !linear, double) else { continue };
                    let x = if fmt.bar_center { (bar_x(b as f32 * bar_t) + bar_x((b + 1) as f32 * bar_t)) / 2.0 } else if b == line.b0 && !linear { line.x_start } else { bar_x(b as f32 * bar_t) };
                    if x < music.min.x || x > music.max.x {
                        continue;
                    }
                    let (y, al) = if fmt.bar_v >= 0.0 { (bottom - 4.0 * sp - fmt.bar_v * sp, if fmt.bar_center { Align2::CENTER_BOTTOM } else { Align2::LEFT_BOTTOM }) } else { (bottom - fmt.bar_v * sp, if fmt.bar_center { Align2::CENTER_TOP } else { Align2::LEFT_TOP }) };
                    mp.text(pos2(x, y), al, n.to_string(), crate::scorelayout::element_font(&el_styles, "Bar Numbers", 10.0, size), INK);
                }
            }
            // (score set: a bracket over instruments joined to the next; bar lines through)
            let last_of_track = rows.get(rk + 1).is_none_or(|r| r.t != row.t);
            if last_of_track && (row.barline || row.barline_start) {
                if let Some(next) = rows.get(rk + 1) {
                    for b in (line.b0..=line.b1).filter(|&b| row.barline || b == line.b0) {
                        let x = bar_x(b as f32 * bar_t);
                        if !linear && x >= music.min.x && x <= music.max.x {
                            mp.vline(x, bottom..=line.top + next.off - 4.0 * sp, Stroke::new(1.0, INK));
                        }
                    }
                }
            }
            let starts_bracket = row.bracket && (rk == 0 || !rows[..rk].iter().rev().find(|r| r.t != row.t).is_some_and(|r| r.bracket));
            if starts_bracket && rows.iter().position(|r| r.t == row.t) == Some(rk) {
                // down to the last staff of the last instrument in the run
                let mut end = rk;
                let mut k = rk;
                while k < rows.len() {
                    let t = rows[k].t;
                    let last = rows.iter().rposition(|r| r.t == t).unwrap_or(k);
                    end = last;
                    if !rows[k].bracket {
                        break;
                    }
                    k = last + 1;
                }
                let x = if linear { head.min.x + 4.0 + if names_on { 80.0 } else { 0.0 } } else { line.x_start - 1.2 * sp };
                let pp = if linear { &headp } else { &mp };
                let (y0, y1) = (bottom - 4.0 * sp, line.top + rows[end].off);
                // (a bracket joins at least two instruments)
                if rows[end].t != row.t {
                pp.line_segment([pos2(x, y0 - 0.5 * sp), pos2(x, y1 + 0.5 * sp)], Stroke::new(0.5 * sp, INK));
                smufl(pp, '\u{E003}', pos2(x - 0.25 * sp, y0 - 0.5 * sp), sp, INK, false);
                smufl(pp, '\u{E004}', pos2(x - 0.25 * sp, y1 + 0.5 * sp), sp, INK, false);
                }
            }
            if row.brace {
                let lower = line.top + rows.get(rk + 1).map_or(row.off, |r| r.off);
                let x = if linear { head.min.x + 8.0 + if st.names { 80.0 } else { 0.0 } } else { line.x_start };
                let pp = if linear { &headp } else { &mp };
                pp.vline(x, bottom - 4.0 * sp..=lower, Stroke::new(1.5, INK));
                brace(pp, x - 3.0, bottom - 4.0 * sp, lower, INK);
            }
        }
        // Bars and Repeats symbols inside bars, bar repeats, endings, segno and coda (global:
        // the bar signs on every staff, the rest above the top staff)
        {
            use lg_core::score::BarKind as BK;
            let (lo, hi) = (line.b0 * bar_t as u32, line.b1 * bar_t as u32);
            let top_bottom = line.top + rows.first().map_or(0.0, |r| r.off);
            for (bi, bs) in score.bars.iter().enumerate() {
                if bs.tick < lo || bs.tick >= hi.max(lo + 1) {
                    continue;
                }
                let x = bar_x(bs.tick as f32);
                let mut hit: Option<Rect> = None;
                match bs.kind {
                    k if k.is_line() => {
                        if bs.tick % bar_t as u32 != 0 {
                            for row in &rows {
                                draw_bar(&mp, k, x + 0.8 * sp, line.top + row.off, sp);
                            }
                            hit = Some(Rect::from_min_max(pos2(x, top_bottom - 4.0 * sp), pos2(x + 1.6 * sp, top_bottom)));
                        }
                    }
                    BK::Repeat1 | BK::Repeat2 => {
                        let bars = if bs.kind == BK::Repeat1 { 1.0 } else { 2.0 };
                        let cx = (x + bar_x(bs.tick as f32 + bars * bar_t)) / 2.0;
                        for row in &rows {
                            smufl(&mp, if bs.kind == BK::Repeat1 { '\u{E500}' } else { '\u{E501}' }, pos2(cx, line.top + row.off - 2.0 * sp), sp, INK, true);
                        }
                        hit = Some(Rect::from_center_size(pos2(cx, top_bottom - 2.0 * sp), vec2(3.0 * sp, 4.0 * sp)));
                    }
                    BK::Ending1 | BK::Ending2 => {
                        let x2 = bar_x((bs.tick + bs.len.max(bar_t as u32 / 4)) as f32).min(*line.xs.last().unwrap_or(&x));
                        let y = top_bottom - 4.0 * sp - 3.0 * sp;
                        let ink = Stroke::new(1.0, INK);
                        mp.line_segment([pos2(x + 0.3 * sp, y + 2.0 * sp), pos2(x + 0.3 * sp, y)], ink);
                        mp.line_segment([pos2(x + 0.3 * sp, y), pos2(x2 - 0.3 * sp, y)], ink);
                        // (the second ending is open: no line down at its end)
                        if bs.kind == BK::Ending1 {
                            mp.line_segment([pos2(x2 - 0.3 * sp, y), pos2(x2 - 0.3 * sp, y + 2.0 * sp)], ink);
                        }
                        let style = score.styles().into_iter().find(|s| s.name == "Repeat Endings").unwrap_or_else(|| lg_core::score::TextStyle::default_named("Plain Text").unwrap());
                        let typing = crate::scoreinsp::ending_typing().lock().ok().and_then(|g| g.clone()).filter(|e| e.0 == bs.tick && e.1 == bs.kind);
                        if let Some((tick, kind, mut text)) = typing {
                            // the new ending's text, typed in place (Return: as typed; Escape: the default)
                            let tr = Rect::from_min_size(pos2(x + 0.6 * sp, y + 0.1 * sp), vec2((x2 - x - sp).max(60.0), 2.2 * sp));
                            let te = ui.put(tr, egui::TextEdit::singleline(&mut text).font(style_font(&style, sp)));
                            crate::widgets::focus_once(ui, &te);
                            if te.lost_focus() {
                                if !ui.input(|i| i.key_pressed(egui::Key::Escape)) && !text.trim().is_empty() {
                                    crate::scoreinsp::set_ending_text(app, tick, kind, text.trim());
                                }
                                *crate::scoreinsp::ending_typing().lock().unwrap_or_else(|e| e.into_inner()) = None;
                            } else if let Ok(mut g) = crate::scoreinsp::ending_typing().lock() {
                                *g = Some((tick, kind, text));
                            }
                        } else {
                            mp.text(pos2(x + 0.8 * sp, y + 0.3 * sp), Align2::LEFT_TOP, &bs.text, style_font(&style, sp), INK);
                        }
                        // (also over every staff whose bar lines aren't connected to the staff above)
                        let joined: Vec<bool> = rows.iter().enumerate().map(|(k, r)| match rows.get(k + 1) {
                            Some(n) if n.t == r.t => r.def.barline != 0,
                            Some(_) => r.barline || r.barline_start,
                            None => false,
                        }).collect();
                        for rk in crate::scorefin::ending_staffs(&joined).into_iter().skip(1) {
                            let y2 = line.top + rows[rk].off - 7.0 * sp;
                            mp.line_segment([pos2(x + 0.3 * sp, y2 + 2.0 * sp), pos2(x + 0.3 * sp, y2)], ink);
                            mp.line_segment([pos2(x + 0.3 * sp, y2), pos2(x2 - 0.3 * sp, y2)], ink);
                            if bs.kind == BK::Ending1 {
                                mp.line_segment([pos2(x2 - 0.3 * sp, y2), pos2(x2 - 0.3 * sp, y2 + 2.0 * sp)], ink);
                            }
                            mp.text(pos2(x + 0.8 * sp, y2 + 0.3 * sp), Align2::LEFT_TOP, &bs.text, style_font(&style, sp), INK);
                        }
                        hit = Some(Rect::from_min_max(pos2(x, y - 0.5 * sp), pos2(x2, y + 2.0 * sp)));
                    }
                    BK::Segno | BK::Coda => {
                        let c = pos2(x + 0.8 * sp, top_bottom - 4.0 * sp - 2.4 * sp);
                        smufl(&mp, if bs.kind == BK::Segno { '\u{E047}' } else { '\u{E048}' }, c, sp, INK, true);
                        hit = Some(Rect::from_center_size(c - vec2(0.0, 1.0 * sp), vec2(3.0 * sp, 3.0 * sp)));
                    }
                    _ => {}
                }
                if let Some(r) = hit {
                    if st.sel_bar == Some(bi) {
                        mp.rect_stroke(r.expand(2.0), 2.0, Stroke::new(1.2, sel_color), egui::StrokeKind::Outside);
                    }
                    let resp = ui.interact(r.intersect(music), ui.scope_id().with(("sc-bar", li, bi)), Sense::click_and_drag());
                    // (repeat signs and special bar lines can't be selected: only the Eraser takes them)
                    if (resp.clicked() || resp.drag_started()) && (crate::scorefin::bar_selectable(bs.kind) || (resp.clicked() && tool == 2)) {
                        st.sel_bar = Some(bi);
                        st.sel_symbol = None;
                        app.selected_notes.clear();
                        symbol_clicked = true;
                        erase_bar = resp.clicked() && tool == 2;
                    }
                    // an ending: dragged by its corner (moves), its right end (length)
                    if matches!(bs.kind, BK::Ending1 | BK::Ending2) {
                        if resp.drag_started() {
                            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(r.min);
                            st.bar_drag_len = from.x > r.max.x - 1.5 * sp;
                            app.checkpoint(if st.bar_drag_len { "Repeat Ending Length" } else { "Move Repeat Ending" });
                        }
                        if resp.dragged() {
                            if let Some(pp) = resp.interact_pointer_pos() {
                                let grid = bar_t / sig.0.max(1) as f32;
                                let t_at = ((line.tick_of(pp.x, bar_t) / grid).round() * grid).max(0.0) as u32;
                                bar_drag = Some((bi, t_at, st.bar_drag_len));
                            }
                        }
                        if resp.drag_stopped() {
                            bar_drag_done = true;
                        }
                    }
                }
            }
        }
        // the music
        for seg in segs.iter() {
            let row = &rows[seg.row];
            let Some(tr) = track_of(row.t) else { continue };
            let Some(region) = tr.regions.get(seg.rix) else { continue };
            let bottom = line.top + row.off;
            let staff = Staff { bottom };
            // (the staff style's Size: the staff's notes at its size)
            let sp = sp * row.size();
            // (bars under one- and two-bar repeat signs hide their notes and rests)
            // (and bars under a multiple rest)
            let in_line = |tick: u32| tick >= line.b0 * bar_t as u32 && tick < line.b1 * bar_t as u32 && !repeated.contains(&(tick / bar_t as u32)) && !multi_hidden(row.t, tick / bar_t as u32);
            let sel_here = sel_region_now == Some((row.t, seg.rix));
            let selected = |i: usize| sel_here && sel_notes_now.contains(&i);
            let voice_of = |i: usize| seg.voice.items.iter().find(|it| it.heads.iter().any(|h| h.note == i)).map_or(0, |it| (!it.stem_up) as u8);
            let color = |i: usize| -> Color32 {
                if selected(i) {
                    return sel_color;
                }
                let n = region.notes.get(i).copied().unwrap_or(Note { channel: 0, pitch: 60, velocity: 80, pos: 0, len: 0, muted: false });
                let a = score.attr(row.id, n.pos, n.pitch);
                // the voice's Color (only in View ▸ Colors ▸ Normal; a note's own colour wins)
                if st.colors == Colors::Normal && a.color == 0 && seg.vdef.color > 0 {
                    return match seg.vdef.color {
                        1 => note_color(&pal, Colors::Pitch, &n, 0, &a),
                        2 => note_color(&pal, Colors::Velocity, &n, 0, &a),
                        c => note_color(&pal, Colors::Normal, &n, 0, &NoteAttr { color: (c - 3) % 16 + 1, ..a }),
                    };
                }
                note_color(&pal, st.colors, &n, voice_of(i), &a)
            };
            // (a mapped style: a note without a head of its own takes its key's Head)
            let drums = row.def.mapped.then(|| crate::scoredrums::rows_for(app, row.t));
            let attr = |i: usize| {
                let n = region.notes.get(i);
                let mut a = n.map(|n| score.attr(row.id, n.pos, n.pitch)).unwrap_or_default();
                if let (Some(d), Some(n)) = (&drums, n) {
                    if a.head == 0 {
                        a.head = d.get(n.pitch as usize).map_or(0, |r| r.head.min(lg_core::score::NOTE_HEADS.len() as u8 - 1));
                    }
                }
                a
            };
            // (Colors pane: rests take the voice's own colour when Rests is on)
            let rest_col = if pal.rests && st.colors == Colors::Normal && seg.vdef.color >= 3 { pal.user[(seg.vdef.color as usize - 3) % 16] } else { INK };
            let tab = row.def.staffs.get(row.staff).and_then(|sd| crate::scorelayout::tab_set(sd.clef_name())).map(|k| {
                let tun = lay.tunings[k].clone();
                let off = (5.0 - tun.pitches.len() as f32) / 2.0;
                let style = score.styles().into_iter().find(|x| x.name == "Tablature");
                let font = style.map_or_else(|| look::regular(1.3 * sp), |s| style_font(&s, sp));
                (tun, off, lay.head_style, font)
            });
            let channel = |i: usize| region.notes.get(i).map_or(1, |n| n.channel + 1);
            let hidden_rests: Vec<u32> = app.project.as_ref().and_then(|p| p.score.track(row.id)).map_or(Vec::new(), |ts| ts.symbols.iter().filter(|s| s.kind == SymbolKind::Rest && s.staff as usize == row.staff && crate::scoresyms::is_invisible(&s.text)).map(|s| s.tick).collect());
            let opts = DrawOpts { color: &color, attr: &attr, hide_rests: seg.hide_rests, hidden_rests: &hidden_rests, in_line: &in_line, vdef: &seg.vdef, beat: nt::Metre::new(sig).beat, show_hidden: !st.printing, parts: [pal.accidentals, pal.dots, pal.ties], rest_col, tab, channel: &channel, ledgers: n_lines_of(&row.def, row.staff) != 0 || !is_drum_clef(&row.def, row.staff) };
            let numbers = draw_voice(&mp, &seg.voice, &staff, sp, &x_of, &opts);
            // a user tuplet's number: double-click edits it (Tuplet window), the Eraser deletes it
            for (tick, r, auto) in numbers {
                let resp = ui.interact(r.expand(2.0).intersect(music), ui.scope_id().with(("sc-tuplet", li, row.id, tick)), Sense::click());
                if resp.double_clicked() {
                    match auto {
                        Some((n, of, base)) => crate::scoretuplet::edit_forced(ui.ctx(), row.t, tick, crate::scorefin::forced_triplet(n, of, base)),
                        None => crate::scoretuplet::edit_at(ui.ctx(), row.t, tick),
                    }
                } else if resp.clicked() && tool == 2 && auto.is_none() {
                    crate::scoretuplet::delete_at(app, row.t, tick);
                }
            }
            // duration bars: the notes' real lengths
            if st.duration_bars > 0 {
                for it in seg.voice.items.iter().filter(|it| in_line(it.tick)) {
                    for h in &it.heads {
                        if st.duration_bars == 1 && !selected(h.note) {
                            continue;
                        }
                        if let Some(n) = region.notes.get(h.note) {
                            if n.pos >= it.tick && n.pos < it.tick + it.dur {
                                let y = y_at(bottom, h.pos, sp);
                                let (a, b) = (x_of(n.pos as f32) + 0.8 * sp, x_of((n.pos + n.len) as f32) + 0.8 * sp);
                                mp.rect_filled(Rect::from_min_max(pos2(a, y - 0.18 * sp), pos2(b, y + 0.18 * sp)), 1.0, Color32::from_rgba_unmultiplied(0x30, 0x70, 0xe0, 140));
                                // its end point: drag to change the note's length
                                let er = Rect::from_center_size(pos2(b, y), vec2(8.0, (0.8 * sp).max(6.0)));
                                if er.intersects(music) {
                                    let resp = ui.interact(er, ui.scope_id().with(("sc-dur", li, row.t, seg.rix, h.note)), Sense::drag());
                                    if resp.hovered() || resp.dragged() {
                                        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                    }
                                    if resp.drag_started() {
                                        app.checkpoint("Change Note Length");
                                    }
                                    if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
                                        let (q, _, _) = quant_of(app, row.id);
                                        let grid = if st.snap { nt::Quant::CHOICES[q].1.straight as f32 } else { 10.0 };
                                        let end = ((line.tick_of(pp.x - 0.8 * sp, bar_t) - n.pos as f32) / grid).round() * grid;
                                        let len = end.max(grid) as u32;
                                        if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(row.t)?.regions.get_mut(seg.rix)?.notes.get_mut(h.note)) {
                                            x.len = len;
                                        }
                                        app.help_tag = Some(vec![("Length:".into(), crate::app::bbdt_len(len, sig))]);
                                    }
                                    if resp.drag_stopped() {
                                        app.after_edit();
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // the notes' heads: click, drag (ids by note, so a head keeps its drag as it moves)
            let mut pieces: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
            for it in seg.voice.items.iter() {
                for h in it.heads.iter() {
                    let piece = pieces.entry(h.note).or_default();
                    *piece += 1;
                    if !in_line(it.tick) {
                        continue;
                    }
                    let hdx = it.heads.first().map_or(0.0, |h0| attr(h0.note).hpos as f32 * 0.1 * sp);
                    let c = head_center(it, h, &staff, sp, x_of(it.tick as f32) + hdx);
                    let r = Rect::from_center_size(c, vec2(sp * 1.6, sp * 1.2) * lg_core::score::size_scale(attr(h.note).size));
                    if !r.intersects(music) {
                        continue;
                    }
                    head_rects.push((row.t, seg.rix, h.note, r));
                    let resp = ui.interact(r.intersect(music), ui.scope_id().with("lg-sc").with(("sc-head", li, row.t, seg.rix, seg.row, h.note, *piece)), Sense::click_and_drag());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() || resp.drag_started() {
                        pressed = Some((row.t, seg.rix, h.note, resp.drag_started()));
                    }
                    if resp.secondary_clicked() {
                        app.selected_region = Some((row.t, seg.rix));
                        if !app.selected_notes.contains(&h.note) {
                            app.selected_notes = vec![h.note];
                        }
                    }
                    // Control-click: the note's menu (Attributes ▸ …); double-click: the Note
                    // Attributes window (the Resize tool: back to the original size)
                    let t_here = row.t;
                    resp.context_menu_fit(|ui| crate::scoreattr::note_menu(app, ui, t_here));
                    if resp.double_clicked() && ui.input(|i| i.modifiers.alt) {
                        // Option-double-click: the Event List with the note selected
                        app.command(&ctx, "Open Event List…");
                    } else if resp.double_clicked() {
                        if tool == crate::scoreattr::RESIZE {
                            crate::scoreattr::ask_reset_size(&ctx, row.t, seg.rix, h.note);
                        } else {
                            crate::scoreattr::double_click(app, &ctx, row.t, seg.rix, h.note);
                        }
                    }
                    if dragging && st.guide_mode == 1 && selected(h.note) && *piece == 1 {
                        guide_x = Some(c.x);
                    }
                    // Guides ▸ Selected Objects / All Objects: a line at every such note's position
                    if *piece == 1 && !st.printing && (st.guide_mode == 3 || (st.guide_mode == 2 && selected(h.note))) {
                        let col = if selected(h.note) { sel_color } else { Color32::from_rgba_unmultiplied(0x30, 0x70, 0xe0, 110) };
                        mp.vline(c.x, line.top - 5.0 * sp..=line.top + block_h, Stroke::new(1.0, col));
                    }
                }
            }
        }
        // symbols: dynamics, hairpins, text, lyrics, chords, slurs, clef changes
        for (rk, row) in rows.iter().enumerate() {
            if rk > 0 && rows[rk - 1].t == row.t && rows[rk - 1].staff == row.staff {
                continue;
            }
            let Some(ts) = score.track(row.id) else { continue };
            let bottom = line.top + row.off;
            for (si, s) in ts.symbols.iter().enumerate().filter(|(_, s)| s.staff as usize == row.staff) {
                let lo = line.b0 as f32 * bar_t;
                let hi = line.b1 as f32 * bar_t;
                // (a multiple rest spans its bars)
                let bars = multi.get(&row.t).and_then(|v| v.iter().find(|m| m.3 == si)).map_or(1, |m| m.1);
                let len = if s.kind == SymbolKind::MultiRest { bars * bar_t as u32 } else { s.len };
                let (a, b) = (s.tick as f32, (s.tick + len) as f32);
                if b < lo || a >= hi {
                    continue;
                }
                let x = x_of(a.max(lo)) + 0.8 * sp;
                let x2 = x_of(b.min(hi)) + 0.8 * sp;
                // (automatic text: REGION, INSTR, SONG, DATE)
                let auto = |k: &str| -> String {
                    match k {
                        "REGION" => track_of(row.t).and_then(|tr| tr.regions.iter().find(|r| r.audio.is_none() && s.tick >= r.start && s.tick < r.start + r.length)).map_or_else(|| project_name.clone(), |r| r.name.clone()),
                        "INSTR" => st.set.and_then(|k| app.project.as_ref()?.score.sets.get(k)).map_or_else(|| row.name.clone(), |s| s.name.clone()),
                        "SONG" => project_name.clone(),
                        _ => crate::scoreset::today(),
                    }
                };
                let ext = || score.styles().into_iter().find(|x| x.name == "Chord Extension").unwrap_or_else(|| score.style_for(s));
                let first_bar = (fmt.count_multi && s.kind == SymbolKind::MultiRest).then(|| (s.tick as f32 / bar_t) as i32 + 1 + fmt.bar_offset);
                let text = SymText { style: score.style_for(s), auto: &auto, ext: &ext, clef_scale: fmt.clef_change, bars, first_bar };
                // (a transposing staff style shows its chord symbols transposed too)
                let moved;
                let s = if s.kind == SymbolKind::Chord && row.style.transpose != 0 {
                    let flats = row.style.written_key(key_at(s.tick)).fifths < 0;
                    moved = Symbol { text: crate::scorechord::transpose(&s.text, row.style.transpose as i32, flats), ..s.clone() };
                    &moved
                } else {
                    s
                };
                if let Some(r) = draw_symbol(&mp, s, x, x2, bottom, sp, st.chord_size, &text) {
                    if s.kind == SymbolKind::Lyric {
                        lyric_rects.push(((row.id, si), r));
                    }
                    if crate::scoremulti::is_selected(&st, (row.id, si)) {
                        mp.rect_stroke(r.expand(2.0), 2.0, Stroke::new(1.2, sel_color), egui::StrokeKind::Outside);
                    }
                    if s.kind == SymbolKind::ChordGrid {
                        // a chord grid: drag to move (Option copies), double-click for another
                        // chord, Control-click for its scale and Hide Chord Name
                        let resp = ui.interact(r.expand(2.0).intersect(music), ui.scope_id().with(("sc-grid", li, row.id, si)), Sense::click_and_drag());
                        if resp.clicked() || resp.drag_started() {
                            st.sel_symbol = Some((row.id, si));
                            app.selected_notes.clear();
                            symbol_clicked = true;
                        }
                        if resp.double_clicked() {
                            crate::scoregrid::open(&ctx, Some(crate::scoregrid::Target { track: row.t, tick: s.tick, staff: s.staff, replace: Some(si) }), 1);
                        }
                        if resp.drag_stopped() {
                            let d = ctx.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map_or(egui::Vec2::ZERO, |(a, b)| b - a));
                            let copy = ctx.input(|i| i.modifiers.alt);
                            let (dx, dy) = ((d.x * 10.0 / sp).round() as i16, (-d.y * 10.0 / sp).round() as i16);
                            let rid = row.id;
                            app.checkpoint(if copy { "Copy Chord Grid" } else { "Move Chord Grid" });
                            if let Some(ts) = app.project.as_mut().map(|p| p.score.track_mut(rid)) {
                                if let Some(mut sym) = ts.symbols.get(si).cloned() {
                                    sym.dx = sym.dx.saturating_add(dx);
                                    sym.dy = sym.dy.saturating_add(dy);
                                    if copy {
                                        ts.symbols.push(sym);
                                    } else {
                                        ts.symbols[si] = sym;
                                    }
                                }
                            }
                            app.after_edit();
                        }
                        let rid = row.id;
                        resp.context_menu_fit(|ui| {
                            for (lab, v) in [("Reduced", "reduced"), ("Normal", ""), ("Enlarged", "enlarged")] {
                                if ui.radio(s.style == v, format!("Scale: {lab}")).clicked() {
                                    app.checkpoint("Chord Grid Scale");
                                    if let Some(x) = app.project.as_mut().and_then(|p| p.score.track_mut(rid).symbols.get_mut(si)) {
                                        x.style = v.to_string();
                                    }
                                    app.after_edit();
                                    ui.close();
                                }
                            }
                            if ui.button(if s.align & 1 == 0 { "Hide Chord Name" } else { "Show Chord Name" }).clicked() {
                                app.checkpoint("Hide Chord Name");
                                if let Some(x) = app.project.as_mut().and_then(|p| p.score.track_mut(rid).symbols.get_mut(si)) {
                                    x.align ^= 1;
                                }
                                app.after_edit();
                                ui.close();
                            }
                        });
                        continue;
                    }
                    let resp = ui.interact(r.expand(2.0).intersect(music), ui.scope_id().with(("sc-sym", li, row.id, si)), Sense::click_and_drag());
                    // lines (slurs, crescendi): square handles at the ends when selected
                    let line_kind = matches!(s.kind, SymbolKind::SlurUp | SymbolKind::SlurDown | SymbolKind::Crescendo | SymbolKind::Decrescendo);
                    if line_kind && st.sel_symbol == Some((row.id, si)) {
                        // (handles: the ends, a slur's two inner handles, a crescendo's opening)
                        let (q, _, _) = quant_of(app, row.id);
                        let grid = nt::Quant::CHOICES[q].1.straight;
                        crate::scoreslur::handles_ui(app, ui, li, row.t, row.id, si, s, x, x2, bottom, sp, music, sel_color, &|px| line.tick_of(px, bar_t), grid);
                    }
                    if matches!(s.kind, SymbolKind::SlurUp | SymbolKind::SlurDown) {
                        let rid = row.id;
                        resp.context_menu_fit(|ui| crate::scoreslur::slur_symbol_menu(app, &ctx, ui, rid, si));
                    }
                    if resp.clicked() && tool == 2 {
                        // the Eraser deletes it
                        let rid = row.id;
                        app.checkpoint("Erase Symbol");
                        if let Some(p) = app.project.as_mut() {
                            let ts = p.score.track_mut(rid);
                            if si < ts.symbols.len() {
                                ts.symbols.remove(si);
                            }
                        }
                        st.sel_symbol = None;
                        app.after_edit();
                        symbol_clicked = true;
                        continue;
                    }
                    if resp.clicked() || resp.drag_started() {
                        // (Shift-click: several symbols selected, scoremulti.rs)
                        let shift = ui.input(|i| i.modifiers.shift) && resp.clicked();
                        crate::scoremulti::click(&mut st, (row.id, si), shift);
                        app.selected_notes.clear();
                        symbol_clicked = true;
                    }
                    if s.kind == SymbolKind::MultiRest && resp.double_clicked() {
                        crate::scorerest::open(&ctx, row.id, si, &s.text, bars);
                    }
                    // double-click (Pointer) or a Text tool click: edit its text in place
                    let editable = matches!(s.kind, SymbolKind::Text | SymbolKind::Lyric | SymbolKind::Chord);
                    if editable && (resp.double_clicked() || (resp.clicked() && tool == 3)) {
                        st.typing = Some((row.t, s.tick, s.kind, s.staff, s.text.clone(), r.left_bottom() + vec2(0.0, 4.0)));
                        crate::scoreattr::set_editing(&ctx, Some((row.id, si)));
                    }
                    if resp.dragged() || resp.drag_stopped() {
                        let (from, now) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
                        if let (Some(from), Some(now)) = (from, now) {
                            let (q, _, _) = quant_of(app, row.id);
                            let grid = nt::Quant::CHOICES[q].1.straight as f32;
                            let mut mv = crate::scoreattr::symbol_drag(s, tool == 4, line_kind && (from.x - r.max.x).abs() < 6.0, from, now, sp, grid, &|x| line.tick_of(x, bar_t));
                            // a slur or crescendo moved from its middle attaches to the nearest note;
                            // an alignment guide shows which
                            if line_kind && !mv.resize && tool != 4 {
                                let ticks = crate::scoreslur::note_ticks(app, row.t);
                                if !ticks.is_empty() {
                                    mv.tick = crate::scoreslur::snap_tick(mv.tick as f32, &ticks, 1);
                                    let gx = x_of(mv.tick as f32) + 0.8 * sp;
                                    mp.vline(gx, (bottom - 6.0 * sp)..=(bottom + 5.0 * sp), Stroke::new(1.0, sel_color));
                                }
                            }
                            // the outline where it goes, and a help tag
                            mp.rect_stroke(r.translate(if mv.resize { vec2(0.0, 0.0) } else { now - from }), 2.0, Stroke::new(1.0, sel_color), egui::StrokeKind::Outside);
                            app.help_tag = Some(mv.tag(sig));
                            if resp.drag_stopped() && now.distance(from) > 2.0 {
                                let copy = ctx.input(|i| i.modifiers.alt);
                                crate::scoreattr::apply_symbol_drag(app, row.id, si, &mv, copy);
                            }
                        }
                    }
                }
            }
            // automatic slurs (a note's Slur attribute): to the next note of the region
            if let Some(tr) = track_of(row.t) {
                for (&(pos, pitch), a) in ts.notes.iter().filter(|(_, a)| a.slur != 0) {
                    let Some(region) = tr.regions.iter().find(|r| r.audio.is_none() && pos >= r.start && pos < r.start + r.length) else { continue };
                    let Some(next) = region.notes.iter().filter(|n| n.pos > pos).min_by_key(|n| n.pos) else { continue };
                    let (lo, hi) = (line.b0 * bar_t as u32, line.b1 * bar_t as u32);
                    if pos < lo || pos >= hi {
                        continue;
                    }
                    let st_ = row.style;
                    let (clef, _) = clef_at(app, row, pos);
                    let k = key_at(pos);
                    let p1 = crate::scorelayout::written_key(st_, k).spell(st_.written(pitch)).step - clef.bottom_line();
                    let p2 = crate::scorelayout::written_key(st_, k).spell(st_.written(next.pitch)).step - clef.bottom_line();
                    // (Automatic Slur Direction in Score ▸ Layout for the automatic choice)
                    let lay = crate::scorelayout::with(|o| (o.slur_dir, o.slur_height, o.slur, o.slur_round));
                    let above = match (a.slur, lay.0) {
                        (1, _) => true,
                        (-1, _) => false,
                        (_, 1) => true,
                        (_, -1) => false,
                        _ => p1 + p2 >= 8,
                    };
                    let d = if above { -1.0 } else { 1.0 };
                    let pa = pos2(x_of(pos as f32) + 1.4 * sp, y_at(bottom, p1, sp) + d * 0.8 * sp);
                    let pb = pos2(x_of(next.pos as f32) + 1.4 * sp, y_at(bottom, p2, sp) + d * 0.8 * sp);
                    curve(&mp, pa, pb, d * (1.0 * sp + (pb.x - pa.x) * 0.06).min(2.5 * sp) * lay.1, sp, INK, lay.2, lay.3);
                    // (a right click on it: the automatic slur's shortcut menu)
                    let hit = Rect::from_two_pos(pa, pb).expand2(vec2(0.0, 1.2 * sp));
                    if ctx.input(|i| i.pointer.button_down(egui::PointerButton::Secondary) || i.pointer.button_released(egui::PointerButton::Secondary)) || egui::Popup::is_any_open(&ctx) {
                        let rs = ui.interact(hit.intersect(music), ui.scope_id().with(("sc-aslur", li, row.t, pos, pitch)), Sense::click());
                        if let Some((rix, idx)) = tr.regions.iter().position(|r| r.audio.is_none() && pos >= r.start && pos < r.start + r.length).and_then(|rix| Some((rix, tr.regions[rix].notes.iter().position(|n| n.pos == pos && n.pitch == pitch)?))) {
                            let t_ = row.t;
                            rs.context_menu_fit(|ui| crate::scoreslur::auto_slur_menu(app, &ctx, ui, t_, rix, idx));
                        }
                    }
                }
            }
        }
        // sustain pedal markings: the regions' controller 64 events, below a track's lowest staff
        // (Default Pedal Position: how far below; 0 hides them)
        let pedal_pos = crate::scorelayout::with(|o| o.pedal_pos);
        for (rk, row) in rows.iter().enumerate().filter(|_| pedal_pos > 0.0) {
            if rows.get(rk + 1).is_some_and(|r| r.t == row.t) {
                continue;
            }
            let Some(tr) = track_of(row.t) else { continue };
            let bottom = line.top + row.off;
            let (lo, hi) = (line.b0 * bar_t as u32, line.b1 * bar_t as u32);
            for (rix, region) in tr.regions.iter().enumerate().filter(|(_, r)| r.audio.is_none()) {
                for (ei, e) in region.ext.events.iter().enumerate().filter(|(_, e)| crate::scoreinsp::is_pedal(e)) {
                    let at = region.start + e.pos;
                    if at < lo || at >= hi {
                        continue;
                    }
                    let c = pos2(x_of(at as f32) + 0.8 * sp, bottom + (pedal_pos * 0.5 + 0.1) * sp);
                    smufl(&mp, if e.value >= 64 { '\u{E650}' } else { '\u{E655}' }, c, sp, INK, true);
                    let r = Rect::from_center_size(c - vec2(0.0, 0.6 * sp), vec2(3.0 * sp, 2.0 * sp));
                    let resp = ui.interact(r.intersect(music), ui.scope_id().with(("sc-ped", li, row.t, rix, ei)), Sense::click());
                    if st.sel_pedal == Some((row.t, rix, ei)) {
                        mp.rect_stroke(r.expand(1.0), 2.0, Stroke::new(1.2, sel_color), egui::StrokeKind::Outside);
                    }
                    if resp.clicked() {
                        st.sel_pedal = Some((row.t, rix, ei));
                        st.sel_symbol = None;
                        st.sel_bar = None;
                        app.selected_notes.clear();
                        symbol_clicked = true;
                    }
                }
            }
        }
        // the playhead
        let ph = app.position() as f32;
        if !st.printing && ph >= line.b0 as f32 * bar_t && ph < line.b1 as f32 * bar_t {
            // (Catch: while playing, the line with the playhead scrolls into view)
            if let Some(dy) = catch_scroll(st.catch && app.playing() && !app.catch_off && !linear, line.top - 6.0 * sp, line.top + block_h + 2.0 * sp, music.y_range()) {
                st.scroll_y = (st.scroll_y + dy).max(0.0);
            }
            let x = x_of(ph);
            if music.x_range().contains(x) {
                mp.vline(x, (line.top - 6.0 * sp)..=(line.top + block_h + 2.0 * sp), Stroke::new(1.2, Color32::from_gray(0x30)));
            }
        }
    }
    // a repeat ending dragged: moved by its corner, lengthened by its right end
    if let Some((bi, t_at, len)) = bar_drag {
        if let Some(b) = app.project.as_mut().and_then(|p| p.score.bars.get_mut(bi)) {
            if len {
                b.len = t_at.saturating_sub(b.tick).max(bar_t as u32 / 4);
            } else {
                b.tick = t_at;
            }
        }
    }
    if bar_drag_done {
        app.after_edit();
    }
    // a click on an instrument name: every region of that track shown, and of the tracks
    // playing through the same channel strip
    for (k, (r, t)) in name_hits.iter().enumerate() {
        if ui.interact(r.expand(2.0), ui.scope_id().with(("sc-name", k)), Sense::click()).clicked() {
            select_instrument(app, &tracks, *t);
        }
    }
    if let Some(x) = guide_x {
        mp.vline(x, music.y_range(), Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x30, 0x70, 0xe0, 160)));
    }
    // A / Show/Hide Automation: the selected track's automation lane below the staffs (Linear view)
    if crate::scoreattr::automation_shown(&ctx) && st.view == View::Linear && !st.printing {
        if let (Some(line), Some(t)) = (lines.first().cloned(), app.selected_region.map(|x| x.0).or(tracks.first().copied())) {
            let x_of = |tick: f32| line.x_of(tick, bar_t) + 0.8 * sp;
            let tick_of = |x: f32| line.tick_of(x - 0.8 * sp, bar_t);
            crate::scoreattr::automation_lane(app, ui, Rect::from_min_max(pos2(music.min.x, music.max.y), pos2(music.max.x, area.max.y)), t, &x_of, &tick_of);
        }
    }
    // the Voice Separation tool: a line drawn between notes; those below it go to the next
    // lower voice (its MIDI channel)
    // the Layout tool (Page view): bars between systems, the systems' own margins
    if tool == 4 && st.view == View::Page && !st.printing && pressed.is_none() {
        crate::scorebreak::layout_tool(app, ui, &bg, &mp, &layout_sys, sp);
    }
    if tool == 6 {
        let mut path = crate::scoreattr::vs_path(&ctx);
        if bg.drag_started() {
            path.clear();
        }
        if bg.dragged() {
            if let Some(pp) = ctx.input(|i| i.pointer.interact_pos()) {
                crate::scoreattr::vs_extend(&mut path, pp);
            }
        }
        if path.len() > 1 {
            mp.add(Shape::line(path.clone(), Stroke::new(1.5, Color32::from_rgb(0xd0, 0x30, 0x30))));
        }
        if bg.drag_stopped() {
            crate::scoreattr::vs_apply(app, &path, &head_rects);
            path.clear();
        }
        crate::scoreattr::vs_store(&ctx, path);
    }
    // Option (or Control-Option) dragged over the background: the Zoom tool's rectangle; its
    // width fills the view (Option-click alone still places the playhead)
    let zoom_drag = pressed.is_none() && ctx.input(|i| i.modifiers.alt && !i.modifiers.command && !i.modifiers.shift) && (bg.dragged() || bg.drag_stopped());
    if zoom_drag {
        if let (Some(a), Some(b)) = (ctx.input(|i| i.pointer.press_origin()), ctx.input(|i| i.pointer.interact_pos())) {
            let band = Rect::from_two_pos(a, b);
            mp.rect_stroke(band, 0.0, Stroke::new(1.0, Color32::from_gray(0x50)), egui::StrokeKind::Inside);
            ctx.set_cursor_icon(egui::CursorIcon::ZoomIn);
            if bg.drag_stopped() && band.width() > 4.0 {
                let f = zoom_factor(music.width(), band.width());
                if linear {
                    st.scroll_x = (st.scroll_x + (band.min.x - music.min.x) / st.bar_w).max(0.0);
                }
                st.space = (st.space * f).clamp(3.0, 24.0);
                st.bar_w = (st.bar_w * f).clamp(80.0, 2400.0);
            }
        }
    }
    // a rubber band on the background (Pointer): selects the notes inside it (Shift adds)
    if tool == 0 && pressed.is_none() && !zoom_drag && (bg.dragged() || bg.drag_stopped()) {
        if let (Some(a), Some(b)) = (ctx.input(|i| i.pointer.press_origin()), ctx.input(|i| i.pointer.interact_pos())) {
            let band = Rect::from_two_pos(a, b);
            mp.rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(0x30, 0x70, 0xe0, 40));
            mp.rect_stroke(band, 0.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x30, 0x70, 0xe0, 200)), egui::StrokeKind::Inside);
            if bg.drag_stopped() {
                let shift = ctx.input(|i| i.modifiers.shift);
                // (Linear view: lyric objects inside the band are selected together)
                if st.view == View::Linear {
                    let lyrics: Vec<(u64, usize)> = lyric_rects.iter().filter(|x| band.intersects(x.1)).map(|x| x.0).collect();
                    crate::scoremulti::band(&mut st, &lyrics, shift);
                }
                let hit = band_select(&head_rects, band);
                if let Some((region, notes)) = hit {
                    if shift && app.selected_region == Some(region) {
                        for n in notes {
                            if !app.selected_notes.contains(&n) {
                                app.selected_notes.push(n);
                            }
                        }
                    } else {
                        app.selected_region = Some(region);
                        app.selected_track = Some(region.0);
                        app.selected_notes = notes;
                    }
                } else if !shift {
                    app.selected_notes.clear();
                }
            }
        }
    }

    // a press: select (Shift toggles), start a move
    if let Some((t, rix, note, false)) = pressed.filter(|_| tool == 2) {
        // the Eraser: the note goes
        app.checkpoint("Erase Note");
        if let Some(r) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(rix)) {
            if note < r.notes.len() {
                r.notes.remove(note);
            }
        }
        app.selected_notes.clear();
        app.after_edit();
        pressed = None;
    }
    if let Some((t, rix, note, drag)) = pressed {
        st.sel_symbol = None;
        // (the Resize and Layout tools drag a note's Size / Horizontal Position)
        let attr_tool = tool == crate::scoreattr::RESIZE || tool == 4;
        st.sel_bar = None;
        let shift = ui.input(|i| i.modifiers.shift);
        if app.selected_region != Some((t, rix)) {
            app.selected_region = Some((t, rix));
            app.selected_track = Some(t);
            app.selected_notes.clear();
        }
        if shift && !drag {
            if let Some(i) = app.selected_notes.iter().position(|x| *x == note) {
                app.selected_notes.remove(i);
            } else {
                app.selected_notes.push(note);
            }
        } else if !app.selected_notes.contains(&note) {
            if shift {
                app.selected_notes.push(note);
            } else {
                app.selected_notes = vec![note];
            }
        }
        // (Control-Command: Ctrl+Alt+Shift on Linux, by keymap's substitution rule: Ctrl+Alt is
        // Logic's Control-Option Zoom)
        let vel = ui.input(|i| crate::keymap::held(i.modifiers, crate::keymap::pointer_press("Control-Command", &["Control-Option"])));
        if drag && (vel || tool == VELOCITY) && tool != 2 {
            // Control-Command-drag, or the Velocity tool (also as the Command-click tool):
            // the selected notes' velocity
            if let Some(pp) = ui.input(|i| i.pointer.press_origin()) {
                crate::scoreattr::start_velocity(app, &ctx, t, rix, pp);
            }
        } else if drag && attr_tool {
            if let Some(pp) = ui.input(|i| i.pointer.press_origin()) {
                crate::scoreattr::start_drag(app, &ctx, tool == crate::scoreattr::RESIZE, pp);
            }
        } else if drag {
            if let (Some(pp), Some(orig)) = (ui.input(|i| i.pointer.press_origin()), app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(rix)).map(|r| r.notes.clone())) {
                st.drag = Some(DragState { region: (t, rix), orig, from: pp, moved: false });
            }
        }
        if !drag {
            if let Some(n) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(rix)?.notes.get(note)).copied() {
                crate::pianoroll::preview(app, t, n.pitch);
            }
        }
    }
    crate::scoreattr::follow_drag(app, &ctx, sp);
    crate::scoreattr::follow_velocity(app, &ctx);
    // a drag: diatonic steps up and down, time on the display grid (or the tick with Snap off)
    if let Some(d) = st.drag.clone() {
        let (pointer, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
        let line = lines.iter().find(|l| d.from.y >= l.top - 8.0 * sp && d.from.y <= l.top + block_h + 6.0 * sp).or(lines.first()).cloned();
        if let (Some(pp), true, Some(line)) = (pointer, down, line) {
            let mut dy = pp.y - d.from.y;
            // Shift (or Settings ▸ Limit Dragging to One Direction In: … Score Editor): one
            // direction only, whichever the drag first went
            let mut horizontal_only = None;
            if let Some(h) = crate::prefs::roll_drag_axis(app, ui) {
                horizontal_only = Some(h);
            }
            let mut px = pp.x;
            match horizontal_only {
                Some(true) => dy = 0.0,
                Some(false) => px = d.from.x,
                None => {}
            }
            let steps = -(dy / (sp / 2.0)).round() as i32;
            let (q, _, _) = quant_of(app, app.project.as_ref().and_then(|p| p.tracks.get(d.region.0)).map_or(0, |t| t.extra.id));
            let grid = if st.snap { nt::Quant::CHOICES[q].1.straight as f32 } else { 10.0 };
            let dt = ((line.tick_of(px, bar_t) - line.tick_of(d.from.x, bar_t)) / grid).round() * grid;
            if (steps != 0 || dt != 0.0) && !d.moved {
                app.checkpoint("Move Notes");
                if let Some(x) = st.drag.as_mut() {
                    x.moved = true;
                }
            }
            if steps != 0 || dt != 0.0 || d.moved {
                let sel = app.selected_notes.clone();
                let key = key_at(d.orig.first().map_or(0, |n| n.pos));
                let style = style_of(app, d.region.0);
                if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(d.region.0)?.regions.get_mut(d.region.1)) {
                    for &i in &sel {
                        if let (Some(o), Some(n)) = (d.orig.get(i), rg.notes.get_mut(i)) {
                            if style.clefs[0] == nt::Clef::Percussion {
                                n.pitch = (o.pitch as i32 + steps).clamp(0, 127) as u8;
                            } else {
                                let wk = crate::scorelayout::written_key(style, key);
                                let step = wk.spell(style.written(o.pitch)).step + steps;
                                n.pitch = (nt::step_pitch(step, wk) as i32 - style.transpose as i32).clamp(0, 127) as u8;
                            }
                            n.pos = (o.pos as f32 + dt).max(0.0) as u32;
                        }
                    }
                    if let Some(n) = sel.first().and_then(|&i| rg.notes.get(i)) {
                        app.help_tag = Some(vec![("Position:".into(), crate::app::bbdt(n.pos, sig)), ("Length:".into(), crate::app::bbdt_len(n.len, sig)), ("Pitch:".into(), crate::app::note_name(n.pitch))]);
                    }
                }
            }
        }
        if !down {
            app.rp.axis = None;
            if st.drag.as_ref().is_some_and(|d| d.moved) {
                // the moved notes keep their score attributes
                let (t, r) = d.region;
                let id = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |t| t.extra.id);
                let now = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|r| r.notes.clone()).unwrap_or_default();
                let copy = ui.input(|i| i.modifiers.alt);
                if copy {
                    // Option-drag: copies at the new place, the originals stay (and keep their
                    // attributes, which the copies take too)
                    let sel = app.selected_notes.clone();
                    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                        let copies: Vec<Note> = sel.iter().filter_map(|&i| now.get(i).copied()).collect();
                        rg.notes = d.orig.clone();
                        let base = rg.notes.len();
                        rg.notes.extend(copies.iter().copied());
                        app.selected_notes = (base..base + copies.len()).collect();
                    }
                    if let Some(p) = app.project.as_mut() {
                        for &i in &sel {
                            if let (Some(o), Some(n)) = (d.orig.get(i), now.get(i)) {
                                let a = p.score.attr(id, o.pos, o.pitch);
                                p.score.edit(id, n.pos, n.pitch, |x| *x = a);
                            }
                        }
                    }
                } else if let Some(p) = app.project.as_mut() {
                    for &i in &app.selected_notes {
                        if let (Some(o), Some(n)) = (d.orig.get(i), now.get(i)) {
                            p.score.moved(id, (o.pos, o.pitch), (n.pos, n.pitch));
                        }
                    }
                }
                app.after_edit();
            }
            st.drag = None;
        }
    }
    // Option-click on a staff (stopped): the playhead goes there, a help tag shows where
    let option_click = bg.clicked() && ui.input(|i| i.modifiers.alt) && !app.playing();
    if option_click {
        if let Some(pp) = bg.interact_pointer_pos() {
            if let Some(line) = lines.iter().find(|l| pp.y >= l.top - 9.0 * sp && pp.y <= l.top + block_h + 7.0 * sp && pp.x >= l.x_start) {
                let tick = line.tick_of(pp.x, bar_t).max(0.0);
                app.locate(tick as f64);
                app.help_tag = Some(vec![("Position:".into(), crate::app::bbdt(tick as u32, sig))]);
            }
        }
    }
    // the display headroom: the score display's top edge drags up and down
    if st.view != View::Page {
        let edge = Rect::from_min_max(pos2(music.min.x, body.min.y), pos2(music.max.x, body.min.y + 4.0));
        let hr = ui.interact(edge, ui.id().with("sc-headroom"), Sense::drag());
        if hr.hovered() || hr.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if hr.dragged() {
            st.headroom = crate::scorelevel::headroom_after(st.headroom, hr.drag_delta().y, sp);
        }
    }
    // the global tracks above the staffs
    if glob_h > 0.0 {
        if let Some(line) = lines.first() {
            crate::scorelevel::draw_globals(app, &ui.painter_at(glob), &st, glob, head_w, &|t| line.x_of(t as f32, bar_t) + 0.8 * sp);
        }
    }
    // the help tag while placing
    let placing = bg.dnd_hover_payload::<Part>().map(|p| *p).or_else(|| (bg.is_pointer_button_down_on() && (tool == 1 || tool == 3)).then_some(st.part));
    if let (Some(part), Some(pp)) = (placing, ui.input(|i| i.pointer.hover_pos())) {
        if let Some(line) = lines.iter().find(|l| pp.y >= l.top - 9.0 * sp && pp.y <= l.top + block_h + 7.0 * sp && pp.x >= l.x_start) {
            if let Some(row) = rows.iter().min_by(|a, b| (line.top + a.off - 2.0 * sp - pp.y).abs().total_cmp(&(line.top + b.off - 2.0 * sp - pp.y).abs())) {
                let pos = ((line.top + row.off - pp.y) / (sp / 2.0)).round() as i32;
                let mut tag = placing_tag(app, row, part, line.tick_of(pp.x, bar_t).max(0.0), pos);
                tag.extend(crate::settings9::multi_tag(app, row.t, multi_part(part)));
                app.help_tag = Some(tag);
            }
        }
    }
    // a Pointer double-click: on a staff while several tracks show, that track alone; on the
    // background away from every staff (or below a single region's), every instrument track
    let level_click = bg.double_clicked() && tool == 0 && pressed.is_none() && !option_click && {
        let pp = bg.interact_pointer_pos();
        let hit = pp.and_then(|pp| {
            let line = lines.iter().find(|l| pp.y >= l.top - 9.0 * sp && pp.y <= l.top + block_h + 7.0 * sp && pp.x >= l.x_start)?;
            let (_, row) = rows.iter().enumerate().min_by(|a, b| (line.top + a.1.off - 2.0 * sp - pp.y).abs().total_cmp(&(line.top + b.1.off - 2.0 * sp - pp.y).abs()))?;
            Some((row.t, line.tick_of(pp.x, bar_t).max(0.0) as u32))
        });
        crate::scorelevel::double_click(app, &mut st, tracks.len(), hit)
    };
    // a Part box symbol dropped on the score, or a double-click with one selected
    let dropped = if level_click { None } else { bg.dnd_release_payload::<Part>().map(|p| *p) };
    if pressed.is_none() && !option_click {
        let one_click = bg.clicked() && (tool == 1 || tool == 3);
        let at = if dropped.is_some() { ui.input(|i| i.pointer.interact_pos()) } else if (bg.double_clicked() && !level_click) || one_click { bg.interact_pointer_pos() } else { None };
        // (the Text tool: a text object where clicked)
        let keep_part = st.part;
        if one_click && tool == 3 {
            // (the Part box's text object chosen is used — Lyric, Chord…; Option: a chord
            // symbol whenever a text object is chosen; else plain text)
            st.part = match st.part {
                Part::Text(_) if ui.input(|i| i.modifiers.alt) => Part::Text(2),
                Part::Text(k) => Part::Text(k),
                _ => Part::Text(0),
            };
        }
        st.indep_drop = false;
        if let Some(part) = dropped {
            st.part = part;
            // (Option-drag from the Part box: a note independent, a symbol placed freely: at
            // the exact place, attached to no note)
            st.indep_drop = !matches!(part, Part::Artic(_) | Part::Head(_)) && ui.input(|i| i.modifiers.alt);
        }
        // a symbol dragged from the Part box onto selected notes (or a Pencil click on one of
        // them with a symbol chosen): attached to the selection, as a Part box click does
        let on_selected = |pp: Pos2| app.selected_region.is_some_and(|(t, r)| head_rects.iter().any(|h| h.0 == t && h.1 == r && app.selected_notes.contains(&h.2) && h.3.expand(3.0).contains(pp)));
        let free = ui.input(|i| i.modifiers.alt);
        let attaches = |p: Part| matches!(p, Part::Artic(_) | Part::Head(_)) || (!free && matches!(p, Part::Dynamic(_) | Part::Line(_)));
        // (the drop lands on a note head, which sits above the background: read it here)
        let head_drop = if ctx.input(|i| i.pointer.any_released()) { egui::DragAndDrop::payload::<Part>(&ctx).map(|p| *p).filter(|&p| attaches(p)) } else { None };
        let release_at = ctx.input(|i| i.pointer.interact_pos());
        let at = if let (Some(part), Some(pp)) = (head_drop, release_at.filter(|&pp| on_selected(pp) && music.contains(pp))) {
            egui::DragAndDrop::clear_payload(&ctx);
            st.part = part;
            let _ = pp;
            apply_part(app, &st, part);
            None
        } else if at.is_some_and(|pp| on_selected(pp)) && (dropped.is_some_and(attaches) || (one_click && tool == 1 && attaches(st.part))) {
            let part = st.part;
            apply_part(app, &st, part);
            None
        } else {
            at
        };
        // (Page view text in the header space or on / outside the margins: global text)
        let global = st.view == View::Page && st.part == Part::Text(0) && at.is_some_and(|pp| {
            let cm = crate::scoreset::SP_PER_CM * sp;
            let content = |k: usize| {
                let pr = pages[k];
                let (l, r) = fmt.margins(k);
                let inner = Rect::from_min_max(pos2(pr.min.x + l * sp, pr.min.y + fmt.top * cm), pos2(pr.max.x - r * sp, pr.max.y - fmt.bottom * cm));
                (inner, inner.min.y + if k == 0 { fmt.header * cm } else { 0.0 })
            };
            crate::scoreglobal::try_insert(app, &ctx, pp, &pages, &content)
        });
        if at.is_some() && !global {
            if let Some(pp) = at {
                // the line and staff under the pointer
                if let Some(line) = lines.iter().find(|l| pp.y >= l.top - 9.0 * sp && pp.y <= l.top + block_h + 7.0 * sp && pp.x >= l.x_start) {
                    if let Some((rk, row)) = rows.iter().enumerate().min_by(|a, b| (line.top + a.1.off - 2.0 * sp - pp.y).abs().total_cmp(&(line.top + b.1.off - 2.0 * sp - pp.y).abs())) {
                        let _ = rk;
                        let tick = line.tick_of(pp.x, bar_t).max(0.0);
                        let bottom = line.top + row.off;
                        let pos = ((bottom - pp.y) / (sp / 2.0)).round() as i32;
                        // (Shift: an event-based item also goes to the other selected regions)
                        let others = crate::settings9::multi_targets(&app.selected_regions, row.t, ui.input(|i| i.modifiers.shift), multi_part(st.part));
                        let part = st.part;
                        insert_at(app, &mut st, row, tick, pos, pp);
                        for t in others {
                            if let Some(other) = rows.iter().find(|r| r.t == t) {
                                st.part = part;
                                insert_at(app, &mut st, other, tick, pos, pp);
                            }
                        }
                    }
                }
            }
            if one_click && tool == 3 {
                st.part = keep_part;
            }
        } else if bg.clicked() && !symbol_clicked && ui.input(|i| i.modifiers.command) && tool == 0 {
            // Command-click on an empty part of a staff: offers Create MIDI Region there
            if let Some(pp) = bg.interact_pointer_pos() {
                if let Some(line) = lines.iter().find(|l| pp.y >= l.top - 9.0 * sp && pp.y <= l.top + block_h + 7.0 * sp && pp.x >= l.x_start) {
                    if let Some(row) = rows.iter().min_by(|a, b| (line.top + a.off - 2.0 * sp - pp.y).abs().total_cmp(&(line.top + b.off - 2.0 * sp - pp.y).abs())) {
                        st.create_at = Some((row.t, line.tick_of(pp.x, bar_t).max(0.0) as u32, pp));
                    }
                }
            }
        } else if bg.clicked() && !symbol_clicked {
            app.selected_notes.clear();
            st.sel_symbol = None;
            st.sel_bar = None;
            st.sel_pedal = None;
            // (the regions are deselected too, their staffs staying on show: the inspectors
            // then edit the defaults for new regions)
            if tool == 0 && (app.selected_region.is_some() || !app.selected_regions.is_empty()) {
                st.held = Some(tracks.clone());
                app.selected_region = None;
                app.selected_regions.clear();
            }
        }
        crate::scoreregion::create_menu(app, &ctx, &mut st.create_at);
    }
    // text being typed for a symbol
    if let Some((t, tick, kind, staff, mut text, at)) = st.typing.clone() {
        let mut done = None;
        let mut tab = false;
        let mut shift_tab = false;
        let area_resp = egui::Area::new(egui::Id::unique("lg-score-typing")).fixed_pos(at).order(egui::Order::Foreground).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new(match kind {
                    SymbolKind::Lyric => "Lyric",
                    SymbolKind::Chord => "Chord symbol",
                    _ => "Text",
                }).size(11.0));
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(160.0));
                r.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                } else if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
                    done = Some(true);
                    tab = true;
                    shift_tab = ui.input(|i| i.modifiers.shift);
                } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                }
            });
        });
        // (a click outside the field ends Text Entry, keeping the text)
        let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p)));
        if outside && done.is_none() {
            done = Some(true);
        }
        st.typing = Some((t, tick, kind, staff, text.clone(), at));
        if let Some(ok) = done {
            st.typing = None;
            let editing = crate::scoreattr::take_editing(&ctx);
            if ok && !text.trim().is_empty() {
                if let Some((rid, si)) = editing {
                    crate::scoreattr::edit_symbol_text(app, rid, si, text.trim());
                } else {
                    // (a lyric under one already at the note starts a further verse; Tab keeps
                    // a verse's syllables at its height)
                    let dy = if kind == SymbolKind::Lyric {
                        let id = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |tr| tr.extra.id);
                        let there: Vec<i16> = app.project.as_ref().and_then(|p| p.score.track(id)).map(|ts| ts.symbols.iter().filter(|x| x.kind == SymbolKind::Lyric && x.tick == tick && x.staff == staff).map(|x| x.dy).collect()).unwrap_or_default();
                        crate::scorelevel::verse_dy(&there, st.lyric_dy)
                    } else {
                        0
                    };
                    st.lyric_dy = (tab && kind == SymbolKind::Lyric).then_some(dy);
                    add_symbol(app, t, Symbol { tick, kind, text: text.trim().to_string(), len: 0, staff, dy, ..Default::default() }, "Insert Text");
                    // (Text goes to every staff whose region is selected)
                    if kind == SymbolKind::Text {
                        let sel: Vec<(usize, usize)> = { let mut v = app.selected_regions.clone(); v.extend(app.selected_region); v };
                        let others = crate::scorefin::extra_text_tracks(&sel, t);
                        if !others.is_empty() {
                            // (the same undo step as the first)
                            if let Some(p) = app.project.as_mut() {
                                for ot in others {
                                    let Some(id) = p.tracks.get(ot).map(|x| x.extra.id) else { continue };
                                    let ts = p.score.track_mut(id);
                                    ts.symbols.push(Symbol { tick, kind, text: text.trim().to_string(), len: 0, staff: 0, dy, ..Default::default() });
                                    ts.symbols.sort_by_key(|x| x.tick);
                                }
                            }
                            app.after_edit();
                        }
                    }
                }
            }
            if !tab {
                st.lyric_dy = None;
            }
            // Tab: on to the next note for the next chord symbol or syllable
            if tab {
                let notes: Vec<(u32, u32)> = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.regions.iter().filter(|r| r.audio.is_none()).flat_map(|r| r.notes.iter().map(|n| (n.pos, n.len))).collect()).unwrap_or_default();
                // (Shift-Tab: the next tied part of a longer note, at its next bar line)
                let next = if shift_tab { crate::scorelevel::next_tied(&notes, tick, bar_t as u32) } else { None }.or_else(|| notes.iter().map(|n| n.0).filter(|&q| q > tick).min());
                if let Some(nx) = next {
                    st.typing = Some((t, nx, kind, staff, String::new(), at + vec2(((nx - tick) as f32 / bar_t) * st.bar_w.min(400.0), 0.0)));
                }
            }
        }
    }
    // Go to Page…
    if let Some(mut s) = st.goto.clone() {
        let mut done = None;
        egui::Area::new(egui::Id::unique("lg-score-goto")).fixed_pos(music.center() - vec2(80.0, 20.0)).order(egui::Order::Foreground).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(format!("Go to Page (1–{}):", st.pages));
                let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(60.0));
                r.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                }
            });
        });
        st.goto = Some(s.clone());
        if let Some(ok) = done {
            st.goto = None;
            if let (true, Ok(n)) = (ok, s.trim().parse::<usize>()) {
                st.goto_page = Some(n.max(1) - 1);
            }
        }
    }
    // Delete / Backspace with a symbol selected (text, bar sign, pedal marking): it goes
    if erase_bar {
        ctx.data_mut(|d| d.insert_temp(state_id(), st.clone()));
        crate::scoreinsp::delete_selected(app);
        st = state(&ctx);
    }
    if (st.sel_symbol.is_some() || st.sel_bar.is_some() || st.sel_pedal.is_some()) && crate::focus::editor(app) && !ctx.egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)) {
        ctx.data_mut(|d| d.insert_temp(state_id(), st.clone()));
        if !crate::scoremulti::delete_selected(app, &ctx) {
            crate::scoreinsp::delete_selected(app);
        }
        st = state(&ctx);
    }
    // global text on the pages (Page view)
    if st.view == View::Page {
        crate::scoreglobal::draw(app, ui, &mp, &pages, st.printing);
    }
    // the print frame done: its shapes to the PDF / printer
    if let (true, Some(from)) = (st.printing, print_from) {
        if let Some((job, view)) = st.print_job.take() {
            let paper = crate::scorepdf::paper(&st);
            crate::scorepdf::finish(app, &ctx, ui.layer_id(), from, &pages, job, paper);
            st.view = view;
        }
        st.printing = false;
    }
    windows(app, &ctx, &mut st, cur_t);
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

/// The Score Project Settings window (Layout ▸ Global Format… and the others) and the Staff
/// Style window.
fn windows(app: &mut App, ctx: &egui::Context, st: &mut State, t: usize) {
    crate::scoreinsp::windows(app, ctx, st);
    crate::scorelevel::config_window(ctx, st);
    if let Some(mut tab) = st.settings {
        let mut open = true;
        egui::Window::new("Score Project Settings").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (k, n) in SETTINGS_TABS.iter().enumerate() {
                    if ui.selectable_label(tab == k, *n).clicked() {
                        tab = k;
                    }
                }
            });
            ui.separator();
            crate::scorelayout::fonts(app, ui, SETTINGS_TABS[tab.min(SETTINGS_TABS.len() - 1)]);
            match tab {
                0 => {
                    crate::scoreset::pane(ui, &mut app.proj, "Global");
                    ui.separator();
                    ui.add(egui::Slider::new(&mut st.space, 3.0..=24.0).text("Staff space (pt)"));
                    ui.add(egui::Slider::new(&mut st.bar_w, 80.0..=2400.0).text("Linear bar width"));
                }
                1 => crate::scoreset::pane(ui, &mut app.proj, "Numbers & Names"),
                2 => crate::scoreset::pane(ui, &mut app.proj, "Tablature"),
                3 => {
                    crate::scoreset::pane(ui, &mut app.proj, "Chords & Grids");
                    ui.separator();
                    ui.add(egui::Slider::new(&mut st.chord_size, 0.6..=2.0).text("Chord symbol size"));
                }
                4 => crate::scoreset::pane(ui, &mut app.proj, "Clefs & Signatures"),
                5 => crate::scoreset::pane(ui, &mut app.proj, "Layout"),
                6 => crate::scoremeaning::pane(ui, &mut app.proj),
                _ => {
                    crate::scorecolors::pane(ui, &mut app.proj);
                    ui.separator();
                    ui.label("View ▸ Colors:");
                    for (c, n) in [(Colors::Normal, "Normal"), (Colors::Pitch, "Pitch"), (Colors::Velocity, "Velocity"), (Colors::Voice, "Voice Assignment"), (Colors::BlackWhite, "Black & White")] {
                        if ui.radio(st.colors == c, n).clicked() {
                            st.colors = c;
                        }
                    }
                }
            }
        });
        st.settings = open.then_some(tab);
    }
    if crate::scorestyle::take_open_request(ctx) {
        st.styles_window = true;
    }
    if st.styles_window {
        let mut open = true;
        crate::scorestyle::window(app, ctx, &mut open, t);
        st.styles_window = open;
    }
    crate::scorestyle::clef_menu(app, ctx);
    crate::scoretuplet::window(app, ctx);
    crate::scorerest::window(app, ctx);
    crate::scoreattr::window(app, ctx);
    crate::scorepdf::dialogs(app, ctx, st);
    crate::scoreglobal::window(app, ctx);
    crate::scoregrid::window(app, ctx);
}

pub const SETTINGS_TABS: [&str; 8] = ["Global", "Numbers & Names", "Tablature", "Chords & Grids", "Clefs & Signatures", "Layout", "MIDI Meaning", "Colors"];

/// Sets a track's staff style (one undo step).
pub fn set_style(app: &mut App, t: usize, name: &str) {
    // the track and every other track with a selected region (one style for several at once)
    let mut ts: Vec<usize> = vec![t];
    if app.selected_regions.iter().any(|x| x.0 == t) {
        ts.extend(app.selected_regions.iter().map(|x| x.0));
    }
    ts.sort_unstable();
    ts.dedup();
    let ids: Vec<u64> = ts.iter().filter_map(|&k| app.project.as_ref()?.tracks.get(k).map(|t| t.extra.id)).collect();
    if ids.is_empty() {
        return;
    }
    app.checkpoint("Staff Style");
    if let Some(p) = app.project.as_mut() {
        for id in ids {
            p.score.track_mut(id).style = name.to_string();
        }
    }
    app.after_edit();
}

pub(crate) fn region_param(app: &mut App, t: usize, what: &str, f: impl FnOnce(&mut lg_core::score::TrackScore)) {
    let Some(id) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|t| t.extra.id) else { return };
    app.checkpoint(what);
    if let Some(p) = app.project.as_mut() {
        f(p.score.track_mut(id));
    }
    app.after_edit();
}

/// Adds a symbol to a track's staff (one undo step).
pub fn add_symbol(app: &mut App, t: usize, s: Symbol, what: &str) {
    let Some(id) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|t| t.extra.id) else { return };
    app.checkpoint(what);
    if let Some(p) = app.project.as_mut() {
        let ts = p.score.track_mut(id);
        // a clef change replaces one at the same bar
        if s.kind == SymbolKind::Clef {
            ts.symbols.retain(|x| !(x.kind == SymbolKind::Clef && x.tick == s.tick && x.staff == s.staff));
        }
        ts.symbols.push(s);
        ts.symbols.sort_by_key(|x| x.tick);
    }
    app.after_edit();
}

/// The drum a drum staff position stands for (the first in the map).
fn drum_at(pos: i32) -> u8 {
    (35u8..=81).find(|&p| nt::drum_position(p).0 == pos).unwrap_or(38)
}

/// A double-click on a staff: the Part box's symbol there.
/// The pitch a note placed at staff position `pos` (half-spaces up from the bottom line) at
/// `tick` gets on `row`: by clef, key and the style's transposition, or a drum staff's map.
fn pitch_under(app: &App, row: &Row, tick: u32, pos: i32, key: nt::Key) -> u8 {
    let (clef, _) = clef_at(app, row, tick);
    if clef == nt::Clef::Percussion {
        crate::scoredrums::pitch_at(&crate::scoredrums::rows_for(app, row.t), pos).unwrap_or_else(|| drum_at(pos))
    } else {
        let wk = crate::scorelayout::written_key(row.style, key);
        (nt::pitch_at(clef, pos, wk) as i32 - row.style.transpose as i32).clamp(0, 127) as u8
    }
}

/// The help tag while placing a Part box item (dragged over the score, or the Pencil or Text
/// tool held down): where it goes, and a note's pitch.
fn placing_tag(app: &App, row: &Row, part: Part, tick: f32, pos: i32) -> Vec<(String, String)> {
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let (q, _, _) = quant_of(app, row.id);
    let grid = nt::Quant::CHOICES[q].1.straight as f32;
    let tick_q = ((tick / grid).floor() * grid).max(0.0) as u32;
    let mut tag = vec![("Position:".to_string(), crate::app::bbdt(tick_q, sig))];
    if let Part::Note(_) = part {
        let key = app.project.as_ref().map_or(nt::Key::default(), |p| nt::Key { fifths: p.score.key_at(tick_q, nt::Key::parse(&p.key).fifths) });
        tag.push(("Pitch:".to_string(), crate::app::note_name(pitch_under(app, row, tick_q, pos, key))));
    }
    tag
}

/// Part box items that Shift inserts into every selected region: those kept as events of
/// their own (not the ones attached to a note: accents, staccato, note heads, ornaments).
fn multi_part(part: Part) -> bool {
    match part {
        Part::Note(_) | Part::Line(_) | Part::Clef(_) | Part::Pedal(_) => true,
        Part::Rest(v) => v != MULTI_REST,
        Part::Text(k) => (3..7).contains(&k),
        _ => false,
    }
}

fn insert_at(app: &mut App, st: &mut State, row: &Row, tick: f32, pos: i32, at: Pos2) {
    let bar_t = app.bar_ticks();
    let (q, _, _) = quant_of(app, row.id);
    let grid = nt::Quant::CHOICES[q].1.straight as f32;
    let free = !matches!(st.part, Part::Note(_)) && st.indep_drop;
    let tick_q = if free { tick.max(0.0) as u32 } else { ((tick / grid).floor() * grid).max(0.0) as u32 };
    if free {
        st.indep_drop = false;
    }
    let key = app.project.as_ref().map_or(nt::Key::default(), |p| nt::Key { fifths: p.score.key_at(tick_q, nt::Key::parse(&p.key).fifths) });
    match st.part {
        Part::Note(v) => {
            let pitch = pitch_under(app, row, tick_q, pos, key);
            let mut len = nt::Value { base: VALUES[v].1, dots: st.dotted as u8 }.ticks();
            if st.triplet {
                len = len * 2 / 3;
            }
            // (a note Option-dragged from the Part box: an independent note, at the exact
            // place rather than on the display grid)
            if std::mem::take(&mut st.indep_drop) {
                let at = tick.max(0.0) as u32;
                if insert_note(app, row.t, at, pitch, len, 80) {
                    if let Some(p) = app.project.as_mut() {
                        p.score.edit(row.id, at, pitch, |a| a.independent = 1);
                    }
                }
            } else if insert_note(app, row.t, tick_q, pitch, len, 80) {
                // (on an exploded staff: the MIDI channel of that staff's voice)
                if let Some(ch) = exploded_channel(row.voice, &row.def).or_else(|| if row.voice.is_none() { crate::scorefin::default_voice_channel(row.def.voices.iter().map(|v| v.channel), app.midi.default_channel) } else { None }) {
                    if let (Some((t, r)), Some(&i)) = (app.selected_region, app.selected_notes.first()) {
                        if let Some(n) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)?.notes.get_mut(i)) {
                            n.channel = ch;
                        }
                    }
                }
            }
        }
        Part::Rest(MULTI_REST) => {
            // a multiple rest at the bar's start, Auto Length (double-click for its settings)
            let at_bar = tick_q / bar_t * bar_t;
            add_symbol(app, row.t, Symbol { tick: at_bar, kind: SymbolKind::MultiRest, text: lg_core::score::MultiRestText { bars: None, church: false }.text(), len: 0, staff: row.staff as u8, ..Default::default() }, "Insert Multiple Rest");
        }
        Part::Rest(v) => {
            // a user rest at the place (its value from the Part box, the dot button)
            add_symbol(app, row.t, Symbol { tick: tick_q, kind: SymbolKind::Rest, text: format!("{} {}", VALUES[v].1, st.dotted as u8), len: 0, staff: row.staff as u8, ..Default::default() }, "Insert Rest");
        }
        Part::NTuplet => {
            // on the note nearest the place (its start), else the place; Option: the last settings
            let at = nearest_note(app, row.t, tick_q).and_then(|(rix, i)| app.project.as_ref()?.tracks.get(row.t)?.regions.get(rix)?.notes.get(i).map(|n| n.pos)).filter(|&p| p.abs_diff(tick_q) < bar_t / 2).unwrap_or(tick_q);
            let ctx = app.ctx.clone();
            let option = ctx.input(|i| i.modifiers.alt);
            crate::scoretuplet::insert(app, &ctx, row.t, at, option);
        }
        Part::Artic(_) | Part::Dynamic(_) => {
            // on the note nearest the click, or (a dynamic) at the place (Option-dragged: free)
            if let Some((rix, i)) = nearest_note(app, row.t, tick_q).filter(|_| !(free && matches!(st.part, Part::Dynamic(_)))) {
                app.selected_region = Some((row.t, rix));
                app.selected_notes = vec![i];
                apply_part(app, st, st.part);
            } else if let Part::Dynamic(d) = st.part {
                add_symbol(app, row.t, Symbol { tick: tick_q, kind: SymbolKind::Dynamic, text: DYNAMICS[d].into(), len: 0, staff: row.staff as u8, ..Default::default() }, "Insert Dynamic");
            }
        }
        Part::Line(k) => {
            let kind = [SymbolKind::SlurUp, SymbolKind::SlurDown, SymbolKind::Crescendo, SymbolKind::Decrescendo][k];
            add_symbol(app, row.t, Symbol { tick: tick_q, kind, text: String::new(), len: bar_t / 2, staff: row.staff as u8, ..Default::default() }, LINES[k]);
            // (the dropped slur or crescendo stays selected, its handles showing)
            st.sel_symbol = app.project.as_ref().and_then(|p| p.score.track(row.id)?.symbols.iter().rposition(|x| x.tick == tick_q && x.kind == kind)).map(|i| (row.id, i));
        }
        Part::Clef(k) => {
            let at_bar = tick_q / bar_t * bar_t;
            add_symbol(app, row.t, Symbol { tick: at_bar, kind: SymbolKind::Clef, text: CLEFS[k].into(), len: 0, staff: row.staff as u8, ..Default::default() }, "Insert Clef");
        }
        Part::Text(7) => {
            // a chord grid: the Chord Grid Selector, its OK inserts it here
            let ctx = app.ctx.clone();
            crate::scoregrid::open(&ctx, Some(crate::scoregrid::Target { track: row.t, tick: tick_q, staff: row.staff as u8, replace: None }), 1);
        }
        Part::Text(k) if k >= 3 => {
            add_symbol(app, row.t, Symbol { tick: tick_q, kind: SymbolKind::AutoText, text: TEXTS[k].into(), staff: row.staff as u8, ..Default::default() }, "Insert Text");
        }
        Part::Text(k) => {
            let kind = [SymbolKind::Text, SymbolKind::Lyric, SymbolKind::Chord][k];
            // (a lyric goes to the bar position of the note there, as the display quantizes it)
            let at_tick = if kind == SymbolKind::Lyric {
                let starts: Vec<u32> = app.project.as_ref().and_then(|p| p.tracks.get(row.t)).map(|tr| tr.regions.iter().filter(|r| r.audio.is_none()).flat_map(|r| r.notes.iter().map(|n| n.pos)).collect()).unwrap_or_default();
                crate::scorelevel::lyric_tick(&starts, tick_q, grid as u32)
            } else {
                tick_q
            };
            st.typing = Some((row.t, at_tick, kind, row.staff as u8, String::new(), at));
        }
        Part::Head(k) => {
            if let Some((rix, i)) = nearest_note(app, row.t, tick_q) {
                app.selected_region = Some((row.t, rix));
                if !app.selected_notes.contains(&i) {
                    app.selected_notes = vec![i];
                }
                apply_part(app, st, Part::Head(k));
            }
        }
        Part::Pedal(_) => crate::scoreinsp::insert_pedal(app, row.t, tick_q),
        Part::Bar(k) => {
            let kind = lg_core::score::BarKind::ALL[k];
            crate::scoreinsp::insert_bar(app, crate::scoreinsp::bar_snap(tick, bar_t, grid as u32, kind), kind);
        }
        Part::Ornament(k) => {
            add_symbol(app, row.t, Symbol { tick: tick_q, kind: SymbolKind::Ornament, text: lg_core::score::ORNAMENTS[k].into(), staff: row.staff as u8, ..Default::default() }, "Insert Symbol");
        }
        Part::Key(k) => insert_key(app, tick_q / bar_t * bar_t, k as i8 - 7),
        Part::Time(k) => crate::scoreinsp::insert_time(app, tick_q / bar_t, k),
        Part::Tab(k) => {
            // (a palm mute and let ring run half a bar; the strums and slap sit at the place)
            let len = if k == 2 || k == 3 { bar_t / 2 } else if k >= 5 { bar_t / 4 } else { 0 };
            add_symbol(app, row.t, Symbol { tick: tick_q, kind: SymbolKind::Text, style: "Tab Marking".into(), text: crate::scoreext::TAB_PARTS[k].0.into(), len, staff: row.staff as u8, ..Default::default() }, "Insert Tablature Marking");
        }
        Part::Break(k) => crate::scoreinsp::insert_break(app, ((tick + bar_t as f32 / 2.0) / bar_t as f32).floor() as u32, lg_core::score::Break::ALL[k]),
    }
}

/// Explode Polyphony: a note added to a voice's own staff takes that voice's MIDI channel
/// (0-based; None when the voice takes every channel or the staff isn't exploded).
pub fn exploded_channel(voice: Option<u8>, def: &lg_core::staffstyle::StaffStyleDef) -> Option<u8> {
    let v = def.voices.get(voice? as usize)?;
    (1..=16).contains(&v.channel).then(|| v.channel - 1)
}

/// The note of a track nearest a tick: (region, index).
fn nearest_note(app: &App, t: usize, tick: u32) -> Option<(usize, usize)> {
    let tr = app.project.as_ref()?.tracks.get(t)?;
    tr.regions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.audio.is_none())
        .flat_map(|(rix, r)| r.notes.iter().enumerate().map(move |(i, n)| (rix, i, n.pos.abs_diff(tick))))
        .filter(|x| x.2 <= 480)
        .min_by_key(|x| x.2)
        .map(|x| (x.0, x.1))
}

/// A note into the track's region at `tick` (or the selected region), selected (one undo step).
pub fn insert_note(app: &mut App, t: usize, tick: u32, pitch: u8, len: u32, velocity: u8) -> bool {
    let Some(track) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return false };
    let rix = track.regions.iter().position(|r| r.audio.is_none() && tick >= r.start && tick < r.start + r.length).or(app.selected_region.filter(|x| x.0 == t).map(|x| x.1));
    let Some(rix) = rix else { return false };
    if crate::scoreext::alias_blocked(app, t, rix) {
        return false;
    }
    app.checkpoint("Insert events");
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(rix)) {
        rg.notes.push(Note { channel: 0, pitch, velocity, pos: tick, len, muted: false });
        rg.notes.sort_by_key(|n| (n.pos, n.pitch));
        let idx = rg.notes.iter().position(|n| n.pos == tick && n.pitch == pitch).unwrap_or(0);
        app.selected_region = Some((t, rix));
        app.selected_notes = vec![idx];
    }
    app.after_edit();
    crate::pianoroll::preview(app, t, pitch);
    true
}

/// The selected notes as (pos, pitch) keys, with their track's id.
pub fn selected_keys(app: &App) -> Option<(u64, Vec<(u32, u8)>)> {
    let (t, r) = app.selected_region?;
    let tr = app.project.as_ref()?.tracks.get(t)?;
    let rg = tr.regions.get(r)?;
    let keys: Vec<(u32, u8)> = app.selected_notes.iter().filter_map(|&i| rg.notes.get(i)).map(|n| (n.pos, n.pitch)).collect();
    (!keys.is_empty()).then_some((tr.extra.id, keys))
}

/// Changes the selected notes' attributes (one undo step); false with nothing selected.
pub fn edit_attrs(app: &mut App, what: &str, f: impl Fn(&mut NoteAttr)) -> bool {
    let Some((id, keys)) = selected_keys(app) else { return false };
    app.checkpoint(what);
    if let Some(p) = app.project.as_mut() {
        for (pos, pitch) in keys {
            p.score.edit(id, pos, pitch, &f);
        }
    }
    app.after_edit();
    true
}

/// A Part box symbol applied to the selected notes (articulations toggle; dynamics set the
/// velocity by MIDI Meaning and place the mark; lines span the selection; clefs change there).
pub fn apply_part(app: &mut App, _st: &State, part: Part) -> bool {
    let Some((t, r)) = app.selected_region else { return false };
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return false };
    if crate::scoreext::alias_blocked(app, t, r) {
        return false;
    }
    let sel: Vec<Note> = app.selected_notes.iter().filter_map(|&i| rg.notes.get(i)).copied().collect();
    if sel.is_empty() {
        return false;
    }
    let first = sel.iter().map(|n| n.pos).min().unwrap_or(0);
    let last = sel.iter().map(|n| n.pos + n.len).max().unwrap_or(first);
    let staff = style_of(app, t).staff_of(sel[0].pitch) as u8;
    match part {
        Part::Artic(k) => {
            let bit = 1u32 << PART_ARTICS[k];
            let all = selected_keys(app).is_some_and(|(id, keys)| keys.iter().all(|&(p, q)| app.project.as_ref().is_some_and(|pr| pr.score.attr(id, p, q).artic & bit != 0)));
            let done = edit_attrs(app, "Attach Symbol", |a| if all { a.artic &= !bit } else { a.artic |= bit });
            if done {
                // (MIDI Meaning: the articulation's velocity and length on the notes)
                let idx = app.selected_notes.clone();
                crate::scoremeaning::articulation(app, t, r, &idx, k, !all);
                app.after_edit();
            }
            done
        }
        Part::Dynamic(d) => {
            let id = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |t| t.extra.id);
            app.checkpoint("Insert Dynamic");
            let idx = app.selected_notes.clone();
            // (MIDI Meaning: the dynamic's velocity and length change on the notes)
            crate::scoremeaning::attach_dynamic(app, t, r, &idx, d, first, staff);
            if let Some(p) = app.project.as_mut() {
                let ts = p.score.track_mut(id);
                ts.symbols.retain(|s| !(s.kind == SymbolKind::Dynamic && s.tick == first && s.staff == staff));
                ts.symbols.push(Symbol { tick: first, kind: SymbolKind::Dynamic, text: DYNAMICS[d].into(), len: 0, staff, ..Default::default() });
                ts.symbols.sort_by_key(|s| s.tick);
            }
            app.after_edit();
            true
        }
        Part::Line(k) => {
            let kind = [SymbolKind::SlurUp, SymbolKind::SlurDown, SymbolKind::Crescendo, SymbolKind::Decrescendo][k];
            add_symbol(app, t, Symbol { tick: first, kind, text: String::new(), len: (last - first).max(240), staff, ..Default::default() }, LINES[k]);
            true
        }
        Part::Clef(k) => {
            let bar = app.bar_ticks();
            add_symbol(app, t, Symbol { tick: first / bar * bar, kind: SymbolKind::Clef, text: CLEFS[k].into(), len: 0, staff, ..Default::default() }, "Insert Clef");
            true
        }
        // note heads are visual only; the normal head restores the standard one
        Part::Head(k) => edit_attrs(app, "Note Head", |a| a.head = k as u8),
        _ => false,
    }
}

/// The staff header's key and time signature: a click (Linear view) or Control-click opens
/// the Key Signature or Time Signature window.
#[allow(clippy::too_many_arguments)]
fn header_clicks(app: &mut App, ui: &mut egui::Ui, r: Rect, x: f32, sp: f32, key: nt::Key, sig: (u8, u8), salt: (usize, bool), track: usize, clef_line: Option<(u8, u32)>) {
    if r.width() <= 0.0 {
        return;
    }
    let resp = ui.interact(r, ui.scope_id().with(("sc-header", salt)), Sense::click());
    let key_end = x + (3.0 + key.fifths.unsigned_abs() as f32 * 1.1) * sp;
    let which = |pp: Pos2| if pp.x < x + 2.6 * sp { None } else if pp.x < key_end + 0.4 * sp { Some(true) } else { Some(false) };
    let ctx = ui.ctx().clone();
    let key_dlg = Dialog::Key { at: 0, fifths: key.fifths, minor: app.project.as_ref().is_some_and(|p| p.key.contains("minor")) };
    let time_dlg = Dialog::Time { bar: 0, beats: sig.0.to_string(), value: [1u8, 2, 4, 8, 16, 32].iter().position(|&d| d == sig.1).unwrap_or(2) };
    let on_clef = resp.interact_pointer_pos().is_some_and(|pp| which(pp).is_none());
    if resp.double_clicked() && on_clef {
        // a double-click on the staff's clef: the Staff Style window on its style
        crate::scorestyle::open_on(&ctx, style_of(app, track).name);
        crate::scorestyle::close_clef_menu(&ctx);
    } else if resp.double_clicked() && resp.interact_pointer_pos().and_then(which) == Some(true) {
        // a double-click between the clef and the time signature: the Key Signature dialog (any view)
        crate::scoreinsp::open_dialog(&ctx, key_dlg.clone());
    } else if salt.1 && resp.clicked() {
        match resp.interact_pointer_pos().and_then(which) {
            Some(true) => crate::scoreinsp::open_dialog(&ctx, key_dlg.clone()),
            Some(false) => crate::scoreinsp::open_dialog(&ctx, time_dlg.clone()),
            // Linear view: a click on the clef opens the staff styles menu
            None => crate::scorestyle::open_clef_menu(&ctx, resp.interact_pointer_pos().unwrap_or(r.min), track),
        }
    }
    // (Wrapped / Page view: Control-click on the clef offers Select Clef…)
    let flag = ui.scope_id().with(("sc-rc-clef", salt));
    if resp.secondary_clicked() {
        let on = resp.interact_pointer_pos().is_some_and(|pp| which(pp).is_none());
        ctx.data_mut(|d| d.insert_temp(flag, on));
    }
    let rc_on_clef = ctx.data(|d| d.get_temp::<bool>(flag)).unwrap_or(false);
    resp.context_menu_fit(|ui| {
        if let (Some((staff, tick)), true) = (clef_line, rc_on_clef) {
            if ui.button("Select Clef…").clicked() {
                crate::scoreattr::open_select_clef(&ctx, track, staff, tick);
                ui.close();
            }
            ui.separator();
        }
        if ui.button("Edit Key Signature…").clicked() {
            crate::scoreinsp::open_dialog(&ctx, key_dlg.clone());
            ui.close();
        }
        if ui.button("Edit Time Signature…").clicked() {
            crate::scoreinsp::open_dialog(&ctx, time_dlg.clone());
            ui.close();
        }
    });
}

/// A key change into the score at a bar (at bar 1: the project's key itself).
pub fn insert_key(app: &mut App, at: u32, fifths: i8) {
    app.checkpoint("Insert Key Signature");
    if let Some(p) = app.project.as_mut() {
        if at == 0 {
            p.key = key_name(fifths);
            p.score.keys.retain(|k| k.0 != 0);
        } else {
            p.score.keys.retain(|k| k.0 != at);
            p.score.keys.push((at, fifths));
            p.score.keys.sort_unstable();
        }
    }
    app.after_edit();
}

pub fn key_name(fifths: i8) -> String {
    const N: [&str; 15] = ["C♭", "G♭", "D♭", "A♭", "E♭", "B♭", "F", "C", "G", "D", "A", "E", "B", "F♯", "C♯"];
    format!("{} major", N[(fifths + 7).clamp(0, 14) as usize])
}

// ---- drawing -------------------------------------------------------------------------------

pub(crate) const GCLEF: char = '\u{E050}';
#[allow(dead_code)]
const GCLEF_8VB: char = '\u{E052}';
#[allow(dead_code)]
const GCLEF_8VA: char = '\u{E053}';
pub(crate) const CCLEF: char = '\u{E05C}';
pub(crate) const FCLEF: char = '\u{E062}';
#[allow(dead_code)]
const FCLEF_8VB: char = '\u{E064}';
pub(crate) const PERC_CLEF: char = '\u{E069}';

/// Clef, key signature and (the first line's) time signature from `x`.
fn draw_header(p: &egui::Painter, x: f32, bottom: f32, sp: f32, show_clef: bool, clef: nt::Clef, octave: i8, key: nt::Key, time: Option<(u8, u8)>, ht: &crate::sigchange::HeaderTime, printing: bool, grand: bool) {
    let mut x = x;
    // SMuFL clefs: origin on their line (G: 2nd, F: 4th, C: its line, percussion: middle)
    let (ch, line) = match clef {
        // (the octave symbol is drawn from Clefs & Signatures ▸ Octave Symbols: the plain clef here)
        nt::Clef::Treble => (GCLEF, 1.0),
        nt::Clef::Bass => (FCLEF, 3.0),
        nt::Clef::Alto => (CCLEF, 2.0),
        nt::Clef::Tenor => (CCLEF, 3.0),
        nt::Clef::Percussion => (PERC_CLEF, 2.0),
    };
    if show_clef {
        smufl(p, ch, pos2(x, bottom - line * sp), sp, INK, false);
        // Octave Symbols: the text of +8 / -8 / +15 / -15 above (below) the clef, in its font
        let text = crate::scoreext::octave_text(octave);
        if !text.is_empty() && matches!(clef, nt::Clef::Treble | nt::Clef::Bass) {
            let (family, follow, line_style) = crate::scoreext::with(|e| (e.oct_font.clone(), e.oct_follow, e.oct_line));
            // (the Octave Symbols text style: an edited family wins, its size scales)
            let (family, scale) = crate::scorelayout::style_family("Octave Symbols", &family);
            let size = scale * if follow { 1.7 * sp } else { 12.0 };
            let y = if octave > 0 { bottom - 5.6 * sp } else { bottom + 1.6 * sp };
            let g = p.layout_no_wrap(text, crate::scoreext::font_for(&family, size), INK);
            let w = g.size().x;
            p.galley(pos2(x + 1.0 * sp - w / 2.0, y - g.size().y / 2.0), g, INK);
            // (the Line menu: a line under the text is solid, dashed or dotted)
            let ly = if octave > 0 { y + 0.9 * sp } else { y - 0.9 * sp };
            let (x0, x1) = (x + 0.2 * sp, x + 1.8 * sp);
            let st = Stroke::new(0.8, INK);
            match line_style {
                1 => {
                    let mut cx = x0;
                    while cx < x1 {
                        p.hline(cx..=(cx + 0.35 * sp).min(x1), ly, st);
                        cx += 0.6 * sp;
                    }
                }
                2 => {
                    let mut cx = x0;
                    while cx < x1 {
                        p.circle_filled(pos2(cx, ly), 0.5, INK);
                        cx += 0.4 * sp;
                    }
                }
                _ => {
                    p.hline(x0..=x1, ly, st);
                }
            }
        }
        x += 3.4 * sp;
    }
    if clef != nt::Clef::Percussion {
        for (pos, acc) in key.signature_positions(clef) {
            accidental(p, pos2(x, bottom - pos as f32 * sp / 2.0), sp, acc, INK);
            x += 1.1 * sp;
        }
    }
    x += 0.8 * sp;
    if let (Some(sig), true) = (time, ht.drawn(printing)) {
        // SMuFL time signature digits, centred on the fourth and second lines (Print Composite
        // Signature: the beat grouping "2+2+3" as the top number; Hide Signature: dimmed)
        let col = ht.color(INK);
        let glyphs = |t: &str| -> String { t.chars().map(|d| char::from_u32(if d == '+' { 0xE08C } else { 0xE080 + d.to_digit(10).unwrap_or(0) }).unwrap_or(' ')).collect() };
        let top = ht.composite.as_ref().map_or_else(|| sig.0.to_string(), |c| c.0.clone());
        for (n, line) in [(top, 3.0), (sig.1.to_string(), 1.0)] {
            // (Time Signature Size: a factor on the regular size, one for a single staff, one for a grand staff)
            let f = crate::scoreext::with(|e| if grand { e.meter.1 } else { e.meter.0 });
            let g = p.layout_no_wrap(glyphs(&n), look::music(4.0 * sp * f), col);
            let base = g.rows.first().and_then(|r| r.glyphs.first()).map_or(0.0, |gl| gl.pos.y);
            let w = g.size().x;
            p.galley(pos2(x + sp - w / 2.0, bottom - line * sp - base), g, col);
        }
    }
}

/// "mf" → SMuFL dynamics letters (p m f r s z n).
pub(crate) fn dynamic_glyphs(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'p' => '\u{E520}',
            'm' => '\u{E521}',
            'f' => '\u{E522}',
            'r' => '\u{E523}',
            's' => '\u{E524}',
            'z' => '\u{E525}',
            'n' => '\u{E526}',
            c => c,
        })
        .collect()
}

/// A string of SMuFL glyphs centred at `at` (its baseline).
pub(crate) fn smufl_text(p: &egui::Painter, s: &str, at: Pos2, sp: f32, col: Color32) {
    let g = p.layout_no_wrap(s.to_string(), look::music(4.0 * sp), col);
    let base = g.rows.first().and_then(|r| r.glyphs.first()).map_or(g.size().y * 0.8, |gl| gl.pos.y);
    p.galley(pos2(at.x - g.size().x / 2.0, at.y - base), g, col);
}

/// An articulation (index into ARTICULATIONS) at `at`, above or below the note.
pub(crate) fn artic_glyph(p: &egui::Painter, a: usize, at: Pos2, sp: f32, above: bool, col: Color32) {
    let pick = |up: u32| char::from_u32(if above { up } else { up + 1 }).unwrap_or(' ');
    let ch = match a {
        0 => '\u{E4C0}',
        1 => '\u{E4C1}',
        2 => pick(0xE4A2),
        3 => pick(0xE4A6),
        4 => pick(0xE4A0),
        5 => pick(0xE4AC),
        6 => pick(0xE4B4),
        7 => pick(0xE4A4),
        8 => '\u{E612}',
        9 => '\u{E610}',
        10 => '\u{E614}',
        11 => '\u{E633}',
        14 => pick(0xE4B6),
        15 => pick(0xE4AE),
        16 => '\u{E5D0}',
        17 => '\u{E5D1}',
        18 => '\u{E5D4}',
        19 => '\u{E5D7}',
        20 => '\u{E5E0}',
        21 => '\u{E5E3}',
        _ => {
            p.text(at, Align2::CENTER_CENTER, if a == 12 { "L.H." } else { "R.H." }, look::regular(1.6 * sp), col);
            return;
        }
    };
    let g = p.layout_no_wrap(ch.to_string(), look::music(4.0 * sp), col);
    // centred on `at` by its ink (the glyph box's middle)
    let base = g.rows.first().and_then(|r| r.glyphs.first()).map_or(g.size().y * 0.8, |gl| gl.pos.y);
    p.galley(pos2(at.x - g.size().x / 2.0, at.y - base), g, col);
}

/// A text style's font at staff space `sp` (Logic's sizes are points on the page, where a staff
/// space is about 7 points at the default scale).
pub(crate) fn style_font(st: &lg_core::score::TextStyle, sp: f32) -> egui::FontId {
    let size = st.size / 7.0 * sp;
    match (st.family.as_str(), st.bold) {
        ("Monospace", _) => egui::FontId::monospace(size),
        ("Bravura", _) => look::music(size),
        // (a font installed on the computer, once loaded: scorefonts.rs)
        (f, _) if crate::scorefonts::family(f).is_some() => egui::FontId::new(size, crate::scorefonts::family(f).unwrap()),
        (_, true) => look::bold(size),
        _ => egui::FontId::new(size, egui::FontFamily::Proportional),
    }
}

/// How a staff symbol's text is drawn: its style and what automatic text stands for.
pub(crate) struct SymText<'a> {
    pub style: lg_core::score::TextStyle,
    pub auto: &'a dyn Fn(&str) -> String,
    /// The Chord Extension style.
    pub ext: &'a dyn Fn() -> lg_core::score::TextStyle,
    /// Smaller Clef Changes (Clefs & Signatures): a clef change's size.
    pub clef_scale: f32,
    /// A multiple rest: the bars it covers.
    pub bars: u32,
    /// A multiple rest with Count multiple rests on: its first bar's number.
    pub first_bar: Option<i32>,
}

/// A chord symbol's lower line (root, letters before the first number), its raised extension
/// and its slash bass: "Cmaj7/E" → ("Cmaj", "7", "/E"); a comma splits by hand ("Cm,add9").
pub(crate) fn chord_parts(text: &str) -> (String, String, String) {
    let (main, bass) = match text.rfind('/') {
        Some(i) if i > 0 && text[i + 1..].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) => (&text[..i], text[i..].to_string()),
        _ => (text, String::new()),
    };
    if let Some((a, b)) = main.split_once(',') {
        return (a.to_string(), b.replace(',', ""), bass);
    }
    // (a typed space adds space between the root and the extension)
    if let Some((a, b)) = crate::scorefin::split_at_space(main) {
        return (a, b, bass);
    }
    match main.char_indices().skip(1).find(|(_, c)| c.is_ascii_digit()) {
        Some((i, _)) => (main[..i].to_string(), main[i..].to_string(), bass),
        None => (main.to_string(), String::new(), bass),
    }
}

/// Text at `at` with a style (underline drawn), aligned by the symbol's Align.
fn styled_text(p: &egui::Painter, s: &Symbol, at: Pos2, text: &str, t: &SymText, sp: f32, col: Color32) -> Rect {
    let al = match s.align {
        1 => Align2::CENTER_CENTER,
        2 => Align2::RIGHT_CENTER,
        _ => Align2::LEFT_CENTER,
    };
    let at = at + vec2(s.dx as f32 * sp / 10.0, -(s.dy as f32) * sp / 10.0);
    // (italic and underline as the style says)
    let fmt = egui::TextFormat { font_id: style_font(&t.style, sp), color: col, italics: t.style.italic, underline: if t.style.underline { Stroke::new(1.0, col) } else { Stroke::NONE }, ..Default::default() };
    let g = p.layout_job(egui::text::LayoutJob::single_section(text.to_string(), fmt));
    let r = al.anchor_size(at, g.size());
    p.galley(r.min, g, col);
    r
}

/// A multiple rest from x to x2 (its bars): modern, an H-bar on the middle line; church
/// style, four- and two-bar rest blocks and a whole rest; the count above in the Multiple
/// Rests text style. Returns its area (for clicks).
fn multi_rest(p: &egui::Painter, s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32, t: &SymText) -> Rect {
    let m = lg_core::score::MultiRestText::parse(&s.text);
    let y = |pos: f32| bottom - pos * sp / 2.0;
    let (l, r) = (x + 0.6 * sp, (x2 - 1.6 * sp).max(x + 4.0 * sp));
    if m.church && t.bars <= 9 {
        // (4-bar rests: longa; 2-bar: breve rest; a whole rest for an odd bar)
        let mut glyphs = vec!['\u{E4E1}'; (t.bars / 4) as usize];
        glyphs.extend(std::iter::repeat_n('\u{E4E2}', ((t.bars % 4) / 2) as usize));
        if t.bars % 2 == 1 {
            glyphs.push('\u{E4E3}');
        }
        let n = glyphs.len().max(1) as f32;
        let step = 1.6 * sp;
        let mut cx = (l + r) / 2.0 - (n - 1.0) * step / 2.0;
        for g in glyphs {
            let line = if g == '\u{E4E3}' { 6.0 } else { 4.0 };
            smufl(p, g, pos2(cx, y(line)), sp, INK, true);
            cx += step;
        }
    } else {
        // the H-bar: a thick bar on the middle line between two vertical strokes
        p.rect_filled(Rect::from_min_max(pos2(l, y(4.0) - 0.45 * sp), pos2(r, y(4.0) + 0.45 * sp)), 0.0, INK);
        for ex in [l, r] {
            p.vline(ex, y(6.0)..=y(2.0), Stroke::new(0.16 * sp, INK));
        }
    }
    let num = styled_text(p, &Symbol { align: 1, ..s.clone() }, pos2((l + r) / 2.0, y(8.0) - 1.6 * sp), &t.bars.to_string(), t, sp, INK);
    // (Count multiple rests: the first and last bar's numbers under the staff)
    if let Some(a) = t.first_bar {
        p.text(pos2((l + r) / 2.0, y(0.0) + 0.9 * sp), Align2::CENTER_TOP, format!("{a}–{}", a + t.bars as i32 - 1), egui::FontId::proportional(1.3 * sp), INK);
    }
    Rect::from_min_max(pos2(l, y(8.0) - 2.6 * sp), pos2(r, y(0.0))).union(num)
}

/// A staff symbol between x and x2 on a staff whose bottom line is at `bottom`; text symbols
/// return where their text went (for clicks).
fn draw_symbol(p: &egui::Painter, s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32, chord_size: f32, t: &SymText) -> Option<Rect> {
    let top = bottom - 4.0 * sp;
    match s.kind {
        // (its Horizontal / Vertical Pos place it precisely)
        SymbolKind::Dynamic => {
            let at = pos2(x + 0.6 * sp + s.dx as f32 * sp / 10.0, bottom + 3.6 * sp - s.dy as f32 * sp / 10.0);
            smufl_text(p, &dynamic_glyphs(&s.text), at, sp, INK);
            // (selectable: the Event inspector's Vertical / Horizontal Pos, the Layout tool)
            return Some(Rect::from_min_size(pos2(at.x, at.y - 1.8 * sp), vec2(s.text.chars().count().max(1) as f32 * 1.4 * sp, 2.4 * sp)));
        }
        SymbolKind::Crescendo | SymbolKind::Decrescendo => return Some(crate::scoreslur::draw_hairpin(p, s, x, x2, bottom, sp, INK)),
        SymbolKind::Text if s.style == "Tab Marking" => return Some(crate::scoreext::tab_marking(p, s, x, x2, top, sp)),
        SymbolKind::Text => return Some(styled_text(p, s, pos2(x, top - 2.6 * sp), &s.text, t, sp, INK)),
        SymbolKind::AutoText => return Some(styled_text(p, s, pos2(x, top - 2.6 * sp), &(t.auto)(&s.text), t, sp, INK)),
        // (drawn with the notes it holds)
        SymbolKind::Tuplet => {}
        // (the engraver writes a user rest; its place, for selecting and the Eraser)
        SymbolKind::MultiRest => return Some(multi_rest(p, s, x, x2, bottom, sp, t)),
        // (an invisible user rest has no place on the page: the Event List edits it)
        SymbolKind::Rest if crate::scoresyms::is_invisible(&s.text) => return None,
        SymbolKind::Rest => return Some(Rect::from_center_size(pos2(x + 0.6 * sp, bottom - 2.0 * sp), vec2(1.6 * sp, 3.0 * sp))),
        SymbolKind::ChordGrid => return crate::scoregrid::draw_symbol(p, s, x, top, sp, INK, REGION_PAPER),
        SymbolKind::Chord => {
            // root (and letters before the first number) on the line, the rest raised in the
            // Chord Extension style; a comma splits them by hand; a slash bass follows the root
            let (lower, upper, bass) = chord_parts(&s.text);
            // (Score ▸ Chords & Grids: Language, Follow staff size, Accidental Scale, Slash Note
            // Position, Alignment)
            let o = crate::scorelayout::with(|o| (o.language, o.chord_follow, o.acc_scale, o.slash_below, o.chord_align));
            let (lower, bass) = crate::scorelayout::chord_language(&lower, &bass, o.0);
            let csp = if o.1 { sp } else { 7.0 };
            let mut root = t.style.clone();
            root.size *= chord_size;
            let mut ext = (t.ext)();
            ext.size *= chord_size;
            let mut acc = root.clone();
            acc.size *= o.2.max(0.1);
            let (root_f, acc_f, ext_f) = (style_font(&root, csp), style_font(&acc, csp), style_font(&ext, csp));
            // the root letter, its accidentals at their own scale, the rest of the lower part
            let draw_low = |at: Pos2, text: &str, paint: bool| -> Rect {
                let mut r = Rect::from_min_size(at, vec2(0.0, 0.0));
                let mut x0 = at.x;
                for (i, c) in text.chars().enumerate() {
                    let is_acc = i > 0 && matches!(c, '#' | '♯' | '♭') || (i > 0 && c == 'b' && text[..text.char_indices().nth(i).map_or(0, |x| x.0)].chars().all(|q| q.is_ascii_uppercase() || "#♯♭b/".contains(q)));
                    let f = if is_acc { acc_f.clone() } else { root_f.clone() };
                    let g = p.layout_no_wrap(c.to_string(), f, INK);
                    let rr = Align2::LEFT_CENTER.anchor_size(pos2(x0, at.y), g.size());
                    if paint {
                        p.galley(rr.min, g, INK);
                    }
                    r = if i == 0 { rr } else { r.union(rr) };
                    x0 = rr.max.x;
                }
                r
            };
            let base = pos2(x, top - 4.4 * sp) + vec2(s.dx as f32 * sp / 10.0, -(s.dy as f32) * sp / 10.0);
            // (Alignment: the symbol's left edge, centre or right edge at its position)
            let width = {
                let w1 = draw_low(base, &lower, false).width();
                let w2 = if upper.is_empty() { 0.0 } else { p.layout_no_wrap(upper.clone(), ext_f.clone(), INK).size().x + 0.1 * sp };
                let w3 = if bass.is_empty() || o.3 { 0.0 } else { draw_low(base, &bass, false).width() };
                w1 + w2 + w3
            };
            let at = base - vec2(match o.4 { 1 => width / 2.0, 2 => width, _ => 0.0 }, 0.0);
            let r1 = draw_low(at, &lower, true);
            let mut r = r1;
            if !upper.is_empty() {
                let r2 = p.text(pos2(r1.max.x + 0.1 * sp, r1.min.y + 0.1 * sp), Align2::LEFT_CENTER, &upper, ext_f.clone(), INK);
                r = r.union(r2);
            }
            if !bass.is_empty() {
                if o.3 {
                    // Slash Note Position ▸ Below: the bass note under the chord, a slash between
                    let below = pos2(at.x + 0.4 * csp, r.max.y + 0.9 * csp);
                    let b = bass.trim_start_matches('/');
                    p.line_segment([pos2(at.x - 0.2 * csp, r.max.y + 0.35 * csp), pos2(at.x + 1.8 * csp, r.max.y - 0.25 * csp)], Stroke::new(1.0, INK));
                    let r3 = draw_low(below, b, true);
                    r = r.union(r3);
                } else {
                    let r3 = draw_low(pos2(r.max.x, at.y), &bass, true);
                    r = r.union(r3);
                }
            }
            return Some(r);
        }
        SymbolKind::Lyric => {
            let mut s2 = s.clone();
            if s2.align == 0 {
                s2.align = 1;
            }
            return Some(styled_text(p, &s2, pos2(x + 0.6 * sp, bottom + 6.0 * sp), &s.text, t, sp, INK));
        }
        SymbolKind::Ornament => ornament(p, &s.text, x, x2, top, bottom, sp, INK),
        SymbolKind::SlurUp | SymbolKind::SlurDown => return Some(crate::scoreslur::draw_slur(p, s, x, x2, bottom, sp, INK)),
        SymbolKind::Clef => {
            let (ch, line) = clef_glyph(clef_named(&s.text));
            // a clef change is drawn smaller (Smaller Clef Changes), before the bar's first note
            smufl(p, ch, pos2(x - 2.4 * sp, bottom - line * sp), sp * t.clef_scale, INK, false);
        }
    }
    None
}

/// A clef's SMuFL glyph and the staff line (from the bottom) it sits on.
fn clef_glyph(c: nt::Clef) -> (char, f32) {
    match c {
        nt::Clef::Treble => (GCLEF, 1.0),
        nt::Clef::Bass => (FCLEF, 3.0),
        nt::Clef::Alto => (CCLEF, 2.0),
        nt::Clef::Tenor => (CCLEF, 3.0),
        nt::Clef::Percussion => (PERC_CLEF, 2.0),
    }
}

/// A bar line of a Bars and Repeats kind at x on a staff (repeat dots in the 2nd and 3rd spaces).
pub(crate) fn draw_bar(p: &egui::Painter, k: lg_core::score::BarKind, x: f32, bottom: f32, sp: f32) {
    use lg_core::score::BarKind as BK;
    let (y0, y1) = (bottom - 4.0 * sp, bottom);
    let thin = Stroke::new(crate::scorelayout::with(|o| o.bar), INK);
    let thick = Stroke::new((0.5 * sp).max(2.0), INK);
    let dots = |dx: f32| {
        for y in [bottom - 1.5 * sp, bottom - 2.5 * sp] {
            p.circle_filled(pos2(x + dx, y), 0.25 * sp, INK);
        }
    };
    // Alternate repeat symbols: book-style brackets, short hooks at the staff's top and bottom
    // reaching toward the music (side +1: to the right of the bar, −1: to the left)
    let alt = crate::scoreext::with(|e| e.alt_repeats);
    let hooks = |side: f32| {
        let edge = x + side * 0.25 * sp;
        for y in [y0, y1] {
            p.hline(edge.min(edge + side * 1.6 * sp)..=edge.max(edge + side * 1.6 * sp), y, thin);
        }
    };
    match k {
        BK::Double => {
            p.vline(x - 0.5 * sp, y0..=y1, thin);
            p.vline(x, y0..=y1, thin);
        }
        BK::Final => {
            p.vline(x - 0.8 * sp, y0..=y1, thin);
            p.vline(x - 0.25 * sp, y0..=y1, thick);
        }
        BK::Dashed => {
            let mut y = y0;
            while y < y1 {
                p.vline(x, y..=(y + 0.5 * sp).min(y1), thin);
                y += 0.8 * sp;
            }
        }
        BK::RepeatStart => {
            p.vline(x + 0.25 * sp, y0..=y1, thick);
            p.vline(x + 0.8 * sp, y0..=y1, thin);
            dots(1.3 * sp);
            if alt {
                hooks(1.0);
            }
        }
        BK::RepeatEnd => {
            p.vline(x - 0.25 * sp, y0..=y1, thick);
            p.vline(x - 0.8 * sp, y0..=y1, thin);
            dots(-1.3 * sp);
            if alt {
                hooks(-1.0);
            }
        }
        BK::RepeatBoth => {
            p.vline(x, y0..=y1, thick);
            p.vline(x - 0.55 * sp, y0..=y1, thin);
            p.vline(x + 0.55 * sp, y0..=y1, thin);
            dots(-1.05 * sp);
            dots(1.05 * sp);
            if alt {
                hooks(1.0);
                hooks(-1.0);
            }
        }
        _ => {
            p.vline(x, y0..=y1, thin);
        }
    }
}

/// A Trills group symbol (lg-core ORNAMENTS) above the staff at x (a trill line to x2).
pub(crate) fn ornament(p: &egui::Painter, name: &str, x: f32, x2: f32, top: f32, bottom: f32, sp: f32, col: Color32) {
    let above = pos2(x + 0.6 * sp, top - 1.6 * sp);
    match name {
        "Trill" => smufl(p, '\u{E566}', above, sp, col, true),
        "Trill Line" => {
            smufl(p, '\u{E566}', above, sp, col, true);
            let mut cx = above.x + 1.6 * sp;
            while cx < x2.max(x + 6.0 * sp) {
                smufl(p, '\u{EAA4}', pos2(cx, above.y), sp, col, false);
                cx += 0.9 * sp;
            }
        }
        "Mordent" => smufl(p, '\u{E56D}', above, sp, col, true),
        "Inverted Mordent" => smufl(p, '\u{E56C}', above, sp, col, true),
        "Turn" => smufl(p, '\u{E567}', above, sp, col, true),
        "Inverted Turn" => smufl(p, '\u{E568}', above, sp, col, true),
        "Arpeggio" => {
            let mut y = bottom + 0.5 * sp;
            while y > top - 0.5 * sp {
                smufl(p, '\u{EAA9}', pos2(x - 0.4 * sp, y), sp, col, true);
                y -= 1.0 * sp;
            }
        }
        "Tremolo 1" => smufl(p, '\u{E220}', pos2(x + 0.6 * sp, top + 1.0 * sp), sp, col, true),
        "Tremolo 2" => smufl(p, '\u{E221}', pos2(x + 0.6 * sp, top + 1.0 * sp), sp, col, true),
        "Tremolo 3" => smufl(p, '\u{E222}', pos2(x + 0.6 * sp, top + 1.0 * sp), sp, col, true),
        "Sharp" => smufl(p, '\u{E262}', above, sp * 0.7, col, true),
        "Flat" => smufl(p, '\u{E260}', above, sp * 0.7, col, true),
        _ => smufl(p, '\u{E261}', above, sp * 0.7, col, true),
    }
}

/// How draw_voice colours and decorates: per note colour and attributes, rests shown or not,
/// which ticks belong to the line being drawn.
struct DrawOpts<'a> {
    color: &'a dyn Fn(usize) -> Color32,
    attr: &'a dyn Fn(usize) -> NoteAttr,
    hide_rests: bool,
    /// Invisible user rests here (their positions): they take their time but aren't drawn.
    hidden_rests: &'a [u32],
    in_line: &'a dyn Fn(u32) -> bool,
    /// The staff style's voice (Rest Slash, Tuplet, Beam Horiz., Head) and the beat in ticks.
    vdef: &'a lg_core::staffstyle::VoiceDef,
    beat: u32,
    /// Hidden items shown (on screen; print leaves them out).
    show_hidden: bool,
    /// Colors pane: accidentals, dots and ties in their note's colour (else black); the rests'.
    parts: [bool; 3],
    rest_col: Color32,
    /// A tablature staff: its tuning set, the lines' offset (staff spaces), Head Style and the
    /// Tablature text style's font; the notes' MIDI channels.
    tab: Option<(crate::scorelayout::Tuning, f32, usize, egui::FontId)>,
    channel: &'a dyn Fn(usize) -> u8,
    /// Ledger lines drawn (a Drum.0 staff has none).
    ledgers: bool,
}

fn y_of(staff: &Staff, pos: i32, sp: f32) -> f32 {
    staff.bottom - pos as f32 * sp / 2.0
}

/// Where a head is drawn: right of the item's time, set off for seconds.
fn head_center(it: &nt::Item, h: &nt::Head, staff: &Staff, sp: f32, x: f32) -> Pos2 {
    let w = head_w(it.value, sp);
    let mut cx = x + 0.8 * sp + w / 2.0;
    if h.shifted {
        cx += if it.stem_up { w - 0.1 * sp } else { -(w - 0.1 * sp) };
    }
    pos2(cx, y_of(staff, h.pos, sp))
}

fn head_w(v: nt::Value, sp: f32) -> f32 {
    if v.base == 1 { 1.6 * sp } else { 1.25 * sp }
}

fn ellipse(c: Pos2, rx: f32, ry: f32, angle: f32, n: usize) -> Vec<Pos2> {
    let (s, co) = angle.sin_cos();
    (0..n)
        .map(|k| {
            let t = k as f32 / n as f32 * std::f32::consts::TAU;
            let (x, y) = (rx * t.cos(), ry * t.sin());
            pos2(c.x + x * co - y * s, c.y + x * s + y * co)
        })
        .collect()
}

/// A notehead: filled (quarter and shorter), open (half), whole.
pub(crate) fn notehead(p: &egui::Painter, c: Pos2, sp: f32, base: u8, col: Color32, paper: Color32) {
    let _ = paper;
    // SMuFL noteheadWhole / noteheadHalf / noteheadBlack: centred on the baseline
    let ch = match base {
        1 => '\u{E0A2}',
        2 => '\u{E0A3}',
        _ => '\u{E0A4}',
    };
    smufl(p, ch, c, sp, col, true);
}

/// A Part box note head (lg-core NOTE_HEADS), SMuFL: black / white forms by the value.
pub(crate) fn special_head(p: &egui::Painter, c: Pos2, sp: f32, base: u8, head: u8, col: Color32) {
    let open = base <= 2;
    let ch = match head {
        1 => ['\u{E0A7}', '\u{E0A8}', '\u{E0A9}'][(base.max(1) as usize).min(4).saturating_sub(1).min(2)],
        2 => '\u{E0B3}',
        3 => if open { '\u{E0D9}' } else { '\u{E0DB}' },
        4 => '\u{E0D9}',
        5 => if open { '\u{E103}' } else { '\u{E101}' },
        6 => if open { '\u{E0BD}' } else { '\u{E0BE}' },
        7 => if open { '\u{E0B8}' } else { '\u{E0B9}' },
        8 => '\u{E0B8}',
        9 => '\u{E0D9}',
        10 => {
            notehead(p, c, sp, base, col, Color32::TRANSPARENT);
            smufl(p, '\u{E0F5}', c - vec2(0.95 * sp, 0.0), sp, col, true);
            smufl(p, '\u{E0F6}', c + vec2(0.95 * sp, 0.0), sp, col, true);
            return;
        }
        // gray: shown grey on screen, left out of print
        _ => {
            notehead(p, c, sp, base, Color32::from_gray(0x90), Color32::TRANSPARENT);
            return;
        }
    };
    smufl(p, ch, c, sp, col, true);
}

fn draw_voice(p: &egui::Painter, v: &nt::Voice, staff: &Staff, sp: f32, x_of: &dyn Fn(f32) -> f32, o: &DrawOpts) -> Vec<(u32, Rect, Option<(u8, u8, u8)>)> {
    let mut numbers = Vec::new();
    let lay = crate::scorelayout::with(|o| o.clone());
    let stem_w = (0.12 * sp).max(1.0) * lay.stem;
    // stem ends, for beams
    let mut stems: Vec<Option<(f32, f32, f32)>> = vec![None; v.items.len()];
    // pitches tied into the item from the one before (no articulation repeated on them)
    let mut tied_in: Vec<u8> = Vec::new();
    for (k, it) in v.items.iter().enumerate() {
        let here = (o.in_line)(it.tick);
        // (a note's Horizontal Position attribute moves it, not its bar position)
        let x = x_of(it.tick as f32) + it.heads.first().map_or(0.0, |h| (o.attr)(h.note).hpos as f32 * 0.1 * sp);
        if it.is_rest() {
            if here && !o.hide_rests && o.vdef.rest == 2 && it.dur >= o.beat {
                // Rest ▸ Slash: a beat slash per beat (rests shorter than a beat stay)
                let beat = o.beat.max(1);
                let first = it.tick.div_ceil(beat) * beat;
                let mut t = first;
                // (Global ▸ Slash Spacing: the distance between beat slashes, 0 = at each beat)
                let spacing = crate::scoreext::with(|e| e.slash_spacing) * sp;
                let mut n = 0.0;
                while t + beat <= it.tick + it.dur {
                    let cx = if spacing > 0.0 { x_of(first as f32) + 1.4 * sp + n * spacing } else { x_of(t as f32) + 1.4 * sp };
                    n += 1.0;
                    let cy = staff.bottom - 2.0 * sp;
                    p.line_segment([pos2(cx - 0.6 * sp, cy + sp), pos2(cx + 0.6 * sp, cy - sp)], Stroke::new(0.45 * sp, INK));
                    t += beat;
                }
            } else if here && !o.hide_rests && !o.hidden_rests.contains(&it.tick) {
                let cx = if it.full_bar { x_of((it.tick + it.dur / 2) as f32) } else { x + 0.8 * sp + 0.6 * sp };
                rest(p, cx, staff.bottom, sp, it.value, it.full_bar, o.rest_col);
            }
            tied_in.clear();
            continue;
        }
        let next_tied: Vec<u8> = it.heads.iter().filter(|h| h.tie).map(|h| h.pitch).collect();
        if !here {
            tied_in = next_tied;
            continue;
        }
        if let Some((tun, line_off, style, font)) = &o.tab {
            // tablature: each note its fret number on its string (the tuning set's Assign
            // picks the string, by pitch or by the note's MIDI channel), in the Head Style
            for h in &it.heads {
                let (s, fret) = tun.place(h.pitch, (o.channel)(h.note));
                let c = pos2(x + 1.2 * sp, staff.bottom - (s as f32 + line_off) * sp);
                let col = (o.color)(h.note);
                let g = p.layout_no_wrap(fret.to_string(), font.clone(), col);
                let r = 0.62 * sp;
                let long = it.value.base <= 2;
                match style {
                    1 => {
                        p.circle_filled(c, r, REGION_PAPER);
                        p.circle_stroke(c, r, Stroke::new(1.0, col));
                    }
                    2 if long => {
                        p.circle_filled(c, r, REGION_PAPER);
                        p.circle_stroke(c, r, Stroke::new(1.0, col));
                    }
                    3 if !long => {
                        p.circle_filled(c, r, col);
                    }
                    3 => {
                        p.circle_filled(c, r, REGION_PAPER);
                        p.circle_stroke(c, r, Stroke::new(1.0, col));
                    }
                    _ => {
                        p.rect_filled(Rect::from_center_size(c, g.size() + vec2(2.0, 0.0)), 0.0, REGION_PAPER);
                    }
                }
                let text_col = if *style == 3 && !long { REGION_PAPER } else { col };
                p.text(c, Align2::CENTER_CENTER, fret.to_string(), font.clone(), text_col);
            }
            tied_in = next_tied;
            continue;
        }
        let stem_col = it.heads.first().map_or(INK, |h| (o.color)(h.note));
        // an independent grace note: small, before its time, with a slashed stem
        if it.indep == 2 {
            draw_grace(p, it, staff, sp, x, o, v.items.get(k + 1).filter(|n| (o.in_line)(n.tick)).map(|n| (n, x_of(n.tick as f32))));
            tied_in = next_tied;
            continue;
        }
        let w = head_w(it.value, sp);
        let hi = it.heads.iter().map(|h| h.pos).max().unwrap_or(0);
        let lo = it.heads.iter().map(|h| h.pos).min().unwrap_or(0);
        // ledger lines (none on a drum staff's cross heads above it… they still need them)
        let base_x = x + 0.8 * sp;
        let shifted = it.heads.iter().any(|h| h.shifted);
        let lx0 = base_x - 0.35 * sp - if shifted && !it.stem_up { w } else { 0.0 };
        let lx1 = base_x + w + 0.35 * sp + if shifted && it.stem_up { w } else { 0.0 };
        let mut l = 10;
        while l <= hi && o.ledgers {
            p.hline(lx0..=lx1, y_of(staff, l, sp), Stroke::new(lay.ledger, INK));
            l += 2;
        }
        let mut l = -2;
        while l >= lo && o.ledgers {
            p.hline(lx0..=lx1, y_of(staff, l, sp), Stroke::new(lay.ledger, INK));
            l -= 2;
        }
        // heads, accidentals, dots, ties
        let mut acc_x = base_x - lay.acc_note * sp - if shifted && !it.stem_up { w } else { 0.0 };
        let mut last_acc_pos = i32::MAX;
        let n_heads = it.heads.len();
        for (h_k, h) in it.heads.iter().enumerate().rev() {
            let c = head_center(it, h, staff, sp, x);
            let col = (o.color)(h.note);
            let (acc_col, dot_col, tie_col) = (if o.parts[0] { col } else { INK }, if o.parts[1] { col } else { INK }, if o.parts[2] { col } else { INK });
            let head = (o.attr)(h.note).head;
            // (the Size attribute: the head drawn larger or smaller)
            let hsp = sp * lg_core::score::size_scale((o.attr)(h.note).size);
            // (the gray head: grey on screen; in print only its stem, no head, accidental or tie)
            let gray_out = head == lg_core::score::HEAD_GRAY && !o.show_hidden;
            if o.vdef.head == 3 || gray_out {
                // Head ▸ Hide
            } else if o.vdef.head == 1 || (o.vdef.head == 2 && (o.attr)(h.note).finger > 0) {
                // Head ▸ Note Names / Finger Names: the name (or finger) inside the head
                notehead(p, c, sp, 1, col, REGION_PAPER);
                let label = if o.vdef.head == 1 { const N: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"]; N[(h.spelled.letter % 7) as usize].to_string() } else { (o.attr)(h.note).finger.to_string() };
                p.text(c, Align2::CENTER_CENTER, label, crate::scorelayout::styled("Note Heads", sp * 1.0), col);
            } else if head != 0 {
                special_head(p, c, hsp, it.value.base, head, col);
            } else if h.cross {
                smufl(p, '\u{E0A9}', c, hsp, col, true);
            } else {
                notehead(p, c, hsp, it.value.base, col, REGION_PAPER);
            }
            if let Some(a) = h.acc.filter(|_| !gray_out) {
                if last_acc_pos != i32::MAX && (last_acc_pos - h.pos).abs() < 6 {
                    acc_x -= lay.acc_acc * sp;
                }
                // (Accidental Position: moved from the Acc./Note Distance)
                let ax = acc_x + (o.attr)(h.note).acc_pos as f32 * 0.1 * sp;
                if h.guide {
                    // a guide accidental, in brackets
                    p.text(pos2(ax - 0.9 * sp, c.y), Align2::CENTER_CENTER, "(", egui::FontId::proportional(2.2 * sp), acc_col);
                    p.text(pos2(ax + 0.75 * sp, c.y), Align2::CENTER_CENTER, ")", egui::FontId::proportional(2.2 * sp), acc_col);
                }
                accidental(p, pos2(ax, c.y), sp, a, acc_col);
                if h.guide {
                    acc_x -= 0.9 * sp;
                }
                last_acc_pos = h.pos;
            }
            for d in 0..it.value.dots {
                let dy = if h.pos % 2 == 0 { -sp / 2.0 } else { 0.0 };
                p.circle_filled(pos2(base_x + w + lay.dot_note * sp + d as f32 * lay.dot_dot * sp + if shifted && it.stem_up { w } else { 0.0 }, c.y + dy), 0.18 * sp, dot_col);
            }
            if h.tie && !h.tie_hidden && !gray_out {
                let next = v.items.get(k + 1).and_then(|next| next.heads.iter().find(|x| x.pitch == h.pitch).map(|nh| (next, nh)));
                // a chord's lower notes tie below, upper above; one note away from the stem
                let below = match h.tie_dir {
                    1 => false,
                    -1 => true,
                    _ => if n_heads > 1 && (n_heads % 2 == 0 || h_k != n_heads / 2) { h_k < n_heads / 2 } else { it.stem_up },
                };
                let dir = if below { 1.0 } else { -1.0 };
                let a = pos2(c.x + 0.5 * sp, c.y + dir * 0.45 * sp);
                let b = match next {
                    // into the next line: a tie to the line's end
                    Some((next, nh)) if (o.in_line)(next.tick) => {
                        let c2 = head_center(next, nh, staff, sp, x_of(next.tick as f32));
                        pos2(c2.x - 0.5 * sp, c2.y + dir * 0.45 * sp)
                    }
                    _ => pos2(c.x + 3.0 * sp, c.y + dir * 0.45 * sp),
                };
                let lift = dir * (0.6 * sp + (b.x - a.x) * 0.05).min(1.6 * sp);
                // (Layout ▸ Ties: the distances from the heads)
                let (tdx, tdy) = crate::scorelayout::with(|o| (o.tie_dx * sp, o.tie_dy * sp * dir));
                tie(p, a + vec2(tdx, tdy), b + vec2(-tdx, tdy), lift, sp, tie_col);
            }
        }
        // articulations and fingering: on the side away from the stem (fermatas above), not on
        // tied continuations
        let fresh: Vec<&nt::Head> = it.heads.iter().filter(|h| !tied_in.contains(&h.pitch)).collect();
        let mut bits = 0u32;
        let mut fingers: Vec<String> = Vec::new();
        for h in &fresh {
            let a = (o.attr)(h.note);
            bits |= a.artic;
            if a.finger > 0 {
                fingers.push(a.finger.to_string());
            }
            if a.pick > 0 {
                fingers.push(["p", "i", "m", "a", "c"][(a.pick as usize - 1).min(4)].to_string());
            }
        }
        if bits != 0 || !fingers.is_empty() {
            let cx = base_x + w / 2.0;
            let above = !it.stem_up || it.stem_hidden || it.value.base == 1;
            let mut y = if above { y_of(staff, hi.max(7), sp) - 1.4 * sp } else { y_of(staff, lo.min(1), sp) + 1.4 * sp };
            for a in 0..ARTICULATIONS.len() {
                if bits & (1 << a) == 0 || a <= 1 {
                    continue;
                }
                artic_glyph(p, a, pos2(cx, y + if above { 0.0 } else { 0.4 * sp }), sp, above, stem_col);
                y += if above { -1.3 * sp } else { 1.3 * sp };
            }
            for f in &fingers {
                p.text(pos2(cx, y), Align2::CENTER_CENTER, f, crate::scorelayout::styled("Fingerings", 1.4 * sp), stem_col);
                y += if above { -1.5 * sp } else { 1.5 * sp };
            }
            if bits & 0b11 != 0 {
                let up = bits & 1 != 0;
                let fy = if up { y_of(staff, hi.max(9), sp) - 1.6 * sp } else { y_of(staff, lo.min(-1), sp) + 1.6 * sp };
                artic_glyph(p, if up { 0 } else { 1 }, pos2(cx, fy), sp, up, stem_col);
            }
        }
        tied_in = next_tied;
        // the stem
        if it.value.base > 1 && !it.stem_hidden {
            let up = it.stem_up;
            let attr = it.heads.first().map(|h| (o.attr)(h.note)).unwrap_or_default();
            // (Stem Position: the note's own Center / Side, else (Default, Automatic) the staff
            // style voice's Stem Pos.: Auto, Center or Side)
            let center = attr.stem_pos == 1 || (matches!(attr.stem_pos, 0 | 2) && o.vdef.stem_pos == 1);
            let sx = if center { base_x + w / 2.0 } else if up { base_x + w - stem_w / 2.0 } else { base_x + stem_w / 2.0 };
            let (from_pos, to_pos) = if up { (lo, hi) } else { (hi, lo) };
            let y0 = y_of(staff, from_pos, sp);
            let mut y1 = y_of(staff, to_pos, sp) + if up { -lay.stem_len * sp } else { lay.stem_len * sp };
            // far from the staff: the stem reaches the middle line
            let mid = y_of(staff, 4, sp);
            if up && y1 > mid {
                y1 = mid;
            }
            if !up && y1 < mid {
                y1 = mid;
            }
            // Stem End: Move Up / Down (half spaces)
            y1 -= attr.stem_end as f32 * sp / 2.0;
            stems[k] = Some((sx, y0, y1));
            if it.beam.is_none() {
                p.line_segment([pos2(sx, y0), pos2(sx, y1)], Stroke::new(stem_w, stem_col));
                for f in 0..it.value.flags() {
                    flag(p, pos2(sx, y1 + if up { f as f32 * 0.8 * sp } else { -(f as f32) * 0.8 * sp }), sp, up, stem_col);
                }
            }
        }
    }
    // beams: a straight beam (slope kept gentle), stems lengthened to meet it
    for b in &v.beams {
        let pts: Vec<(usize, f32, f32, f32)> = b.items.iter().filter_map(|&i| stems[i].map(|(x, y0, y1)| (i, x, y0, y1))).collect();
        if pts.len() < 2 {
            for &(i, x, y0, y1) in &pts {
                // a beam cut by the line's end: the stem and its flags
                p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(stem_w, INK));
                for f in 0..v.items[i].value.flags() {
                    flag(p, pos2(x, y1 + if b.up { f as f32 * 0.8 * sp } else { -(f as f32) * 0.8 * sp }), sp, b.up, INK);
                }
            }
            continue;
        }
        let (f, l) = (pts[0], pts[pts.len() - 1]);
        let dx = (l.1 - f.1).max(1.0);
        // (Global ▸ Beaming Slant Factor, Minimum / Maximum Slant: the interval of the first and
        // last notes in staff steps)
        let steps = |i: usize| v.items[i].heads.iter().map(|h| h.pos).max().unwrap_or(0);
        let slope = if o.vdef.beam == 1 { 0.0 } else { crate::scorelayout::beam_slope((l.3 - f.3) / dx, steps(l.0) - steps(f.0), &lay) };
        // move the line so every stem is at least 2.5 spaces
        let mut off = 0.0f32;
        for &(_, x, y0, _) in &pts {
            let line_y = f.3 + slope * (x - f.1);
            let need = if b.up { y0 - 2.6 * sp } else { y0 + 2.6 * sp };
            if b.up && line_y + off > need {
                off = need - line_y;
            }
            if !b.up && line_y + off < need {
                off = need - line_y;
            }
        }
        let line = |x: f32| f.3 + off + slope * (x - f.1);
        let thick = 0.5 * sp;
        let dir = if b.up { 1.0 } else { -1.0 };
        let col = v.items[b.items[0]].heads.first().map_or(INK, |h| (o.color)(h.note));
        for &(_, x, y0, _) in &pts {
            p.line_segment([pos2(x, y0), pos2(x, line(x))], Stroke::new(stem_w, col));
        }
        let max_level = pts.iter().map(|&(i, ..)| v.items[i].value.flags()).max().unwrap_or(1);
        for level in 0..max_level {
            let dy = dir * level as f32 * 0.75 * sp;
            let has = |i: usize| v.items[i].value.flags() > level;
            for (k, &(i, x, ..)) in pts.iter().enumerate() {
                if !has(i) {
                    continue;
                }
                let next = pts.get(k + 1).filter(|n| has(n.0));
                let prev = k.checked_sub(1).map(|j| pts[j]).filter(|n| has(n.0));
                let (xa, xb) = if let Some(n) = next {
                    (x, n.1)
                } else if prev.is_some() {
                    continue;
                } else if k + 1 < pts.len() {
                    (x, x + 1.1 * sp)
                } else {
                    (x - 1.1 * sp, x)
                };
                let (ya, yb) = (line(xa) + dy, line(xb) + dy);
                p.add(Shape::convex_polygon(vec![pos2(xa - stem_w / 2.0, ya), pos2(xb + stem_w / 2.0, yb), pos2(xb + stem_w / 2.0, yb + dir * thick), pos2(xa - stem_w / 2.0, ya + dir * thick)], col, Stroke::NONE));
            }
        }
    }
    // triplet and tuplet numbers (the voice's Tuplet: Up / Down / Hide for automatic triplets;
    // a user tuplet's own Hide bracket / Hide number / Show note value; hidden numbers show in
    // parentheses on screen and aren't printed)
    for t in &v.tuplets {
        let (a, b) = (&v.items[t.first], &v.items[t.last]);
        if !(o.in_line)(a.tick) {
            continue;
        }
        let (hide_bracket, hide_number, show_value) = match t.spec {
            Some(sp) => (sp.hide_bracket, sp.hide_number, sp.show_value),
            None => (o.vdef.tuplet == 3, o.vdef.tuplet == 3, false),
        };
        let up = match (t.spec.map_or(0, |s| s.dir), o.vdef.tuplet) {
            (1, _) | (0, 1) => true,
            (-1, _) | (0, 2) => false,
            _ => t.up,
        };
        let t = &nt::Tuplet { up, ..t.clone() };
        let xa = x_of(a.tick as f32) + 0.8 * sp;
        let xb = x_of(b.tick as f32) + 0.8 * sp + 1.25 * sp;
        let ys: Vec<f32> = (t.first..=t.last).filter_map(|i| stems[i].map(|s| s.2)).collect();
        let y = if t.up {
            ys.iter().copied().fold(staff.bottom - 4.0 * sp, f32::min) - 1.0 * sp
        } else {
            ys.iter().copied().fold(staff.bottom, f32::max) + 1.1 * sp
        };
        if (a.beam.is_none() || a.beam != b.beam) && !hide_bracket {
            let d = if t.up { 0.5 * sp } else { -0.5 * sp };
            let tw = crate::scorelayout::with(|o| o.tuplet);
            p.line_segment([pos2(xa, y + d), pos2(xa, y)], Stroke::new(tw, INK));
            p.line_segment([pos2(xa, y), pos2(xb, y)], Stroke::new(tw, INK));
            p.line_segment([pos2(xb, y), pos2(xb, y + d)], Stroke::new(tw, INK));
        }
        let c = pos2((xa + xb) / 2.0, y);
        let label = if hide_number { format!("({})", t.n) } else if show_value && t.base > 0 { format!("{}:{}", t.n, t.of) } else { t.n.to_string() };
        let col = if hide_number { Color32::from_gray(0x80) } else { INK };
        let g = p.layout_no_wrap(label, crate::scorelayout::styled("Tuplets", sp * 1.5), col);
        let r = Rect::from_center_size(c, g.size() + vec2(0.2 * sp, 0.0));
        if !(hide_number && t.spec.is_none() && hide_bracket && !o.show_hidden) {
            p.rect_filled(r, 0.0, REGION_PAPER);
            p.galley(r.min + vec2(0.1 * sp, 0.0), g, col);
            if show_value && t.base > 0 && !hide_number {
                // the note value as the lower number
                p.text(pos2(c.x, r.max.y + 0.2 * sp), Align2::CENTER_TOP, format!("1/{}", t.base), look::regular(sp * 1.0), INK);
            }
        }
        if t.spec.is_some() {
            numbers.push((a.tick, r, None));
        } else if hide_number && hide_bracket && o.show_hidden {
            // (a hidden automatic triplet number: double-click it, OK makes it a forced visible triplet)
            numbers.push((a.tick, r, Some((t.n, t.of, t.base))));
        }
    }
    numbers
}

/// A filled band between two curves of as many points (a tie's crescent, a flag): one mesh,
/// its edges stroked thinly for smoothness.
fn band(p: &egui::Painter, a: &[Pos2], b: &[Pos2], col: Color32) {
    let n = a.len().min(b.len());
    if n < 2 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for k in 0..n {
        mesh.colored_vertex(a[k], col);
        mesh.colored_vertex(b[k], col);
    }
    for k in 0..n as u32 - 1 {
        let i = 2 * k;
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::Path(PathShape::line(a[..n].to_vec(), PathStroke::new(0.7, col))));
    p.add(Shape::Path(PathShape::line(b[..n].to_vec(), PathStroke::new(0.7, col))));
}

pub(crate) fn bezier(pts: [Pos2; 4], n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let u = 1.0 - t;
            let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            pos2(f(pts[0].x, pts[1].x, pts[2].x, pts[3].x), f(pts[0].y, pts[1].y, pts[2].y, pts[3].y))
        })
        .collect()
}

/// Logic's grace note scale (an independent grace note is a small eighth).
pub const GRACE_SCALE: f32 = 0.65;

/// An independent grace note: a small eighth set left of its time, stem up with a slash
/// through it and its flag, accidental and ledger lines, tied into the next note.
fn draw_grace(p: &egui::Painter, it: &nt::Item, staff: &Staff, sp: f32, x: f32, o: &DrawOpts, next: Option<(&nt::Item, f32)>) {
    let Some(h) = it.heads.first() else { return };
    let a = (o.attr)(h.note);
    let g = sp * GRACE_SCALE;
    let col = (o.color)(h.note);
    let cy = y_of(staff, h.pos, sp);
    let c = pos2(x - 0.6 * sp + a.hpos as f32 * 0.1 * sp, cy);
    let w = head_w(it.value, g);
    let mut l = 10;
    while l <= h.pos {
        p.hline(c.x - w / 2.0 - 0.3 * g..=c.x + w / 2.0 + 0.3 * g, y_of(staff, l, sp), Stroke::new(1.0, INK));
        l += 2;
    }
    let mut l = -2;
    while l >= h.pos {
        p.hline(c.x - w / 2.0 - 0.3 * g..=c.x + w / 2.0 + 0.3 * g, y_of(staff, l, sp), Stroke::new(1.0, INK));
        l -= 2;
    }
    let head = a.head;
    if head != 0 {
        special_head(p, c, g, it.value.base, head, col);
    } else {
        notehead(p, c, g, it.value.base, col, REGION_PAPER);
    }
    if let Some(alter) = h.acc {
        accidental(p, pos2(c.x - w / 2.0 - 0.7 * g + a.acc_pos as f32 * 0.1 * sp, c.y), g, alter, col);
    }
    // the stem (up unless the Stem attribute turns it down), its flag and the slash
    let up = a.stem != -1;
    if a.stem != 2 {
        let stem_w = (0.12 * g).max(1.0);
        let sx = if up { c.x + w / 2.0 - stem_w / 2.0 } else { c.x - w / 2.0 + stem_w / 2.0 };
        let y1 = if up { cy - 3.3 * g } else { cy + 3.3 * g };
        p.line_segment([pos2(sx, cy), pos2(sx, y1)], Stroke::new(stem_w, col));
        flag(p, pos2(sx, y1), g, up, col);
        let d = if up { 1.0 } else { -1.0 };
        p.line_segment([pos2(sx - 0.8 * g, y1 + d * 2.0 * g), pos2(sx + 1.0 * g, y1 + d * 0.6 * g)], Stroke::new((0.12 * g).max(1.0), col));
    }
    // the tie into the main note
    if h.tie && !h.tie_hidden {
        let below = match h.tie_dir {
            1 => false,
            -1 => true,
            _ => up,
        };
        let dir = if below { 1.0 } else { -1.0 };
        let from = pos2(c.x + 0.3 * g, c.y + dir * 0.45 * g);
        let to = match next.and_then(|(n, nx)| n.heads.first().map(|nh| head_center(n, nh, staff, sp, nx))) {
            Some(c2) => pos2(c2.x - 0.45 * sp, c2.y + dir * 0.4 * sp),
            None => pos2(c.x + 1.8 * sp, c.y + dir * 0.45 * g),
        };
        tie(p, from, to, dir * 0.5 * sp, g, col);
    }
}

pub(crate) fn tie(p: &egui::Painter, a: Pos2, b: Pos2, lift: f32, sp: f32, col: Color32) {
    curve(p, a, b, lift, sp, col, crate::scorelayout::with(|o| o.tie), 0.0);
}

/// A tie or slur bow: `thick` its thickness factor, `round` its Curvature (control points
/// toward the ends: rounder; toward the middle: flatter ends).
pub(crate) fn curve(p: &egui::Painter, a: Pos2, b: Pos2, lift: f32, sp: f32, col: Color32, thick: f32, round: f32) {
    let f = (0.25 - round * 0.2).clamp(0.02, 0.45);
    let c1 = pos2(a.x + (b.x - a.x) * f, a.y + lift);
    let c2 = pos2(a.x + (b.x - a.x) * (1.0 - f), b.y + lift);
    let outer = bezier([a, c1, c2, b], 24);
    let thick = lift.signum() * 0.22 * sp * thick;
    let inner = bezier([a, pos2(c1.x, c1.y - thick), pos2(c2.x, c2.y - thick), b], 24);
    band(p, &outer, &inner, col);
}

pub(crate) fn flag(p: &egui::Painter, at: Pos2, sp: f32, up: bool, col: Color32) {
    // SMuFL flag8thUp / flag8thDown: their origin is the stem's end (the stem is 0.12 sp wide)
    let ch = if up { '\u{E240}' } else { '\u{E241}' };
    smufl(p, ch, pos2(at.x - 0.06 * sp, at.y), sp, col, false);
}


/// Rests at x (centre) on a staff whose bottom line is at `bottom`.
pub(crate) fn rest(p: &egui::Painter, x: f32, bottom: f32, sp: f32, v: nt::Value, full_bar: bool, col: Color32) {
    let _ = full_bar;
    let y = |pos: f32| bottom - pos * sp / 2.0;
    // SMuFL rests: the whole rest hangs from the fourth line, the others sit on the middle one
    let (ch, line) = match v.base {
        1 => ('\u{E4E3}', 6.0),
        2 => ('\u{E4E4}', 4.0),
        4 => ('\u{E4E5}', 4.0),
        8 => ('\u{E4E6}', 4.0),
        16 => ('\u{E4E7}', 4.0),
        32 => ('\u{E4E8}', 4.0),
        128 => ('\u{E4EA}', 4.0),
        _ => ('\u{E4E9}', 4.0),
    };
    smufl(p, ch, pos2(x, y(line)), sp, col, true);
}

/// ♯ ♭ ♮ (and double signs as two) centred at `c`.
pub(crate) fn accidental(p: &egui::Painter, c: Pos2, sp: f32, alter: i8, col: Color32) {
    // SMuFL accidentalFlat / Natural / Sharp / DoubleSharp / DoubleFlat
    let ch = match alter {
        -2 => '\u{E264}',
        -1 => '\u{E260}',
        1 => '\u{E262}',
        2 => '\u{E263}',
        _ => '\u{E261}',
    };
    smufl(p, ch, c, sp, col, true);
}

/// A SMuFL glyph with its origin (the baseline's left end, or its centre with `centre`) at `at`.
pub(crate) fn smufl(p: &egui::Painter, ch: char, at: Pos2, sp: f32, col: Color32, centre: bool) {
    let g = p.layout_no_wrap(ch.to_string(), look::music(4.0 * sp), col);
    let base = g.rows.first().and_then(|r| r.glyphs.first()).map_or(g.size().y * 0.8, |gl| gl.pos.y);
    let w = g.size().x;
    let x = if centre { at.x - w / 2.0 } else { at.x };
    p.galley(pos2(x, at.y - base), g, col);
}

/// A smooth curve through points (Catmull-Rom), sampled.
fn spline(pts: &[(f32, f32)], per: usize) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for i in 0..pts.len().saturating_sub(1) {
        let p0 = pts[i.saturating_sub(1)];
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            out.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    if let Some(l) = pts.last() {
        out.push(*l);
    }
    out
}


fn brace(p: &egui::Painter, x: f32, y0: f32, y1: f32, col: Color32) {
    let h = y1 - y0;
    let m = (y0 + y1) / 2.0;
    let pts = [(0.0, y0), (-4.0, y0 + h * 0.15), (0.0, m - h * 0.12), (-5.0, m), (0.0, m + h * 0.12), (-4.0, y1 - h * 0.15), (0.0, y1)];
    let s = spline(&pts, 8);
    let pts: Vec<Pos2> = s.iter().map(|&(dx, y)| pos2(x + dx, y)).collect();
    p.add(Shape::Path(PathShape::line(pts, PathStroke::new(2.0, col))));
}

/// A Part box note icon: head, stem, flags.
pub(crate) fn note_icon(p: &egui::Painter, r: Rect, v: nt::Value, col: Color32) {
    // (Logic's Part box notes are tall: the size follows the cell's height)
    let sp = (r.height() / 6.6).clamp(3.5, 6.2);
    let c = pos2(r.center().x - 0.2 * sp, r.center().y + 1.5 * sp);
    notehead(p, c, sp, v.base, col, Color32::TRANSPARENT);
    if v.base == 1 || v.base == 2 {
        // the icons on a dark strip: open heads drawn as rings
        p.add(Shape::closed_line(ellipse(c, if v.base == 1 { 0.8 * sp } else { 0.64 * sp }, 0.45 * sp, if v.base == 1 { 0.0 } else { -0.35 }, 24), Stroke::new(1.3, col)));
    }
    if v.base > 1 {
        let x = c.x + 0.62 * sp;
        let top = c.y - 3.4 * sp;
        p.line_segment([pos2(x, c.y), pos2(x, top)], Stroke::new(1.0, col));
        for f in 0..v.flags() {
            flag(p, pos2(x, top + f as f32 * 0.7 * sp), sp * 0.8, true, col);
        }
    }
    for k in 0..v.dots {
        p.circle_filled(pos2(c.x + (1.1 + 0.6 * k as f32) * sp, c.y - 0.1 * sp), 0.22 * sp, col);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_option_drag_rectangle_zooms_the_score() {
        assert_eq!(super::zoom_factor(800.0, 200.0), 4.0);
        assert_eq!(super::zoom_factor(800.0, 900.0), 1.0);
        assert_eq!(super::zoom_factor(800.0, 10.0), 8.0);
    }

    use super::*;

    #[test]
    fn selection_color_setting() {
        let mut v = crate::settings::Values::default();
        assert_eq!(selection_color(&v), Color32::from_rgb(0x80, 0xb0, 0x66));
        v.0.insert(SELECTION_COLOR.into(), "#ff0010".into());
        assert_eq!(selection_color(&v), Color32::from_rgb(0xff, 0, 0x10));
        v.0.remove(SELECTION_COLOR);
        assert_eq!(selection_color(&v), Color32::from_rgb(0x80, 0xb0, 0x66));
    }

    #[test]
    fn ruler_in_inches() {
        let mut v = crate::settings::Values::default();
        assert_eq!(ruler_unit_cm(&v), 1.0);
        v.0.insert("Score /  / Display distance values in inches".into(), "1".into());
        assert_eq!(ruler_unit_cm(&v), 2.54);
    }

    #[test]
    fn pages_in_pairs() {
        let music = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
        assert_eq!(page_slot(3, false, 50.0, music, 400.0, 20.0), (3, 50.0));
        // page 1 alone on the right, then 2 | 3, 4 | 5
        assert_eq!(page_slot(0, true, 0.0, music, 400.0, 20.0), (0, 510.0));
        assert_eq!(page_slot(1, true, 0.0, music, 400.0, 20.0), (1, 90.0));
        assert_eq!(page_slot(2, true, 0.0, music, 400.0, 20.0), (1, 510.0));
    }

    #[test]
    fn rubber_band_takes_one_regions_notes() {
        let r = |x: f32| Rect::from_min_size(pos2(x, 0.0), vec2(5.0, 5.0));
        let heads = [(0, 0, 3, r(0.0)), (0, 0, 1, r(10.0)), (0, 1, 0, r(12.0)), (0, 0, 1, r(40.0)), (0, 0, 2, r(100.0))];
        let band = Rect::from_min_max(pos2(-1.0, -1.0), pos2(50.0, 3.0));
        assert_eq!(band_select(&heads, band), Some(((0, 0), vec![1, 3])));
        assert_eq!(band_select(&heads, Rect::from_min_max(pos2(200.0, 0.0), pos2(210.0, 3.0))), None);
    }

    #[test]
    fn spline_passes_through_points() {
        let s = spline(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)], 4);
        assert_eq!(s.first(), Some(&(0.0, 0.0)));
        assert_eq!(s.last(), Some(&(2.0, 0.0)));
        assert!(s.iter().any(|&(x, y)| (x - 1.0).abs() < 1e-4 && (y - 1.0).abs() < 1e-4));
    }

    #[test]
    fn chord_symbol_lines() {
        let f = |t: &str| super::chord_parts(t);
        assert_eq!(f("Cmaj7/E"), ("Cmaj".into(), "7".into(), "/E".into()));
        assert_eq!(f("F#m7b5"), ("F#m".into(), "7b5".into(), String::new()));
        assert_eq!(f("Cm,add9"), ("Cm".into(), "add9".into(), String::new()));
        assert_eq!(f("Bb"), ("Bb".into(), String::new(), String::new()));
    }
}
