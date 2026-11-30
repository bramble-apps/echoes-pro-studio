//! The audio editors (Logic Pro 13): with an audio region selected, the bottom editor's tabs
//! are Track | File | Smart Tempo (research: interactions/UI-ANIMATIONS.txt "AUDIO EDITORS",
//! screenshots ui-audio-track-editor.png, ui-audio-file-editor.png, ui-smart-tempo-editor.png).
//!
//! - Track (Audio Track Editor): the region on the bar grid (ruler in bar / beat /
//!   division), the -100..100 % amplitude scale, the waveform; drag the lower edges to trim,
//!   the top corners for the fades (Control-Shift-drag in a fade for its curve), the body to
//!   move; Automation shows the region's gain line; Flex shows transients, dragged into flex
//!   markers (Flex Time). Pointer / Command-click tools as Logic's pop-ups; Snap.
//! - File (Audio File Editor): the whole file: overview strip with the visible area's box,
//!   sample-accurate ruler (Samples, Min:Sec:Ms, SMPTE, Bars/Beats), drag to select (Snap Edits
//!   to Zero Crossings), the destructive Functions with backup and undo, transients, the
//!   Anchor, Region and S. Loop lanes, prelisten.
//! - Smart Tempo (Smart Tempo Editor): Analyze, then the beat markers to drag, BAR / BEAT,
//!   TEMPO and SIGNATURE readouts, x2 and /2, Tempo: Constant / Variable, the overview; the
//!   project follows through Apply Region Tempo to Project Tempo (smarttempo.rs).
//!
//! What Studio keeps of an audio region beyond lg-core's Region (its offset into the file,
//! fades, gain, anchor, flex markers) is here by (track, region) until lg-core carries it.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use egui::{pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Sense, Stroke};
use lg_audio::fade::RegionFades;
use lg_audio::peaks::Overview;
use lg_audio::AudioFile;

use crate::app::App;
use crate::glyphs::{br, ph, tb};
use crate::look;

const TABS_H: f32 = 36.0;
/// The editor tabs' strip (the MIDI Smart Tempo Editor's too, stmidi.rs).
pub const TABS_HEIGHT: f32 = TABS_H;
const LOCAL_H: f32 = 40.0;
const AMP_W: f32 = 64.0;
const FILE_AMP_W: f32 = 50.0;
const PPQ_F: f64 = lg_core::events::PPQ as f64;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Track,
    File,
    SmartTempo,
}

/// The Audio File Editor's ruler (its View menu).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ruler {
    #[default]
    Samples,
    MinSec,
    Smpte,
    BarsBeats,
}

/// What Studio keeps of an audio region beyond lg-core's Region.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionAudio {
    /// The file it was made for (a region index now on another file is a different region).
    pub file: PathBuf,
    /// Where the region starts in the file (frames).
    pub offset: usize,
    pub fades: RegionFades,
    /// Region gain (dB).
    pub gain_db: f32,
    /// The anchor: frames from the region's start in the file.
    pub anchor: usize,
    /// Flex markers: (source frame, destination frame), both from the region's start.
    pub flex: Vec<(usize, usize)>,
    /// The flex markers audio quantization placed (their source frames; flexedit.rs).
    pub flex_auto: Vec<usize>,
    /// Reverse (the region plays its audio backwards; the file is left as it is).
    pub reverse: bool,
    /// Flex Pitch: the region's notes with their edits (frames of the file; empty: unedited).
    pub pitch: Vec<lg_audio::flexpitch::Note>,
    /// Flex & Follow: the file's Smart Tempo beats follow the project tempo (flex.rs).
    pub follow: bool,
    /// The Region inspector's Smart Tempo setting (tempomode.rs): 1 On, 2 On + Align Bars,
    /// 3 On + Align Bars and Beats (with `follow`).
    pub smart_tempo: u8,
}

/// A decoded file: its samples at its own rate, the overview, its transients.
pub struct Loaded {
    pub audio: AudioFile,
    pub overview: Overview,
    pub transients: Option<Vec<usize>>,
    stamp: Option<std::time::SystemTime>,
    /// WAV / AIFF (written back by the destructive Functions); MP3, FLAC… only shown.
    pub editable: bool,
}

/// The Track editor's drags.
#[derive(Clone, Copy, Debug)]
enum TDrag {
    TrimStart { start: u32, length: u32, offset: usize },
    TrimEnd { length: u32 },
    FadeIn,
    FadeOut,
    Curve { out: bool, orig: i8, y0: f32 },
    Move { from: f64, start: u32 },
    Gain { orig: f32, y0: f32 },
    Marquee { from: f64 },
    Flex { src: usize, index: Option<usize> },
    /// A marquee's audio dragged between its two edge markers (sources), from where they
    /// played (destination frames) and the press's x.
    FlexPair { a: usize, b: usize, d0: f64, d1: f64, x0: f32 },
    Zoom { from: f64 },
}

/// The File editor's drags.
#[derive(Clone, Copy, Debug)]
enum FDrag {
    Select { from: usize },
    Overview,
    Anchor,
    RegionStart { offset: usize, start: u32 },
    RegionEnd,
    Transient { index: usize },
    Scroll { frame: f64, x: f32 },
    /// The Pencil redrawing the waveform.
    Pencil,
    /// The Eraser dragged over transient markers (Transient Editing Mode).
    EraseTransients,
    /// A selection moved (Option: its length kept) from where the press was.
    MoveSel { a: usize, b: usize, from: usize },
}

/// A Pencil stroke in the Audio File Editor: the file before it, the channel drawn (None:
/// Option, both channels), the first and the last frame drawn and the value there.
#[derive(Clone)]
struct Pencil {
    file: PathBuf,
    before: AudioFile,
    ch: Option<usize>,
    first: usize,
    last: usize,
    last_v: f32,
}

/// The open sheets: Change Gain, Function Settings, Time and Pitch Machine.
#[derive(Clone, Debug)]
enum Dialog {
    ChangeGain { percent: f32, db: f32, relative: bool },
    Settings,
    TimePitch { tempo_pct: f32, cents: f32 },
    /// Settings ▸ Audio ▸ File Editor ▸ Warning before processing function by key command.
    Confirm { cmd: String, msg: String },
    /// Save A Copy As / Save Selection As: the conversion choices.
    SaveCopy(SaveCopy),
}

/// Save A Copy As's choices (Logic's sheet): sample rate (0: the file's), bit depth (0: the
/// file's), file format, stereo conversion, dither type, Add resulting files to Project Audio.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveCopy {
    pub whole: bool,
    pub rate: u32,
    pub bits: u16,
    pub aiff: bool,
    /// 0 Off, 1 Mono to Stereo, 2 Stereo to Mono.
    pub stereo: usize,
    pub dither: crate::share::Dither,
    pub add_to_pa: bool,
}

pub const STEREO_CONVERSIONS: [&str; 3] = ["Off", "Mono to Stereo", "Stereo to Mono"];

impl SaveCopy {
    /// The copy as it is written: resampled, re-channelled, at the bit depth (dithered).
    pub fn convert(&self, src: &AudioFile) -> AudioFile {
        let mut out = src.clone();
        let c = out.channels.max(1);
        match self.stereo {
            1 if c == 1 => {
                out.data = out.data.iter().flat_map(|s| [*s, *s]).collect();
                out.channels = 2;
            }
            2 if c == 2 => {
                out.data = out.data.chunks(2).map(|f| (f[0] + f.get(1).copied().unwrap_or(0.0)) * 0.5).collect();
                out.channels = 1;
            }
            _ => {}
        }
        if self.rate != 0 && self.rate != out.rate {
            let frames = (out.frames() as f64 * self.rate as f64 / out.rate.max(1) as f64).round() as usize;
            out.data = lg_audio::stretch::resample(&out.data, out.channels, frames);
            out.rate = self.rate;
        }
        if self.bits != 0 {
            out.float = self.bits == 32;
            out.bits = self.bits;
            if !out.float {
                crate::share::dither(&mut out.data, self.bits, self.dither, 1);
            }
        }
        out.format = if self.aiff { lg_audio::Format::Aiff } else { lg_audio::Format::Wav };
        out
    }
}

pub struct AudioEdit {
    pub tab: Tab,
    files: HashMap<PathBuf, Loaded>,
    pub regions: HashMap<(usize, usize), RegionAudio>,
    snaps: Vec<(usize, HashMap<(usize, usize), RegionAudio>)>,
    redo_snaps: Vec<(usize, HashMap<(usize, usize), RegionAudio>)>,
    /// The region the views were last fitted to, the editor's width then, and whether it was
    /// zoomed since (else a new width fits again).
    pub fitted: Option<(usize, usize)>,
    fit_w: f32,
    zoomed: bool,
    // Audio Track Editor
    pub t_bar_w: f32,
    pub t_scroll: f64,
    pub tool: crate::edit::Tool,
    pub cmd_tool: crate::edit::Tool,
    pub snap_on: bool,
    pub snap_mode: usize,
    pub show_automation: bool,
    /// Audio Track Editor automation inspector (ateauto.rs): the mode before Automation Off, the Value slider's parameters as set.
    pub ate_prev_mode: HashMap<usize, crate::automation::AutoMode>,
    pub ate_vals: HashMap<String, f32>,
    pub show_flex: bool,
    pub flex_mode: usize,
    pub catch: bool,
    pub wave_zoom: f32,
    t_drag: Option<TDrag>,
    /// The Marquee tool's range (ticks).
    pub marquee: Option<(f64, f64)>,
    // Audio File Editor
    pub f_start: f64,
    pub f_per_px: f64,
    pub sel: Option<(usize, usize)>,
    pub ruler: Ruler,
    pub amp_percent: bool,
    pub transient_mode: bool,
    pub sensitivity: f32,
    pub zero_cross: bool,
    pub lock_anchor: bool,
    pub sample_loop: Option<(usize, usize)>,
    pub file_tool: usize,
    pub prelisten_cycle: bool,
    pub prelisten_vol: f32,
    pub f_scroll_in_play: bool,
    pub f_amp_zoom: f32,
    f_drag: Option<FDrag>,
    /// View ▸ Show as Sample & Hold: close up, each sample a flat step.
    pub sample_hold: bool,
    file_undo: Vec<(PathBuf, FileUndo, String)>,
    file_redo: Vec<(PathBuf, FileUndo, String)>,
    /// The File tab's selection as last recorded in its undo history (Settings ▸ Audio ▸ File
    /// Editor ▸ Record selection changes in Undo History).
    sel_seen: Option<Option<(usize, usize)>>,
    dialog: Option<Dialog>,
    /// Function Settings: Normalize to (dB), the fade curve, Search Silence's threshold (dB).
    pub normalize_db: f32,
    pub fade_curve: i8,
    pub silence_db: f32,
    pub clipboard: Option<AudioFile>,
    /// Function Settings: S Curve for Fade-In and Fade-Out; the settings read from Logic's
    /// settings file yet (they are kept there on change, for every project).
    /// Save A Copy As's last choices.
    pub last_copy: Option<SaveCopy>,
    pub fade_s_in: bool,
    pub fade_s_out: bool,
    fs_loaded: bool,
    /// Files opened in the External Sample Editor (Shift-W) and their modification time: a
    /// save there reloads them here.
    pub external: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    /// The Audio File Editor's Pencil: the stroke's file samples before it (frame, channel
    /// values) and the frames drawn, for restoring when the pointer moves back left.
    pencil: Option<Pencil>,
    ext_checked: Option<std::time::Instant>,
    /// Scrubbing in the ruler: the frame last heard; the overview held (preview playing);
    /// the selection the looped preview plays.
    scrub_at: Option<usize>,
    /// The Solo tool's drag: where it began (frames).
    solo_from: Option<usize>,
    ov_hold: bool,
    looped_sel: Option<(usize, usize)>,
    /// Where the editor's preview started in the file (frames) and when (seconds).
    preview_start: Option<(usize, f64)>,
    /// A confirmed command runs without asking again.
    confirmed: bool,
    /// Smart Tempo.
    pub st: crate::smarttempo::State,
    pub(crate) ctx: Option<egui::Context>,
}

impl Default for AudioEdit {
    fn default() -> Self {
        // (snapshots: LG_AUDIO_TAB=track|file|tempo)
        let tab = match std::env::var("LG_AUDIO_TAB").as_deref() {
            Ok("file") => Tab::File,
            Ok("tempo") => Tab::SmartTempo,
            _ => Tab::Track,
        };
        AudioEdit {
            tab,
            files: HashMap::new(),
            regions: HashMap::new(),
            snaps: Vec::new(),
            redo_snaps: Vec::new(),
            fitted: None,
            fit_w: 0.0,
            zoomed: false,
            t_bar_w: 240.0,
            t_scroll: 0.0,
            tool: crate::edit::Tool::Pointer,
            cmd_tool: crate::edit::Tool::Marquee,
            snap_on: true,
            snap_mode: 0,
            show_automation: false,
            ate_prev_mode: HashMap::new(),
            ate_vals: HashMap::new(),
            show_flex: false,
            flex_mode: 1,
            catch: false,
            wave_zoom: 1.0,
            t_drag: None,
            marquee: None,
            f_start: 0.0,
            f_per_px: 100.0,
            sel: None,
            ruler: Ruler::Samples,
            amp_percent: true,
            transient_mode: false,
            sensitivity: 0.5,
            zero_cross: true,
            lock_anchor: true,
            sample_loop: None,
            file_tool: 0,
            prelisten_cycle: false,
            prelisten_vol: 0.75,
            f_scroll_in_play: false,
            f_amp_zoom: 1.0,
            f_drag: None,
            sample_hold: false,
            file_undo: Vec::new(),
            sel_seen: None,
            file_redo: Vec::new(),
            dialog: None,
            normalize_db: 0.0,
            fade_curve: 0,
            silence_db: -60.0,
            clipboard: None,
            last_copy: None,
            fade_s_in: false,
            fade_s_out: false,
            fs_loaded: false,
            external: Vec::new(),
            pencil: None,
            ext_checked: None,
            scrub_at: None,
            solo_from: None,
            ov_hold: false,
            looped_sel: None,
            preview_start: None,
            confirmed: false,
            st: Default::default(),
            ctx: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// colours (measured on the screenshots, 2x)

fn pick(d: u32, l: u32) -> Color32 {
    kn_ui::theme::rgb(if kn_ui::theme::is_light() { l } else { d })
}
fn editor_bg() -> Color32 {
    pick(0x262626, 0xececee)
}
fn ruler_bg() -> Color32 {
    pick(0x303031, 0xdedee0)
}
fn amp_bg() -> Color32 {
    pick(0x141414, 0xe2e2e4)
}
fn track_body() -> Color32 {
    pick(0x2c405d, 0xc3d6ef)
}
fn track_header() -> Color32 {
    Color32::from_rgb(0xcf, 0xe3, 0xfd)
}
fn track_wave() -> Color32 {
    pick(0x9cbde8, 0x3b6cb0)
}
fn file_bg() -> Color32 {
    pick(0x373737, 0xf2f2f2)
}
fn file_wave() -> Color32 {
    pick(0xf4f4f4, 0x2e2e2e)
}
fn overview_bg() -> Color32 {
    pick(0x464545, 0xd2d2d4)
}
fn file_ruler_bg() -> Color32 {
    pick(0x141514, 0xe0e0e2)
}
fn lane_bg() -> Color32 {
    pick(0x1b1b1c, 0xe6e6e8)
}
fn lane_label_bg() -> Color32 {
    pick(0x262627, 0xdadadc)
}
fn region_lane() -> Color32 {
    Color32::from_rgb(0x52, 0x7c, 0xb9)
}
fn st_bg() -> Color32 {
    pick(0x19232f, 0xdde6f2)
}
fn st_wave() -> Color32 {
    pick(0x3f6190, 0x6286bd)
}
fn st_grid() -> Color32 {
    pick(0x2a3a50, 0xb6c6dc)
}
fn st_downbeat() -> Color32 {
    pick(0x4e6788, 0x8ea6c6)
}
fn orange() -> Color32 {
    Color32::from_rgb(0xe0, 0x84, 0x30)
}
fn scale_text() -> Color32 {
    pick(0xb4b4b6, 0x505052)
}

// ---------------------------------------------------------------------------------------------
// region data

/// The extras kept for a region (defaults: the file from its start, no fades).
pub fn extras(app: &App, t: usize, r: usize) -> RegionAudio {
    let file = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)?.audio.as_ref().map(|a| a.file.clone())).unwrap_or_default();
    app.audio_edit.regions.get(&(t, r)).filter(|x| x.file == file).cloned().unwrap_or(RegionAudio { file, ..Default::default() })
}

pub fn set_extras(app: &mut App, t: usize, r: usize, x: RegionAudio) {
    app.audio_edit.regions.insert((t, r), x);
}

/// Before an edit of the project or the extras: one undo step for both.
pub fn checkpoint(app: &mut App, what: &str) {
    let before = app.audio_edit.regions.clone();
    app.checkpoint(what);
    let n = app.undo.len();
    app.audio_edit.snaps.push((n, before));
    app.audio_edit.redo_snaps.clear();
}

/// The extras follow the app's Undo / Redo.
fn sync_undo(app: &mut App) {
    let n = app.undo.len();
    if app.redo.is_empty() {
        app.audio_edit.redo_snaps.clear();
    }
    while app.audio_edit.snaps.last().is_some_and(|s| s.0 > n) {
        let (k, before) = app.audio_edit.snaps.pop().unwrap();
        let now = std::mem::replace(&mut app.audio_edit.regions, before);
        app.audio_edit.redo_snaps.push((k, now));
    }
    while app.audio_edit.redo_snaps.last().is_some_and(|s| s.0 <= n) {
        let (k, after) = app.audio_edit.redo_snaps.pop().unwrap();
        let now = std::mem::replace(&mut app.audio_edit.regions, after);
        app.audio_edit.snaps.push((k, now));
    }
}

/// The file decoded (cached; read again when it changed on disk).
pub(crate) fn load<'a>(app: &'a mut App, path: &Path) -> Option<&'a Loaded> {
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let fresh = app.audio_edit.files.get(path).is_some_and(|l| l.stamp == stamp);
    if !fresh {
        let (audio, editable) = match AudioFile::read(path) {
            Ok(a) => (a, true),
            Err(_) => (AudioFile::new(crate::audio::rate(), 2, crate::audio::load_audio(path)?), false),
        };
        let overview = Overview::new(&audio.data, audio.channels);
        app.audio_edit.files.insert(path.to_path_buf(), Loaded { audio, overview, transients: None, stamp, editable });
    }
    app.audio_edit.files.get(path)
}

/// A file decoded once (the Tracks area's waveforms and trims, regiontrim.rs): no check that
/// it changed on disk, so drawing doesn't stat files every frame.
pub(crate) fn loaded<'a>(app: &'a mut App, path: &Path) -> Option<&'a Loaded> {
    if app.audio_edit.files.contains_key(path) {
        return app.audio_edit.files.get(path);
    }
    load(app, path)
}

pub(crate) fn loaded_ref<'a>(app: &'a App, path: &Path) -> Option<&'a Loaded> {
    app.audio_edit.files.get(path)
}

/// A file's sample rate (as decoded).
pub fn rate_of(app: &App, path: &Path) -> Option<u32> {
    app.audio_edit.files.get(path).map(|l| l.audio.rate)
}

pub fn loaded_seconds(app: &App, path: &Path) -> Option<f64> {
    if crate::stmidi::is_key(path) {
        return crate::stmidi::key_seconds(app, path);
    }
    app.audio_edit.files.get(path).map(|l| l.audio.seconds())
}

thread_local! {
    /// Deleted transient markers, per file: invalidated (their threshold raised to the maximum),
    /// so detection leaves them out until the + button (Increase Number of Transients) reaches
    /// the highest sensitivity, which revalidates them.
    static INVALID: std::cell::RefCell<HashMap<PathBuf, Vec<usize>>> = Default::default();
}

/// Copies an Apple Loop into the project's Audio Files folder (once): the copy's path.
pub fn keep_loop_copy(dir: &Path, path: &Path) -> Option<PathBuf> {
    if path.starts_with(dir) {
        return None;
    }
    let to = dir.join(path.file_name()?);
    if !to.exists() {
        std::fs::create_dir_all(dir).ok()?;
        std::fs::copy(path, &to).ok()?;
    }
    Some(to)
}

/// Markers deleted from a file's transients: invalidated.
pub fn invalidate(path: &Path, gone: &[usize]) {
    INVALID.with_borrow_mut(|m| m.entry(path.to_path_buf()).or_default().extend_from_slice(gone));
}

/// Detected transients without the invalidated ones; at the highest sensitivity every
/// invalidated marker is valid again.
pub fn revalidate(path: &Path, found: Vec<usize>, sens: f32) -> Vec<usize> {
    INVALID.with_borrow_mut(|m| {
        if sens >= 0.999 {
            m.remove(path);
            return found;
        }
        let bad = m.get(path).cloned().unwrap_or_default();
        // (a marker found again within 2 ms of a deleted one is the same marker)
        found.into_iter().filter(|v| !bad.iter().any(|b| b.abs_diff(*v) < 96)).collect()
    })
}

fn transients(app: &mut App, path: &Path) -> Vec<usize> {
    // (not read yet: read and analysed now, as Logic analyses before using transient markers)
    if !app.audio_edit.files.contains_key(path) {
        let _ = load(app, path);
    }
    let sens = app.audio_edit.sensitivity;
    let fresh = app.audio_edit.files.get(path).is_some_and(|l| l.transients.is_none());
    if fresh && crate::aloops::info(path).is_some() {
        // (an Apple Loop's transients: a copy of the loop is kept in the project's Audio
        // Files folder, as Logic saves it there)
        let _ = keep_loop_copy(&crate::freeze::audio_dir(app), path);
    }
    let Some(l) = app.audio_edit.files.get_mut(path) else { return Vec::new() };
    if l.transients.is_none() {
        let found = lg_audio::transients::detect(&l.audio.data, l.audio.channels, l.audio.rate, sens);
        l.transients = Some(revalidate(path, found, sens));
    }
    l.transients.clone().unwrap_or_default()
}

/// The selected region if it's an audio region: (track, region, the region, its file).
fn selected(app: &App) -> Option<(usize, usize, lg_core::Region, PathBuf)> {
    let (t, r) = app.selected_region?;
    let rg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.clone();
    let f = rg.audio.as_ref()?.file.clone();
    Some((t, r, rg, f))
}

/// True when the selected region is an audio region (the bottom editor shows these tabs).
pub fn is_audio_region(app: &App) -> bool {
    selected(app).is_some()
}

/// The region's audio span in its file (frames): start, end.
fn region_frames(app: &App, rg: &lg_core::Region, x: &RegionAudio, rate: u32) -> (usize, usize) {
    let secs = app.seconds_at((rg.start + rg.length) as f64) - app.seconds_at(rg.start as f64);
    let src = flex_src(&x.flex, secs * rate as f64);
    (x.offset, x.offset + src.max(0.0) as usize)
}

/// A flex-warped region's source frame for an output frame (both from the region's start).
pub(crate) fn flex_src(flex: &[(usize, usize)], dst: f64) -> f64 {
    let mut prev = (0.0, 0.0);
    for &(s, d) in flex {
        let (s, d) = (s as f64, d as f64);
        if dst <= d {
            return if d > prev.1 { prev.0 + (dst - prev.1) * (s - prev.0) / (d - prev.1) } else { s };
        }
        prev = (s, d);
    }
    prev.0 + (dst - prev.1)
}

fn flex_dst(flex: &[(usize, usize)], src: f64) -> f64 {
    let mut prev = (0.0, 0.0);
    for &(s, d) in flex {
        let (s, d) = (s as f64, d as f64);
        if src <= s {
            return if s > prev.0 { prev.1 + (src - prev.0) * (d - prev.1) / (s - prev.0) } else { d };
        }
        prev = (s, d);
    }
    prev.1 + (src - prev.0)
}

/// Sets a region's span to file seconds `s..e` (Trim Region To Selection; the region keeps its
/// place in time for the audio it plays).
pub fn set_region_span(app: &mut App, t: usize, r: usize, s: f64, e: f64) -> bool {
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return false };
    let Some(file) = rg.audio.as_ref().map(|a| a.file.clone()) else { return crate::stmidi::set_span(app, t, r, s, e) };
    let Some(rate) = load(app, &file).map(|l| l.audio.rate) else { return false };
    let mut x = extras(app, t, r);
    let old_off = x.offset as f64 / rate as f64;
    let start_sec = app.seconds_at(rg.start as f64) + (s - old_off);
    let start = crate::smarttempo::tick_at(app, start_sec.max(0.0));
    let end = crate::smarttempo::tick_at(app, start_sec.max(0.0) + (e - s));
    checkpoint(app, "Trim Region");
    x.offset = (s.max(0.0) * rate as f64) as usize;
    set_extras(app, t, r, x);
    if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        g.start = start.round() as u32;
        g.length = (end - start).round().max(1.0) as u32;
    }
    app.after_edit();
    true
}

// ---------------------------------------------------------------------------------------------
// playback

/// How the engine plays an audio region (the file's part, gain, fades, flex), made on the
/// engine's loading thread: `Plan::render` gives stereo samples at the engine's rate.
#[derive(Clone, Debug)]
pub struct Plan {
    pub file: PathBuf,
    pub offset: usize,
    /// The region's length in seconds (as it plays).
    pub seconds: f64,
    pub gain_db: f32,
    pub fades: RegionFades,
    pub flex: Vec<(usize, usize)>,
    pub reverse: bool,
    /// The track's Flex mode, and Flex Pitch's edited notes (frames of the file).
    pub mode: lg_audio::flex::Mode,
    pub notes: Vec<lg_audio::flexpitch::Note>,
    /// The track's Flex Time parameters, and Flex Pitch's Keep Unvoiced Formants.
    pub params: lg_audio::flex::Params,
    pub keep_unvoiced: bool,
    /// An Apple Loop's markers and pitch moves (aloops.rs).
    pub aloop: Option<crate::aloops::Play>,
}

impl Plan {
    pub fn render(&self) -> Option<Vec<f32>> {
        crate::flex::cached(self, || self.render_now())
    }

    fn render_now(&self) -> Option<Vec<f32>> {
        let a = match AudioFile::read(&self.file) {
            Ok(a) => a,
            Err(_) => AudioFile::new(crate::audio::rate(), 2, crate::audio::load_audio(&self.file)?),
        };
        let rate = a.rate as f64;
        let out_frames = (self.seconds * rate).round() as usize;
        let src_frames = flex_src(&self.flex, out_frames as f64).ceil() as usize;
        let mut part = a.slice(self.offset..self.offset + src_frames);
        if !self.notes.is_empty() {
            // Flex Pitch: the notes' edits on this part (its own pitch track)
            let c = part.channels.max(1);
            let mono: Vec<f32> = part.data.chunks(c).map(|f| f.iter().sum::<f32>() / c as f32).collect();
            let tr = lg_audio::flexpitch::track(&mono, part.rate);
            let notes: Vec<lg_audio::flexpitch::Note> = self.notes.iter().filter(|n| n.end > self.offset).map(|n| {
                let mut n = n.clone();
                n.start = n.start.saturating_sub(self.offset);
                n.end -= self.offset;
                n
            }).collect();
            part.data = lg_audio::flexpitch::render_opts(&part.data, c, &tr, &notes, self.keep_unvoiced);
        }
        if !self.flex.is_empty() {
            let trs = match self.mode {
                // (an Apple Loop slices at its own markers)
                lg_audio::flex::Mode::Slicing | lg_audio::flex::Mode::Rhythmic | lg_audio::flex::Mode::Polyphonic if self.aloop.as_ref().is_some_and(|a| a.markers.len() > 2) => self.aloop.as_ref().map(|a| a.markers_at(part.rate, self.offset)).unwrap_or_default(),
                lg_audio::flex::Mode::Slicing | lg_audio::flex::Mode::Rhythmic | lg_audio::flex::Mode::Polyphonic => lg_audio::transients::detect(&part.data, part.channels, part.rate, self.params.sensitivity()),
                _ => Vec::new(),
            };
            part.data = lg_audio::flex::render_with(&part.data, part.channels, part.rate, &self.flex, out_frames, self.mode, &trs, &self.params);
        }
        part.data.resize(out_frames.min(part.data.len() / part.channels) * part.channels, 0.0);
        if let Some(a) = &self.aloop {
            a.apply_pitch(&mut part.data, part.channels, part.rate);
        }
        if self.reverse {
            let c = part.channels.max(1);
            let frames: Vec<Vec<f32>> = part.data.chunks(c).rev().map(|f| f.to_vec()).collect();
            part.data = frames.concat();
        }
        let g = 10f32.powf(self.gain_db / 20.0);
        if g != 1.0 {
            part.data.iter_mut().for_each(|s| *s *= g);
        }
        self.fades.apply(&mut part.data, part.channels, part.rate);
        Some(crate::aloops::to_engine(&part))
    }
}

/// Every audio region the engine plays: (track, start tick, how).
pub fn playback(app: &App) -> Vec<(usize, u32, Plan)> {
    let Some(p) = &app.project else { return Vec::new() };
    let mut out = Vec::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        // (one audio region per track sounds at a time: overlapped, the later one is heard)
        let spans: Vec<Option<(u32, u32)>> = tr.regions.iter().enumerate().map(|(r, rg)| (rg.audio.is_some() && !rg.muted && crate::regionparams::plays(app, t, r)).then_some((rg.start, rg.start + rg.length))).collect();
        for (r, rg) in tr.regions.iter().enumerate() {
            let Some(a) = &rg.audio else { continue };
            if rg.muted || !crate::regionparams::plays(app, t, r) {
                continue;
            }
            let x = extras(app, t, r);
            let end = audible_end(&spans, r);
            if end <= rg.start {
                continue;
            }
            let seconds = app.seconds_at(end as f64) - app.seconds_at(rg.start as f64);
            let (mut mode, mut flex, notes) = crate::flex::plan_for(app, t, rg, &x);
            let (params, keep_unvoiced) = crate::flex::params_for(app, t);
            let aloop = crate::aloops::plan(app, rg, &x, &mut mode, &mut flex);
            out.push((t, rg.start, Plan { file: a.file.clone(), offset: x.offset, seconds, gain_db: x.gain_db, fades: x.fades, flex, reverse: x.reverse, mode, notes, params, keep_unvoiced, aloop }));
        }
    }
    out
}

/// Where audio region `i` of a track stops sounding: its end, or where a later-starting playing
/// audio region of the track begins (regions starting together: the last one listed plays).
pub fn audible_end(spans: &[Option<(u32, u32)>], i: usize) -> u32 {
    let Some((s, e)) = spans.get(i).copied().flatten() else { return 0 };
    spans.iter().enumerate().filter_map(|(k, x)| x.map(|x| (k, x))).filter(|&(k, (s2, _))| k != i && (s2 > s || (s2 == s && k > i)) && s2 < e).map(|(_, (s2, _))| s2).min().unwrap_or(e)
}

// ---------------------------------------------------------------------------------------------
// the editor

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    app.audio_edit.ctx = Some(ui.ctx().clone());
    load_function_settings(app);
    sync_undo(app);
    crate::smarttempo::poll(app);
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, editor_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let Some((t, r, rg, file)) = selected(app) else {
        p.text(area.center(), Align2::CENTER_CENTER, "Select an audio region", look::regular(14.0), look::text_dim());
        return;
    };
    // the tabs: Track | File | Smart Tempo
    let tabs = Rect::from_min_size(area.min, vec2(area.width(), TABS_H));
    let names = ["Track", "File", "Smart Tempo"];
    let tw = 110.0;
    let tx0 = tabs.center().x - tw * 1.5;
    let pill = Rect::from_min_size(pos2(tx0, tabs.min.y + 6.0), vec2(tw * 3.0, 24.0));
    p.rect_filled(pill, 7.0, look::group_bg());
    let cur = app.audio_edit.tab as usize;
    for (i, n) in names.iter().enumerate() {
        let r = Rect::from_min_size(pos2(tx0 + i as f32 * tw, pill.min.y), vec2(tw, 24.0));
        if i == cur {
            p.rect_filled(r.shrink(1.0), 6.0, look::accent());
        } else if i > 0 && i - 1 != cur {
            p.vline(r.min.x, r.y_range().shrink(6.0), Stroke::new(1.0, look::line()));
        }
        p.text(r.center(), Align2::CENTER_CENTER, *n, look::regular(13.0), if i == cur { Color32::WHITE } else { look::text() });
        if ui.interact(r, ui.scope_id().with(("aetab", i)), Sense::click()).clicked() {
            app.audio_edit.tab = [Tab::Track, Tab::File, Tab::SmartTempo][i];
        }
    }
    let body = Rect::from_min_max(pos2(area.min.x, tabs.max.y), area.max);
    let Some(rate) = load(app, &file).map(|l| l.audio.rate) else {
        p.text(body.center(), Align2::CENTER_CENTER, format!("Can't read {}", file.display()), look::regular(13.0), look::text_dim());
        return;
    };
    let _ = rate;
    // a new region, or the editor resized while not zoomed: the views fit again
    if app.audio_edit.fitted != Some((t, r)) || (!app.audio_edit.zoomed && (body.width() - app.audio_edit.fit_w).abs() > 1.0) {
        app.audio_edit.fitted = None;
        app.audio_edit.st.fitted_for = None;
        app.audio_edit.zoomed = false;
        app.audio_edit.fit_w = body.width();
    }
    match app.audio_edit.tab {
        Tab::Track => track_editor(app, ui, body, t, r, &rg, &file),
        Tab::File => {
            file_editor(app, ui, body, t, r, &rg, &file);
            let down = ui.input(|i| i.pointer.any_down());
            record_sel_change(app, &file, down);
        }
        Tab::SmartTempo => tempo_editor(app, ui, body, t, r, &rg, &file),
    }
    dialogs(app, ui.ctx(), &file);
    app.audio_edit.fitted = Some((t, r));
}

// ---------------------------------------------------------------------------------------------
// small controls

/// A local-bar button: a rounded capsule with a drawn glyph (accent when on).
fn icon_button(ui: &mut egui::Ui, r: Rect, id: egui::Id, on: bool, tip: &str, glyph: impl FnOnce(&Painter, Rect, Color32)) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click()).on_hover_text(tip);
    let p = ui.painter();
    let fill = if on { look::accent() } else if resp.hovered() { look::button_on() } else { look::group_bg() };
    p.rect_filled(r, 6.0, fill);
    glyph(p, r, if on { Color32::WHITE } else { look::text() });
    resp
}

/// An icon (Bramble Icons) centred at `c`.
fn gl(p: &Painter, c: Pos2, icon: &str, col: Color32) {
    crate::glyphs::paint(p, Rect::from_center_size(c, vec2(20.0, 20.0)), icon, 17.0, col);
}

/// The small chevrons of pop-ups.
fn caret(p: &Painter, c: Pos2, icon: &str, col: Color32) {
    crate::glyphs::paint(p, Rect::from_center_size(c, vec2(12.0, 12.0)), icon, 10.0, col);
}

/// A small horizontal slider with a glyph before it (Logic's zoom and volume sliders).
fn mini_slider(ui: &mut egui::Ui, r: Rect, id: egui::Id, v: &mut f32, glyph: &str) -> bool {
    let p = ui.painter().clone();
    p.text(pos2(r.min.x + 8.0, r.center().y), Align2::CENTER_CENTER, glyph, look::regular(13.0), look::text());
    let track = Rect::from_min_max(pos2(r.min.x + 22.0, r.center().y - 2.0), pos2(r.max.x - 4.0, r.center().y + 2.0));
    let resp = ui.interact(track.expand2(vec2(6.0, 8.0)), id, Sense::click_and_drag());
    let mut changed = false;
    if let (true, Some(pp)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let nv = ((pp.x - track.min.x) / track.width()).clamp(0.0, 1.0);
        changed = nv != *v;
        *v = nv;
    }
    p.rect_filled(track, 2.0, look::lcd_bg());
    p.rect_filled(Rect::from_min_max(track.min, pos2(track.min.x + track.width() * *v, track.max.y)), 2.0, look::text_dim());
    p.circle_filled(pos2(track.min.x + track.width() * *v, track.center().y), 7.0, Color32::from_gray(0xe8));
    changed
}

/// The Smart Tempo Editor's Horizontal Zoom slider: dragging moves the knob, a click beside
/// it steps a notch towards the click (stextra::zoom_click).
fn zoom_slider(ui: &mut egui::Ui, r: Rect, id: egui::Id, v: &mut f32, glyph: &str) -> bool {
    let p = ui.painter().clone();
    p.text(pos2(r.min.x + 8.0, r.center().y), Align2::CENTER_CENTER, glyph, look::regular(13.0), look::text());
    let track = Rect::from_min_max(pos2(r.min.x + 22.0, r.center().y - 2.0), pos2(r.max.x - 4.0, r.center().y + 2.0));
    let resp = ui.interact(track.expand2(vec2(6.0, 8.0)), id, Sense::click_and_drag());
    let old = *v;
    if let Some(pp) = resp.interact_pointer_pos() {
        let at = ((pp.x - track.min.x) / track.width()).clamp(0.0, 1.0);
        if resp.dragged() && !resp.drag_started() {
            *v = at;
        } else if resp.clicked() {
            *v = crate::stextra::zoom_click(*v, at, 7.0 / track.width().max(1.0), 0.1);
        }
    }
    p.rect_filled(track, 2.0, look::lcd_bg());
    p.circle_filled(pos2(track.min.x + track.width() * *v, track.center().y), 7.0, Color32::from_gray(0xe8));
    *v != old
}

/// A tool pop-up: the tool's glyph and a chevron; the menu lists the tools.
fn tool_popup(ui: &mut egui::Ui, r: Rect, id: egui::Id, tool: crate::edit::Tool, tools: &[crate::edit::Tool], tip: &str) -> Option<crate::edit::Tool> {
    let resp = icon_button(ui, r, id, false, tip, |p, r, c| {
        gl(p, pos2(r.min.x + 13.0, r.center().y), crate::glyphs::tool(tool), c);
        caret(p, pos2(r.max.x - 9.0, r.center().y), ph::CARET_DOWN, c);
    });
    let mut out = None;
    egui::Popup::menu(&resp).show_fit(|ui| {
        ui.set_min_width(180.0);
        for &t in tools {
            if ui.add(egui::Button::selectable(t == tool, t.name())).clicked() {
                out = Some(t);
                ui.close();
            }
        }
    });
    out
}

fn tick_label(tick: f64, sig: (u8, u8), level: u8) -> String {
    let t = tick.max(0.0) as u32;
    let beat_t = lg_core::events::PPQ * 4 / sig.1.max(1) as u32;
    let bar_t = beat_t * sig.0.max(1) as u32;
    let div_t = lg_core::events::PPQ / 4;
    let bar = t / bar_t + 1;
    let beat = (t % bar_t) / beat_t + 1;
    let div = (t % beat_t) / div_t + 1;
    match level {
        0 => format!("{bar}"),
        1 => format!("{bar} {beat}"),
        _ => format!("{bar} {beat} {div}"),
    }
}

/// Labels on a vertical amplitude scale: -100..100 % (or sample values) every `step`.
fn amp_scale(p: &Painter, col: Rect, lane: Rect, step: f32, percent: bool, zoom: f32) {
    let mut v = -100.0;
    while v <= 100.0 + 0.01 {
        let y = lane.center().y - v / 100.0 * lane.height() / 2.0 * zoom;
        if y >= lane.min.y - 0.5 && y <= lane.max.y + 0.5 {
            let label = if percent { format!("{v:.0}") } else { format!("{:.0}", v / 100.0 * 32768.0) };
            p.text(pos2(col.max.x - 9.0, y), Align2::RIGHT_CENTER, label, look::regular(10.5), scale_text());
            p.hline(col.max.x - 6.0..=col.max.x - 2.0, y, Stroke::new(1.0, scale_text()));
        }
        v += step;
    }
}

// ---------------------------------------------------------------------------------------------
// Audio Track Editor

const SNAPS: [&str; 7] = ["Smart", "Bar", "Beat", "Division", "Ticks", "Frames", "Samples"];
const TRACK_TOOLS: [crate::edit::Tool; 14] = {
    use crate::edit::Tool::*;
    // (Vibrato and Volume: Flex Pitch's, only here, not in the Tracks area)
    [Pointer, Pencil, Eraser, Text, Scissors, Glue, Solo, Mute, Zoom, Fade, Marquee, Flex, Vibrato, Volume]
};

fn snap_tick(app: &App, tick: f64, px_per_tick: f64) -> f64 {
    let ae = &app.audio_edit;
    if !ae.snap_on {
        return tick;
    }
    let bar = app.bar_ticks() as f64;
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let beat = PPQ_F * 4.0 / sig.1.max(1) as f64;
    let grid = match SNAPS[ae.snap_mode.min(SNAPS.len() - 1)] {
        "Bar" => bar,
        "Beat" => beat,
        "Division" => PPQ_F / 4.0,
        "Ticks" => 1.0,
        "Frames" => PPQ_F * app.tempo() / 60.0 / 30.0,
        "Samples" => return tick,
        // Smart: the finest grid line at least 8 points apart
        _ => {
            let mut g = bar;
            for c in [beat, PPQ_F / 4.0, PPQ_F / 16.0, 1.0] {
                if c * px_per_tick >= 8.0 {
                    g = c;
                }
            }
            g
        }
    };
    (tick / grid).round() * grid
}

fn track_editor(app: &mut App, ui: &mut egui::Ui, body: Rect, t: usize, r: usize, rg: &lg_core::Region, file: &Path) {
    let p = ui.painter_at(body);
    let x = extras(app, t, r);
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let bar_t = app.bar_ticks() as f64;
    // fit the region when it's new to the editor
    // (Flex Pitch shown: Logic's inspector column at the left, flex.rs)
    let auto_w = crate::ateauto::inspector_w(app);
    let flex_w = if app.audio_edit.show_flex && crate::flex::track(app, t).mode == lg_audio::flex::Mode::Pitch { 150.0 } else { 0.0 };
    let insp_w = auto_w + flex_w;
    let main = Rect::from_min_max(pos2(body.min.x + insp_w + AMP_W, body.min.y + LOCAL_H), body.max);
    if app.audio_edit.fitted != Some((t, r)) {
        let w = main.width().max(100.0) as f64;
        let span = (rg.length as f64).max(bar_t / 4.0) * 1.08;
        app.audio_edit.t_bar_w = (w / span * bar_t) as f32;
        app.audio_edit.t_scroll = (rg.start as f64 - span * 0.01).max(0.0);
    }
    // ---- the local bar
    let local = Rect::from_min_size(body.min, vec2(body.width(), LOCAL_H));
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(local.min + vec2(10.0, 0.0), vec2(320.0, LOCAL_H))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        crate::menus::local_bar(app, ui, &[("Edit", "audiotrack-Edit"), ("Functions", "audiotrack-Functions"), ("View", "audiotrack-View")]);
    });
    let mut bx = local.min.x + 300.0;
    let cy = local.center().y;
    let b = |x: f32, w: f32| Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
    let ae_id = ui.scope_id().with("ate");
    if icon_button(ui, b(bx, 36.0), ae_id.with("auto"), app.audio_edit.show_automation, "Show/Hide Automation", |p, r, c| gl(p, r.center(), ph::LINE_SEGMENTS, c)).clicked() {
        crate::ateauto::toggle(app);
    }
    bx += 38.0;
    if icon_button(ui, b(bx, 36.0), ae_id.with("flex"), app.audio_edit.show_flex, "Show/Hide Flex", |p, r, c| gl(p, r.center(), br::FLEX, c)).clicked() {
        app.audio_edit.show_flex = !app.audio_edit.show_flex;
        // (Flex off for the track: asked whether to turn it on, flextool.rs)
        if app.audio_edit.show_flex {
            crate::flextool::ask_enable(app, t);
        }
    }
    bx += 44.0;
    if app.audio_edit.show_flex {
        // the track's Flex mode (flex.rs), then Follow Tempo / Pitch Correction
        let fr = b(bx, 128.0);
        let names: Vec<&str> = lg_audio::flex::Mode::ALL.iter().map(|m| m.name()).collect();
        let cur = crate::flex::track(app, t).mode;
        p.rect_filled(fr, 6.0, look::group_bg());
        let k = lg_audio::flex::Mode::ALL.iter().position(|m| *m == cur).unwrap_or(0);
        if let Some(k) = crate::widgets::choice_slot(ui, fr, ae_id.with("fmode"), k, &names) {
            // (Shift-choosing: every audio track)
            if ui.input(|i| i.modifiers.shift) {
                crate::flex::set_mode_all(app, lg_audio::flex::Mode::ALL[k]);
            } else {
                crate::flex::set_mode(app, t, lg_audio::flex::Mode::ALL[k]);
            }
        }
        bx += 136.0;
        // (what room the tools and the right-hand controls leave)
        bx = crate::flex::editor_bar(app, ui, pos2(bx, cy), local.width() - 980.0, t, r) + 6.0;
    }
    if icon_button(ui, b(bx, 36.0), ae_id.with("catch"), app.audio_edit.catch, "Catch Playhead", |p, r, c| gl(p, r.center(), ph::ARROW_LINE_RIGHT, c)).clicked() {
        app.audio_edit.catch = !app.audio_edit.catch;
    }
    // the tools, centred
    let tcx = local.center().x.max(bx + 140.0);
    if let Some(tl) = tool_popup(ui, b(tcx - 64.0, 56.0), ae_id.with("tool"), app.audio_edit.tool, &TRACK_TOOLS, "Left-click Tool") {
        app.audio_edit.tool = tl;
    }
    if let Some(tl) = tool_popup(ui, b(tcx + 0.0, 56.0), ae_id.with("cmdtool"), app.audio_edit.cmd_tool, &TRACK_TOOLS, "Ctrl-click Tool") {
        app.audio_edit.cmd_tool = tl;
    }
    // Snap, the waveform zoom, fit, the horizontal zoom (at the right)
    let mut rx = local.max.x - 10.0;
    let zr = Rect::from_min_size(pos2(rx - 96.0, cy - 12.0), vec2(96.0, 24.0));
    let mut zv = ((app.audio_edit.t_bar_w / 20.0).ln() / (4000.0f32 / 20.0).ln()).clamp(0.0, 1.0);
    if mini_slider(ui, zr, ae_id.with("hz"), &mut zv, "↔") {
        app.audio_edit.zoomed = true;
        let centre = app.audio_edit.t_scroll + main.width() as f64 / app.audio_edit.t_bar_w as f64 * bar_t / 2.0;
        app.audio_edit.t_bar_w = 20.0 * (4000.0f32 / 20.0).powf(zv);
        app.audio_edit.t_scroll = (centre - main.width() as f64 / app.audio_edit.t_bar_w as f64 * bar_t / 2.0).max(0.0);
    }
    rx = zr.min.x - 8.0;
    if icon_button(ui, b(rx - 36.0, 36.0), ae_id.with("fit"), false, "Zoom to Fit Region", |p, r, c| gl(p, r.center(), tb::ARROW_AUTOFIT_WIDTH, c)).clicked() {
        app.audio_edit.fitted = None;
    }
    rx -= 40.0;
    let wz = icon_button(ui, b(rx - 36.0, 36.0), ae_id.with("wz"), app.audio_edit.wave_zoom > 1.0, "Waveform Zoom (drag up or down; click: 100 %)", |p, r, c| gl(p, r.center(), ph::WAVEFORM, c));
    if wz.dragged() {
        app.audio_edit.wave_zoom = (app.audio_edit.wave_zoom * (1.0 - wz.drag_delta().y * 0.02)).clamp(1.0, 32.0);
    } else if wz.clicked() {
        app.audio_edit.wave_zoom = 1.0;
    }
    rx -= 44.0;
    // Snap: ⏻ [Smart ⇕] (left out when the editor is too narrow for it)
    if rx - 230.0 > tcx + 70.0 {
        let sr = b(rx - 120.0, 120.0);
        let sresp = ui.interact(sr, ae_id.with("snapm"), Sense::click());
        p.rect_filled(sr, 6.0, if sresp.hovered() { look::button_on() } else { look::group_bg() });
        p.text(pos2(sr.min.x + 10.0, cy), Align2::LEFT_CENTER, SNAPS[app.audio_edit.snap_mode.min(SNAPS.len() - 1)], look::regular(13.0), look::text());
        caret(&p, pos2(sr.max.x - 11.0, cy), ph::CARET_UP_DOWN, look::text());
        egui::Popup::menu(&sresp).show_fit(|ui| {
            for (k, n) in SNAPS.iter().enumerate() {
                if ui.add(egui::Button::selectable(k == app.audio_edit.snap_mode, *n)).clicked() {
                    app.audio_edit.snap_mode = k;
                    ui.close();
                }
            }
            ui.separator();
            let mut z = app.audio_edit.zero_cross;
            if ui.checkbox(&mut z, "Snap Edits to Zero Crossings").clicked() {
                app.audio_edit.zero_cross = z;
            }
        });
        rx -= 124.0;
        if icon_button(ui, b(rx - 32.0, 32.0), ae_id.with("snap"), app.audio_edit.snap_on, "Snap", |p, r, c| gl(p, r.center(), ph::POWER, c)).clicked() {
            app.audio_edit.snap_on = !app.audio_edit.snap_on;
        }
        p.text(pos2(rx - 38.0, cy), Align2::RIGHT_CENTER, "Snap:", look::regular(13.0), look::text());
    }
    p.hline(local.x_range(), local.max.y, Stroke::new(1.0, look::line()));

    // ---- ruler, region lane, amplitude scale
    // (the Audio Track Editor's own global tracks: globals.rs, shown with the S button)
    let glob_h = crate::globals::strip_height(app, crate::globals::WIN_AUDIO);
    let gx = body.min.x + insp_w;
    let gscroll = (app.audio_edit.t_scroll / app.bar_ticks().max(1) as f64) as f32;
    crate::globals::editor_strip(app, ui, Rect::from_min_max(pos2(gx, main.min.y), pos2(main.max.x, main.min.y + glob_h)), main.min.x, gscroll, app.audio_edit.t_bar_w, crate::globals::WIN_AUDIO);
    crate::globals::editor_button(app, ui, Rect::from_min_size(pos2(gx + 4.0, main.min.y + glob_h - 0.0 + 22.0 - 20.0), vec2(20.0, 18.0)), crate::globals::WIN_AUDIO);
    let main = Rect::from_min_max(pos2(main.min.x, main.min.y + glob_h), main.max);
    let ruler = Rect::from_min_max(pos2(main.min.x, main.min.y), pos2(main.max.x, main.min.y + 22.0));
    let header = Rect::from_min_max(pos2(main.min.x, ruler.max.y + 1.0), pos2(main.max.x, ruler.max.y + 23.0));
    let wave = Rect::from_min_max(pos2(main.min.x, header.max.y), main.max);
    let amp = Rect::from_min_max(pos2(body.min.x + insp_w, main.min.y), pos2(main.min.x, body.max.y));
    if auto_w > 0.0 {
        crate::ateauto::inspector(app, ui, Rect::from_min_max(pos2(body.min.x, main.min.y), pos2(body.min.x + auto_w, body.max.y)), t, r);
    }
    if flex_w > 0.0 {
        crate::flex::pitch_inspector(app, ui, Rect::from_min_max(pos2(body.min.x + auto_w, main.min.y), pos2(body.min.x + insp_w, body.max.y)), t, r);
    }
    p.rect_filled(amp, 0.0, amp_bg());
    p.rect_filled(ruler, 0.0, ruler_bg());
    p.rect_filled(Rect::from_min_max(header.min, wave.max), 0.0, look::lane_bg());
    let (bw, scroll) = (app.audio_edit.t_bar_w as f64, app.audio_edit.t_scroll);
    let px_per_tick = bw / bar_t;
    let x_of = move |tick: f64| main.min.x + ((tick - scroll) * px_per_tick) as f32;
    let tick_of = move |x: f32| scroll + (x - main.min.x) as f64 / px_per_tick;
    // scrolling and zoom (wheel: time; ⌘ + wheel or a pinch: zoom)
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| main.contains(h));
    if hover {
        let (sd, zoom, cmd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command));
        let at = ui.input(|i| i.pointer.hover_pos()).map_or(main.center().x, |h| h.x);
        let z = if cmd && sd.y != 0.0 { 1.0 + sd.y * 0.003 } else { zoom };
        if (z - 1.0).abs() > 0.001 {
            app.audio_edit.zoomed = true;
            let anchor = tick_of(at);
            app.audio_edit.t_bar_w = (app.audio_edit.t_bar_w * z).clamp(20.0, 4000.0);
            app.audio_edit.t_scroll = (anchor - (at - main.min.x) as f64 / (app.audio_edit.t_bar_w as f64 / bar_t)).max(0.0);
        } else {
            let d = if sd.x != 0.0 { sd.x } else { sd.y };
            app.audio_edit.t_scroll = (app.audio_edit.t_scroll - d as f64 / px_per_tick).max(0.0);
        }
    }
    // the grid and the ruler's labels (bar / beat / division as there's room)
    let beat_t = PPQ_F * 4.0 / sig.1.max(1) as f64;
    let div_t = PPQ_F / 2.0;
    let rp = ui.painter_at(ruler);
    let wp = ui.painter_at(Rect::from_min_max(header.min, wave.max));
    let first = (tick_of(main.min.x) / div_t).floor().max(0.0) as i64;
    let last = (tick_of(main.max.x) / div_t).ceil() as i64;
    let beat_px = beat_t * px_per_tick;
    for k in first..=last {
        let tick = k as f64 * div_t;
        let x = x_of(tick);
        let is_bar = (tick / bar_t).fract().abs() < 1e-9;
        let is_beat = (tick / beat_t).fract().abs() < 1e-9;
        let (level, h) = if is_bar { (0, 22.0) } else if is_beat { (1, 9.0) } else { (2, 5.0) };
        if level == 2 && div_t * px_per_tick < 6.0 || level == 1 && beat_px < 6.0 {
            continue;
        }
        rp.vline(x, ruler.max.y - h..=ruler.max.y, Stroke::new(1.0, if is_bar { scale_text() } else { look::text_dim() }));
        let show = match level {
            0 => true,
            1 => beat_px > 46.0,
            _ => div_t * px_per_tick > 46.0,
        };
        if show && level == 0 || show && bw > 200.0 {
            rp.text(pos2(x + 3.0, ruler.min.y + 8.0), Align2::LEFT_CENTER, tick_label(tick, sig, level), if level == 0 { look::semibold(12.5) } else { look::regular(12.0) }, look::text());
        }
        if level < 2 || div_t * px_per_tick > 14.0 {
            wp.vline(x, header.min.y..=wave.max.y, Stroke::new(1.0, if is_bar { look::line() } else { look::grid_line() }));
        }
    }
    let ruler_resp = ui.interact(ruler, ui.scope_id().with("aterul"), Sense::click());
    crate::menus::context_menu(app, &ruler_resp, "audiotrack-editor-ruler");
    if ruler_resp.clicked() {
        if let Some(pp) = ruler_resp.interact_pointer_pos() {
            let tk = tick_of(pp.x).max(0.0);
            app.locate(tk);
        }
    }
    // ---- the track's other audio regions (ateselect.rs), then the one in focus
    let others = crate::ateselect::hits(app, t, r, header.min.y, wave.max.y, &|v| x_of(v));
    crate::ateselect::draw(app, &wp, &others, t, header.height(), track_body(), track_header());
    // ---- the region
    let rx0 = x_of(rg.start as f64);
    let rx1 = x_of((rg.start + rg.length) as f64);
    let reg = Rect::from_min_max(pos2(rx0, header.min.y), pos2(rx1, wave.max.y));
    let head = Rect::from_min_max(pos2(rx0, header.min.y), pos2(rx1, header.max.y));
    let rbody = Rect::from_min_max(pos2(rx0, header.max.y), pos2(rx1, wave.max.y));
    let muted = rg.muted;
    wp.rect_filled(rbody, 0.0, if muted { Color32::from_gray(0x50) } else { track_body() });
    wp.rect_filled(head, 0.0, if muted { Color32::from_gray(0xa0) } else { track_header() });
    let name = if x.gain_db.abs() > 0.01 { format!("{}   {:+.1} dB", rg.name, x.gain_db) } else { rg.name.clone() };
    wp.with_clip_rect(head.intersect(wave.union(header))).text(pos2(head.min.x + 22.0, head.center().y), Align2::LEFT_CENTER, name, look::regular(12.5), Color32::from_rgb(0x1c, 0x2c, 0x44));
    // the region's play glyph (▷) as Logic's header
    let tri = head.min + vec2(9.0, head.height() / 2.0);
    wp.add(egui::Shape::convex_polygon(vec![tri + vec2(-3.0, -4.5), tri + vec2(4.0, 0.0), tri + vec2(-3.0, 4.5)], Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_rgb(0x1c, 0x2c, 0x44))));
    // the waveform
    let lane = rbody.shrink2(vec2(0.0, 1.0));
    let mid = lane.center().y;
    let half = lane.height() / 2.0;
    let g = 10f32.powf(x.gain_db / 20.0) * app.audio_edit.wave_zoom;
    let region_secs = app.seconds_at((rg.start + rg.length) as f64) - app.seconds_at(rg.start as f64);
    let start_sec = app.seconds_at(rg.start as f64);
    if let Some(l) = app.audio_edit.files.get(file) {
        let rate = l.audio.rate as f64;
        let from = rx0.max(wave.min.x).floor() as i32;
        let to = rx1.min(wave.max.x).ceil() as i32;
        let wc = if muted { Color32::from_gray(0x90) } else { track_wave() };
        for px in from..to {
            let s0 = app.seconds_at(tick_of(px as f32)) - start_sec;
            let s1 = app.seconds_at(tick_of(px as f32 + 1.0)) - start_sec;
            if s1 < 0.0 || s0 > region_secs {
                continue;
            }
            let f0 = x.offset as f64 + flex_src(&x.flex, s0.max(0.0) * rate);
            let f1 = x.offset as f64 + flex_src(&x.flex, s1.min(region_secs) * rate);
            let (mn, mx) = l.overview.range(&l.audio.data, None, f0, f1.max(f0 + 1.0));
            // fades as heard (the waveform follows the fade)
            let fg = x.fades.gain_at(s0.max(0.0), region_secs);
            let (a, b) = ((mx * g * fg).clamp(-1.0, 1.0), (mn * g * fg).clamp(-1.0, 1.0));
            wp.vline(px as f32 + 0.5, (mid - a * half)..=(mid - b * half).max(mid - a * half + 1.0), Stroke::new(1.0, wc));
        }
    }
    wp.hline(lane.x_range(), mid, Stroke::new(1.0, Color32::from_white_alpha(200)));
    // the fades: darker outside the curve, the curve drawn
    let (tempo0, tmap) = app.project.as_ref().map_or((120.0, Vec::new()), |p| (p.tempo, p.tempo_map.clone()));
    let sec_x = move |s: f64| x_of(crate::smarttempo::tick_at_tempo(tempo0, &tmap, start_sec + s));
    let fin = x.fades.in_ms as f64 / 1000.0;
    let fout = x.fades.out_ms as f64 / 1000.0;
    let shade = Color32::from_black_alpha(110);
    for (on, out) in [(fin > 0.0, false), (fout > 0.0, true)] {
        if !on {
            continue;
        }
        let n = 40;
        let mut curve = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let f = k as f64 / n as f64;
            let (s, gv) = if out {
                (region_secs - fout + f * fout, x.fades.gain_at(region_secs - fout + f * fout, region_secs))
            } else {
                (f * fin, x.fades.gain_at(f * fin, region_secs))
            };
            curve.push(pos2(sec_x(s), rbody.max.y - gv * rbody.height()));
        }
        for w in curve.windows(2) {
            let q = vec![w[0], w[1], pos2(w[1].x, rbody.min.y), pos2(w[0].x, rbody.min.y)];
            wp.add(egui::Shape::convex_polygon(q, shade, Stroke::NONE));
        }
        wp.add(egui::Shape::line(curve, Stroke::new(1.5, Color32::from_white_alpha(230))));
    }
    let rate_of_file = rate_of(app, file).unwrap_or(48_000) as f64;
    // flex: the transients (grey) and the flex markers (orange)
    let mut flex_hits: Vec<(f32, usize, Option<usize>)> = Vec::new();
    // (every transient's source frame, for Logic's three- and four-marker clicks)
    let mut tr_srcs: Vec<usize> = Vec::new();
    if app.audio_edit.show_flex {
        let trs = transients(app, file);
        if let Some(rate) = rate_of(app, file) {
            let (a, bnd) = region_frames(app, rg, &x, rate);
            for f in trs.into_iter().filter(|f| *f >= a && *f < bnd) {
                let src = f - x.offset;
                tr_srcs.push(src);
                let dst = flex_dst(&x.flex, src as f64);
                let px = sec_x(dst / rate as f64);
                if x.flex.iter().any(|m| m.0 == src) {
                    continue;
                }
                wp.vline(px, rbody.min.y..=rbody.max.y, Stroke::new(1.0, Color32::from_white_alpha(70)));
                flex_hits.push((px, src, None));
            }
            for (k, m) in x.flex.iter().enumerate() {
                let px = sec_x(m.1 as f64 / rate as f64);
                // (markers audio quantization placed where it stretched the audio: white)
                let mc = if x.flex_auto.contains(&m.0) { Color32::WHITE } else { orange() };
                wp.vline(px, rbody.min.y..=rbody.max.y, Stroke::new(1.5, mc));
                wp.add(egui::Shape::convex_polygon(vec![pos2(px - 5.0, rbody.min.y), pos2(px + 5.0, rbody.min.y), pos2(px, rbody.min.y + 6.0)], mc, Stroke::NONE));
                flex_hits.push((px, m.0, Some(k)));
            }
        }
    }
    // the marquee
    if let Some((a, bq)) = app.audio_edit.marquee {
        let mr = Rect::from_min_max(pos2(x_of(a.min(bq)), header.min.y), pos2(x_of(a.max(bq)), wave.max.y));
        wp.rect_filled(mr, 0.0, Color32::from_white_alpha(40));
        wp.rect_stroke(mr, 0.0, Stroke::new(1.0, Color32::from_white_alpha(160)), egui::StrokeKind::Inside);
    }
    // ---- the region's gestures
    let area_resp = ui.interact(Rect::from_min_max(header.min, wave.max), ui.scope_id().with("atebody"), Sense::click_and_drag());
    // Flex Pitch: the notes, over the region (their own gestures)
    let dst_x = |d: f64| sec_x(d / rate_of_file);
    crate::flex::pitch_view(app, ui, rbody, t, r, &dst_x);
    // automation lanes over the region (ateauto.rs: the Tracks area's lanes, the same data)
    if app.audio_edit.show_automation {
        let row = Rect::from_x_y_ranges(main.x_range(), rbody.y_range());
        crate::automation::lane(app, ui, row, t, &|v| x_of(v as f64), &|x| tick_of(x) as f32);
    }
    let on_region = area_resp.hover_pos().or(area_resp.interact_pointer_pos()).is_some_and(|h| reg.contains(h));
    if on_region {
        // over a flex marker its menu; on a Flex track the reset items first (flexedit.rs)
        let at = area_resp.hover_pos().map_or(f32::NAN, |h| h.x);
        let marker = flex_hits.iter().find(|f| f.2.is_some() && (f.0 - at).abs() < 4.0).and_then(|f| f.2).filter(|_| app.audio_edit.show_flex);
        area_resp.context_menu_fit(|ui| match marker {
            Some(k) => crate::flexedit::marker_menu(app, ui, t, r, k),
            None => {
                crate::flexedit::background_items(app, ui, t, r);
                crate::menus::show_items(app, ui, crate::menus::context("region-audio"));
            }
        });
    }
    let cmd = ui.input(|i| i.modifiers.command);
    let tool = if cmd { app.audio_edit.cmd_tool } else { app.audio_edit.tool };
    let hover = area_resp.hover_pos();
    // what's under the pointer
    let zone = |h: Pos2| -> &'static str {
        if !reg.expand2(vec2(5.0, 0.0)).contains(h) {
            return "";
        }
        let fin_x = sec_x(fin);
        let fout_x = sec_x(region_secs - fout);
        if app.audio_edit.show_flex && flex_hits.iter().any(|f| (f.0 - h.x).abs() < 4.0) && h.y > rbody.min.y {
            return "flex";
        }
        let top = h.y < head.max.y + 8.0;
        if top && ((h.x - rx0).abs() < 12.0 || (fin > 0.0 && (h.x - fin_x).abs() < 6.0)) {
            return "fadein";
        }
        if top && ((h.x - rx1).abs() < 12.0 || (fout > 0.0 && (h.x - fout_x).abs() < 6.0)) {
            return "fadeout";
        }
        if (h.x - rx0).abs() < 6.0 {
            return "start";
        }
        if (h.x - rx1).abs() < 6.0 {
            return "end";
        }
        let shift_ctrl = ui.input(|i| i.modifiers.shift && (i.modifiers.ctrl || i.modifiers.command));
        if shift_ctrl && fin > 0.0 && h.x < fin_x {
            return "curvein";
        }
        if shift_ctrl && fout > 0.0 && h.x > fout_x {
            return "curveout";
        }
        "body"
    };
    if let Some(h) = hover {
        if tool == crate::edit::Tool::Pointer {
            let z = zone(h);
            let icon = match z {
                "start" | "end" | "fadein" | "fadeout" | "flex" => Some(egui::CursorIcon::ResizeHorizontal),
                "gain" | "curvein" | "curveout" => Some(egui::CursorIcon::ResizeVertical),
                _ => None,
            };
            // (Flex on: the pointer says what a click adds: upper half one marker, lower half
            // three; over a transient or not)
            let icon = if app.audio_edit.show_flex && crate::flex::track(app, t).on && h.y > rbody.min.y && (z == "body" || z == "flex") && !flex_hits.iter().any(|f| f.2.is_some() && (f.0 - h.x).abs() < 4.0) {
                let on_tr = flex_hits.iter().any(|f| f.2.is_none() && (f.0 - h.x).abs() < 4.0);
                Some(match (h.y < rbody.center().y, on_tr) {
                    (true, true) => egui::CursorIcon::ResizeColumn,
                    (true, false) => egui::CursorIcon::VerticalText,
                    (false, true) => egui::CursorIcon::ResizeHorizontal,
                    (false, false) => egui::CursorIcon::Crosshair,
                })
            } else {
                icon
            };
            if let Some(i) = icon {
                ui.ctx().set_cursor_icon(i);
            }
            // the fade handles, shown at the top corners while the pointer is near
            if z == "fadein" || z == "fadeout" {
                let hx = if z == "fadein" { sec_x(fin) } else { sec_x(region_secs - fout) };
                wp.circle_filled(pos2(hx, head.max.y), 4.5, Color32::WHITE);
                wp.circle_stroke(pos2(hx, head.max.y), 4.5, Stroke::new(1.0, Color32::from_gray(0x30)));
            }
        } else if reg.contains(h) {
            ui.ctx().set_cursor_icon(match tool {
                crate::edit::Tool::Scissors | crate::edit::Tool::Marquee => egui::CursorIcon::Crosshair,
                crate::edit::Tool::Zoom => egui::CursorIcon::ZoomIn,
                crate::edit::Tool::Flex if app.audio_edit.show_flex => crate::buildefacts::flex_tool_cursor(flex_hits.iter().any(|f| (f.0 - h.x).abs() < 4.0)),
                _ => egui::CursorIcon::PointingHand,
            });
        }
        // over a flex marker: an x in the region header that deletes it
        if app.audio_edit.show_flex && reg.contains(h) {
            crate::buildefacts::paint_marker_x(&wp, &flex_hits, head, h);
        }
    }
    let flex_x_px = if area_resp.clicked() && app.audio_edit.show_flex { area_resp.interact_pointer_pos().and_then(|pp| crate::buildefacts::marker_x_button(&flex_hits, head.center().y, pp)) } else { None };
    let rate = rate_of(app, file).unwrap_or(48_000);
    if area_resp.drag_started() {
        // where the press was (the drag starts a few points later)
        if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(area_resp.interact_pointer_pos()) {
            let z = zone(pp);
            let tk = tick_of(pp.x);
            // Flex on: a click in the waveform adds markers as Logic's (flexedit.rs): one in the
            // upper half, three in the lower; inside a marquee four or three
            let on_marker = z == "flex" && flex_hits.iter().any(|f| f.2.is_some() && (f.0 - pp.x).abs() < 4.0);
            let flex_click = tool == crate::edit::Tool::Pointer && app.audio_edit.show_flex && crate::flex::track(app, t).on && pp.y > rbody.min.y && !on_marker && (z == "body" || z == "flex");
            let flex_d = if flex_click {
                let upper = pp.y < rbody.center().y;
                let to_src = |tick: f64| flex_src(&x.flex, (app.seconds_at(tick) - start_sec).max(0.0) * rate as f64).round().max(0.0) as usize;
                let at = to_src(tk);
                let near = flex_hits.iter().filter(|f| f.2.is_none() && (f.0 - pp.x).abs() < 4.0).map(|f| f.1).next();
                let mq = app.audio_edit.marquee.filter(|m| tk >= m.0.min(m.1) && tk <= m.0.max(m.1)).map(|m| (to_src(m.0.min(m.1)), to_src(m.0.max(m.1))));
                let (adds, moving) = match mq {
                    Some((a, b)) if b > a + 4 => crate::flexedit::marquee_markers(&tr_srcs, a, b, at, upper),
                    _ => {
                        let (v, c) = crate::flexedit::click_markers(&tr_srcs, at, near, upper);
                        (v, vec![c])
                    }
                };
                checkpoint(app, "Flex Marker");
                let mut nx = extras(app, t, r);
                crate::flexedit::add_at(&mut nx.flex, &adds);
                let map = lg_audio::flex::TimeMap::new(&nx.flex);
                let d = match moving[..] {
                    [a, b] => Some(TDrag::FlexPair { a, b, d0: map.dst(a as f64), d1: map.dst(b as f64), x0: pp.x }),
                    [c] => Some(TDrag::Flex { src: c, index: nx.flex.iter().position(|m| m.0.abs_diff(c) < 2) }),
                    _ => None,
                };
                set_extras(app, t, r, nx);
                d
            } else {
                None
            };
            let d = if flex_d.is_some() {
                app.audio_edit.t_drag = flex_d;
                None
            } else {
                match tool {
                crate::edit::Tool::Pointer => match z {
                    "start" => Some(TDrag::TrimStart { start: rg.start, length: rg.length, offset: x.offset }),
                    "end" => Some(TDrag::TrimEnd { length: rg.length }),
                    "fadein" => Some(TDrag::FadeIn),
                    "fadeout" => Some(TDrag::FadeOut),
                    "curvein" => Some(TDrag::Curve { out: false, orig: x.fades.in_curve, y0: pp.y }),
                    "curveout" => Some(TDrag::Curve { out: true, orig: x.fades.out_curve, y0: pp.y }),
                    "gain" => Some(TDrag::Gain { orig: x.gain_db, y0: pp.y }),
                    "flex" => flex_hits.iter().min_by(|a, b| (a.0 - pp.x).abs().total_cmp(&(b.0 - pp.x).abs())).map(|f| {
                        TDrag::Flex { src: f.1, index: f.2 }
                    }),
                    // (the lower half of the region: the Pointer is the Marquee; audio8.rs)
                    "body" if crate::audio8::pointer_is_marquee(pp.y, rbody.center().y) => Some(TDrag::Marquee { from: snap_tick(app, tk, px_per_tick) }),
                    "body" => Some(TDrag::Move { from: tk, start: rg.start }),
                    _ => None,
                },
                crate::edit::Tool::Fade if z != "" => Some(if pp.x < reg.center().x { TDrag::FadeIn } else { TDrag::FadeOut }),
                crate::edit::Tool::Marquee => Some(TDrag::Marquee { from: snap_tick(app, tk, px_per_tick) }),
                crate::edit::Tool::Zoom => Some(TDrag::Zoom { from: tk }),
                crate::edit::Tool::Flex if z != "" => {
                    let src = ((app.seconds_at(tk) - start_sec).max(0.0) * rate as f64) as usize;
                    Some(TDrag::Flex { src: flex_src(&x.flex, src as f64) as usize, index: None })
                }
                _ => None,
                }
            };
            if let Some(d) = d {
                if !matches!(d, TDrag::Marquee { .. } | TDrag::Zoom { .. }) {
                    checkpoint(app, match d {
                        TDrag::TrimStart { .. } | TDrag::TrimEnd { .. } => "Resize Region",
                        TDrag::FadeIn | TDrag::FadeOut => "Region Fade Length",
                        TDrag::Curve { .. } => "Region Fade Curve",
                        TDrag::Gain { .. } => "Region Gain",
                        TDrag::Flex { .. } => "Flex Marker",
                        _ => "Move Region",
                    });
                }
                app.audio_edit.t_drag = Some(d);
            }
        }
    }
    if let (true, Some(pp), Some(d)) = (area_resp.dragged(), area_resp.interact_pointer_pos(), app.audio_edit.t_drag) {
        let free = ui.input(|i| i.modifiers.shift);
        let snapped = if free { tick_of(pp.x) } else { snap_tick(app, tick_of(pp.x), px_per_tick) };
        let mut nx = extras(app, t, r);
        let file_frames = load(app, file).map_or(0, |l| l.audio.frames());
        match d {
            TDrag::TrimStart { start, length, offset } => {
                let end = (start + length) as f64;
                let start_s = app.seconds_at(start as f64);
                // not before the file's start, not past the region's end
                let min_tick = crate::smarttempo::tick_at(app, (start_s - offset as f64 / rate as f64).max(0.0));
                let nt = snapped.clamp(min_tick, end - 1.0);
                let dsec = app.seconds_at(nt) - start_s;
                nx.offset = (offset as f64 + dsec * rate as f64).round().max(0.0) as usize;
                // (Snap Edits to Zero Crossings: the trimmed start lands where the file crosses
                // zero, as a split's does; audio8.rs)
                if nx.flex.is_empty() && app.audio_edit.zero_cross {
                    let zc = crate::audio8::snap_frame(app.audio_edit.files.get(file).map(|l| &l.audio), true, nx.offset);
                    nx.offset = zc;
                }
                if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                    g.start = nt.round() as u32;
                    g.length = (end - nt).round().max(1.0) as u32;
                }
                set_extras(app, t, r, nx);
                app.help_tag = Some(vec![("Position:".into(), crate::app::bbdt(nt as u32, sig)), ("Length:".into(), crate::app::bbdt_len((end - nt) as u32, sig)), ("Trim:".into(), trim_amount((end - nt).round() as i64 - length as i64, sig))]);
            }
            TDrag::TrimEnd { length } => {
                let start = rg.start as f64;
                // up to the file's end
                let max_sec = start_sec + (file_frames.saturating_sub(x.offset)) as f64 / rate as f64;
                let max_tick = crate::smarttempo::tick_at(app, max_sec);
                let ne = snapped.clamp(start + 1.0, max_tick.max(start + 1.0));
                // (Snap Edits to Zero Crossings: the end at the zero crossing nearest it)
                let ne = if x.flex.is_empty() && app.audio_edit.zero_cross {
                    let fr = x.offset as f64 + (app.seconds_at(ne) - start_sec) * rate as f64;
                    let zc = crate::audio8::snap_frame(app.audio_edit.files.get(file).map(|l| &l.audio), true, fr.round().max(0.0) as usize);
                    crate::smarttempo::tick_at(app, start_sec + (zc as f64 - x.offset as f64) / rate as f64).clamp(start + 1.0, max_tick.max(start + 1.0))
                } else {
                    ne
                };
                if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                    g.length = (ne - start).round().max(1.0) as u32;
                }
                app.help_tag = Some(vec![("Length:".into(), crate::app::bbdt_len((ne - start) as u32, sig)), ("Trim:".into(), trim_amount((ne - start).round() as i64 - length as i64, sig))]);
            }
            TDrag::FadeIn => {
                let s = (app.seconds_at(tick_of(pp.x)) - start_sec).clamp(0.0, region_secs);
                nx.fades.in_ms = (s * 1000.0).round().min(u16::MAX as f64) as u16;
                app.help_tag = Some(vec![("Fade In:".into(), format!("{} ms", nx.fades.in_ms))]);
                set_extras(app, t, r, nx);
            }
            TDrag::FadeOut => {
                let s = (start_sec + region_secs - app.seconds_at(tick_of(pp.x))).clamp(0.0, region_secs);
                nx.fades.out_ms = (s * 1000.0).round().min(u16::MAX as f64) as u16;
                app.help_tag = Some(vec![("Fade Out:".into(), format!("{} ms", nx.fades.out_ms))]);
                set_extras(app, t, r, nx);
            }
            TDrag::Curve { out, orig, y0 } => {
                let c = (orig as f32 + (pp.y - y0) * 0.8).round().clamp(-99.0, 99.0) as i8;
                if out {
                    nx.fades.out_curve = c;
                } else {
                    nx.fades.in_curve = c;
                }
                app.help_tag = Some(vec![("Curve:".into(), format!("{c}"))]);
                set_extras(app, t, r, nx);
            }
            TDrag::Gain { orig, y0 } => {
                let db = (orig - (pp.y - y0) * 36.0 / rbody.height().max(1.0)).clamp(-30.0, 6.0);
                nx.gain_db = (db * 10.0).round() / 10.0;
                app.help_tag = Some(vec![("Gain:".into(), format!("{:+.1} dB", nx.gain_db))]);
                set_extras(app, t, r, nx);
            }
            TDrag::Move { from, start } => {
                let nt = if free { start as f64 + tick_of(pp.x) - from } else { snap_tick(app, start as f64 + tick_of(pp.x) - from, px_per_tick) };
                if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                    g.start = nt.max(0.0).round() as u32;
                }
                app.help_tag = Some(vec![("Position:".into(), crate::app::bbdt(nt.max(0.0) as u32, sig))]);
            }
            TDrag::Marquee { from } => {
                app.audio_edit.marquee = Some((from, snapped));
                let (a, bq) = (from.min(snapped), from.max(snapped));
                app.help_tag = Some(vec![("Marquee:".into(), crate::app::bbdt(a as u32, sig)), ("Length:".into(), crate::app::bbdt_len((bq - a) as u32, sig))]);
            }
            TDrag::Zoom { from } => app.audio_edit.marquee = Some((from, tick_of(pp.x))),
            TDrag::FlexPair { a, b, d0, d1, x0 } => {
                let dx = (app.seconds_at(tick_of(pp.x)) - app.seconds_at(tick_of(x0))) * rate as f64;
                let mut flex = nx.flex.clone();
                let ka = flex.iter().position(|m| m.0 == a);
                let kb = flex.iter().position(|m| m.0 == b);
                if let (Some(ka), Some(kb)) = (ka, kb) {
                    let lo = if ka > 0 { flex[ka - 1].1 as f64 + 1.0 } else { 1.0 };
                    let hi = flex.get(kb + 1).map_or(f64::MAX, |m| m.1 as f64 - 1.0);
                    let dx = dx.clamp(lo - d0, hi - d1);
                    flex[ka].1 = (d0 + dx).round().max(1.0) as usize;
                    flex[kb].1 = (d1 + dx).round().max(flex[ka].1 as f64 + 1.0) as usize;
                    nx.flex = flex;
                    set_extras(app, t, r, nx);
                }
            }
            TDrag::Flex { src, index, .. } => {
                let dst_sec = (app.seconds_at(tick_of(pp.x)) - start_sec).clamp(0.0, region_secs);
                let dst = (dst_sec * rate as f64) as usize;
                // between the neighbouring markers
                let mut flex = nx.flex.clone();
                // Option: the marker moves with its audio, nothing stretched (flexedit.rs)
                if let Some(k) = index.filter(|k| *k < flex.len() && ui.input(|i| i.modifiers.alt)) {
                    nx.flex = crate::flexedit::moved_without_stretch(&flex, k, dst.max(1));
                    let k2 = nx.flex.iter().position(|m| m.1 == dst.max(1));
                    let src2 = k2.map_or(src, |k2| nx.flex[k2].0);
                    set_extras(app, t, r, nx);
                    app.audio_edit.t_drag = Some(TDrag::Flex { src: src2, index: k2 });
                    return;
                }
                // (onto a neighbouring marker: that one jumps to the transient beyond it)
                if let Some(k) = index.filter(|k| *k < flex.len()) {
                    crate::flexedit::cross_extend(&mut flex, k, dst, &tr_srcs);
                }
                if let Some(k) = index.filter(|k| *k < flex.len()) {
                    flex.remove(k);
                }
                let lo = flex.iter().filter(|m| m.0 < src).map(|m| m.1 + 1).max().unwrap_or(1);
                let hi = flex.iter().filter(|m| m.0 > src).map(|m| m.1.saturating_sub(1)).min().unwrap_or(usize::MAX);
                flex.push((src, dst.clamp(lo, hi.max(lo))));
                flex.sort_by_key(|m| m.0);
                let k = flex.iter().position(|m| m.0 == src);
                nx.flex = flex;
                set_extras(app, t, r, nx);
                app.audio_edit.t_drag = Some(TDrag::Flex { src, index: k });
            }
        }
    }
    if area_resp.drag_stopped() && tool == crate::edit::Tool::Eraser && app.audio_edit.show_flex {
        // the Eraser dragged across flex markers deletes them
        if let (Some(a), Some(b)) = (ui.input(|i| i.pointer.press_origin()), area_resp.interact_pointer_pos()) {
            if a.y > rbody.min.y {
                crate::flexedit::erase(app, t, r, &flex_hits, a.x, b.x);
            }
        }
    }
    if area_resp.drag_stopped() {
        if let Some(d) = app.audio_edit.t_drag.take() {
            match d {
                TDrag::Zoom { from } => {
                    if let Some((a, bq)) = app.audio_edit.marquee.take() {
                        let _ = from;
                        let (a, bq) = (a.min(bq), a.max(bq));
                        if bq - a > 10.0 {
                            app.audio_edit.zoomed = true;
                            app.audio_edit.t_scroll = a;
                            app.audio_edit.t_bar_w = ((main.width() as f64 / (bq - a) * bar_t) as f32).clamp(20.0, 4000.0);
                        }
                    }
                }
                TDrag::Marquee { .. } => {}
                TDrag::Move { start, .. } => {
                    // Option: a copy goes there, the region stays; either way what it lands on
                    // is cut where they overlap (the Drag mode, as in the Tracks area)
                    let moved_to = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|g| g.start);
                    let mut k = r;
                    if ui.input(|i| i.modifiers.alt) && moved_to.is_some_and(|m| m != start) {
                        let x = extras(app, t, r);
                        if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                            let mut c = tr.regions[r].clone();
                            c.source = None;
                            c.origin = tr.regions[r].source.clone().or(tr.regions[r].origin.clone());
                            tr.regions[r].start = start;
                            tr.regions.push(c);
                            k = tr.regions.len() - 1;
                        }
                        set_extras(app, t, k, x);
                        app.selected_region = Some((t, k));
                    }
                    crate::arranging::after_move(app, t, k);
                    app.after_edit();
                }
                _ => app.after_edit(),
            }
        }
    }
    // a background drag selects the regions it crosses (ateselect.rs)
    {
        let on_any = |h: Pos2| reg.contains(h) || others.iter().any(|o| o.1.contains(h));
        crate::ateselect::band(app, ui, &area_resp, &wp, Rect::from_min_max(header.min, wave.max), &on_any, tool == crate::edit::Tool::Pointer && app.audio_edit.t_drag.is_none(), t, r, &|px| tick_of(px));
    }
    let shift_click = ui.input(|i| i.modifiers.shift);
    if let Some(px) = flex_x_px {
        crate::flexedit::erase(app, t, r, &flex_hits, px, px);
    } else if area_resp.clicked() && tool == crate::edit::Tool::Pointer && area_resp.interact_pointer_pos().is_some_and(|pp| !reg.contains(pp) && crate::ateselect::click(app, &others, t, r, pp, shift_click)) {
        // (another region selected)
    } else if area_resp.clicked() {
        if let Some(pp) = area_resp.interact_pointer_pos() {
            let tk = tick_of(pp.x);
            match tool {
                crate::edit::Tool::Scissors if reg.contains(pp) => split(app, t, r, snap_tick(app, tk, px_per_tick)),
                crate::edit::Tool::Eraser if app.audio_edit.show_flex && pp.y > rbody.min.y && crate::flexedit::erase(app, t, r, &flex_hits, pp.x, pp.x) => {}
                crate::edit::Tool::Eraser if reg.contains(pp) => {
                    checkpoint(app, "Delete Region");
                    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                        if r < tr.regions.len() {
                            tr.regions.remove(r);
                        }
                    }
                    app.audio_edit.regions.remove(&(t, r));
                    app.after_edit();
                }
                crate::edit::Tool::Mute if reg.contains(pp) => {
                    checkpoint(app, "Mute Region");
                    if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                        g.muted = !g.muted;
                    }
                    app.after_edit();
                }
                crate::edit::Tool::Zoom => {
                    app.audio_edit.zoomed = true;
                    app.audio_edit.t_bar_w = (app.audio_edit.t_bar_w * 0.5).max(20.0);
                }
                _ => {
                    app.audio_edit.marquee = None;
                    if !reg.contains(pp) {
                        app.locate(snap_tick(app, tk, px_per_tick).max(0.0));
                    }
                }
            }
        }
    }
    if area_resp.double_clicked() && app.audio_edit.show_flex {
        // a double-click on a flex marker removes it
        if let Some(pp) = area_resp.interact_pointer_pos() {
            let hit = flex_hits.iter().find(|f| f.2.is_some() && (f.0 - pp.x).abs() < 4.0).and_then(|f| f.2);
            if let Some(k) = hit {
                checkpoint(app, "Delete Flex Marker");
                let mut nx = extras(app, t, r);
                if k < nx.flex.len() {
                    nx.flex.remove(k);
                }
                set_extras(app, t, r, nx);
                app.after_edit();
            }
        }
    }
    // the playhead
    let ph = x_of(app.position());
    if app.audio_edit.catch && app.playing() && (ph > main.max.x || ph < main.min.x) {
        app.audio_edit.t_scroll = app.position();
    }
    if main.x_range().contains(ph) {
        ui.painter_at(main).vline(ph, main.y_range(), Stroke::new(crate::prefs::playhead_width(), look::playhead()));
    }
    // the amplitude scale
    amp_scale(&p, amp, lane, 25.0, true, 1.0);
    p.vline(amp.max.x, amp.y_range(), Stroke::new(1.0, look::line()));
}

/// Splits an audio region at a tick (Scissors): the right part continues in the file.
fn split(app: &mut App, t: usize, r: usize, tick: f64) {
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return };
    let tick = tick.round() as u32;
    if tick <= rg.start || tick >= rg.start + rg.length {
        return;
    }
    let file = rg.audio.as_ref().map(|a| a.file.clone()).unwrap_or_default();
    let rate = rate_of(app, &file).unwrap_or(48_000) as f64;
    let x = extras(app, t, r);
    checkpoint(app, "Split Region");
    let dsec = app.seconds_at(tick as f64) - app.seconds_at(rg.start as f64);
    let mut right = rg.clone();
    right.start = tick;
    right.length = rg.start + rg.length - tick;
    right.source = None;
    right.origin = rg.source.clone().or(rg.origin.clone());
    let mut rx = x.clone();
    rx.offset = x.offset + flex_src(&x.flex, dsec * rate) as usize;
    // (Snap Edits to Zero Crossings: the right part starts where the file crosses zero; audio8.rs)
    if x.flex.is_empty() {
        let zc = app.audio_edit.zero_cross;
        rx.offset = crate::audio8::snap_frame(app.audio_edit.files.get(&file).map(|l| &l.audio), zc, rx.offset);
    }
    rx.fades.in_ms = 0;
    // the markers after the cut, from the right part's start
    let (cs, cd) = (flex_src(&x.flex, dsec * rate), dsec * rate);
    rx.flex = x.flex.iter().filter(|m| m.0 as f64 > cs + 1.0).map(|m| ((m.0 as f64 - cs).round() as usize, (m.1 as f64 - cd).round().max(1.0) as usize)).collect();
    let mut lx = x;
    lx.fades.out_ms = 0;
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return };
    if let Some(g) = tr.regions.get_mut(r) {
        g.length = tick - rg.start;
    }
    tr.regions.push(right);
    let ri = tr.regions.len() - 1;
    set_extras(app, t, r, lx);
    set_extras(app, t, ri, rx);
    app.after_edit();
}

// ---------------------------------------------------------------------------------------------
// Audio File Editor

/// A trim's change of length for the help tag: "+ 0 1 0 0" / "− 0 0 2 0".
pub fn trim_amount(d: i64, sig: (u8, u8)) -> String {
    format!("{} {}", if d < 0 { "−" } else { "+" }, crate::app::bbdt_len(d.unsigned_abs() as u32, sig))
}

fn fmt_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn frame_text(app: &App, frame: usize, rate: u32, len: bool) -> String {
    let secs = frame as f64 / rate.max(1) as f64;
    match app.audio_edit.ruler {
        Ruler::Samples => format!("{frame}"),
        Ruler::MinSec => {
            let ms = (secs * 1000.0).round() as u64;
            format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
        }
        Ruler::Smpte => {
            let fr = (secs * 30.0) as u64;
            format!("{:02}:{:02}:{:02}:{:02}", fr / 108_000, fr / 1800 % 60, fr / 30 % 60, fr % 30)
        }
        Ruler::BarsBeats => {
            let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
            let ticks = secs * app.tempo() / 60.0 * PPQ_F;
            if len { crate::app::bbdt_len(ticks as u32, sig) } else { crate::app::bbdt(ticks as u32, sig) }
        }
    }
}

fn file_editor(app: &mut App, ui: &mut egui::Ui, body: Rect, t: usize, r: usize, rg: &lg_core::Region, file: &Path) {
    let p = ui.painter_at(body);
    let x = extras(app, t, r);
    let (frames, channels, rate) = match app.audio_edit.files.get(file) {
        Some(l) => (l.audio.frames(), l.audio.channels, l.audio.rate),
        None => return,
    };
    let (reg_a, reg_b) = region_frames(app, rg, &x, rate);
    let wave_w = (body.width() - FILE_AMP_W).max(50.0) as f64;
    if app.audio_edit.fitted != Some((t, r)) {
        app.audio_edit.f_per_px = (frames.max(1) as f64 / wave_w).max(0.01);
        app.audio_edit.f_start = 0.0;
        app.audio_edit.sel = None;
    }
    // ---- the local bar
    let local = Rect::from_min_size(body.min, vec2(body.width(), LOCAL_H));
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(local.min + vec2(10.0, 0.0), vec2(420.0, LOCAL_H))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        crate::menus::local_bar(app, ui, &[("Audio File", "audiofile-AudioFile"), ("Edit", "audiofile-Edit"), ("Functions", "audiofile-Functions"), ("View", "audiofile-View")]);
    });
    let cy = local.center().y;
    let b = |x: f32, w: f32| Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
    let id = ui.scope_id().with("afe");
    let mut bx = local.min.x + 352.0;
    if icon_button(ui, b(bx, 36.0), id.with("trm"), app.audio_edit.transient_mode, "Transient Editing Mode", |p, r, c| {
        gl(p, r.center(), ph::ARROWS_OUT_LINE_HORIZONTAL, c);
    }).clicked() {
        app.audio_edit.transient_mode = !app.audio_edit.transient_mode;
    }
    bx += 40.0;
    if icon_button(ui, b(bx, 36.0), id.with("catch"), app.audio_edit.catch, "Catch Playhead", |p, r, c| gl(p, r.center(), ph::ARROW_LINE_RIGHT, c)).clicked() {
        app.audio_edit.catch = !app.audio_edit.catch;
    }
    // the tools and prelisten group, centred where there's room
    let gx = (local.center().x - 250.0).max(bx + 50.0);
    let tcx = gx + 120.0;
    {
        use crate::edit::Tool;
        let tools = [Tool::Pointer, Tool::Pencil, Tool::Zoom, Tool::Eraser, Tool::Solo];
        let cur = tools[app.audio_edit.file_tool.min(4)];
        if let Some(tl) = tool_popup(ui, b(tcx - 120.0, 56.0), id.with("tool"), cur, &tools, "Left-click Tool") {
            app.audio_edit.file_tool = tools.iter().position(|x| *x == tl).unwrap_or(0);
        }
        // the Command-click tool: the Move tool, the Pencil in Transient Editing Mode
        let tm = app.audio_edit.transient_mode;
        let tip = if tm { "Ctrl-click Tool: Pencil (marks transients)" } else { "Ctrl-click Tool: Move (drag to scroll, or move a selection)" };
        let hr = icon_button(ui, b(tcx - 60.0, 56.0), id.with("hand"), false, tip, |p, r, c| {
            gl(p, pos2(r.min.x + 14.0, r.center().y), if tm { crate::glyphs::tool(Tool::Pencil) } else { ph::HAND }, c);
            caret(p, pos2(r.max.x - 9.0, r.center().y), ph::CARET_DOWN, c);
        });
        let _ = hr;
    }
    let pre = icon_button(ui, b(tcx + 4.0, 36.0), id.with("pre"), false, "Prelisten (the selection, else the region); right-click: Preview routing", |p, r, c| gl(p, r.center(), ph::SPEAKER_SIMPLE_LOW, c));
    egui::Popup::context_menu(&pre).show_fit(crate::afepreview::menu);
    if pre.clicked() {
        prelisten(app, file);
    }
    if icon_button(ui, b(tcx + 44.0, 36.0), id.with("cyc"), app.audio_edit.prelisten_cycle, "Cycle (prelisten repeats)", |p, r, c| gl(p, r.center(), ph::REPEAT, c)).clicked() {
        app.audio_edit.prelisten_cycle = !app.audio_edit.prelisten_cycle;
    }
    let vr = b(tcx + 86.0, 110.0);
    let mut vol = app.audio_edit.prelisten_vol;
    if mini_slider(ui, vr, id.with("vol"), &mut vol, "") {
        app.audio_edit.prelisten_vol = vol;
    }
    gl(&p, pos2(vr.min.x + 8.0, cy), ph::SPEAKER_SIMPLE_NONE, look::text());
    gl(&p, pos2(vr.max.x + 10.0, cy), ph::SPEAKER_SIMPLE_HIGH, look::text());
    // the selection's start and length (else the region's) in the ruler's units
    let (s0, slen) = match app.audio_edit.sel {
        Some((a, b2)) => (a.min(b2), a.abs_diff(b2)),
        None => (reg_a, reg_b - reg_a),
    };
    let room = (local.max.x - 200.0) - (vr.max.x + 30.0);
    let rw = room.min(300.0);
    let rr = Rect::from_min_size(pos2(local.max.x - 200.0 - rw, cy - 13.0), vec2(rw, 26.0));
    if rw >= 150.0 {
        p.rect_filled(rr, 6.0, look::lcd_bg());
        p.vline(rr.center().x, rr.y_range().shrink(4.0), Stroke::new(1.0, look::line()));
        p.text(pos2(rr.center().x - 10.0, cy), Align2::RIGHT_CENTER, frame_text(app, s0, rate, false), look::regular(14.0), look::lcd_text());
        p.text(pos2(rr.max.x - 10.0, cy), Align2::RIGHT_CENTER, frame_text(app, slen, rate, true), look::regular(14.0), look::lcd_text());
    }
    // vertical (amplitude) and horizontal zoom
    let hz = Rect::from_min_size(pos2(local.max.x - 96.0, cy - 12.0), vec2(90.0, 24.0));
    let vz = Rect::from_min_size(pos2(local.max.x - 190.0, cy - 12.0), vec2(90.0, 24.0));
    let mut vzv = ((app.audio_edit.f_amp_zoom.ln()) / 32f32.ln()).clamp(0.0, 1.0);
    if mini_slider(ui, vz, id.with("vz"), &mut vzv, "↕") {
        app.audio_edit.f_amp_zoom = 32f32.powf(vzv);
    }
    let fit = frames.max(1) as f64 / wave_w;
    let lo = 0.05f64;
    let mut hzv = (1.0 - ((app.audio_edit.f_per_px / lo).ln() / (fit / lo).ln().max(1e-6))).clamp(0.0, 1.0) as f32;
    if mini_slider(ui, hz, id.with("hz"), &mut hzv, "↔") {
        app.audio_edit.zoomed = true;
        let centre = app.audio_edit.f_start + app.audio_edit.f_per_px * wave_w / 2.0;
        app.audio_edit.f_per_px = lo * (fit / lo).powf(1.0 - hzv as f64);
        app.audio_edit.f_start = (centre - app.audio_edit.f_per_px * wave_w / 2.0).max(0.0);
    }
    p.hline(local.x_range(), local.max.y, Stroke::new(1.0, look::line()));

    // ---- geometry: overview, ruler, waveform lanes, Anchor / Region / S. Loop lanes
    let ov = Rect::from_min_max(pos2(body.min.x, local.max.y + 1.0), pos2(body.max.x, local.max.y + 27.0));
    let ruler = Rect::from_min_max(pos2(body.min.x + FILE_AMP_W, ov.max.y + 1.0), pos2(body.max.x, ov.max.y + 26.0));
    let lanes_h = 16.0;
    let lanes = Rect::from_min_max(pos2(body.min.x, body.max.y - 3.0 * lanes_h), body.max);
    let wave = Rect::from_min_max(pos2(body.min.x + FILE_AMP_W, ruler.max.y), pos2(body.max.x, lanes.min.y));
    let amp = Rect::from_min_max(pos2(body.min.x, ruler.min.y), pos2(wave.min.x, lanes.min.y));
    p.rect_filled(ov, 0.0, overview_bg());
    p.rect_filled(Rect::from_min_max(pos2(body.min.x, ruler.min.y), ruler.max), 0.0, file_ruler_bg());
    p.rect_filled(wave, 0.0, file_bg());
    p.rect_filled(amp, 0.0, amp_bg());
    // scroll and zoom
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| wave.contains(h) || ruler.contains(h));
    let wave_w = wave.width() as f64;
    if hover {
        let (sd, zoom, cmd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command));
        let at = ui.input(|i| i.pointer.hover_pos()).map_or(wave.center().x, |h| h.x);
        let z = if cmd && sd.y != 0.0 { 1.0 + sd.y * 0.003 } else { zoom };
        if (z - 1.0).abs() > 0.001 {
            app.audio_edit.zoomed = true;
            let anchor = app.audio_edit.f_start + (at - wave.min.x) as f64 * app.audio_edit.f_per_px;
            app.audio_edit.f_per_px = (app.audio_edit.f_per_px / z as f64).clamp(lo, fit.max(lo));
            app.audio_edit.f_start = (anchor - (at - wave.min.x) as f64 * app.audio_edit.f_per_px).max(0.0);
        } else {
            let d = if sd.x != 0.0 { sd.x } else { sd.y };
            app.audio_edit.f_start = (app.audio_edit.f_start - d as f64 * app.audio_edit.f_per_px).clamp(0.0, (frames as f64 - wave_w * app.audio_edit.f_per_px).max(0.0));
        }
    }
    let (fs, fpp) = (app.audio_edit.f_start, app.audio_edit.f_per_px);
    let x_of = move |f: f64| wave.min.x + ((f - fs) / fpp) as f32;
    let f_of = move |x: f32| (fs + (x - wave.min.x) as f64 * fpp).max(0.0);
    // the overview: the whole file, the visible area boxed
    if let Some(l) = app.audio_edit.files.get(file) {
        let n = ov.width() as usize;
        let per = frames as f64 / n.max(1) as f64;
        let cols = l.overview.columns(&l.audio.data, None, 0.0, per, n);
        let mid = ov.center().y;
        for (k, (mn, mx)) in cols.iter().enumerate() {
            let xk = ov.min.x + k as f32 + 0.5;
            let (a, bb) = (mid - mx * ov.height() * 0.45, mid - mn * ov.height() * 0.45);
            p.vline(xk, a..=bb.max(a + 1.0), Stroke::new(1.0, file_wave()));
        }
        let vis = Rect::from_min_max(pos2(ov.min.x + (fs / per) as f32, ov.min.y + 1.0), pos2(ov.min.x + ((fs + wave_w * fpp) / per) as f32, ov.max.y - 1.0));
        p.rect_filled(vis, 0.0, Color32::from_white_alpha(28));
        p.rect_stroke(vis, 0.0, Stroke::new(1.0, Color32::from_gray(0xc0)), egui::StrokeKind::Inside);
    }
    let ov_resp = ui.interact(ov, id.with("ov"), Sense::click_and_drag());
    if ov_resp.drag_started() || ov_resp.clicked() {
        app.audio_edit.f_drag = Some(FDrag::Overview);
    }
    if let (true, Some(pp)) = (ov_resp.dragged() || ov_resp.clicked(), ov_resp.interact_pointer_pos()) {
        let per = frames as f64 / ov.width().max(1.0) as f64;
        let centre = (pp.x - ov.min.x) as f64 * per;
        app.audio_edit.f_start = (centre - wave_w * fpp / 2.0).clamp(0.0, (frames as f64 - wave_w * fpp).max(0.0));
    }
    // the ruler: nice steps at least 90 points apart
    let rp = ui.painter_at(ruler);
    let unit = match app.audio_edit.ruler {
        Ruler::Samples => 1.0,
        _ => rate as f64 / 1000.0,
    };
    let want = 90.0 * fpp / unit;
    let mag = 10f64.powf(want.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= want).unwrap_or(10.0 * mag) * unit;
    let mut f = (fs / step).floor() * step;
    while x_of(f) < ruler.max.x {
        let xk = x_of(f);
        if xk >= ruler.min.x - 1.0 {
            rp.vline(xk, ruler.min.y + 12.0..=ruler.max.y, Stroke::new(1.0, scale_text()));
            let label = match app.audio_edit.ruler {
                Ruler::Samples => fmt_thousands(f.round() as u64),
                _ => frame_text(app, f.round() as usize, rate, false),
            };
            rp.text(pos2(xk, ruler.min.y + 7.0), Align2::CENTER_CENTER, label, look::regular(11.5), look::text());
            for k in 1..5 {
                let xs = x_of(f + step * k as f64 / 5.0);
                rp.vline(xs, ruler.max.y - 4.0..=ruler.max.y, Stroke::new(1.0, look::text_dim()));
            }
            ui.painter_at(wave).vline(xk, wave.y_range(), Stroke::new(1.0, pick(0x444444, 0xdddddd)));
        }
        f += step;
    }
    // the region's start bracket in the ruler
    let rsx = x_of(reg_a as f64);
    if ruler.x_range().contains(rsx) {
        rp.line_segment([pos2(rsx, ruler.max.y - 10.0), pos2(rsx, ruler.max.y)], Stroke::new(1.5, Color32::from_gray(0xd8)));
        rp.line_segment([pos2(rsx, ruler.max.y - 10.0), pos2(rsx + 4.0, ruler.max.y - 13.0)], Stroke::new(1.5, Color32::from_gray(0xd8)));
    }
    // the waveform: a lane per channel
    let wp = ui.painter_at(wave);
    // outside the region: darker
    let dim = Color32::from_black_alpha(60);
    wp.rect_filled(Rect::from_min_max(wave.min, pos2(x_of(reg_a as f64).max(wave.min.x), wave.max.y)), 0.0, dim);
    wp.rect_filled(Rect::from_min_max(pos2(x_of(reg_b as f64).min(wave.max.x), wave.min.y), wave.max), 0.0, dim);
    // the selection
    if let Some((a, b2)) = app.audio_edit.sel {
        let sr = Rect::from_min_max(pos2(x_of(a.min(b2) as f64), wave.min.y), pos2(x_of(a.max(b2) as f64).max(x_of(a.min(b2) as f64) + 1.0), wave.max.y));
        wp.rect_filled(sr, 0.0, pick(0x6a6a6c, 0xc4d6f0));
    }
    let lane_h = wave.height() / channels.max(1) as f32;
    let zoom = app.audio_edit.f_amp_zoom;
    if let Some(l) = app.audio_edit.files.get(file) {
        let n = wave.width().ceil() as usize;
        for ch in 0..channels {
            let lane = Rect::from_min_size(pos2(wave.min.x, wave.min.y + ch as f32 * lane_h), vec2(wave.width(), lane_h));
            let mid = lane.center().y;
            let half = lane.height() / 2.0 - 2.0;
            if fpp < 2.0 {
                // close up: the samples joined, or with Sample & Hold each held until the next
                let mut pts = Vec::new();
                let f0 = fs.floor() as usize;
                let f1 = (fs + wave_w * fpp).ceil() as usize + 1;
                for fr in f0..f1.min(frames) {
                    let v = (l.audio.at(fr, ch) * zoom).clamp(-1.0, 1.0);
                    pts.push(pos2(x_of(fr as f64), mid - v * half));
                }
                if app.audio_edit.sample_hold {
                    pts = hold_steps(&pts, x_of(f1.min(frames) as f64));
                }
                if fpp < 0.2 {
                    for q in pts.iter().step_by(if app.audio_edit.sample_hold { 2 } else { 1 }) {
                        wp.circle_filled(*q, 2.0, file_wave());
                    }
                }
                wp.add(egui::Shape::line(pts, Stroke::new(1.2, file_wave())));
            } else {
                let cols = l.overview.columns(&l.audio.data, Some(ch), fs, fpp, n);
                for (k, (mn, mx)) in cols.iter().enumerate() {
                    let xk = wave.min.x + k as f32 + 0.5;
                    let a = mid - (mx * zoom).clamp(-1.0, 1.0) * half;
                    let bb = mid - (mn * zoom).clamp(-1.0, 1.0) * half;
                    wp.vline(xk, a..=bb.max(a + 1.0), Stroke::new(1.0, file_wave()));
                }
            }
            wp.hline(lane.x_range(), mid, Stroke::new(1.0, file_wave()));
            if ch > 0 {
                wp.hline(lane.x_range(), lane.min.y, Stroke::new(1.0, look::line()));
            }
            let steps = if lane.height() > 220.0 { 20.0 } else if lane.height() > 110.0 { 50.0 } else { 100.0 };
            amp_scale(&p, amp, Rect::from_min_max(pos2(amp.min.x, lane.min.y + 2.0), pos2(amp.max.x, lane.max.y - 2.0)), steps, app.audio_edit.amp_percent, zoom);
        }
    }
    // transients (Transient Editing Mode)
    let mut tr_hits: Vec<(f32, usize)> = Vec::new();
    if app.audio_edit.transient_mode {
        let trs = transients(app, file);
        for (k, fr) in trs.iter().enumerate() {
            let xk = x_of(*fr as f64);
            if wave.x_range().contains(xk) {
                wp.vline(xk, wave.y_range(), Stroke::new(1.0, Color32::from_rgb(0x9a, 0x9a, 0xff)));
                wp.add(egui::Shape::convex_polygon(vec![pos2(xk - 4.0, wave.min.y), pos2(xk + 4.0, wave.min.y), pos2(xk, wave.min.y + 6.0)], Color32::from_rgb(0x9a, 0x9a, 0xff), Stroke::NONE));
                tr_hits.push((xk, k));
            }
        }
    }
    // the playhead (where the project's playhead is in the file)
    let ph_sec = app.seconds_at(app.position()) - app.seconds_at(rg.start as f64);
    let ph_f = x.offset as f64 + ph_sec * rate as f64;
    if ph_sec >= 0.0 && wave.x_range().contains(x_of(ph_f)) {
        wp.vline(x_of(ph_f), wave.y_range(), Stroke::new(crate::prefs::playhead_width(), look::playhead()));
    }
    if (app.audio_edit.catch || app.audio_edit.f_scroll_in_play) && app.playing() && (x_of(ph_f) > wave.max.x || x_of(ph_f) < wave.min.x) && ph_sec >= 0.0 {
        app.audio_edit.f_start = ph_f;
    }
    // ---- the lanes: Anchor, Region, S. Loop
    let lane_rect = |k: usize| Rect::from_min_size(pos2(lanes.min.x, lanes.min.y + k as f32 * lanes_h), vec2(lanes.width(), lanes_h));
    // (Flex on: no Anchor area)
    let flex_on = crate::flex::track(app, t).on;
    for (k, name) in ["Anchor", "Region", "S. Loop"].iter().enumerate() {
        if k == 0 && flex_on {
            continue;
        }
        let lr = lane_rect(k);
        let label = Rect::from_min_max(lr.min, pos2(wave.min.x, lr.max.y));
        p.rect_filled(lr, 0.0, lane_bg());
        p.rect_filled(label, 0.0, lane_label_bg());
        p.text(pos2(label.min.x + 4.0, lr.center().y), Align2::LEFT_CENTER, *name, look::regular(11.0), look::text());
        p.hline(lr.x_range(), lr.min.y, Stroke::new(1.0, look::line()));
    }
    let lp = ui.painter_at(Rect::from_min_max(pos2(wave.min.x, lanes.min.y), lanes.max));
    // the anchor (a small flag at the region's anchor)
    let ax = if flex_on { f32::NAN } else { x_of((x.offset + x.anchor) as f64) };
    let al = lane_rect(0);
    if !flex_on {
        lp.vline(ax, al.y_range(), Stroke::new(1.5, look::text()));
        lp.add(egui::Shape::convex_polygon(vec![pos2(ax, al.min.y + 2.0), pos2(ax + 7.0, al.min.y + 6.0), pos2(ax, al.min.y + 10.0)], look::text(), Stroke::NONE));
    }
    // the region
    let rl = lane_rect(1);
    let rbar = Rect::from_min_max(pos2(x_of(reg_a as f64), rl.min.y + 1.0), pos2(x_of(reg_b as f64), rl.max.y));
    lp.rect_filled(rbar, 0.0, region_lane());
    lp.with_clip_rect(rbar.intersect(lanes)).text(pos2(rbar.min.x.max(wave.min.x) + 4.0, rl.center().y), Align2::LEFT_CENTER, &rg.name, look::semibold(12.0), Color32::WHITE);
    // the sample loop
    if let Some((a, b2)) = app.audio_edit.sample_loop {
        let sl = lane_rect(2);
        let lr = Rect::from_min_max(pos2(x_of(a as f64), sl.min.y + 1.0), pos2(x_of(b2 as f64), sl.max.y));
        lp.rect_filled(lr, 0.0, Color32::from_rgb(0xc8, 0x9a, 0x2a));
    }
    // ---- gestures
    let lanes_resp = ui.interact(Rect::from_min_max(pos2(wave.min.x, lanes.min.y), lanes.max), id.with("lanes"), Sense::click_and_drag());
    if let Some(h) = lanes_resp.hover_pos() {
        if (h.x - ax).abs() < 5.0 && al.y_range().contains(h.y) || rl.y_range().contains(h.y) && ((h.x - rbar.min.x).abs() < 5.0 || (h.x - rbar.max.x).abs() < 5.0) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
    }
    if lanes_resp.drag_started() {
        // where the press was (the drag starts a few points later)
        if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(lanes_resp.interact_pointer_pos()) {
            let d = if al.y_range().contains(pp.y) && !flex_on {
                Some(FDrag::Anchor)
            } else if rl.y_range().contains(pp.y) && (pp.x - rbar.min.x).abs() < 8.0 {
                Some(FDrag::RegionStart { offset: x.offset, start: rg.start })
            } else if rl.y_range().contains(pp.y) && (pp.x - rbar.max.x).abs() < 8.0 {
                Some(FDrag::RegionEnd)
            } else {
                None
            };
            if let Some(d) = d {
                checkpoint(app, if matches!(d, FDrag::Anchor) { "Move Anchor" } else { "Resize Region" });
                app.audio_edit.f_drag = Some(d);
            }
        }
    }
    let wave_resp = ui.interact(wave, id.with("wave"), Sense::click_and_drag());
    let (cmd, alt, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.alt, i.modifiers.shift));
    // the Left-click tool (0 Pointer, 1 Pencil, 2 Zoom, 3 Eraser); the Command-click tool:
    // the Move tool (scrolls, moves a selection), the Pencil in Transient Editing Mode
    let tool = app.audio_edit.file_tool;
    let cmd_pencil = cmd && app.audio_edit.transient_mode;
    let sel0 = app.audio_edit.sel;
    let in_sel = move |x: f32| sel0.is_some_and(|(a, b2)| {
        let f = f_of(x);
        a != b2 && f >= a.min(b2) as f64 && f <= a.max(b2) as f64
    });
    if let Some(h) = wave_resp.hover_pos() {
        if app.audio_edit.transient_mode && tr_hits.iter().any(|t| (t.0 - h.x).abs() < 4.0) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if matches!(app.audio_edit.f_drag, Some(FDrag::MoveSel { .. })) || (alt || cmd) && in_sel(h.x) {
            // moving a selection: the two-headed arrow
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if cmd && !cmd_pencil {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
    let snap_zero = |app: &App, fr: usize| -> usize {
        if !app.audio_edit.zero_cross {
            return fr;
        }
        app.audio_edit.files.get(file).map_or(fr, |l| lg_audio::ops::zero_crossing(&l.audio, fr, (fpp * 6.0).max(32.0) as usize))
    };
    let lane_h = wave.height() / channels.max(1) as f32;
    let value_at = move |y: f32, ch: usize| -> f32 {
        let mid = wave.min.y + (ch as f32 + 0.5) * lane_h;
        let half = (lane_h / 2.0 - 2.0).max(1.0);
        ((mid - y) / half / zoom).clamp(-1.0, 1.0)
    };
    let lane_of = move |y: f32| (((y - wave.min.y) / lane_h).floor().max(0.0) as usize).min(channels.saturating_sub(1));
    // the Solo tool: dragging scrubs the audio under the pointer; with Option the selection
    // grows over the scrubbed stretch (from where the drag began)
    let solo = tool == 4 && !cmd;
    if solo {
        if let Some(pp) = wave_resp.interact_pointer_pos() {
            let now = (f_of(pp.x).max(0.0) as usize).min(frames);
            if wave_resp.drag_started() {
                let at = ui.input(|i| i.pointer.press_origin()).map_or(now, |o| (f_of(o.x).max(0.0) as usize).min(frames));
                app.audio_edit.scrub_at = Some(at);
                app.audio_edit.solo_from = Some(at);
            } else if wave_resp.dragged() {
                if let Some(prev) = app.audio_edit.scrub_at.filter(|p| *p != now) {
                    let dt = ui.input(|i| i.stable_dt).clamp(0.008, 0.1);
                    scrub(app, file, prev, now, dt);
                    app.audio_edit.scrub_at = Some(now);
                }
                if alt {
                    if let Some(a) = app.audio_edit.solo_from {
                        app.audio_edit.sel = Some(solo_selection(app.audio_edit.sel, a, now));
                    }
                }
            }
        }
        if wave_resp.drag_stopped() {
            app.audio_edit.scrub_at = None;
            app.audio_edit.solo_from = None;
        }
    }
    if wave_resp.drag_started() && !solo {
        // where the press was (the drag starts a few points later)
        if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(wave_resp.interact_pointer_pos()) {
            let hit = tr_hits.iter().find(|t| (t.0 - pp.x).abs() < 4.0).map(|t| t.1);
            let sel_now = app.audio_edit.sel;
            app.audio_edit.f_drag = Some(if cmd && !cmd_pencil && in_sel(pp.x) || alt && !shift && in_sel(pp.x) {
                let (a, b2) = sel_now.unwrap_or((0, 0));
                FDrag::MoveSel { a: a.min(b2), b: a.max(b2), from: f_of(pp.x) as usize }
            } else if cmd && !cmd_pencil {
                FDrag::Scroll { frame: fs, x: pp.x }
            } else if app.audio_edit.transient_mode && tool == 3 {
                FDrag::EraseTransients
            } else if let Some(k) = hit {
                FDrag::Transient { index: k }
            } else if tool == 1 && !app.audio_edit.transient_mode && !cmd {
                // the Pencil: close up only (where the samples show), never Apple Loops
                if let Some(why) = locked(app, file) {
                    app.tell(why);
                    FDrag::Overview
                } else if fpp >= 2.0 {
                    app.tell("Zoom in to draw with the Pencil");
                    FDrag::Overview
                } else if let Some(l) = app.audio_edit.files.get(file) {
                    let fr = (f_of(pp.x).round() as usize).min(frames.saturating_sub(1));
                    let ch = (!alt).then(|| lane_of(pp.y));
                    let v = value_at(pp.y, ch.unwrap_or(0));
                    app.audio_edit.pencil = Some(Pencil { file: file.to_path_buf(), before: l.audio.clone(), ch, first: fr, last: fr, last_v: v });
                    pencil_to(app, fr + 1, v);
                    FDrag::Pencil
                } else {
                    FDrag::Overview
                }
            } else {
                let fr = snap_zero(app, f_of(pp.x).round() as usize).min(frames);
                let from = match (shift, sel_now) {
                    // Shift: the nearer boundary moves; Option-Shift: the farther one
                    (true, Some((a, b2))) => {
                        let near_a = fr.abs_diff(a.min(b2)) <= fr.abs_diff(a.max(b2));
                        if near_a != alt { a.max(b2) } else { a.min(b2) }
                    }
                    _ => fr,
                };
                FDrag::Select { from }
            });
        }
    }
    if let Some(d) = app.audio_edit.f_drag {
        let pp = wave_resp.interact_pointer_pos().or(lanes_resp.interact_pointer_pos());
        if let (true, Some(pp)) = (wave_resp.dragged() || lanes_resp.dragged(), pp) {
            let fr = f_of(pp.x).round().clamp(0.0, frames as f64) as usize;
            match d {
                FDrag::Select { from } => {
                    let fr = snap_zero(app, fr);
                    app.audio_edit.sel = Some((from.min(fr), from.max(fr)));
                    app.help_tag = Some(vec![("Start:".into(), frame_text(app, from.min(fr), rate, false)), ("Length:".into(), frame_text(app, from.abs_diff(fr), rate, true))]);
                    // drag past the edges: scroll
                    if pp.x > wave.max.x - 4.0 || pp.x < wave.min.x + 4.0 {
                        let dir = if pp.x > wave.max.x - 4.0 { 1.0 } else { -1.0 };
                        app.audio_edit.f_start = (app.audio_edit.f_start + dir * 8.0 * fpp).clamp(0.0, (frames as f64 - wave_w * fpp).max(0.0));
                    }
                }
                FDrag::MoveSel { a, b, from } => {
                    // the selection moved, its length kept
                    let len = b - a;
                    let na = (a as i64 + fr as i64 - from as i64).clamp(0, (frames - len.min(frames)) as i64) as usize;
                    let na = snap_zero(app, na);
                    app.audio_edit.sel = Some((na, na + len));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    app.help_tag = Some(vec![("Start:".into(), frame_text(app, na, rate, false)), ("Length:".into(), frame_text(app, len, rate, true))]);
                }
                FDrag::Pencil => {
                    let ch = app.audio_edit.pencil.as_ref().and_then(|p| p.ch).unwrap_or(0);
                    pencil_to(app, fr, value_at(pp.y, ch));
                }
                FDrag::EraseTransients => {
                    let gone: Vec<usize> = tr_hits.iter().filter(|t| (t.0 - pp.x).abs() < 4.0).map(|t| t.1).collect();
                    if let (false, Some(tr)) = (gone.is_empty(), app.audio_edit.files.get_mut(file).and_then(|l| l.transients.as_mut())) {
                        let keep: Vec<usize> = tr.iter().enumerate().filter(|(k, _)| !gone.contains(k)).map(|(_, v)| *v).collect();
                        let lost: Vec<usize> = tr.iter().copied().filter(|v| !keep.contains(v)).collect();
                        *tr = keep;
                        invalidate(file, &lost);
                    }
                }
                FDrag::Scroll { frame, x: x0 } => {
                    app.audio_edit.f_start = (frame - (pp.x - x0) as f64 * fpp).clamp(0.0, (frames as f64 - wave_w * fpp).max(0.0));
                }
                FDrag::Anchor => {
                    let mut nx = extras(app, t, r);
                    nx.anchor = fr.saturating_sub(nx.offset).min(reg_b - reg_a);
                    set_extras(app, t, r, nx);
                }
                FDrag::RegionStart { offset, start } => {
                    let fr = snap_zero(app, fr).min(reg_b.saturating_sub(1));
                    let mut nx = extras(app, t, r);
                    nx.offset = fr;
                    set_extras(app, t, r, nx);
                    // the region's audio stays where it plays: its start moves with the offset
                    let dsec = (fr as f64 - offset as f64) / rate as f64;
                    let end_tick = (rg.start + rg.length) as f64;
                    let ns = crate::smarttempo::tick_at(app, app.seconds_at(start as f64) + dsec).max(0.0);
                    if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                        g.start = ns.round() as u32;
                        g.length = (end_tick - ns).round().max(1.0) as u32;
                    }
                }
                FDrag::RegionEnd => {
                    let fr = snap_zero(app, fr).max(reg_a + 1);
                    let secs = (fr - x.offset) as f64 / rate as f64;
                    let s0 = app.seconds_at(rg.start as f64);
                    let end = crate::smarttempo::tick_at(app, s0 + secs);
                    if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                        g.length = (end - g.start as f64).round().max(1.0) as u32;
                    }
                }
                FDrag::Transient { index } => {
                    if let Some(l) = app.audio_edit.files.get_mut(file) {
                        if let Some(tr) = l.transients.as_mut() {
                            if index < tr.len() {
                                tr[index] = fr;
                            }
                        }
                    }
                }
                FDrag::Overview => {}
            }
        }
        if wave_resp.drag_stopped() || lanes_resp.drag_stopped() || ov_resp.drag_stopped() {
            app.audio_edit.f_drag = None;
            if matches!(d, FDrag::RegionStart { .. } | FDrag::RegionEnd) {
                app.after_edit();
            }
            if matches!(d, FDrag::Pencil) {
                pencil_done(app);
            }
            if let (FDrag::Transient { .. }, Some(l)) = (d, app.audio_edit.files.get_mut(file)) {
                if let Some(tr) = l.transients.as_mut() {
                    tr.sort_unstable();
                }
            }
        }
    }
    if wave_resp.clicked() {
        if let Some(pp) = wave_resp.interact_pointer_pos() {
            let hit = tr_hits.iter().find(|t| (t.0 - pp.x).abs() < 4.0).map(|t| t.1);
            let sel_now = app.audio_edit.sel.filter(|s| s.0 != s.1);
            if app.audio_edit.transient_mode && (tool == 1 || cmd_pencil) {
                // the Pencil: the strongest transient near the click marked, else a marker there
                let fr = (f_of(pp.x) as usize).min(frames);
                let near = app.audio_edit.files.get(file).map_or(fr, |l| strongest_transient(&l.audio, fr, (rate / 50) as usize));
                if let Some(tr) = app.audio_edit.files.get_mut(file).and_then(|l| l.transients.as_mut()) {
                    if !tr.contains(&near) {
                        tr.push(near);
                        tr.sort_unstable();
                    }
                }
            } else if app.audio_edit.transient_mode && tool == 3 {
                // the Eraser: the marker clicked goes
                if let (Some(k), Some(tr)) = (hit, app.audio_edit.files.get_mut(file).and_then(|l| l.transients.as_mut())) {
                    let v = tr.remove(k);
                    invalidate(file, &[v]);
                }
            } else if let (true, Some((a, b2))) = (shift, sel_now) {
                // Shift-click: the nearer boundary to here; Option-Shift-click: the farther one
                let fr = snap_zero(app, (f_of(pp.x).round() as usize).min(frames));
                let (lo, hi) = (a.min(b2), a.max(b2));
                let near_lo = fr.abs_diff(lo) <= fr.abs_diff(hi);
                app.audio_edit.sel = Some(if near_lo != alt { (fr.min(hi), fr.max(hi)) } else { (lo.min(fr), lo.max(fr)) });
            } else {
                match tool {
                    2 => {
                        app.audio_edit.zoomed = true;
                        let anchor = f_of(pp.x);
                        let k = if alt { 2.0 } else { 0.5 };
                        app.audio_edit.f_per_px = (fpp * k).clamp(lo, fit.max(lo));
                        app.audio_edit.f_start = (anchor - (pp.x - wave.min.x) as f64 * app.audio_edit.f_per_px).max(0.0);
                    }
                    _ => {
                        app.audio_edit.sel = None;
                        // the playhead to where the file plays on the timeline
                        let fr = f_of(pp.x);
                        let s = app.seconds_at(rg.start as f64) + (fr - x.offset as f64) / rate as f64;
                        if s >= 0.0 {
                            let tk = crate::smarttempo::tick_at(app, s);
                            app.locate(tk);
                        }
                    }
                }
            }
        }
    }
    if wave_resp.double_clicked() && app.audio_edit.transient_mode {
        // a double-click on a marker (Pointer or Pencil) deletes it; between two markers it
        // selects the audio between them
        if let Some(pp) = wave_resp.interact_pointer_pos() {
            let hit = tr_hits.iter().find(|t| (t.0 - pp.x).abs() < 4.0).map(|t| t.1);
            let fr = f_of(pp.x) as usize;
            if let Some(tr) = app.audio_edit.files.get_mut(file).and_then(|l| l.transients.as_mut()) {
                match hit {
                    Some(k) => {
                        let v = tr.remove(k);
                        invalidate(file, &[v]);
                    }
                    None => {
                        let a = tr.iter().rev().find(|&&v| v <= fr).copied().unwrap_or(0);
                        let b2 = tr.iter().find(|&&v| v > fr).copied().unwrap_or(frames);
                        app.audio_edit.sel = Some((a, b2));
                    }
                }
            }
        }
    }
    // the shortcut menus: the waveform's, the ruler's (its units), the amplitude scale's
    wave_resp.context_menu_fit(|ui| {
        let mut z = app.audio_edit.zero_cross;
        if ui.checkbox(&mut z, "Snap Edits to Zero Crossings").clicked() {
            app.audio_edit.zero_cross = z;
            ui.close();
        }
        let mut tm = app.audio_edit.transient_mode;
        if ui.checkbox(&mut tm, "Transient Editing Mode").clicked() {
            app.audio_edit.transient_mode = tm;
            ui.close();
        }
    });
    let ruler_resp = ui.interact(ruler, id.with("ruler"), Sense::click_and_drag());
    ruler_resp.context_menu_fit(|ui| {
        for (n, u) in [("Samples", Ruler::Samples), ("Min:Sec:Ms", Ruler::MinSec), ("SMPTE Time", Ruler::Smpte), ("Bars/Beats", Ruler::BarsBeats)] {
            if ui.add(egui::Button::selectable(app.audio_edit.ruler == u, n)).clicked() {
                app.audio_edit.ruler = u;
                ui.close();
            }
        }
    });
    let amp_resp = ui.interact(amp, id.with("ampscale"), Sense::click());
    amp_resp.context_menu_fit(|ui| {
        for (n, pc) in [("Amplitude Percentage", true), ("Amplitude Sample Value", false)] {
            if ui.add(egui::Button::selectable(app.audio_edit.amp_percent == pc, n)).clicked() {
                app.audio_edit.amp_percent = pc;
                ui.close();
            }
        }
    });
    // the ruler: a double-click plays from there (again: stops); click-hold and move scrubs
    if ruler_resp.double_clicked() {
        if let Some(pp) = ruler_resp.interact_pointer_pos() {
            play_from(app, file, "afe-ruler", (f_of(pp.x) as usize).min(frames));
        }
    }
    if ruler_resp.dragged() {
        if let (Some(pp), Some(prev)) = (ruler_resp.interact_pointer_pos(), app.audio_edit.scrub_at) {
            let now = (f_of(pp.x) as usize).min(frames);
            if now != prev {
                let dt = ui.input(|i| i.stable_dt).clamp(0.008, 0.1);
                scrub(app, file, prev, now, dt);
                app.audio_edit.scrub_at = Some(now);
            }
        } else if let Some(pp) = ruler_resp.interact_pointer_pos() {
            app.audio_edit.scrub_at = Some((f_of(pp.x) as usize).min(frames));
        }
    }
    if ruler_resp.drag_stopped() {
        app.audio_edit.scrub_at = None;
    }
    // the overview: a double-click plays from there; click-hold plays until released
    let ov_frame = |x: f32| (((x - ov.min.x) as f64 * frames as f64 / ov.width().max(1.0) as f64) as usize).min(frames);
    if ov_resp.double_clicked() {
        if let Some(pp) = ov_resp.interact_pointer_pos() {
            play_from(app, file, "afe-ov", ov_frame(pp.x));
        }
    }
    let held = ui.input(|i| i.pointer.primary_down() && i.pointer.press_start_time().is_some_and(|t0| i.time - t0 > 0.4) && i.pointer.press_origin().is_some_and(|o| ov.contains(o)) && !i.pointer.is_decidedly_dragging());
    if held && !app.audio_edit.ov_hold {
        app.audio_edit.ov_hold = true;
        if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
            play_from(app, file, "afe-ovhold", ov_frame(o.x));
        }
    } else if app.audio_edit.ov_hold && !ui.input(|i| i.pointer.primary_down()) {
        app.audio_edit.ov_hold = false;
        app.preview.stop();
    }
    if app.audio_edit.ov_hold {
        // the Preview pointer: where the preview is in the file
        if let Some(fr) = app.audio_edit.preview_frame(app.ctx.input(|i| i.time), rate) {
            let xk = ov.min.x + (fr as f64 / frames.max(1) as f64) as f32 * ov.width();
            p.vline(xk, ov.y_range(), Stroke::new(1.5, Color32::from_rgb(0x3a, 0x9a, 0xff)));
        }
    }
    // Cycle on: the looped preview follows the selection as it changes
    if app.audio_edit.prelisten_cycle && app.audio_edit.sel != app.audio_edit.looped_sel && app.preview.is_playing(&format!("afe:{}", file.display()), app.ctx.input(|i| i.time)) && app.audio_edit.f_drag.is_none() {
        app.preview.stop();
        prelisten(app, file);
    }
    p.vline(amp.max.x, amp.y_range(), Stroke::new(1.0, look::line()));
}

/// The selection, else the region (frames).
fn sel_or_region(app: &mut App, file: &Path) -> Option<Range<usize>> {
    // the Smart Tempo Editor: its selected beats
    if app.audio_edit.tab == Tab::SmartTempo {
        let secs = app.audio_edit.st.maps.get(file).and_then(|a| crate::stextra::sel_secs(&a.map.beats, app.audio_edit.st.range));
        if let (Some((s0, s1)), Some(rate)) = (secs, load(app, file).map(|l| l.audio.rate)) {
            return Some((s0 * rate as f64) as usize..(s1 * rate as f64) as usize);
        }
    }
    if let Some((a, b)) = app.audio_edit.sel.filter(|s| s.0 != s.1) {
        return Some(a.min(b)..a.max(b));
    }
    let (t, r, rg, _) = selected(app)?;
    let x = extras(app, t, r);
    let rate = load(app, file)?.audio.rate;
    let (a, b) = region_frames(app, &rg, &x, rate);
    Some(a..b)
}

/// Prelisten (the Preview button, Option-Space Play/Stop Selection): the selection (else the
/// region) played once, or looped with Cycle on; again: stops.
fn prelisten(app: &mut App, file: &Path) {
    let Some(range) = sel_or_region(app, file) else { return };
    let Some(rate) = load(app, file).map(|l| l.audio.rate) else { return };
    let vol = crate::afepreview::routed_gain(app, file, app.audio_edit.prelisten_vol * app.audio_edit.prelisten_vol * 1.6 * crate::stextra::balance_gains(app.audio_edit.st.balance).0);
    let id = format!("afe:{}", file.display());
    let seg = (range.start as f64 / rate as f64, (range.end - range.start) as f64 / rate as f64);
    crate::preview::toggle(app, &id, file, vol, Some(seg), app.audio_edit.prelisten_cycle);
    app.audio_edit.looped_sel = app.audio_edit.sel;
    app.audio_edit.preview_start = Some((range.start, app.ctx.input(|i| i.time)));
}

/// Option-drag with the Solo tool: the selection grows to take in the scrubbed stretch
/// (`from` .. `now`), keeping what was selected before.
pub fn solo_selection(sel: Option<(usize, usize)>, from: usize, now: usize) -> (usize, usize) {
    let (a, b) = (from.min(now), from.max(now));
    match sel.filter(|s| s.0 != s.1) {
        Some((x, y)) => (a.min(x.min(y)), b.max(x.max(y))),
        None => (a, b),
    }
}

/// Plays the file from `frame` to its end (`id`: the same one again stops it).
fn play_from(app: &mut App, file: &Path, id: &str, frame: usize) {
    let Some(l) = load(app, file) else { return };
    let (rate, frames) = (l.audio.rate, l.audio.frames());
    let vol = crate::afepreview::routed_gain(app, file, app.audio_edit.prelisten_vol * app.audio_edit.prelisten_vol * 1.6);
    let seg = (frame as f64 / rate as f64, frames.saturating_sub(frame) as f64 / rate as f64);
    crate::preview::toggle(app, &format!("{id}:{}", file.display()), file, vol, Some(seg), false);
    app.audio_edit.preview_start = Some((frame, app.ctx.input(|i| i.time)));
}

/// Scrubbing: the audio the pointer passed over (`from` to `to`, backwards when moving left)
/// squeezed into the time the move took, so it follows the pointer's speed and direction.
fn scrub(app: &mut App, file: &Path, from: usize, to: usize, dt: f32) {
    let Some(l) = load(app, file) else { return };
    let (a, b) = (from.min(to), from.max(to).min(l.audio.frames()));
    if b <= a {
        return;
    }
    let mut part = crate::aloops::to_engine(&l.audio.slice(a..b));
    if to < from {
        let frames: Vec<[f32; 2]> = part.chunks(2).rev().map(|f| [f[0], f.get(1).copied().unwrap_or(f[0])]).collect();
        part = frames.into_iter().flatten().collect();
    }
    let want = ((dt as f64 * 48_000.0) as usize).max(64);
    let out = lg_audio::stretch::resample(&part, 2, want);
    let vol = app.audio_edit.prelisten_vol * app.audio_edit.prelisten_vol * 1.6;
    crate::preview::play_samples(app, "afe-scrub", out, vol);
}

/// The strongest transient near `fr` (within `win` frames): the biggest rise in level; `fr`
/// itself when there's none.
pub fn strongest_transient(a: &AudioFile, fr: usize, win: usize) -> usize {
    let c = a.channels.max(1);
    let n = a.frames();
    let (lo, hi) = (fr.saturating_sub(win), (fr + win).min(n));
    let level = |f: usize| (0..c).map(|ch| a.data[f * c + ch].abs()).fold(0f32, f32::max);
    let step = 32usize;
    let mut best = (0f32, fr);
    let mut f = lo + step;
    while f + step <= hi {
        let before = (f - step..f).map(level).fold(0f32, f32::max);
        let after = (f..f + step).map(level).fold(0f32, f32::max);
        let rise = after - before;
        if rise > best.0 {
            best = (rise, f);
        }
        f += step / 2;
    }
    if best.0 > 0.05 { best.1 } else { fr }
}

impl AudioEdit {
    /// Where the editor's preview is in its file now (frames), while one plays.
    pub fn preview_frame(&self, now: f64, rate: u32) -> Option<usize> {
        let (f, t0) = self.preview_start?;
        Some(f + ((now - t0).max(0.0) * rate as f64) as usize)
    }
}

/// Sample & Hold: each point held flat until the next sample's x (the last until `end_x`).
pub fn hold_steps(pts: &[egui::Pos2], end_x: f32) -> Vec<egui::Pos2> {
    let mut out = Vec::with_capacity(pts.len() * 2);
    for (k, q) in pts.iter().enumerate() {
        out.push(*q);
        out.push(pos2(pts.get(k + 1).map_or(end_x, |n| n.x), q.y));
    }
    out
}

pub const FE_UNDO_STEPS: &str = "Audio / File Editor / Number of Undo Steps:";
pub const FE_NORMALIZE_UNDO: &str = "Audio / File Editor / Record Normalize operations in Undo History";
pub const FE_CLEAR_UNDO: &str = "Audio / File Editor / Clear Undo History when closing project";
pub const FE_WARN: &str = "Audio / File Editor / Warning before processing function by key command";

/// The Functions that change the file (the key-command warning asks before these).
pub const DESTRUCTIVE: &[&str] = &["Normalize", "Fade-In", "Fade-Out", "Silence", "Invert", "Reverse", "Trim", "Remove DC Offset", "Cut", "Paste", "Delete", "Delete and Move", "Write Sample Loop to Audio File"];

/// The File Editor's undo steps kept (Settings value; Logic's default 5, at least 1).
pub fn undo_steps(v: &str) -> usize {
    v.trim().parse::<usize>().unwrap_or(5).max(1)
}

/// A project closed: with Clear Undo History when closing project, the File Editor's history goes.
pub fn project_closed(app: &mut App) {
    crate::projaudio::project_closed(app);
    if app.logic_settings.on(FE_CLEAR_UNDO) {
        app.audio_edit.file_undo.clear();
        app.audio_edit.file_redo.clear();
    }
}

/// A destructive Function on the selection (else the region): the backup made once, an undo
/// step, the file written, the engine reloaded.
fn destructive(app: &mut App, file: &Path, what: &str, f: impl FnOnce(&mut AudioFile, Range<usize>)) -> bool {
    let Some(range) = sel_or_region(app, file) else { return false };
    let Some(l) = load(app, file) else { return false };
    if !l.editable {
        app.tell("Only WAV and AIFF files can be changed here");
        return true;
    }
    let before = l.audio.clone();
    if let Some(why) = locked(app, file) {
        app.tell(why);
        return true;
    }
    let mut after = before.clone();
    f(&mut after, range.clone());
    store(app, file, what, before, after, range)
}

/// Why the Audio File Editor's destructive functions (and its Pencil) can't change `file`:
/// an Apple Loop, a surround file, or a file a region on a Flex Pitch track plays.
pub fn locked(app: &App, file: &Path) -> Option<&'static str> {
    if crate::afsearch::is_apple_loop(file) {
        return Some("Apple Loops can't be changed in the Audio File Editor");
    }
    if app.audio_edit.files.get(file).is_some_and(|l| l.audio.channels > 2) {
        return Some("Surround files can't be changed in the Audio File Editor");
    }
    let p = app.project.as_ref()?;
    for (t, tr) in p.tracks.iter().enumerate() {
        let f = crate::flex::track(app, t);
        if f.on && f.mode == lg_audio::flex::Mode::Pitch && (0..tr.regions.len()).any(|r| extras(app, t, r).file == file) {
            return Some("The file is used by a region on a Flex Pitch track");
        }
    }
    None
}

/// Writes a destructive edit's result: the backup made once, an undo step, the file written,
/// the engine reloaded.
fn store(app: &mut App, file: &Path, what: &str, before: AudioFile, after: AudioFile, range: Range<usize>) -> bool {
    let old_rate = before.rate;
    if !lg_audio::ops::has_backup(file) {
        if let Err(e) = lg_audio::ops::create_backup(file) {
            app.tell(format!("Couldn't make a backup: {e}"));
            return true;
        }
    }
    if let Err(e) = after.write(file) {
        app.tell(format!("Couldn't write {}: {e}", file.display()));
        return true;
    }
    // (Settings ▸ Audio ▸ File Editor: Record Normalize operations in Undo History, Number of Undo Steps)
    if what != "Normalize" || app.logic_settings.get(FE_NORMALIZE_UNDO) != "0" {
        app.audio_edit.file_undo.push((file.to_path_buf(), FileUndo::Audio(before), what.to_string()));
        let keep = undo_steps(&app.logic_settings.get(FE_UNDO_STEPS));
        let n = app.audio_edit.file_undo.len();
        app.audio_edit.file_undo.drain(..n.saturating_sub(keep));
    }
    app.audio_edit.file_redo.clear();
    // Trim: the regions on this file now start earlier in it
    if what == "Trim" {
        trim_regions(app, file, range.clone(), old_rate);
        app.audio_edit.sel = Some((0, range.end - range.start));
    }
    app.audio_edit.files.remove(file);
    let _ = load(app, file);
    app.load_engine();
    app.tell(what.to_string());
    true
}

/// The project's regions on `file` with their span in it (frames).
fn file_regions(app: &App, file: &Path, rate: u32) -> Vec<(usize, usize, usize, usize)> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, rg) in tr.regions.iter().enumerate() {
            if rg.audio.as_ref().is_some_and(|a| a.file == file) {
                let (a, b) = region_frames(app, rg, &extras(app, t, r), rate);
                out.push((t, r, a, b));
            }
        }
    }
    out
}

/// True when a Trim keeping `a..b` changes regions in the Tracks area (they play audio
/// outside it).
fn trim_affects(app: &App, file: &Path, a: usize, b: usize) -> bool {
    let Some(rate) = app.audio_edit.files.get(file).map(|l| l.audio.rate) else { return false };
    file_regions(app, file, rate).iter().any(|&(_, _, ra, rb)| ra < a || rb > b)
}

/// After a Trim keeping `keep`: regions wholly outside it are removed, regions partly outside
/// shortened to it, every region's offset moved to the trimmed file.
fn trim_regions(app: &mut App, file: &Path, keep: Range<usize>, rate: u32) {
    let mut plan = Vec::new();
    for (t, r, a0, b0) in file_regions(app, file, rate) {
        let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { continue };
        if b0 <= keep.start || a0 >= keep.end {
            plan.push((t, r, None));
            continue;
        }
        let (a1, b1) = (a0.max(keep.start), b0.min(keep.end));
        if (a1, b1) == (a0, b0) {
            plan.push((t, r, Some((a1 - keep.start, rg.start, rg.length))));
            continue;
        }
        let s0 = app.seconds_at(rg.start as f64) + (a1 - a0) as f64 / rate.max(1) as f64;
        let st = crate::smarttempo::tick_at(app, s0.max(0.0));
        let en = crate::smarttempo::tick_at(app, s0.max(0.0) + (b1 - a1) as f64 / rate.max(1) as f64);
        plan.push((t, r, Some((a1 - keep.start, st.round() as u32, (en - st).round().max(1.0) as u32))));
    }
    if plan.iter().any(|p| p.2.map_or(true, |(_, s, l)| app.project.as_ref().and_then(|pr| pr.tracks.get(p.0)?.regions.get(p.1)).is_some_and(|g| g.start != s || g.length != l))) {
        checkpoint(app, "Trim");
    }
    for (t, r, v) in plan.into_iter().rev() {
        match v {
            Some((off, st, len)) => {
                let mut x = extras(app, t, r);
                x.offset = off;
                set_extras(app, t, r, x);
                if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                    g.start = st;
                    g.length = len;
                }
            }
            None => {
                let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { continue };
                if r >= tr.regions.len() {
                    continue;
                }
                tr.regions.remove(r);
                let n = tr.regions.len();
                app.audio_edit.regions.remove(&(t, r));
                for k in r..n {
                    if let Some(x) = app.audio_edit.regions.remove(&(t, k + 1)) {
                        app.audio_edit.regions.insert((t, k), x);
                    }
                }
                match app.selected_region {
                    Some((st, sr)) if st == t && sr == r => app.selected_region = None,
                    Some((st, sr)) if st == t && sr > r => app.selected_region = Some((t, sr - 1)),
                    _ => {}
                }
            }
        }
    }
    app.after_edit();
}

/// The Pencil: a stroke to `fr` at value `v` (left to right draws, back left restores what
/// was there).
fn pencil_to(app: &mut App, fr: usize, v: f32) {
    let Some(mut pc) = app.audio_edit.pencil.take() else { return };
    if let Some(l) = app.audio_edit.files.get_mut(&pc.file) {
        let c = l.audio.channels.max(1);
        let n = l.audio.frames();
        let fr = fr.min(n.saturating_sub(1));
        let chans: Vec<usize> = match pc.ch {
            Some(ch) => vec![ch.min(c - 1)],
            None => (0..c).collect(),
        };
        if fr > pc.last {
            let span = (fr - pc.last) as f32;
            for f in pc.last + 1..=fr {
                let y = pc.last_v + (v - pc.last_v) * (f - pc.last) as f32 / span;
                for &ch in &chans {
                    l.audio.data[f * c + ch] = y.clamp(-1.0, 1.0);
                }
            }
            pc.last = fr;
            pc.last_v = v;
        } else if fr < pc.last {
            // moving back left: the original waveform again
            for f in fr.max(pc.first) + 1..=pc.last {
                for &ch in &chans {
                    l.audio.data[f * c + ch] = pc.before.data[f * c + ch];
                }
            }
            pc.last = fr.max(pc.first);
            pc.last_v = pc.before.data.get(pc.last * c + chans[0]).copied().unwrap_or(0.0);
        }
    }
    app.audio_edit.pencil = Some(pc);
}

/// The Pencil released: the drawn part's edges smoothed into the waveform around it, then the
/// file written (backup, undo).
fn pencil_done(app: &mut App) {
    let Some(pc) = app.audio_edit.pencil.take() else { return };
    let Some(l) = app.audio_edit.files.get_mut(&pc.file) else { return };
    if pc.last <= pc.first {
        l.audio = pc.before;
        return;
    }
    let c = l.audio.channels.max(1);
    let chans: Vec<usize> = match pc.ch {
        Some(ch) => vec![ch.min(c - 1)],
        None => (0..c).collect(),
    };
    smooth_edges(&mut l.audio.data, &pc.before.data, c, &chans, pc.first, pc.last);
    let after = l.audio.clone();
    let file = pc.file.clone();
    store(app, &file, "Pencil", pc.before, after, pc.first..pc.last + 1);
}

/// Crossfades a redrawn span's first and last few frames with the original (no clicks at the
/// joins).
pub fn smooth_edges(data: &mut [f32], orig: &[f32], c: usize, chans: &[usize], first: usize, last: usize) {
    let w = ((last - first) / 4).clamp(1, 32);
    for k in 0..w {
        let g = (k + 1) as f32 / (w + 1) as f32;
        for &ch in chans {
            let (a, b) = ((first + k) * c + ch, (last - k) * c + ch);
            if a < data.len() {
                data[a] = orig[a] * (1.0 - g) + data[a] * g;
            }
            if b < data.len() && b >= a {
                data[b] = orig[b] * (1.0 - g) + data[b] * g;
            }
        }
    }
}

/// The Function Settings from Logic's settings file (once), and back to it on a change: they
/// apply to every project.
const FS_KEY: &str = "Bramble / File Editor / Function Settings";

fn load_function_settings(app: &mut App) {
    if app.audio_edit.fs_loaded {
        return;
    }
    app.audio_edit.fs_loaded = true;
    let v = app.logic_settings.get(FS_KEY);
    let mut it = v.split(',');
    let mut next = || it.next().and_then(|x| x.trim().parse::<f32>().ok());
    if let (Some(n), Some(f), Some(sd), Some(si), Some(so)) = (next(), next(), next(), next(), next()) {
        app.audio_edit.normalize_db = n.clamp(-40.0, 0.0);
        app.audio_edit.fade_curve = f.clamp(-99.0, 99.0) as i8;
        app.audio_edit.silence_db = sd.clamp(-96.0, -20.0);
        app.audio_edit.fade_s_in = si != 0.0;
        app.audio_edit.fade_s_out = so != 0.0;
    }
}

fn save_function_settings(app: &mut App) {
    let a = &app.audio_edit;
    let v = format!("{},{},{},{},{}", a.normalize_db, a.fade_curve, a.silence_db, a.fade_s_in as u8, a.fade_s_out as u8);
    if app.logic_settings.get(FS_KEY) != v {
        app.logic_settings.0.insert(FS_KEY.into(), v);
        if !app.automated {
            app.logic_settings.save();
        }
    }
}

/// An S-shaped fade (Function Settings' S Curve): gain at `x` (0..1 into the fade).
pub fn s_curve(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// An S-curve Fade-In (else Fade-Out) over `r`.
pub fn s_fade(a: &mut AudioFile, r: Range<usize>, out: bool) {
    let c = a.channels.max(1);
    let (s0, e0) = (r.start.min(a.frames()), r.end.min(a.frames()));
    let n = (e0 - s0).max(1);
    for (k, f) in (s0..e0).enumerate() {
        let x = if out { 1.0 - (k + 1) as f32 / n as f32 } else { k as f32 / n as f32 };
        let g = s_curve(x);
        for s in &mut a.data[f * c..f * c + c] {
            *s *= g;
        }
    }
}

/// Files the External Sample Editor saved since they were opened there: reloaded here and in
/// the engine (a check about once a second).
pub fn poll_external(app: &mut App) {
    if app.audio_edit.external.is_empty() {
        return;
    }
    let now = std::time::Instant::now();
    if app.audio_edit.ext_checked.is_some_and(|t| now.duration_since(t).as_millis() < 900) {
        return;
    }
    app.audio_edit.ext_checked = Some(now);
    let mut changed = Vec::new();
    for (f, m) in app.audio_edit.external.iter_mut() {
        let cur = std::fs::metadata(&*f).and_then(|x| x.modified()).ok();
        if cur.is_some() && cur != *m {
            *m = cur;
            changed.push(f.clone());
        }
    }
    for f in changed {
        app.audio_edit.files.remove(&f);
        let _ = load(app, &f);
        app.load_engine();
        app.tell(format!("{} changed in the external editor", f.file_name().and_then(|n| n.to_str()).unwrap_or("The file")));
    }
}

/// Opened in the External Sample Editor: watched from now.
pub fn watch_external(app: &mut App, f: &Path) {
    let m = std::fs::metadata(f).and_then(|x| x.modified()).ok();
    app.audio_edit.external.retain(|e| e.0 != f);
    app.audio_edit.external.push((f.to_path_buf(), m));
}

/// One step of the File tab's undo history: the file's audio before an edit, or the selection
/// before it changed.
pub enum FileUndo {
    Audio(AudioFile),
    Sel(Option<(usize, usize)>),
}

pub const FE_SEL_UNDO: &str = "Audio / File Editor / Record selection changes in Undo History";

/// Each frame of the File tab: a finished selection change becomes an undo step when Record
/// selection changes in Undo History is on.
fn record_sel_change(app: &mut App, file: &Path, pointer_down: bool) {
    let now = app.audio_edit.sel;
    let Some(seen) = app.audio_edit.sel_seen else {
        app.audio_edit.sel_seen = Some(now);
        return;
    };
    if pointer_down || seen == now {
        return;
    }
    app.audio_edit.sel_seen = Some(now);
    if app.logic_settings.get(FE_SEL_UNDO) == "0" {
        return;
    }
    push_sel_undo(app, file, seen);
}

fn push_sel_undo(app: &mut App, file: &Path, before: Option<(usize, usize)>) {
    app.audio_edit.file_undo.push((file.to_path_buf(), FileUndo::Sel(before), "Selection Change".to_string()));
    let keep = undo_steps(&app.logic_settings.get(FE_UNDO_STEPS));
    let n = app.audio_edit.file_undo.len();
    app.audio_edit.file_undo.drain(..n.saturating_sub(keep));
    app.audio_edit.file_redo.clear();
}

fn file_undo(app: &mut App, redo: bool) -> bool {
    let stack = if redo { &mut app.audio_edit.file_redo } else { &mut app.audio_edit.file_undo };
    let Some((path, step, what)) = stack.pop() else { return false };
    let audio = match step {
        FileUndo::Audio(a) => a,
        FileUndo::Sel(sel) => {
            let current = app.audio_edit.sel;
            app.audio_edit.sel = sel;
            app.audio_edit.sel_seen = Some(sel);
            let other = if redo { &mut app.audio_edit.file_undo } else { &mut app.audio_edit.file_redo };
            other.push((path, FileUndo::Sel(current), what));
            return true;
        }
    };
    let current = match AudioFile::read(&path) {
        Ok(a) => a,
        Err(_) => return false,
    };
    if audio.write(&path).is_err() {
        return false;
    }
    let other = if redo { &mut app.audio_edit.file_undo } else { &mut app.audio_edit.file_redo };
    other.push((path.clone(), FileUndo::Audio(current), what.clone()));
    app.audio_edit.files.remove(&path);
    let _ = load(app, &path);
    app.load_engine();
    app.tell(format!("{} {what}", if redo { "Redo" } else { "Undo" }));
    true
}

// ---------------------------------------------------------------------------------------------
// Smart Tempo Editor

/// The Smart Tempo Editor of a MIDI region (stmidi.rs): the same editor, the notes shown.
pub fn midi_tempo_editor(app: &mut App, ui: &mut egui::Ui, body: Rect, t: usize, r: usize, rg: &lg_core::Region) {
    let p = ui.painter_at(body);
    p.rect_filled(body, 0.0, editor_bg());
    // a new region, or the editor resized while not zoomed: the view fits again
    if app.audio_edit.fitted != Some((t, r)) || (!app.audio_edit.zoomed && (body.width() - app.audio_edit.fit_w).abs() > 1.0) {
        app.audio_edit.fitted = None;
        app.audio_edit.st.fitted_for = None;
        app.audio_edit.zoomed = false;
        app.audio_edit.fit_w = body.width();
    }
    let key = crate::stmidi::key(t, r);
    tempo_editor(app, ui, body, t, r, rg, &key);
    app.audio_edit.fitted = Some((t, r));
}

/// The Smart Tempo Editor's display source: an audio file's waveform, or a MIDI region's notes
/// (`file` is then the region's key, stmidi.rs; seconds are from the region's start).
fn tempo_editor(app: &mut App, ui: &mut egui::Ui, body: Rect, t: usize, r: usize, rg: &lg_core::Region, file: &Path) {
    let p = ui.painter_at(body);
    let id = ui.scope_id().with("ste");
    let midi = crate::stmidi::is_key(file);
    if std::env::var_os("LG_AUDIO_ANALYZE").is_some() && !app.audio_edit.st.maps.contains_key(file) && !crate::smarttempo::analysing(app, file) && app.audio_edit.fitted != Some((t, r)) {
        crate::smarttempo::analyze(app, file);
    }
    let Some(analysis) = app.audio_edit.st.maps.get(file).cloned() else {
        // before analysis: Logic's words and the Analyze button
        let busy = crate::smarttempo::analysing(app, file);
        let lines = if midi {
            ["The selected MIDI region does not contain tempo, downbeat, or time signature information.", "Click \"Analyze\" to start Smart Tempo detection and open the Smart Tempo Editor."]
        } else {
            ["The audio file for the selected region does not contain tempo, downbeat, or time signature information.", "Click \"Analyze\" to start Smart Tempo detection and open the Smart Tempo Editor."]
        };
        for (k, l) in lines.iter().enumerate() {
            p.text(body.center() - vec2(0.0, 36.0 - k as f32 * 18.0), Align2::CENTER_CENTER, *l, look::regular(13.0), look::text_dim());
        }
        let br = Rect::from_center_size(body.center() + vec2(0.0, 22.0), vec2(96.0, 26.0));
        let label = if busy { "Analyzing…" } else { "Analyze" };
        if ui.put(br, egui::Button::new(label).corner_radius(6.0)).clicked() && !busy {
            crate::smarttempo::analyze(app, file);
        }
        if busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        return;
    };
    // (Adapt: the editor's tempo edits go to the project tempo, tempomode.rs)
    crate::tempomode::adapt_editor(app, file, ui.input(|i| i.pointer.any_down()));
    let map = analysis.map.clone();
    // (a MIDI region: its notes, in seconds from its start, for the waveform)
    let notes = if midi { crate::stmidi::notes(app, t, r) } else { Vec::new() };
    let (frames, rate) = if midi {
        let len = crate::stmidi::seconds(app, t, r).unwrap_or(0.0).max(map.beats.last().copied().unwrap_or(0.0));
        ((len * 1000.0) as usize, 1000)
    } else {
        app.audio_edit.files.get(file).map_or((0, 48_000), |l| (l.audio.frames(), l.audio.rate))
    };
    let secs = frames as f64 / rate as f64;
    let x = extras(app, t, r);
    let (ra, rb) = if midi {
        (0.0, crate::stmidi::seconds(app, t, r).unwrap_or(secs))
    } else {
        let (reg_a, reg_b) = region_frames(app, rg, &x, rate);
        (reg_a as f64 / rate as f64, reg_b as f64 / rate as f64)
    };
    let (lo_pitch, hi_pitch) = notes.iter().fold((127u8, 0u8), |a, n| (a.0.min(n.2), a.1.max(n.2)));
    // ---- the local bar: Edit / View, scope, catch, the readouts, Tempo mode, click, listen, zoom
    let local = Rect::from_min_size(body.min, vec2(body.width(), LOCAL_H));
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(local.min + vec2(10.0, 0.0), vec2(200.0, LOCAL_H))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        crate::menus::local_bar(app, ui, &[("Edit", "smarttempo-Edit"), ("View", "smarttempo-View")]);
    });
    let cy = local.center().y;
    let b = |x: f32, w: f32| Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
    let scope = app.audio_edit.st.region_scope;
    let sr = b(local.min.x + 152.0, 36.0);
    let resp = ui.interact(sr, id.with("scope"), Sense::click()).on_hover_text(if scope { "Hint Mode: on (off: Beat Marker mode)" } else { "Hint Mode: off (Beat Marker mode)" });
    p.rect_filled(sr, 6.0, if scope { orange() } else { look::group_bg() });
    {
        gl(&p, sr.center(), ph::ARROWS_OUT_LINE_HORIZONTAL, Color32::WHITE);
    }
    if resp.clicked() {
        app.audio_edit.st.region_scope = !scope;
    }
    // (narrow: the controls that don't fit go into the "⋯" menu, st_bar_layout)
    let lay = st_bar_layout(local.width(), !app.audio_edit.st.apply_auto);
    if lay.catch && icon_button(ui, b(local.min.x + 192.0, 36.0), id.with("catch"), app.audio_edit.catch, "Catch Playhead", |p, r, c| gl(p, r.center(), ph::ARROW_LINE_RIGHT, c)).clicked() {
        app.audio_edit.catch = !app.audio_edit.catch;
    }
    crate::sthints::apply_button(app, ui, pos2(local.min.x + if lay.catch { 236.0 } else { 196.0 }, cy), file);
    // the readouts: BAR BEAT | TEMPO | x2 /2 | SIGNATURE
    let sel_beat = app.audio_edit.st.selected.filter(|s| *s < map.beats.len());
    let beat_i = sel_beat.unwrap_or_else(|| map.beats.iter().position(|&s| s >= ra - 1e-6).unwrap_or(0));
    let (bar, beat) = map.bar_beat(beat_i);
    let tempo = if map.variable { map.tempo_at(map.beats.get(beat_i).copied().unwrap_or(0.0)) } else { map.tempo() };
    let lw = if lay.compact_lcd { 310.0 } else { 386.0 };
    let lx = (local.center().x - 30.0 - lw / 2.0).min(local.max.x - lay.right_w - lay.tempo_w - lw).max(local.min.x + lay.left_w);
    let lcd = Rect::from_min_size(pos2(lx, cy - 17.0), vec2(lw, 34.0));
    p.rect_filled(lcd, 7.0, look::lcd_bg());
    let cols = if lay.compact_lcd {
        [lcd.min.x, lcd.min.x + 100.0, lcd.min.x + 172.0, lcd.min.x + 208.0, lcd.max.x]
    } else {
        [lcd.min.x, lcd.min.x + 122.0, lcd.min.x + 212.0, lcd.min.x + 256.0, lcd.max.x]
    };
    for cx in &cols[1..4] {
        p.vline(*cx, lcd.y_range().shrink(6.0), Stroke::new(1.0, look::line()));
    }
    let big = look::regular(20.0);
    let small = look::regular(9.0);
    let bb = Rect::from_min_max(pos2(cols[0], lcd.min.y), pos2(cols[1], lcd.max.y));
    p.text(pos2(bb.center().x - 18.0, lcd.min.y + 13.0), Align2::RIGHT_CENTER, format!("{bar}."), big.clone(), look::lcd_text());
    p.text(pos2(bb.center().x + 26.0, lcd.min.y + 13.0), Align2::RIGHT_CENTER, format!("{beat}."), big.clone(), look::lcd_text());
    p.text(pos2(bb.center().x - 22.0, lcd.max.y - 6.0), Align2::CENTER_CENTER, "BAR", small.clone(), look::lcd_dim());
    p.text(pos2(bb.center().x + 18.0, lcd.max.y - 6.0), Align2::CENTER_CENTER, "BEAT", small.clone(), look::lcd_dim());
    let tr = Rect::from_min_max(pos2(cols[1], lcd.min.y), pos2(cols[2], lcd.max.y));
    p.text(pos2(tr.center().x, lcd.min.y + 13.0), Align2::CENTER_CENTER, format!("{tempo:.1}"), big.clone(), if sel_beat.is_some() || map.variable { look::lcd_text() } else { look::lcd_dim() });
    p.text(pos2(tr.center().x, lcd.max.y - 6.0), Align2::CENTER_CENTER, "TEMPO", small.clone(), look::lcd_dim());
    // drag the tempo up or down
    let tresp = ui.interact(tr, id.with("tempo"), Sense::click_and_drag()).on_hover_text("Drag up or down to change the tempo; double-click to type one");
    if tresp.hovered() || tresp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if tresp.drag_started() {
        app.audio_edit.st.taps.clear();
    }
    // Beat Marker mode: a double-click types a new file tempo into the display
    if tresp.double_clicked() && !scope {
        app.audio_edit.st.tempo_text = Some(format!("{tempo:.1}"));
    }
    if let Some(mut txt) = app.audio_edit.st.tempo_text.take() {
        p.rect_filled(tr.shrink2(vec2(6.0, 4.0)), 4.0, look::lcd_bg());
        let ed = ui.put(tr.shrink2(vec2(8.0, 6.0)), egui::TextEdit::singleline(&mut txt).font(look::regular(16.0)).horizontal_align(egui::Align::Center).id_salt(id.with("tempo-text")));
        ed.request_focus();
        let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if enter || ed.lost_focus() && !esc {
            if let Some(v) = crate::smarttempo::parse_tempo(&txt) {
                crate::smarttempo::set_tempo(app, file, v);
            }
        } else if !esc {
            app.audio_edit.st.tempo_text = Some(txt);
        }
    }
    if tresp.dragged() && tresp.drag_delta().y != 0.0 {
        let fine = ui.input(|i| i.modifiers.shift);
        let nb = (tempo - tresp.drag_delta().y as f64 * if fine { 0.05 } else { 0.5 }).clamp(20.0, 400.0);
        crate::smarttempo::set_tempo(app, file, (nb * 10.0).round() / 10.0);
    }
    let xr = Rect::from_min_max(pos2(cols[2], lcd.min.y), pos2(cols[3], lcd.max.y));
    let x2 = Rect::from_min_max(xr.min, pos2(xr.max.x, xr.center().y));
    let h2 = Rect::from_min_max(pos2(xr.min.x, xr.center().y), xr.max);
    p.text(x2.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, "x2", look::regular(13.0), look::lcd_text());
    p.text(h2.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, "/2", look::regular(13.0), look::lcd_text());
    if ui.interact(x2, id.with("x2"), Sense::click()).on_hover_text("Double Tempo").clicked() {
        crate::smarttempo::edit(app, file, |m| m.double());
    }
    if ui.interact(h2, id.with("h2"), Sense::click()).on_hover_text("Half Tempo").clicked() {
        crate::smarttempo::edit(app, file, |m| m.halve());
    }
    let sg = Rect::from_min_max(pos2(cols[3], lcd.min.y), pos2(cols[4], lcd.max.y));
    p.text(pos2(sg.center().x, lcd.min.y + 13.0), Align2::CENTER_CENTER, format!("{}/{}", map.beats_per_bar, map.beat_unit), big, look::lcd_text());
    p.text(pos2(sg.center().x, lcd.max.y - 6.0), Align2::CENTER_CENTER, "SIGNATURE", small, look::lcd_dim());
    let sresp = ui.interact(sg, id.with("sig"), Sense::click());
    egui::Popup::menu(&sresp).show_fit(|ui| {
        for (n, d) in [(2u8, 4u8), (3, 4), (4, 4), (5, 4), (6, 4), (7, 4), (6, 8), (7, 8), (9, 8), (12, 8)] {
            if ui.add(egui::Button::selectable(map.beats_per_bar == n && map.beat_unit == d, format!("{n}/{d}"))).clicked() {
                crate::sthints::set_signature(app, file, n, d);
                ui.close();
            }
        }
    });
    // Tempo: Constant | Variable
    let mx = lcd.max.x + 12.0;
    if lay.tempo_label {
        p.text(pos2(mx, cy), Align2::LEFT_CENTER, "Tempo:", look::regular(13.0), look::text());
    }
    let mr = b(if lay.tempo_label { mx + 50.0 } else { mx }, if lay.tempo_label { 118.0 } else { 100.0 });
    let modes: Vec<&str> = crate::menus::context("smart-tempo-tempo-mode-popup").iter().filter(|i| !i.separator).map(|i| i.label.as_str()).collect();
    let modes = if modes.is_empty() { vec!["Constant", "Variable"] } else { modes };
    let mut pick_mode: Option<String> = None;
    if lay.tempo_popup {
        p.rect_filled(mr, 6.0, look::group_bg());
        let mresp = ui.interact(mr, id.with("mode"), Sense::click());
        p.text(pos2(mr.min.x + 10.0, cy), Align2::LEFT_CENTER, if map.variable { "Variable" } else { "Constant" }, look::regular(13.0), look::text());
        caret(&p, pos2(mr.max.x - 11.0, cy), ph::CARET_UP_DOWN, look::text());
        egui::Popup::menu(&mresp).show_fit(|ui| {
            for m in &modes {
                if ui.add(egui::Button::selectable((*m == "Variable") == map.variable, *m)).clicked() {
                    pick_mode = Some(m.to_string());
                    ui.close();
                }
            }
        });
    }
    // the right-hand controls, from the right: zoom, listen, click, cycle, loop, balance, ⋯
    let mut rx = local.max.x - 6.0;
    let hz = Rect::from_min_size(pos2(rx - 94.0, cy - 12.0), vec2(94.0, 24.0));
    if lay.zoom {
        rx -= 100.0;
    }
    let listen_r = b(rx - 38.0, 36.0);
    let click_r = b(rx - 78.0, 36.0);
    if lay.click_listen {
        rx -= 84.0;
    }
    let cycle_r = b(rx - 38.0, 36.0);
    let loop_r = b(rx - 78.0, 36.0);
    if lay.loop_cycle {
        rx -= 84.0;
    }
    let bal_r = Rect::from_min_size(pos2(rx - 96.0, cy - 12.0), vec2(90.0, 24.0));
    if lay.balance {
        rx -= 98.0;
    }
    let (mut do_listen, mut do_click, mut do_cycle, mut do_loop) = (false, false, false, false);
    let mut zoom_step: Option<f64> = None;
    if lay.overflow() {
        let more = ui.interact(b(rx - 38.0, 36.0), id.with("st-more"), Sense::click()).on_hover_text("More");
        p.rect_filled(b(rx - 38.0, 36.0), 6.0, if more.hovered() { look::button_on() } else { look::group_bg() });
        gl(&p, b(rx - 38.0, 36.0).center(), ph::DOTS_THREE, look::text());
        egui::Popup::menu(&more).show_fit(|ui| {
            ui.set_min_width(210.0);
            if !lay.catch && ui.add(egui::Button::selectable(app.audio_edit.catch, "Catch Playhead")).clicked() {
                app.audio_edit.catch = !app.audio_edit.catch;
                ui.close();
            }
            if !lay.tempo_popup {
                ui.label(egui::RichText::new("Tempo").color(look::text_dim()));
                for m in &modes {
                    if ui.add(egui::Button::selectable((*m == "Variable") == map.variable, *m)).clicked() {
                        pick_mode = Some(m.to_string());
                        ui.close();
                    }
                }
                ui.separator();
            }
            if !lay.balance {
                let mut bal = app.audio_edit.st.balance;
                if ui.add(egui::Slider::new(&mut bal, 0.0..=1.0).show_value(false).text("Click / Audio")).changed() {
                    app.audio_edit.st.balance = bal;
                }
            }
            if !lay.loop_cycle {
                do_loop = ui.button("Is a Loop").clicked();
                do_cycle = ui.add(egui::Button::selectable(app.cycle_on(), "Cycle")).clicked();
            }
            if !lay.click_listen {
                do_click = ui.add(egui::Button::selectable(app.audio_edit.st.click, "Metronome Click")).clicked();
                do_listen = ui.button("Listen").clicked();
            }
            if !lay.zoom {
                if ui.button("Zoom In").clicked() {
                    zoom_step = Some(1.0 / 1.5);
                }
                if ui.button("Zoom Out").clicked() {
                    zoom_step = Some(1.5);
                }
            }
            if do_loop || do_cycle || do_click || do_listen {
                ui.close();
            }
        });
    }
    if let Some(z) = zoom_step {
        app.audio_edit.zoomed = true;
        let w = (body.width() - AMP_W) as f64;
        let st = &mut app.audio_edit.st;
        let centre = st.view_start + st.sec_per_px * w / 2.0;
        st.sec_per_px = (st.sec_per_px * z).max(1e-4);
        st.view_start = (centre - st.sec_per_px * w / 2.0).max(0.0);
    }
    if let Some(m) = pick_mode {
        {
            let name = m;
            // (the other option: the file is analysed again that way, as Logic's)
            let change = (name == "Variable") != map.variable;
            crate::smarttempo::edit(app, file, |bm| if name == "Variable" { bm.variable = true } else { bm.make_constant() });
            if change {
                crate::smarttempo::analyze(app, file);
            }
        }
    }
    // (Logic's Horizontal Zoom: left zooms in, right out; a click beside the knob steps)
    let min_spp = (secs / 600.0).max(1e-4);
    let mut zv = crate::stextra::zoom_value(app.audio_edit.st.sec_per_px, min_spp);
    if lay.zoom && zoom_slider(ui, hz, id.with("hz"), &mut zv, "↔") {
        app.audio_edit.zoomed = true;
        let w = (body.width() - AMP_W) as f64;
        let centre = app.audio_edit.st.view_start + app.audio_edit.st.sec_per_px * w / 2.0;
        app.audio_edit.st.sec_per_px = crate::stextra::zoom_spp(zv, min_spp);
        app.audio_edit.st.view_start = (centre - app.audio_edit.st.sec_per_px * w / 2.0).max(0.0);
    }
    if do_listen || lay.click_listen && icon_button(ui, listen_r, id.with("listen"), app.audio_edit.st.listen, "Listen", |p, r, c| gl(p, r.center(), ph::SPEAKER_SIMPLE_LOW, c)).clicked() {
        app.audio_edit.st.listen = !app.audio_edit.st.listen;
        if app.audio_edit.st.listen && midi {
            crate::stmidi::preview(app, t, r);
            app.audio_edit.st.listen = false;
        } else if app.audio_edit.st.listen {
            prelisten(app, file);
            app.audio_edit.st.listen = false;
        }
    }
    if do_click || lay.click_listen && icon_button(ui, click_r, id.with("click"), app.audio_edit.st.click, "Metronome Click", |p, r, c| gl(p, r.center(), tb::METRONOME, c)).clicked() {
        crate::smarttempo::command(app, "Toggle Metronome Click - Smart Tempo Editor");
    }
    // Cycle (the selection, else the whole file), Is a Loop, the click / audio balance
    if do_cycle || lay.loop_cycle && icon_button(ui, cycle_r, id.with("st-cycle"), app.cycle_on(), "Cycle: the cycle becomes the selection, or the whole file when nothing is selected", |p, r, c| {
        p.text(r.center(), Align2::CENTER_CENTER, "\u{21bb}", look::regular(15.0), c);
    }).clicked() {
        if let Some(rt) = crate::smarttempo::region_time(app, t, r) {
            crate::stextra::set_cycle_to_selection(app, file, &rt, secs);
        }
    }
    if do_loop || lay.loop_cycle && icon_button(ui, loop_r, id.with("st-loop"), false, "Is a Loop: runs loop detection on this file (whole bars, one constant tempo)", |p, r, c| {
        p.text(r.center(), Align2::CENTER_CENTER, "\u{221e}", look::regular(16.0), c);
    }).clicked() {
        crate::stextra::is_a_loop(app, file, secs);
    }
    let mut bal = app.audio_edit.st.balance;
    if lay.balance && mini_slider(ui, bal_r, id.with("st-balance"), &mut bal, "\u{266a}") {
        app.audio_edit.st.balance = bal;
    }
    // (right of centre the metronome click is lowered: stextra.rs)
    crate::stextra::set_click_trim(crate::stextra::balance_gains(app.audio_edit.st.balance).1);
    p.hline(local.x_range(), local.max.y, Stroke::new(1.0, look::line()));

    // ---- the overview strip, ruler, region header, main view
    let ov = Rect::from_min_max(pos2(body.min.x, local.max.y + 1.0), pos2(body.max.x, local.max.y + 46.0));
    let ruler = Rect::from_min_max(pos2(body.min.x + AMP_W, ov.max.y + 3.0), pos2(body.max.x, ov.max.y + 38.0));
    let header = Rect::from_min_max(pos2(ruler.min.x, ruler.max.y + 1.0), pos2(body.max.x, ruler.max.y + 20.0));
    let main = Rect::from_min_max(pos2(ruler.min.x, header.max.y), body.max);
    let amp = Rect::from_min_max(pos2(body.min.x, ruler.min.y), pos2(ruler.min.x, body.max.y));
    p.rect_filled(Rect::from_min_max(ov.min, pos2(ov.max.x, ov.max.y + 2.0)), 0.0, editor_bg());
    p.rect_filled(ov.shrink2(vec2(1.0, 2.0)), 0.0, st_bg());
    p.rect_filled(Rect::from_min_max(pos2(body.min.x, ruler.min.y), ruler.max), 0.0, amp_bg());
    p.rect_filled(Rect::from_min_max(header.min, main.max), 0.0, st_bg());
    p.rect_filled(amp, 0.0, amp_bg());
    let w = main.width() as f64;
    if app.audio_edit.st.fitted_for.as_deref() != Some(file) || app.audio_edit.fitted != Some((t, r)) {
        let span = (rb - ra).max(0.5);
        app.audio_edit.st.sec_per_px = span * 1.02 / w;
        app.audio_edit.st.view_start = (ra - span * 0.01).max(0.0);
        app.audio_edit.st.fitted_for = Some(file.to_path_buf());
    }
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| main.contains(h) || ruler.contains(h) || header.contains(h));
    if hover {
        let (sd, zoom, cmd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command));
        let at = ui.input(|i| i.pointer.hover_pos()).map_or(main.center().x, |h| h.x);
        let z = if cmd && sd.y != 0.0 { 1.0 + sd.y * 0.003 } else { zoom };
        let st = &mut app.audio_edit.st;
        if (z - 1.0).abs() > 0.001 {
            app.audio_edit.zoomed = true;
            let anchor = st.view_start + (at - main.min.x) as f64 * st.sec_per_px;
            st.sec_per_px = (st.sec_per_px / z as f64).clamp(1e-4, (secs / w).max(1e-4) * 2.0);
            st.view_start = (anchor - (at - main.min.x) as f64 * st.sec_per_px).max(0.0);
        } else {
            let d = if sd.x != 0.0 { sd.x } else { sd.y };
            st.view_start = (st.view_start - d as f64 * st.sec_per_px).clamp(0.0, secs.max(0.0));
        }
        // Down Arrow: zoom in a step, centred on the pointer
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            let st = &mut app.audio_edit.st;
            app.audio_edit.zoomed = true;
            let anchor = st.view_start + (at - main.min.x) as f64 * st.sec_per_px;
            st.sec_per_px = (st.sec_per_px / 1.5).max(1e-4);
            st.view_start = (anchor - (at - main.min.x) as f64 * st.sec_per_px).max(0.0);
        }
    }
    // View > Scroll in Play: the playhead stays centred and the display scrolls
    if app.audio_edit.st.scroll_in_play && app.playing() {
        if let Some(rt) = crate::smarttempo::region_time(app, t, r) {
            let ph = crate::smarttempo::tick_to_file(app, &rt, app.position());
            let st = &mut app.audio_edit.st;
            st.view_start = (ph - w * st.sec_per_px / 2.0).max(0.0);
        }
    }
    let (vs, spp) = (app.audio_edit.st.view_start, app.audio_edit.st.sec_per_px);
    let x_of = move |s: f64| main.min.x + ((s - vs) / spp) as f32;
    let s_of = move |x: f32| vs + (x - main.min.x) as f64 * spp;
    // overview: the file's waveform as blocks (a MIDI region: its notes), bar lines, the
    // visible box
    if midi || app.audio_edit.files.contains_key(file) {
        let inner = ov.shrink2(vec2(1.0, 4.0));
        let n = inner.width() as usize;
        let per = frames as f64 / n.max(1) as f64;
        let mid = inner.center().y;
        for (bs, _) in map.bars() {
            let xk = inner.min.x + (bs * rate as f64 / per) as f32;
            p.vline(xk, inner.y_range(), Stroke::new(1.0, st_grid()));
        }
        if let Some(l) = app.audio_edit.files.get(file).filter(|_| !midi) {
            let cols = l.overview.columns(&l.audio.data, None, 0.0, per, n);
            for (k, (mn, mx)) in cols.iter().enumerate() {
                let a = mid - mx.abs().max(mn.abs()) * inner.height() * 0.5;
                let bb = mid + mx.abs().max(mn.abs()) * inner.height() * 0.5;
                if bb - a > 0.5 {
                    p.vline(inner.min.x + k as f32 + 0.5, a..=bb, Stroke::new(1.0, st_wave()));
                }
            }
        }
        let ov_x = |s: f64| inner.min.x + (s * rate as f64 / per) as f32;
        midi_notes(&p, inner, &notes, (lo_pitch, hi_pitch), &ov_x, None);
        // the selection, grey, as in the main display
        if let Some((s0, s1)) = crate::stextra::sel_secs(&map.beats, app.audio_edit.st.range) {
            let x0 = inner.min.x + (s0 * rate as f64 / per) as f32;
            let x1 = inner.min.x + (s1 * rate as f64 / per) as f32;
            p.rect_filled(Rect::from_min_max(pos2(x0, inner.min.y), pos2(x1.max(x0 + 1.0), inner.max.y)), 0.0, Color32::from_white_alpha(46));
        }
        let vis = Rect::from_min_max(pos2(inner.min.x + (vs * rate as f64 / per) as f32, ov.min.y + 2.0), pos2(inner.min.x + ((vs + w * spp) * rate as f64 / per) as f32, ov.max.y - 2.0));
        p.rect_stroke(vis, 2.0, Stroke::new(1.0, Color32::from_gray(0x90)), egui::StrokeKind::Inside);
        let ovr = ui.interact(ov, id.with("ov"), Sense::click_and_drag());
        if let (true, Some(pp)) = (ovr.dragged() || ovr.clicked(), ovr.interact_pointer_pos()) {
            let c = (pp.x - inner.min.x) as f64 * per / rate as f64;
            app.audio_edit.st.view_start = (c - w * spp / 2.0).clamp(0.0, secs.max(0.0));
            // a double-click plays from that point
            if ovr.double_clicked() {
                if let Some(rt) = crate::smarttempo::region_time(app, t, r) {
                    let tk = crate::smarttempo::file_to_tick(app, &rt, c);
                    if tk >= 0.0 {
                        app.locate(tk);
                        if !app.playing() {
                            app.play_stop();
                        }
                    }
                }
            }
        }
    }
    // ruler: bar numbers, the signature under bar 1, the beat markers
    let rp = ui.painter_at(ruler);
    let mp = ui.painter_at(Rect::from_min_max(header.min, main.max));
    // View ▸ Downmix Waveform (a multitrack set's region): the set's downmix, darker
    crate::stdownmix::draw(app, &mp, main, file, vs, spp);
    // the selection (the selected beats): grey across the main display
    if let Some((s0, s1)) = crate::stextra::sel_secs(&map.beats, app.audio_edit.st.range) {
        mp.rect_filled(Rect::from_min_max(pos2(x_of(s0), header.min.y), pos2(x_of(s1).max(x_of(s0) + 1.0), main.max.y)), 0.0, Color32::from_white_alpha(46));
    }
    let first_bar_shown = map.bars().into_iter().find(|b| b.1 >= 1).map(|b| b.0);
    for (k, &bs) in map.beats.iter().enumerate() {
        let xk = x_of(bs);
        if xk < main.min.x - 2.0 || xk > main.max.x + 2.0 {
            continue;
        }
        let (bar, beat) = map.bar_beat(k);
        let down = beat == 1;
        let selected_b = sel_beat == Some(k) || app.audio_edit.st.range.is_some_and(|(a, b2)| k >= a.min(b2) && k <= a.max(b2));
        mp.vline(xk, header.max.y..=main.max.y, Stroke::new(1.0, if down { st_downbeat() } else { st_grid() }));
        let col = if selected_b { orange() } else if down { look::text() } else { look::text_dim() };
        rp.vline(xk, if down { ruler.min.y + 2.0 } else { ruler.max.y - 9.0 }..=ruler.max.y, Stroke::new(1.0, col));
        if down && (bar >= 1 || bars_dense(spp, &map)) {
            rp.text(pos2(xk + 4.0, ruler.min.y + 10.0), Align2::LEFT_CENTER, format!("{bar}"), look::regular(13.0), look::text());
        }
        if Some(bs) == first_bar_shown {
            rp.text(pos2(xk + 4.0, ruler.min.y + 26.0), Align2::LEFT_CENTER, format!("{}/{}", map.beats_per_bar, map.beat_unit), look::regular(13.0), look::text());
        }
        // the marker's handle
        let hy = ruler.max.y - 1.0;
        let tri = vec![pos2(xk - 4.0, hy - 6.0), pos2(xk + 4.0, hy - 6.0), pos2(xk, hy)];
        if selected_b || down {
            rp.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        }
    }
    // the tempo curve overlay
    if app.audio_edit.st.show_curve && map.beats.len() > 2 {
        let lo = map.curve().iter().map(|c| c.1).fold(f64::MAX, f64::min) - 5.0;
        let hi = map.curve().iter().map(|c| c.1).fold(f64::MIN, f64::max) + 5.0;
        let pts: Vec<Pos2> = map.curve().iter().map(|(s, bpm)| pos2(x_of(*s), main.max.y - ((bpm - lo) / (hi - lo)) as f32 * main.height())).collect();
        mp.add(egui::Shape::line(pts, Stroke::new(1.5, orange())));
    }
    // the region header and the waveform
    let hx0 = x_of(ra).max(header.min.x);
    let hx1 = x_of(rb).min(header.max.x);
    if hx1 > hx0 {
        let hr = Rect::from_min_max(pos2(hx0, header.min.y + 1.0), pos2(hx1, header.max.y));
        mp.rect_filled(hr, 2.0, st_wave());
        mp.with_clip_rect(hr).text(pos2(hr.min.x + 6.0, hr.center().y), Align2::LEFT_CENTER, &rg.name, look::regular(13.0), Color32::WHITE);
        // (a multitrack set's region: the name is a pop-up of the set's files and its downmix)
        crate::stdownmix::file_popup(app, ui, hr, file);
    }
    if let Some(l) = app.audio_edit.files.get(file) {
        let mid = main.center().y;
        let half = main.height() / 2.0 - 3.0;
        let n = main.width().ceil() as usize;
        let cols = l.overview.columns(&l.audio.data, None, vs * rate as f64, spp * rate as f64, n);
        for (k, (mn, mx)) in cols.iter().enumerate() {
            let s = s_of(main.min.x + k as f32);
            if s < 0.0 || s > secs {
                continue;
            }
            let inside = s >= ra && s <= rb;
            let a = mid - mx.clamp(-1.0, 1.0) * half;
            let bb = mid - mn.clamp(-1.0, 1.0) * half;
            mp.vline(main.min.x + k as f32 + 0.5, a..=bb.max(a + 1.0), Stroke::new(1.0, if inside { st_wave() } else { st_wave().gamma_multiply(0.45) }));
        }
        mp.hline(main.x_range(), mid, Stroke::new(1.0, st_grid()));
    }
    // (a MIDI region: its notes, by pitch, where the waveform is)
    midi_notes(&mp, main.shrink2(vec2(0.0, 6.0)), &notes, (lo_pitch, hi_pitch), &x_of, Some((ra, rb)));
    // transients (View ▸ Show Transients; a MIDI region's: its notes' onsets)
    let mut trs = Vec::new();
    if midi {
        trs = crate::stmidi::onsets(app, t, r);
    } else if app.audio_edit.st.show_transients || app.audio_edit.st.snap_transients {
        trs = transients(app, file).into_iter().map(|f| f as f64 / rate as f64).collect::<Vec<_>>();
    }
    if app.audio_edit.st.show_transients {
        for &s in &trs {
            let xk = x_of(s);
            if main.x_range().contains(xk) {
                mp.vline(xk, main.min.y..=main.min.y + 10.0, Stroke::new(1.0, look::text_dim()));
            }
        }
    }
    // the playhead
    let rt = crate::smarttempo::region_time(app, t, r);
    if let Some(rt) = &rt {
        let ph = x_of(crate::smarttempo::tick_to_file(app, rt, app.position()));
        if main.x_range().contains(ph) {
            mp.vline(ph, header.min.y..=main.max.y, Stroke::new(crate::prefs::playhead_width(), look::playhead()));
        }
    }
    crate::sthints::draw_locks(&map, &mp, main, &x_of, None);
    if crate::sthints::hint_view(app, ui, id, main, ruler, &x_of, &s_of, file, rt.as_ref()) {
        if midi {
            p.vline(amp.max.x, amp.y_range(), Stroke::new(1.0, look::line()));
            return;
        }
        amp_scale(&p, amp, Rect::from_min_max(pos2(amp.min.x, main.min.y + 3.0), pos2(amp.max.x, main.max.y - 3.0)), 25.0, true, 1.0);
        p.vline(amp.max.x, amp.y_range(), Stroke::new(1.0, look::line()));
        return;
    }
    // ---- gestures: the beat markers (click selects, drag moves, double-click: the downbeat),
    // Shift-drag selects beats, a click elsewhere places the playhead
    let gest = Rect::from_min_max(ruler.min, main.max);
    let resp = ui.interact(gest, id.with("main"), Sense::click_and_drag());
    let near = |px: f32| -> Option<usize> {
        let k = map.nearest_beat(s_of(px))?;
        ((x_of(map.beats[k]) - px).abs() < 5.0).then_some(k)
    };
    if let Some(h) = resp.hover_pos() {
        if near(h.x).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
    }
    let drag_key = id.with("drag");
    let alt = ui.input(|i| i.modifiers.alt);
    if resp.drag_started() {
        // where the press was (the drag starts a few points later)
        if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
            let shift = ui.input(|i| i.modifiers.shift);
            if alt {
                // Option-drag: zooms in on the stretch when released
                ui.data_mut(|d| d.insert_temp(drag_key, (i64::MIN, pp.x as f64)));
            } else if let (false, Some(k)) = (shift, near(pp.x)) {
                app.audio_edit.st.selected = Some(k);
                app.audio_edit.st.range = None;
                crate::smarttempo::edit(app, file, |_| {});
                // one undo step for the whole drag
                if let Some(a) = app.audio_edit.st.maps.get_mut(file) {
                    a.undo.push(a.map.clone());
                    a.redo.clear();
                }
                ui.data_mut(|d| d.insert_temp(drag_key, (k as i64, 0.0f64)));
            } else {
                let k = map.nearest_beat(s_of(pp.x)).unwrap_or(0);
                ui.data_mut(|d| d.insert_temp(drag_key, (-1i64 - k as i64, 0.0f64)));
            }
        }
    }
    if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
        let (k, _) = ui.data(|d| d.get_temp::<(i64, f64)>(drag_key)).unwrap_or((i64::MIN, 0.0));
        if k >= 0 {
            let mut s = s_of(pp.x).clamp(0.0, secs);
            // Snap to Transients, or ⌘-drag: onto the nearest analysis point (transient)
            if (app.audio_edit.st.snap_transients || ui.input(|i| i.modifiers.command)) && !ui.input(|i| i.modifiers.shift) {
                let trs = if trs.is_empty() { transients(app, file).into_iter().map(|f| f as f64 / rate as f64).collect() } else { trs.clone() };
                if let Some(&tsec) = trs.iter().min_by(|a, b| (*a - s).abs().total_cmp(&(*b - s).abs())) {
                    if ((x_of(tsec) - pp.x).abs()) < 6.0 {
                        s = tsec;
                    }
                }
            }
            if let Some(a) = app.audio_edit.st.maps.get_mut(file) {
                a.map.move_beat(k as usize, s);
                let (bar, beat) = a.map.bar_beat(k as usize);
                let tempo = a.map.tempo_at(s);
                app.help_tag = Some(vec![("Beat:".into(), format!("{bar}. {beat}.")), ("Tempo:".into(), format!("{tempo:.2}"))]);
            }
        } else if k != i64::MIN {
            let from = (-1 - k) as usize;
            let to = map.nearest_beat(s_of(pp.x)).unwrap_or(from);
            app.audio_edit.st.range = Some((from.min(to), from.max(to)));
            app.audio_edit.st.selected = None;
        }
    }
    if resp.drag_stopped() {
        if let (Some((i64::MIN, x0)), Some(pp)) = (ui.data(|d| d.get_temp::<(i64, f64)>(drag_key)), resp.interact_pointer_pos()) {
            if let Some((vs2, spp2)) = crate::stextra::zoom_to(vs, spp, x0 as f32, pp.x, main.min.x, w) {
                app.audio_edit.zoomed = true;
                app.audio_edit.st.view_start = vs2;
                app.audio_edit.st.sec_per_px = spp2;
            }
        }
        ui.data_mut(|d| d.remove::<(i64, f64)>(drag_key));
        // the edit undone if nothing moved
        if let Some(a) = app.audio_edit.st.maps.get_mut(file) {
            if a.undo.last() == Some(&a.map) {
                a.undo.pop();
            }
        }
    }
    if resp.double_clicked() {
        if let Some(k) = resp.interact_pointer_pos().and_then(|pp| near(pp.x)) {
            crate::smarttempo::edit(app, file, |m| m.set_downbeat(k));
        } else if let (Some(pp), Some(rt)) = (resp.interact_pointer_pos(), &rt) {
            // away from a beat: playback starts there
            let tk = crate::smarttempo::file_to_tick(app, rt, s_of(pp.x));
            if tk >= 0.0 {
                app.locate(tk);
                if !app.playing() {
                    app.play_stop();
                }
            }
        }
    } else if resp.clicked() && alt {
        // Option-click: zooms out
        if let Some(pp) = resp.interact_pointer_pos() {
            let (vs2, spp2) = crate::stextra::zoom_out(vs, spp, pp.x, main.min.x, (secs / w).max(1e-4) * 2.0);
            app.audio_edit.zoomed = true;
            app.audio_edit.st.view_start = vs2;
            app.audio_edit.st.sec_per_px = spp2;
        }
    } else if resp.clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            match near(pp.x) {
                Some(k) => {
                    app.audio_edit.st.selected = Some(k);
                    app.audio_edit.st.range = None;
                }
                None => {
                    app.audio_edit.st.selected = None;
                    app.audio_edit.st.range = None;
                    if let Some(rt) = &rt {
                        let tk = crate::smarttempo::file_to_tick(app, rt, s_of(pp.x));
                        if tk >= 0.0 {
                            app.locate(tk);
                        }
                    }
                }
            }
        }
    }
    let ctx_resp = resp.clone();
    ctx_resp.context_menu_fit(|ui| {
        ui.set_min_width(230.0);
        for item in crate::menus::local("smarttempo-Edit").iter().filter(|i| !i.separator && i.children.is_empty()) {
            if ui.button(&item.label).clicked() {
                if !command(app, &item.label) {
                    crate::stmidi::command(app, &item.label);
                }
                ui.close();
            }
        }
        crate::sthints::lock_items(app, ui, file);
    });
    crate::sthints::handles(app, ui, id, main, &x_of, &s_of, file);
    if midi {
        p.vline(amp.max.x, amp.y_range(), Stroke::new(1.0, look::line()));
        return;
    }
    amp_scale(&p, amp, Rect::from_min_max(pos2(amp.min.x, main.min.y + 3.0), pos2(amp.max.x, main.max.y - 3.0)), 25.0, true, 1.0);
    p.vline(amp.max.x, amp.y_range(), Stroke::new(1.0, look::line()));
    let _ = x;
}

/// A MIDI region's notes in the Smart Tempo Editor (main display or overview), by pitch between
/// `range`'s lowest and highest; outside the region (`region`: its seconds) dimmed.
fn midi_notes(p: &Painter, area: Rect, notes: &[(f64, f64, u8, u8)], range: (u8, u8), x_of: &dyn Fn(f64) -> f32, region: Option<(f64, f64)>) {
    if notes.is_empty() {
        return;
    }
    let (lo, hi) = (range.0.min(range.1) as f32, range.1.max(range.0) as f32);
    let rows = (hi - lo + 3.0).max(12.0);
    let row = area.height() / rows;
    let h = row.clamp(1.5, 7.0);
    let mid = (lo + hi) / 2.0;
    for &(s, len, pitch, _) in notes {
        let x0 = x_of(s);
        let x1 = x_of(s + len).max(x0 + 2.0);
        if x1 < area.min.x || x0 > area.max.x {
            continue;
        }
        let y = area.center().y - (pitch as f32 - mid) * row;
        let inside = region.is_none_or(|(a, b)| s >= a - 1e-6 && s < b);
        let col = if inside { st_wave() } else { st_wave().gamma_multiply(0.45) };
        let r = Rect::from_min_max(pos2(x0, y - h / 2.0), pos2(x1, y + h / 2.0)).intersect(area);
        p.rect_filled(r, (h / 2.0).min(2.0), col);
    }
}

/// The Smart Tempo Editor's local bar at a width: which controls show; those that don't fit go
/// into its "⋯" menu (dropped in this order: the click/audio balance, Is a Loop and Cycle, the
/// "Tempo:" label, the LCD compacted, the Tempo pop-up, click and Listen, Horizontal Zoom, Catch).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StBar {
    pub catch: bool,
    pub compact_lcd: bool,
    pub tempo_label: bool,
    pub tempo_popup: bool,
    pub balance: bool,
    pub loop_cycle: bool,
    pub click_listen: bool,
    pub zoom: bool,
    /// Widths (points): left group, the Tempo pop-up block, the right group with "⋯".
    pub left_w: f32,
    pub tempo_w: f32,
    pub right_w: f32,
}

impl StBar {
    pub fn overflow(&self) -> bool {
        !(self.catch && self.tempo_popup && self.balance && self.loop_cycle && self.click_listen && self.zoom)
    }

    fn measure(&mut self, apply: bool) -> f32 {
        // Edit / View, Hint Mode, Catch, Apply Changes (when shown)
        self.left_w = if self.catch { 232.0 } else { 192.0 } + if apply { 112.0 } else { 0.0 } + 8.0;
        self.tempo_w = match (self.tempo_popup, self.tempo_label) {
            (false, _) => 0.0,
            (true, true) => 12.0 + 50.0 + 118.0,
            (true, false) => 12.0 + 100.0,
        } + 10.0;
        self.right_w = 6.0 + if self.zoom { 100.0 } else { 0.0 } + if self.click_listen { 84.0 } else { 0.0 } + if self.loop_cycle { 84.0 } else { 0.0 } + if self.balance { 98.0 } else { 0.0 } + if self.overflow() { 44.0 } else { 0.0 } + 8.0;
        self.left_w + if self.compact_lcd { 310.0 } else { 386.0 } + self.tempo_w + self.right_w
    }
}

pub fn st_bar_layout(width: f32, apply: bool) -> StBar {
    let mut l = StBar { catch: true, compact_lcd: false, tempo_label: true, tempo_popup: true, balance: true, loop_cycle: true, click_listen: true, zoom: true, left_w: 0.0, tempo_w: 0.0, right_w: 0.0 };
    let steps: [fn(&mut StBar); 8] = [|l| l.balance = false, |l| l.loop_cycle = false, |l| l.tempo_label = false, |l| l.compact_lcd = true, |l| l.tempo_popup = false, |l| l.click_listen = false, |l| l.zoom = false, |l| l.catch = false];
    for s in steps {
        if l.measure(apply) <= width {
            break;
        }
        s(&mut l);
    }
    l.measure(apply);
    l
}

fn bars_dense(spp: f64, map: &lg_audio::tempo::BeatMap) -> bool {
    let bar_secs = 60.0 / map.tempo() * map.beats_per_bar as f64;
    bar_secs / spp > 30.0
}

// ---------------------------------------------------------------------------------------------
// sheets

fn dialogs(app: &mut App, ctx: &egui::Context, file: &Path) {
    let Some(d) = app.audio_edit.dialog.clone() else { return };
    let mut open = true;
    let mut close = false;
    match d {
        Dialog::ChangeGain { mut percent, mut db, mut relative } => {
            let peak = sel_or_region(app, file).and_then(|r| app.audio_edit.files.get(file).map(|l| lg_audio::ops::peak(&l.audio, r))).unwrap_or(0.0);
            egui::Window::new("Change Gain").collapsible(false).resizable(false).open(&mut open).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut relative, true, "Change Relative");
                    ui.radio_value(&mut relative, false, "Change Absolute");
                });
                ui.add_space(4.0);
                egui::Grid::new("cg").num_columns(3).show(ui, |ui| {
                    ui.label("Change:");
                    if ui.add(egui::DragValue::new(&mut percent).range(1.0..=1000.0).speed(0.5).suffix(" %")).changed() {
                        db = lg_audio::ops::percent_to_db(percent);
                    }
                    if ui.add(egui::DragValue::new(&mut db).range(-40.0..=20.0).speed(0.05).suffix(" dB")).changed() {
                        percent = 100.0 * 10f32.powf(db / 20.0);
                    }
                    ui.end_row();
                    ui.label("Maximum Level:");
                    ui.label(format!("{:.1} %", peak * 100.0));
                    ui.label(format!("{:.1} dB", 20.0 * peak.max(1e-6).log10()));
                    ui.end_row();
                    ui.label("Result:");
                    let res = if relative { peak * 10f32.powf(db / 20.0) } else { 10f32.powf(db / 20.0) };
                    ui.label(format!("{:.1} %", res * 100.0));
                    ui.label(if res > 1.0 { "clips" } else { "" });
                    ui.end_row();
                });
                if ui.button("Search Maximum").clicked() {
                    db = -20.0 * peak.max(1e-6).log10();
                    percent = 100.0 * 10f32.powf(db / 20.0);
                    relative = true;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui.button("Change").clicked() {
                        let gain_db = if relative { db } else { db - 20.0 * peak.max(1e-6).log10() };
                        destructive(app, file, "Change Gain", |a, r| lg_audio::ops::change_gain(a, r, gain_db));
                        close = true;
                    }
                });
            });
            if !close {
                app.audio_edit.dialog = Some(Dialog::ChangeGain { percent, db, relative });
            }
        }
        Dialog::Settings => {
            let (mut nd, mut fc, mut sd) = (app.audio_edit.normalize_db, app.audio_edit.fade_curve as i32, app.audio_edit.silence_db);
            let (mut si, mut so) = (app.audio_edit.fade_s_in, app.audio_edit.fade_s_out);
            egui::Window::new("Function Settings").collapsible(false).resizable(false).open(&mut open).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                egui::Grid::new("fs").num_columns(3).show(ui, |ui| {
                    // Normalize: Peak at (percent, or dB)
                    ui.label("Normalize: Peak at");
                    let mut pct = 100.0 * 10f32.powf(nd / 20.0);
                    if ui.add(egui::DragValue::new(&mut pct).range(1.0..=100.0).speed(0.2).suffix(" %")).changed() {
                        nd = lg_audio::ops::percent_to_db(pct);
                    }
                    ui.add(egui::DragValue::new(&mut nd).range(-40.0..=0.0).speed(0.1).suffix(" dB"));
                    ui.end_row();
                    ui.label("Fade Curve:");
                    ui.add(egui::Slider::new(&mut fc, -99..=99));
                    ui.vertical(|ui| {
                        ui.checkbox(&mut si, "S Curve (Fade-In)");
                        ui.checkbox(&mut so, "S Curve (Fade-Out)");
                    });
                    ui.end_row();
                    ui.label("Silence Threshold:");
                    ui.add(egui::DragValue::new(&mut sd).range(-96.0..=-20.0).speed(0.5).suffix(" dB"));
                    ui.end_row();
                });
                if ui.button("OK").clicked() {
                    close = true;
                }
            });
            app.audio_edit.normalize_db = nd;
            app.audio_edit.fade_curve = fc as i8;
            app.audio_edit.silence_db = sd;
            app.audio_edit.fade_s_in = si;
            app.audio_edit.fade_s_out = so;
            save_function_settings(app);
        }
        Dialog::Confirm { cmd, msg } => {
            egui::Window::new("Audio File Editor").collapsible(false).resizable(false).title_bar(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_max_width(340.0);
                ui.label(egui::RichText::new(format!("{cmd}: this changes the audio file permanently.")).strong());
                ui.label(&msg);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                    if ui.button("Process").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        close = true;
                        app.audio_edit.dialog = None;
                        app.audio_edit.confirmed = true;
                        command(app, &cmd);
                        app.audio_edit.confirmed = false;
                    }
                });
            });
        }
        Dialog::SaveCopy(mut d) => {
            let mut go = false;
            let title = if d.whole { "Save A Copy As" } else { "Save Selection As" };
            egui::Window::new(title).collapsible(false).resizable(false).open(&mut open).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                egui::Grid::new("sca").num_columns(2).show(ui, |ui| {
                    ui.label("Sample Rate:");
                    egui::ComboBox::from_id_salt("sca-rate").selected_text(if d.rate == 0 { "Original".to_string() } else { format!("{} kHz", d.rate as f32 / 1000.0) }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.rate, 0, "Original");
                        for r in crate::share::RATES {
                            ui.selectable_value(&mut d.rate, r, format!("{} kHz", r as f32 / 1000.0));
                        }
                    });
                    ui.end_row();
                    ui.label("Bit Depth:");
                    egui::ComboBox::from_id_salt("sca-bits").selected_text(crate::share::BITS.iter().find(|b| b.1 == d.bits).map_or("Original", |b| b.0)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.bits, 0, "Original");
                        for (n, b) in crate::share::BITS {
                            ui.selectable_value(&mut d.bits, b, n);
                        }
                    });
                    ui.end_row();
                    ui.label("File Format:");
                    egui::ComboBox::from_id_salt("sca-fmt").selected_text(if d.aiff { "AIFF" } else { "WAVE" }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.aiff, false, "WAVE");
                        ui.selectable_value(&mut d.aiff, true, "AIFF");
                    });
                    ui.end_row();
                    ui.label("Stereo Conversion:");
                    egui::ComboBox::from_id_salt("sca-st").selected_text(STEREO_CONVERSIONS[d.stereo.min(2)]).show_ui(ui, |ui| {
                        for (k, n) in STEREO_CONVERSIONS.iter().enumerate() {
                            ui.selectable_value(&mut d.stereo, k, *n);
                        }
                    });
                    ui.end_row();
                    ui.label("Dither Type:");
                    egui::ComboBox::from_id_salt("sca-dither").selected_text(d.dither.name()).show_ui(ui, |ui| {
                        for x in crate::share::Dither::ALL {
                            ui.selectable_value(&mut d.dither, x, x.name());
                        }
                    });
                    ui.end_row();
                });
                ui.checkbox(&mut d.add_to_pa, "Add resulting files to Project Audio");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui.button("Save").clicked() {
                        go = true;
                    }
                });
            });
            if go {
                let cmd = if d.whole { "Save A Copy of Audio File As…" } else { "Save Selection As…" };
                app.audio_edit.last_copy = Some(d);
                app.audio_edit.dialog = None;
                app.audio_edit.confirmed = true;
                command(app, cmd);
                app.audio_edit.confirmed = false;
                close = true;
            } else if !close {
                app.audio_edit.dialog = Some(Dialog::SaveCopy(d));
            }
        }
        Dialog::TimePitch { mut tempo_pct, mut cents } => {
            egui::Window::new("Time and Pitch Machine").collapsible(false).resizable(false).open(&mut open).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                egui::Grid::new("tpm").num_columns(2).show(ui, |ui| {
                    ui.label("Tempo Change:");
                    ui.add(egui::DragValue::new(&mut tempo_pct).range(-75.0..=300.0).speed(0.1).suffix(" %"));
                    ui.end_row();
                    ui.label("Transposition:");
                    ui.add(egui::DragValue::new(&mut cents).range(-2400.0..=2400.0).speed(1.0).suffix(" cents"));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui.button("Process and Paste").clicked() {
                        let (tp, c) = (tempo_pct as f64, cents as f64);
                        destructive(app, file, "Time and Pitch Machine", |a, r| {
                            let ch = a.channels;
                            let part = a.data[r.start * ch..r.end * ch].to_vec();
                            let mut out = if c.abs() > 0.01 { lg_audio::stretch::pitch_shift(&part, ch, a.rate, c) } else { part };
                            if tp.abs() > 0.001 {
                                out = lg_audio::stretch::stretch(&out, ch, a.rate, 1.0 / (1.0 + tp / 100.0));
                            }
                            a.data.splice(r.start * ch..r.end * ch, out);
                        });
                        close = true;
                    }
                });
            });
            if !close {
                app.audio_edit.dialog = Some(Dialog::TimePitch { tempo_pct, cents });
            }
        }
    }
    if close || !open {
        app.audio_edit.dialog = None;
    }
}

// ---------------------------------------------------------------------------------------------
// commands

/// Commands that also mean something elsewhere (Undo, Copy…): ours only while the pointer is
/// over the editor (or its local menus).
const GENERIC: &[&str] = &["Undo", "Redo", "Cut", "Copy", "Paste", "Delete", "Select All", "Delete and Move"];

/// Every command name `command` runs (for the menus' enabling).
pub const COMMANDS: &[&str] = &[
    // Audio File: the local menu and the key commands
    "Create Backup", "Revert to Backup", "Save A Copy of Audio File As…", "Save Selection As…", "Detect Transients", "Detect Transients of Audio File", "Update File Information", "Refresh Overview",
    "Select All Previous Samples", "Select All Following Samples", "Region -> Selection", "Selection -> Region", "Create New Region", "Sample Loop -> Selection", "Selection -> Sample Loop", "Write Sample Loop to Audio File",
    "Selection Start", "Selection End", "Region Start", "Region End", "Region Anchor", "Previous Transient", "Next Transient",
    "Go to Region Start", "Go to Region End", "Go to Region Anchor", "Go to Previous Transient", "Go to Next Transient",
    "Selection Start To Previous Transient", "Selection Start To Next Transients", "Selection End To Previous Transient", "Selection End To Next Transient",
    "Set Selection Start To Previous Transient", "Set Selection Start To Next Transients", "Set Selection End To Previous Transient", "Set Selection End To Next Transient",
    "Selection Start and End to Previous Transient", "Selection Start and End to Next Transient", "Selection Start and End to Previous Transient and Play", "Selection Start and End to Next Transient and Play",
    "Region Anchor to Previous Transient", "Region Anchor to Next Transient", "Set Region Anchor to Previous Transient", "Set Region Anchor to Next Transient", "Set Region Anchor to Playhead", "Set Region Anchor to Region Start",
    "Snap Edits to Zero Crossings", "Toggle Snap Edits to Zero Crossings", "Lock Position in Track when moving Anchor",
    "Normalize", "Change Gain…", "Fade-In", "Fade-Out", "Silence", "Invert", "Reverse", "Trim", "Remove DC Offset", "Function Settings…", "Time and Pitch Machine…", "Adjust Tempo by Selection and Locators", "Search Peak", "Search Silence",
    "Samples", "Min:Sec:Ms", "SMPTE Time", "Bars/Beats", "Transient Editing Mode", "Toggle Transient Editing Mode", "Amplitude Percentage", "Amplitude Sample Value", "Scroll in Play", "Show as Sample & Hold", "Show File in Finder", "Show Files in Finder",
    "Increase Number of Transients", "Decrease Number of Transients",
    "Play/Stop All", "Play/Stop Region", "Play/Stop Region to Anchor", "Play/Stop Region from Anchor",
    "Open Audio File Editor…", "Show/Hide Audio File Editor",
    // Smart Tempo
    "Undo Edit Hint Marker", "Downmix Waveform", "Apply Region Tempo to Project Tempo…", "Apply Region Tempo to Project Tempo", "Apply Project Tempo to Region and Downbeat", "Maintain Time Position of All Regions", "Maintain Time Positions of All Regions",
    "Apply Changes Automatically", "Snap to Transients", "Snap To Transients", "Analyze Tempo", "Delete Hints", "Clear Hints", "Remove Tempo Information", "Revert to Original Recording Tempo", "Revert Changes",
    "All", "All Following", "All Previous", "Set Downbeat to Playhead Position", "Convert all Beat Hints to Downbeat Hints", "Convert all Downbeat Hints to Beat Hints",
    "Show Tempo Curve Overlay", "Show Transients", "Tap Tempo - Smart Tempo Editor", "Tap Tempo (Downbeat)", "Toggle Metronome Click - Smart Tempo Editor",
    "Scroll Left", "Scroll Right", "Select from Start to Playhead", "Select from Playhead to End", "Zoom All", "Center around Playhead", "Half Tempo", "Double Tempo", "Set Average Tempo for Selection", "Set Average Tempo within each Bar",
    "Extend First Tempo in Selection to Beginning", "Extend Last Tempo in Selection to End", "Trim Region To Selection", "Forward by Bar", "Rewind by Bar", "Forward by Beat", "Rewind by Beat", "Forward 8 Bars", "Rewind 8 Bars",
    // Project Audio (what applies to the selected region's file)
    "Select Previous Audio File", "Select Next Audio File", "Add Region",
    // the Audio Track Editor
    "Show/Hide Flex", "Show/Hide Automation",
    // while over the editor
    "Undo", "Redo", "Cut", "Copy", "Paste", "Delete", "Select All", "Delete and Move",
];

/// The Smart Tempo Editor's view key commands (Scroll Left / Right, Zoom All, Center around
/// Playhead) for region (`t`, `r`), audio or MIDI.
pub fn st_view_command(app: &mut App, name: &str, t: usize, r: usize) -> bool {
    match name {
        "Scroll Left" | "Scroll Right" => {
            let w = 600.0 * app.audio_edit.st.sec_per_px;
            let d = if name == "Scroll Left" { -w / 4.0 } else { w / 4.0 };
            app.audio_edit.st.view_start = (app.audio_edit.st.view_start + d).max(0.0);
            true
        }
        "Zoom All" => {
            app.audio_edit.st.fitted_for = None;
            true
        }
        "Center around Playhead" => {
            if let Some(rt) = crate::smarttempo::region_time(app, t, r) {
                let s = crate::smarttempo::tick_to_file(app, &rt, app.position());
                app.audio_edit.st.view_start = (s - 300.0 * app.audio_edit.st.sec_per_px).max(0.0);
            }
            true
        }
        _ => false,
    }
}

fn in_editor(app: &App) -> bool {
    crate::focus::editor(app) || app.audio_edit.ctx.as_ref().is_some_and(|c| c.input(|i| i.pointer.hover_pos()).is_some_and(|h| app.editor_rect.contains(h)))
}

/// Runs a command of the audio editors by its Logic name (key commands of the groups "Audio File
/// Editor", "Smart Tempo Editor", "Project Audio", "Windows Showing Audio Files", and the local
/// menus). False when it isn't one of theirs or doesn't apply now.
pub fn command(app: &mut App, name: &str) -> bool {
    // Cut / Delete with a marquee in the Track tab: that segment (ateselect.rs)
    if app.audio_edit.tab == Tab::Track && in_editor(app) && crate::ateselect::marquee_command(app, name) {
        return true;
    }
    // Undo, Copy… in the Track tab are the app's (the project's)
    if GENERIC.contains(&name) && (!in_editor(app) || app.audio_edit.tab == Tab::Track) {
        return false;
    }
    // (a view mode: no file needed)
    if name == "Show as Sample & Hold" {
        app.audio_edit.sample_hold = !app.audio_edit.sample_hold;
        return true;
    }
    // the editor-wide ones
    match name {
        "Open Audio File Editor…" | "Show/Hide Audio File Editor" => {
            if !is_audio_region(app) {
                return false;
            }
            let showing = app.bottom == crate::app::Bottom::PianoRoll && app.audio_edit.tab == Tab::File;
            if name.starts_with("Show/Hide") && showing {
                app.bottom = crate::app::Bottom::None;
            } else {
                app.bottom = crate::app::Bottom::PianoRoll;
                app.audio_edit.tab = Tab::File;
            }
            return true;
        }
        "Show/Hide Flex" => {
            app.audio_edit.show_flex = !app.audio_edit.show_flex;
            if let Some(t) = app.selected_region.map(|x| x.0).filter(|_| app.audio_edit.show_flex) {
                crate::flextool::ask_enable(app, t);
            }
            return true;
        }
        "Show/Hide Automation" if is_audio_region(app) && in_editor(app) => {
            return crate::ateauto::command(app, name);
        }
        "Toggle Snap Edits to Zero Crossings" | "Snap Edits to Zero Crossings" => {
            app.audio_edit.zero_cross = !app.audio_edit.zero_cross;
            return true;
        }
        "Lock Position in Track when moving Anchor" => {
            app.audio_edit.lock_anchor = !app.audio_edit.lock_anchor;
            return true;
        }
        "Select Previous Audio File" | "Select Next Audio File" => return next_audio_region(app, name.contains("Next")),
        _ => {}
    }
    let Some((t, r, rg, file)) = selected(app) else { return false };
    // Smart Tempo's names: in its tab (a few apply from anywhere)
    const ANYWHERE: &[&str] = &["Analyze Tempo", "Apply Region Tempo to Project Tempo…", "Apply Region Tempo to Project Tempo", "Apply Project Tempo to Region and Downbeat", "Set Downbeat to Playhead Position"];
    if app.audio_edit.tab == Tab::SmartTempo || ANYWHERE.contains(&name) {
        if st_view_command(app, name, t, r) {
            return true;
        }
        if app.audio_edit.tab == Tab::SmartTempo && GENERIC.contains(&name) {
            return crate::smarttempo::command(app, name);
        }
        if crate::smarttempo::command(app, name) {
            return true;
        }
    }
    // the Audio File Editor's names: in its tab (Project Audio's from anywhere)
    if app.audio_edit.tab != Tab::File && !["Detect Transients of Audio File", "Add Region", "Show Files in Finder"].contains(&name) {
        return false;
    }
    let Some(l) = load(app, &file) else { return false };
    let (frames, rate) = (l.audio.frames(), l.audio.rate);
    let x = extras(app, t, r);
    let (reg_a, reg_b) = region_frames(app, &rg, &x, rate);
    let sel = app.audio_edit.sel.map(|(a, b)| (a.min(b), a.max(b)));
    let play_frame = {
        let s = app.seconds_at(app.position()) - app.seconds_at(rg.start as f64);
        (x.offset as f64 + s * rate as f64).clamp(0.0, frames as f64) as usize
    };
    let confirmed = app.audio_edit.confirmed;
    let mut trs = || transients_of(app, &file);
    let prev_tr = |trs: &[usize], f: usize| trs.iter().rev().find(|&&x| x < f).copied();
    let next_tr = |trs: &[usize], f: usize| trs.iter().find(|&&x| x > f).copied();
    let locate_frame = |app: &mut App, f: usize| {
        let s = app.seconds_at(rg.start as f64) + (f as f64 - x.offset as f64) / rate as f64;
        let tk = crate::smarttempo::tick_at(app, s.max(0.0));
        app.locate(tk);
        // and into view
        let w = 600.0 * app.audio_edit.f_per_px;
        if (f as f64) < app.audio_edit.f_start || f as f64 > app.audio_edit.f_start + w {
            app.audio_edit.f_start = (f as f64 - w / 4.0).max(0.0);
        }
    };
    match name {
        // ---- Audio File
        "Create Backup" => match lg_audio::ops::create_backup(&file) {
            Ok(_) => app.tell("Backup created"),
            Err(e) => app.tell(format!("Couldn't make a backup: {e}")),
        },
        "Revert to Backup" => {
            if !lg_audio::ops::has_backup(&file) {
                app.tell("There's no backup of this file");
                return true;
            }
            // (Logic: Revert to Backup can't be undone; the file's undo steps go with it)
            app.audio_edit.file_undo.retain(|u| u.0 != file);
            app.audio_edit.file_redo.retain(|u| u.0 != file);
            match lg_audio::ops::revert_to_backup(&file) {
                Ok(()) => {
                    app.audio_edit.files.remove(&file);
                    app.load_engine();
                    app.tell("Reverted to the backup");
                }
                Err(e) => app.tell(format!("Couldn't revert: {e}")),
            }
        }
        "Save A Copy of Audio File As…" | "Save Selection As…" if !confirmed => {
            let l = app.audio_edit.files.get(&file);
            let aiff = l.is_some_and(|l| l.audio.format == lg_audio::Format::Aiff);
            let mut d = app.audio_edit.last_copy.clone().unwrap_or(SaveCopy { whole: true, rate: 0, bits: 0, aiff, stereo: 0, dither: crate::share::Dither::None, add_to_pa: false });
            d.whole = name.starts_with("Save A Copy");
            app.audio_edit.dialog = Some(Dialog::SaveCopy(d));
        }
        "Save A Copy of Audio File As…" | "Save Selection As…" => {
            let whole = name.starts_with("Save A Copy");
            let opts = app.audio_edit.last_copy.clone().unwrap_or(SaveCopy { whole, rate: 0, bits: 0, aiff: false, stereo: 0, dither: crate::share::Dither::None, add_to_pa: false });
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("audio").to_string();
            let ext = if opts.aiff { "aif".to_string() } else { "wav".to_string() };
            let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
            let mut k = 1;
            let path = loop {
                let p = dir.join(format!("{stem}{}#{k:02}.{ext}", if whole { "" } else { " selection" }));
                if !p.exists() {
                    break p;
                }
                k += 1;
            };
            let Some(l) = app.audio_edit.files.get(&file) else { return false };
            let part = if whole { l.audio.clone() } else { l.audio.slice(sel.map_or(reg_a..reg_b, |s| s.0..s.1)) };
            let out = opts.convert(&part);
            match out.write(&path) {
                Ok(()) => {
                    app.tell(format!("Saved {}", path.display()));
                    if opts.add_to_pa {
                        crate::projaudio::add_files(app, vec![path.clone()]);
                    }
                }
                Err(e) => app.tell(format!("Couldn't save: {e}")),
            }
        }
        "Detect Transients" | "Detect Transients of Audio File" => {
            if let Some(l) = app.audio_edit.files.get_mut(&file) {
                l.transients = None;
            }
            app.audio_edit.transient_mode = true;
            let n = transients_of(app, &file).len();
            app.tell(format!("{n} transients"));
        }
        "Update File Information" | "Refresh Overview" => {
            app.audio_edit.files.remove(&file);
            let _ = load(app, &file);
        }
        // ---- Edit
        "Undo" => return file_undo(app, false),
        "Redo" => return file_undo(app, true),
        "Copy" | "Cut" => {
            let Some((a, b)) = sel.filter(|s| s.0 != s.1) else { return false };
            app.audio_edit.clipboard = app.audio_edit.files.get(&file).map(|l| l.audio.slice(a..b));
            if name == "Cut" {
                destructive(app, &file, "Cut", |au, r| {
                    let c = au.channels;
                    au.data.drain(r.start * c..r.end * c);
                });
                app.audio_edit.sel = Some((a, a));
            }
        }
        "Paste" => {
            let Some(clip) = app.audio_edit.clipboard.clone() else { return false };
            let at = sel.map_or(play_frame, |s| s.0);
            // over a selection: the selected audio is replaced
            let over = sel.filter(|s| s.0 != s.1);
            let ok = destructive(app, &file, "Paste", |au, r| {
                let _ = r;
                let c = au.channels;
                let data: Vec<f32> = (0..clip.frames()).flat_map(|f| (0..c).map(move |ch| (f, ch))).map(|(f, ch)| clip.at(f, ch)).collect();
                let at = at.min(au.frames());
                let end = over.map_or(at, |s| s.1.min(au.frames()));
                au.data.splice(at * c..end * c, data);
            });
            if ok {
                app.audio_edit.sel = Some((at, at + clip.frames()));
            }
        }
        // Delete: erased without copying, a gap (silence) left; Delete and Move: the
        // following audio moves earlier
        "Delete" => {
            let Some((a, b)) = sel.filter(|s| s.0 != s.1) else { return false };
            // Transient Editing Mode: the transient markers in the selection go
            if app.audio_edit.transient_mode {
                if let Some(tr) = app.audio_edit.files.get_mut(&file).and_then(|l| l.transients.as_mut()) {
                    let gone: Vec<usize> = tr.iter().copied().filter(|&v| v >= a && v <= b).collect();
                    tr.retain(|&v| v < a || v > b);
                    invalidate(&file, &gone);
                }
                return true;
            }
            destructive(app, &file, "Delete", lg_audio::ops::silence);
        }
        "Delete and Move" => {
            let Some((a, b)) = sel.filter(|s| s.0 != s.1) else { return false };
            destructive(app, &file, "Delete and Move", |au, r| {
                let c = au.channels;
                au.data.drain(r.start * c..r.end * c);
            });
            app.audio_edit.sel = Some((a, a.min(b)));
        }
        "Select All" => app.audio_edit.sel = Some((0, frames)),
        "Select All Previous Samples" => app.audio_edit.sel = Some((0, sel.map_or(play_frame, |s| s.1))),
        "Select All Following Samples" => app.audio_edit.sel = Some((sel.map_or(play_frame, |s| s.0), frames)),
        "Region -> Selection" => app.audio_edit.sel = Some((reg_a, reg_b)),
        "Selection -> Region" => {
            let Some((a, b)) = sel.filter(|s| s.0 != s.1) else { return false };
            return set_region_span(app, t, r, a as f64 / rate as f64, b as f64 / rate as f64);
        }
        "Create New Region" | "Add Region" => {
            let (a, b) = sel.filter(|s| s.0 != s.1).unwrap_or((reg_a, reg_b));
            checkpoint(app, "Create Region");
            let start_sec = app.seconds_at(rg.start as f64) + (a as f64 - x.offset as f64) / rate as f64;
            let st = crate::smarttempo::tick_at(app, start_sec.max(0.0));
            let en = crate::smarttempo::tick_at(app, start_sec.max(0.0) + (b - a) as f64 / rate as f64);
            let mut nr = rg.clone();
            nr.name = format!("{}.1", rg.name);
            nr.start = st.round() as u32;
            nr.length = (en - st).round().max(1.0) as u32;
            nr.source = None;
            nr.origin = rg.source.clone().or(rg.origin.clone());
            let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return false };
            tr.regions.push(nr);
            let ri = tr.regions.len() - 1;
            set_extras(app, t, ri, RegionAudio { file: file.clone(), offset: a, ..Default::default() });
            app.selected_region = Some((t, ri));
            app.after_edit();
        }
        "Sample Loop -> Selection" => {
            let Some(l) = app.audio_edit.sample_loop else { return false };
            app.audio_edit.sel = Some(l);
        }
        "Selection -> Sample Loop" => {
            let Some(s) = sel.filter(|s| s.0 != s.1) else { return false };
            app.audio_edit.sample_loop = Some(s);
        }
        "Write Sample Loop to Audio File" => {
            let Some((a, b)) = app.audio_edit.sample_loop else { return false };
            // a RIFF 'smpl' chunk (one forward loop)
            // (the sample period at 8, the unity note at 12: the layout readers expect)
            let smpl = lg_synth::wav::smpl_chunk(rate, 60, Some((a as u32, b as u32)));
            destructive(app, &file, "Write Sample Loop", move |au, _| {
                au.extra.retain(|c| &c.0 != b"smpl");
                au.extra.push((*b"smpl", smpl));
            });
        }
        // ---- Go to / Set
        "Selection Start" => locate_frame(app, sel.map_or(reg_a, |s| s.0)),
        "Selection End" => locate_frame(app, sel.map_or(reg_b, |s| s.1)),
        "Region Start" | "Go to Region Start" => locate_frame(app, reg_a),
        "Region End" | "Go to Region End" => locate_frame(app, reg_b),
        "Region Anchor" | "Go to Region Anchor" => locate_frame(app, x.offset + x.anchor),
        "Previous Transient" | "Go to Previous Transient" => {
            let Some(f) = prev_tr(&trs(), play_frame) else { return false };
            locate_frame(app, f);
        }
        "Next Transient" | "Go to Next Transient" => {
            let Some(f) = next_tr(&trs(), play_frame) else { return false };
            locate_frame(app, f);
        }
        "Selection Start To Previous Transient" | "Set Selection Start To Previous Transient" | "Selection Start To Next Transients" | "Set Selection Start To Next Transients" => {
            let (a, b) = sel.unwrap_or((play_frame, play_frame));
            let f = if name.contains("Previous") { prev_tr(&trs(), a) } else { next_tr(&trs(), a) };
            let Some(f) = f else { return false };
            app.audio_edit.sel = Some((f.min(b), f.max(b)));
        }
        "Selection End To Previous Transient" | "Set Selection End To Previous Transient" | "Selection End To Next Transient" | "Set Selection End To Next Transient" => {
            let (a, b) = sel.unwrap_or((play_frame, play_frame));
            let f = if name.contains("Previous") { prev_tr(&trs(), b) } else { next_tr(&trs(), b) };
            let Some(f) = f else { return false };
            app.audio_edit.sel = Some((a.min(f), a.max(f)));
        }
        "Selection Start and End to Previous Transient" | "Selection Start and End to Next Transient" | "Selection Start and End to Previous Transient and Play" | "Selection Start and End to Next Transient and Play" => {
            // the selection becomes the span between two transients, a step back or on
            let trs = trs();
            let (a, _) = sel.unwrap_or((play_frame, play_frame));
            let s = if name.contains("Previous") { prev_tr(&trs, a) } else { next_tr(&trs, a) };
            let Some(s) = s else { return false };
            let e = next_tr(&trs, s).unwrap_or(frames);
            app.audio_edit.sel = Some((s, e));
            if name.ends_with("and Play") {
                prelisten(app, &file);
            }
        }
        "Region Anchor to Previous Transient" | "Set Region Anchor to Previous Transient" | "Region Anchor to Next Transient" | "Set Region Anchor to Next Transient" | "Set Region Anchor to Playhead" | "Set Region Anchor to Region Start" => {
            let cur = x.offset + x.anchor;
            let f = match name {
                n if n.contains("Previous") => prev_tr(&trs(), cur),
                n if n.contains("Next") => next_tr(&trs(), cur),
                n if n.contains("Playhead") => Some(play_frame),
                _ => Some(reg_a),
            };
            let Some(f) = f else { return false };
            checkpoint(app, "Move Anchor");
            let mut nx = extras(app, t, r);
            nx.anchor = f.clamp(reg_a, reg_b) - reg_a;
            set_extras(app, t, r, nx);
        }
        // ---- Functions (destructive)
        "Normalize" => {
            let db = app.audio_edit.normalize_db;
            destructive(app, &file, "Normalize", |a, r| {
                lg_audio::ops::normalize(a, r, db);
            });
        }
        "Change Gain…" => app.audio_edit.dialog = Some(Dialog::ChangeGain { percent: 100.0, db: 0.0, relative: true }),
        "Fade-In" => {
            let c = app.audio_edit.fade_curve;
            if app.audio_edit.fade_s_in {
                destructive(app, &file, "Fade-In", |a, r| s_fade(a, r, false));
            } else {
                destructive(app, &file, "Fade-In", |a, r| lg_audio::ops::fade_in(a, r, c));
            }
        }
        "Fade-Out" => {
            let c = app.audio_edit.fade_curve;
            if app.audio_edit.fade_s_out {
                destructive(app, &file, "Fade-Out", |a, r| s_fade(a, r, true));
            } else {
                destructive(app, &file, "Fade-Out", |a, r| lg_audio::ops::fade_out(a, r, c));
            }
        }
        "Silence" => {
            destructive(app, &file, "Silence", lg_audio::ops::silence);
        }
        "Invert" => {
            destructive(app, &file, "Invert", lg_audio::ops::invert);
        }
        "Reverse" => {
            destructive(app, &file, "Reverse", lg_audio::ops::reverse);
        }
        "Trim" => {
            let Some((a, b)) = sel.filter(|s| s.0 != s.1) else {
                app.tell("Select what to keep first");
                return true;
            };
            // regions in the Tracks area play parts the Trim removes: ask first
            if !confirmed && trim_affects(app, &file, a, b) {
                app.audio_edit.dialog = Some(Dialog::Confirm { cmd: "Trim".into(), msg: "Regions in the Tracks area use parts of this file outside the selection. Trim shortens them, or removes the ones wholly outside it.".into() });
                return true;
            }
            destructive(app, &file, "Trim", lg_audio::ops::trim);
        }
        "Remove DC Offset" => {
            destructive(app, &file, "Remove DC Offset", lg_audio::ops::remove_dc);
        }
        "Function Settings…" => app.audio_edit.dialog = Some(Dialog::Settings),
        "Time and Pitch Machine…" => app.audio_edit.dialog = Some(Dialog::TimePitch { tempo_pct: 0.0, cents: 0.0 }),
        "Adjust Tempo by Selection and Locators" => {
            // the project's tempo so the selection lasts as long as the cycle (locators)
            let Some((a, b)) = sel.filter(|s| s.0 != s.1) else { return false };
            let (c0, c1) = app.cycle;
            if c1 <= c0 {
                return false;
            }
            let secs = (b - a) as f64 / rate as f64;
            let beats = (c1 - c0) as f64 / PPQ_F;
            let bpm = beats * 60.0 / secs;
            checkpoint(app, "Adjust Tempo");
            app.set_tempo(bpm);
            app.after_edit();
            app.tell(format!("Tempo {bpm:.2} BPM"));
        }
        "Search Peak" => {
            let range = sel.filter(|s| s.0 != s.1).map_or(reg_a..reg_b, |s| s.0..s.1);
            let Some(f) = app.audio_edit.files.get(&file).and_then(|l| lg_audio::ops::search_peak(&l.audio, range)) else { return false };
            app.audio_edit.sel = Some((f, f));
            locate_frame(app, f);
        }
        "Search Silence" => {
            let from = sel.map_or(reg_a, |s| s.1);
            let th = 10f32.powf(app.audio_edit.silence_db / 20.0);
            let Some(s) = app.audio_edit.files.get(&file).and_then(|l| lg_audio::ops::search_silence(&l.audio, from, th, (rate / 20) as usize)) else {
                app.tell("No silence found");
                return true;
            };
            app.audio_edit.sel = Some((s.start, s.end));
            locate_frame(app, s.start);
        }
        // ---- View
        "Samples" => app.audio_edit.ruler = Ruler::Samples,
        "Min:Sec:Ms" => app.audio_edit.ruler = Ruler::MinSec,
        "SMPTE Time" => app.audio_edit.ruler = Ruler::Smpte,
        "Bars/Beats" => app.audio_edit.ruler = Ruler::BarsBeats,
        "Transient Editing Mode" | "Toggle Transient Editing Mode" => app.audio_edit.transient_mode = !app.audio_edit.transient_mode,
        "Increase Number of Transients" | "Decrease Number of Transients" => {
            let d = if name.starts_with("Increase") { 0.1 } else { -0.1 };
            app.audio_edit.sensitivity = (app.audio_edit.sensitivity + d).clamp(0.0, 1.0);
            if let Some(l) = app.audio_edit.files.get_mut(&file) {
                l.transients = None;
            }
            app.audio_edit.transient_mode = true;
        }
        "Amplitude Percentage" => app.audio_edit.amp_percent = true,
        "Amplitude Sample Value" => app.audio_edit.amp_percent = false,
        "Scroll in Play" => {
            if app.audio_edit.tab == Tab::SmartTempo {
                app.audio_edit.st.scroll_in_play = !app.audio_edit.st.scroll_in_play;
            } else {
                app.audio_edit.f_scroll_in_play = !app.audio_edit.f_scroll_in_play;
            }
        }
        "Show File in Finder" | "Show Files in Finder" => {
            let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
            // (never from checks and snapshots: it opens a window on the desktop)
            if std::env::var_os("LG_SNAP").is_some() {
                app.tell(format!("Show in Files: {}", dir.display()));
                return true;
            }
            let _ = std::process::Command::new("xdg-open").arg(dir).stdin(std::process::Stdio::null()).spawn();
        }
        // ---- playing
        "Play/Stop All" | "Play/Stop Region" | "Play/Stop Region to Anchor" | "Play/Stop Region from Anchor" => {
            let range = match name {
                "Play/Stop All" => 0..frames,
                "Play/Stop Region to Anchor" => reg_a..x.offset + x.anchor,
                "Play/Stop Region from Anchor" => x.offset + x.anchor..reg_b,
                _ => reg_a..reg_b,
            };
            let keep = app.audio_edit.sel;
            app.audio_edit.sel = Some((range.start, range.end));
            prelisten(app, &file);
            app.audio_edit.sel = keep;
        }
        _ => return false,
    }
    true
}

pub fn transients_of(app: &mut App, file: &Path) -> Vec<usize> {
    transients(app, file)
}

/// Select Previous / Next Audio File: the previous or next audio region in the project.
fn next_audio_region(app: &mut App, forward: bool) -> bool {
    let Some(p) = &app.project else { return false };
    let all: Vec<(usize, usize)> = p.tracks.iter().enumerate().flat_map(|(t, tr)| tr.regions.iter().enumerate().filter(|(_, r)| r.audio.is_some()).map(move |(r, _)| (t, r))).collect();
    if all.is_empty() {
        return false;
    }
    let cur = app.selected_region.and_then(|s| all.iter().position(|x| *x == s));
    let k = match (cur, forward) {
        (Some(i), true) => (i + 1).min(all.len() - 1),
        (Some(i), false) => i.saturating_sub(1),
        (None, _) => 0,
    };
    app.selected_region = Some(all[k]);
    app.selected_track = Some(all[k].0);
    true
}

/// The menu items shown ticked (the local menus' ✓ items), None when not ours.
pub fn checked(app: &App, label: &str) -> Option<bool> {
    if !is_audio_region(app) || !in_editor(app) {
        return None;
    }
    let ae = &app.audio_edit;
    if ae.tab == Tab::SmartTempo {
        if let Some(c) = crate::smarttempo::checked(app, label) {
            return Some(c);
        }
    }
    Some(match label {
        "Samples" => ae.ruler == Ruler::Samples,
        "Min:Sec:Ms" => ae.ruler == Ruler::MinSec,
        "SMPTE Time" => ae.ruler == Ruler::Smpte,
        "Bars/Beats" => ae.ruler == Ruler::BarsBeats,
        "Amplitude Percentage" => ae.amp_percent,
        "Amplitude Sample Value" => !ae.amp_percent,
        "Transient Editing Mode" => ae.transient_mode,
        "Snap Edits to Zero Crossings" => ae.zero_cross,
        "Lock Position in Track when moving Anchor" => ae.lock_anchor,
        "Scroll in Play" => ae.f_scroll_in_play,
        "Show as Sample & Hold" => ae.sample_hold,
        _ => return None,
    })
}

/// A key press while the pointer is over the audio editor: Logic's bindings for the tab's area
/// ("Audio File Editor", "Smart Tempo Editor", "Windows Showing Audio Files") run here first.
/// True when one ran.
pub fn key_press(app: &mut App, key: egui::Key, m: egui::Modifiers) -> bool {
    if !is_audio_region(app) {
        return false;
    }
    // ⌘Z / ⇧⌘Z in the File tab: the file's own undo (Logic's Audio File Editor keeps one)
    if app.audio_edit.tab == Tab::File && m.command && key == egui::Key::Z && !app.audio_edit.file_undo.is_empty() | m.shift {
        return file_undo(app, m.shift);
    }
    // Option-Space: Play/Stop Selection (the editor's preview)
    if matches!(app.audio_edit.tab, Tab::File | Tab::SmartTempo) && key == egui::Key::Space && m.alt && !m.command && !m.shift && !m.ctrl {
        if let Some((_, _, _, file)) = selected(app) {
            prelisten(app, &file);
            return true;
        }
    }
    let areas: &[&str] = match app.audio_edit.tab {
        Tab::File => &["Audio File Editor", "Windows Showing Audio Files"],
        Tab::SmartTempo => &["Smart Tempo Editor", "Windows Showing Audio Files"],
        Tab::Track => &["Windows Showing Audio Files"],
    };
    // the tab's own area first (its ⌃ keys before the window-wide ⌘ ones: ⌃⇧R is Reverse
    // here, ⇧⌘R Show File in Finder), ⌘ before ⌃ within an area
    for area in areas {
        for ctrl in [false, true] {
            let names: Vec<String> = crate::keymap::bindings().iter().filter(|b| b.area == *area && b.ctrl == ctrl && b.key == key && b.cmd == m.command && b.alt == m.alt && b.shift == m.shift).map(|b| b.command.clone()).collect();
            for n in names {
                // Settings ▸ Audio ▸ File Editor ▸ Warning before processing function by key
                // command: a destructive Function asks first
                if app.audio_edit.tab == Tab::File && DESTRUCTIVE.contains(&n.as_str()) && app.logic_settings.on(FE_WARN) && !app.audio_edit.confirmed {
                    app.audio_edit.dialog = Some(Dialog::Confirm { cmd: n.clone(), msg: "Do you want to process the audio file? It can be undone in the Audio File Editor.".into() });
                    return true;
                }
                if command(app, &n) {
                    return true;
                }
            }
        }
    }
    false
}

/// Toggles Logic's metronome (the Smart Tempo Editor's M) through the app.
pub fn toggle_click(app: &mut App) {
    if let Some(ctx) = app.audio_edit.ctx.clone() {
        app.key_command(&ctx, "Toggle Metronome Click");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_tempo_bar_fits_narrow_widths() {
        let full = st_bar_layout(1700.0, false);
        assert!(!full.overflow() && !full.compact_lcd);
        for w in [1100.0, 900.0, 640.0, 600.0] {
            let l = st_bar_layout(w, false);
            let lcd = if l.compact_lcd { 310.0 } else { 386.0 };
            assert!(l.left_w + lcd + l.tempo_w + l.right_w <= w, "{w}: {l:?}");
            assert!(l.overflow());
        }
        // the Apply Changes button takes room too
        assert!(st_bar_layout(900.0, true).compact_lcd || !st_bar_layout(900.0, true).balance);
    }

    #[test]
    fn overlapped_audio_regions_the_later_one_is_heard() {
        let spans = vec![Some((0, 3840)), Some((1920, 3840)), None, Some((1920, 5000))];
        assert_eq!(audible_end(&spans, 0), 1920, "cut where a later one starts");
        assert_eq!(audible_end(&spans, 1), 1920, "same start: the last listed plays (this one ends at once)");
        assert_eq!(audible_end(&spans, 3), 5000);
        assert_eq!(audible_end(&spans, 2), 0, "not playing");
    }

    #[test]
    fn sample_and_hold_steps() {
        let s = hold_steps(&[pos2(0.0, 1.0), pos2(10.0, 5.0)], 20.0);
        assert_eq!(s, vec![pos2(0.0, 1.0), pos2(10.0, 1.0), pos2(10.0, 5.0), pos2(20.0, 5.0)]);
        let mut app = crate::tm::test_app();
        let _ = command(&mut app, "Show as Sample & Hold");
        assert!(app.audio_edit.sample_hold);
    }

    /// An app with one audio track whose regions play `file` (start ticks, lengths).
    fn audio_app(file: &Path, regions: &[(u32, u32)]) -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut t = lg_core::Track::new("Audio", lg_core::TrackKind::Audio);
        for (k, &(start, length)) in regions.iter().enumerate() {
            t.regions.push(lg_core::Region { name: format!("r{k}"), start, length, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: file.to_path_buf(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        }
        p.tracks.push(t);
        app.after_edit();
        app
    }

    fn tmp_wav(name: &str, data: Vec<f32>, channels: usize) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lg-afe-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("take.wav");
        AudioFile::new(48_000, channels, data).write(&p).unwrap();
        p
    }

    #[test]
    fn save_copy_converts() {
        let src = AudioFile::new(48_000, 1, vec![0.5; 4800]);
        let mut d = SaveCopy { whole: true, rate: 24_000, bits: 16, aiff: true, stereo: 1, dither: crate::share::Dither::None, add_to_pa: false };
        let out = d.convert(&src);
        assert_eq!((out.channels, out.rate, out.bits, out.float, out.format), (2, 24_000, 16, false, lg_audio::Format::Aiff));
        assert_eq!(out.frames(), 2400);
        d.stereo = 2;
        let st = AudioFile::new(48_000, 2, vec![1.0, 0.0, 1.0, 0.0]);
        d.rate = 0;
        assert_eq!(d.convert(&st).channels, 1, "stereo to mono");
        assert!((d.convert(&st).data[0] - 0.5).abs() < 0.01);
    }

    #[test]
    fn s_curve_fades_and_pencil_edges() {
        assert_eq!(s_curve(0.0), 0.0);
        assert_eq!(s_curve(1.0), 1.0);
        assert!((s_curve(0.5) - 0.5).abs() < 1e-6);
        assert!(s_curve(0.1) < 0.1, "slow start");
        let mut a = AudioFile::new(48_000, 1, vec![1.0; 100]);
        s_fade(&mut a, 0..100, false);
        assert_eq!(a.data[0], 0.0);
        assert!(a.data[99] > 0.99);
        let mut b = AudioFile::new(48_000, 1, vec![1.0; 100]);
        s_fade(&mut b, 0..100, true);
        assert!(b.data[0] > 0.99 && b.data[99] < 0.01);
        // the Pencil's drawn span blends into the original at both ends
        let orig = vec![0.0; 64];
        let mut data = vec![1.0; 64];
        smooth_edges(&mut data, &orig, 1, &[0], 0, 63);
        assert!(data[0] < 0.1 && data[63] < 0.1 && data[32] == 1.0);
    }

    #[test]
    fn deleted_transients_come_back_only_at_the_highest_sensitivity() {
        let p = std::path::Path::new("/tmp/claude-test-invalid.wav");
        invalidate(p, &[1000]);
        assert_eq!(revalidate(p, vec![500, 1010, 3000], 0.6), vec![500, 3000]);
        assert_eq!(revalidate(p, vec![500, 1010, 3000], 1.0), vec![500, 1010, 3000]);
        assert_eq!(revalidate(p, vec![500, 1010], 0.6), vec![500, 1010], "revalidated");
    }

    #[test]
    fn a_loop_copy_goes_into_the_audio_files_folder_once() {
        let base = std::env::temp_dir().join(format!("lg-loopcopy-{}", std::process::id()));
        let src = base.join("lib/Loop.caf");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, b"x").unwrap();
        let dir = base.join("Audio Files");
        let to = keep_loop_copy(&dir, &src).unwrap();
        assert!(to.exists() && to.starts_with(&dir));
        assert!(keep_loop_copy(&dir, &to).is_none(), "already in the project");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn strongest_transient_near_a_click() {
        let mut v = vec![0.0f32; 4800];
        for x in v.iter_mut().skip(2000) {
            *x = 0.8;
        }
        let a = AudioFile::new(48_000, 1, v);
        let f = strongest_transient(&a, 2300, 960);
        assert!((1950..=2050).contains(&f), "{f}");
        let quiet = AudioFile::new(48_000, 1, vec![0.0; 4800]);
        assert_eq!(strongest_transient(&quiet, 1000, 960), 1000, "none found: the click");
    }

    #[test]
    fn delete_leaves_a_gap_delete_and_move_closes_it_paste_replaces() {
        let file = tmp_wav("del", (0..48_000).map(|k| if k % 2 == 0 { 0.5 } else { -0.5 }).collect(), 1);
        let mut app = audio_app(&file, &[(0, 3840)]);
        app.selected_region = Some((0, 0));
        app.audio_edit.tab = Tab::File;
        // (the editor has the key focus: Delete, Paste are its own)
        app.bottom = crate::app::Bottom::PianoRoll;
        app.kf.area = crate::focus::Area::Editor;
        assert!(load(&mut app, &file).is_some());
        app.audio_edit.sel = Some((100, 200));
        assert!(command(&mut app, "Delete"));
        let a = AudioFile::read(&file).unwrap();
        assert_eq!(a.frames(), 48_000, "Delete: the length kept");
        assert!(a.data[100..200].iter().all(|x| *x == 0.0));
        app.audio_edit.sel = Some((100, 200));
        assert!(command(&mut app, "Delete and Move"));
        assert_eq!(AudioFile::read(&file).unwrap().frames(), 47_900);
        app.audio_edit.clipboard = Some(AudioFile::new(48_000, 1, vec![0.25; 10]));
        app.audio_edit.sel = Some((0, 50));
        assert!(command(&mut app, "Paste"));
        let b = AudioFile::read(&file).unwrap();
        assert_eq!(b.frames(), 47_900 - 50 + 10, "the selection replaced");
        assert!(lg_audio::ops::backup_path(&file).extension().is_some_and(|e| e == "dup"));
        // Revert to Backup can't be undone
        assert!(command(&mut app, "Revert to Backup"));
        assert!(app.audio_edit.file_undo.iter().all(|u| u.0 != file));
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn functions_refuse_surround_and_flex_pitch_files() {
        let file = tmp_wav("lock", vec![0.1; 6 * 4800], 6);
        let mut app = audio_app(&file, &[(0, 3840)]);
        app.selected_region = Some((0, 0));
        app.audio_edit.tab = Tab::File;
        assert!(load(&mut app, &file).is_some());
        assert!(locked(&app, &file).is_some(), "surround");
        let f2 = tmp_wav("lock2", vec![0.1; 4800], 1);
        let mut app2 = audio_app(&f2, &[(0, 3840)]);
        assert!(load(&mut app2, &f2).is_some());
        assert!(locked(&app2, &f2).is_none());
        app2.flex.tracks.insert(0, crate::flex::TrackFlex { on: true, mode: lg_audio::flex::Mode::Pitch, ..Default::default() });
        assert!(locked(&app2, &f2).is_some(), "Flex Pitch");
        app2.selected_region = Some((0, 0));
        app2.audio_edit.tab = Tab::File;
        app2.audio_edit.sel = Some((0, 100));
        assert!(command(&mut app2, "Silence"));
        assert!(AudioFile::read(&f2).unwrap().data[0] != 0.0, "unchanged");
        for f in [file, f2] {
            let _ = std::fs::remove_dir_all(f.parent().unwrap());
        }
    }

    #[test]
    fn trim_removes_and_shortens_regions_after_asking() {
        // 1 s of audio; regions: all of it from bar 1, and one wholly outside the selection
        let file = tmp_wav("trim", vec![0.2; 48_000], 1);
        let mut app = audio_app(&file, &[(0, 1920), (7680, 960)]);
        assert!(load(&mut app, &file).is_some());
        let mut x = extras(&app, 0, 1);
        x.offset = 40_000;
        set_extras(&mut app, 0, 1, x);
        app.selected_region = Some((0, 0));
        app.audio_edit.tab = Tab::File;
        app.audio_edit.sel = Some((0, 24_000));
        assert!(command(&mut app, "Trim"));
        assert!(matches!(app.audio_edit.dialog, Some(Dialog::Confirm { .. })), "regions use parts outside it: asks");
        app.audio_edit.dialog = None;
        app.audio_edit.confirmed = true;
        assert!(command(&mut app, "Trim"));
        app.audio_edit.confirmed = false;
        let tr = &app.project.as_ref().unwrap().tracks[0];
        assert_eq!(tr.regions.len(), 1, "the region outside is gone");
        assert!(tr.regions[0].length < 1920, "the other shortened");
        assert_eq!(AudioFile::read(&file).unwrap().frames(), 24_000);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn key_command_functions_ask_first() {
        let file = tmp_wav("warn", vec![0.2; 4800], 1);
        let mut app = audio_app(&file, &[(0, 3840)]);
        app.selected_region = Some((0, 0));
        app.audio_edit.tab = Tab::File;
        assert!(load(&mut app, &file).is_some());
        assert!(app.logic_settings.on(FE_WARN), "on by default");
        // Normalize's key command (⌃N)
        let hit = crate::keymap::bindings().iter().find(|b| b.area == "Audio File Editor" && b.command == "Normalize").cloned();
        if let Some(b) = hit {
            let m = egui::Modifiers { alt: b.alt, shift: b.shift, ctrl: b.ctrl, command: b.cmd, mac_cmd: false };
            assert!(key_press(&mut app, b.key, m));
            assert!(matches!(app.audio_edit.dialog, Some(Dialog::Confirm { ref cmd, .. }) if cmd == "Normalize"));
        }
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn function_settings_kept_for_every_project() {
        let mut app = crate::tm::test_app();
        app.audio_edit.normalize_db = -3.0;
        app.audio_edit.fade_s_in = true;
        save_function_settings(&mut app);
        let saved = app.logic_settings.clone();
        let mut other = crate::tm::test_app();
        other.logic_settings = saved;
        load_function_settings(&mut other);
        assert_eq!(other.audio_edit.normalize_db, -3.0);
        assert!(other.audio_edit.fade_s_in && !other.audio_edit.fade_s_out);
    }

    #[test]
    fn file_editor_undo_settings() {
        assert_eq!(undo_steps(""), 5);
        assert_eq!(undo_steps("12"), 12);
        assert_eq!(undo_steps("0"), 1);
        let mut app = crate::tm::test_app();
        app.audio_edit.file_undo.push((PathBuf::from("a.wav"), FileUndo::Audio(AudioFile::new(48_000, 1, vec![0.0])), "Silence".into()));
        app.logic_settings.0.insert(FE_CLEAR_UNDO.into(), "0".into());
        project_closed(&mut app);
        assert_eq!(app.audio_edit.file_undo.len(), 1);
        app.logic_settings.0.insert(FE_CLEAR_UNDO.into(), "1".into());
        project_closed(&mut app);
        assert!(app.audio_edit.file_undo.is_empty());
    }

    #[test]
    fn trim_help_tag_amount() {
        assert_eq!(trim_amount(3840 + 960, (4, 4)), "+ 1 1 0 0");
        assert_eq!(trim_amount(-240, (4, 4)), "− 0 0 1 0");
    }

    #[test]
    fn flex_maps_both_ways() {
        let flex = vec![(1000, 1500), (3000, 3000)];
        assert_eq!(flex_src(&flex, 750.0), 500.0);
        assert_eq!(flex_dst(&flex, 500.0), 750.0);
        assert_eq!(flex_src(&flex, 2250.0), 2000.0);
        assert_eq!(flex_src(&flex, 4000.0), 4000.0);
        for d in [0.0, 100.0, 1499.0, 2000.0, 5000.0] {
            assert!((flex_dst(&flex, flex_src(&flex, d)) - d).abs() < 1e-6);
        }
        assert_eq!(flex_src(&[], 123.0), 123.0);
    }

    #[test]
    fn labels() {
        assert_eq!(fmt_thousands(1_920_000), "1,920,000");
        assert_eq!(fmt_thousands(50), "50");
        assert_eq!(tick_label(0.0, (4, 4), 0), "1");
        assert_eq!(tick_label(960.0 * 4.0 + 960.0 + 480.0, (4, 4), 2), "2 2 3");
        assert_eq!(tick_label(960.0, (4, 4), 1), "1 2");
    }

    #[test]
    fn every_command_listed() {
        // the local menus' items Studio runs are in COMMANDS (menus enable by it)
        for menu in ["audiofile-AudioFile", "audiofile-Edit", "audiofile-Functions", "audiofile-View", "smarttempo-Edit", "smarttempo-View"] {
            fn walk(items: &[crate::menus::Item], out: &mut Vec<String>) {
                for i in items {
                    if i.children.is_empty() && !i.separator {
                        out.push(i.label.clone());
                    }
                    walk(&i.children, out);
                }
            }
            let mut labels = Vec::new();
            walk(crate::menus::local(menu), &mut labels);
            assert!(!labels.is_empty(), "{menu}");
            for l in labels {
                if l == "Show as Sample & Hold" || l.starts_with("Can’t") {
                    continue;
                }
                assert!(COMMANDS.contains(&l.as_str()), "{menu}: {l}");
            }
        }
    }

    #[test]
    fn plans_render_cut_gain_and_fades() {
        let dir = std::env::temp_dir().join(format!("lg-ae-plan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.wav");
        let mut a = AudioFile::new(48_000, 1, vec![0.5; 48_000]);
        a.bits = 16;
        a.write(&path).unwrap();
        let plan = Plan { file: path.clone(), offset: 12_000, seconds: 0.5, gain_db: -6.0206, fades: RegionFades { in_ms: 100, ..Default::default() }, flex: Vec::new(), reverse: false, mode: Default::default(), notes: Vec::new(), params: Default::default(), keep_unvoiced: false, aloop: None };
        let out = plan.render().unwrap();
        assert_eq!(out.len(), 48_000);
        assert_eq!(out[0], 0.0);
        assert!((out[2 * 10_000] - 0.25).abs() < 0.002, "{}", out[2 * 10_000]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selection_changes_are_undo_steps() {
        let mut app = crate::tm::test_app();
        let f = PathBuf::from("a.wav");
        app.audio_edit.sel = Some((0, 10));
        record_sel_change(&mut app, &f, false);
        app.audio_edit.sel = Some((5, 20));
        // (while the drag goes on: nothing yet)
        record_sel_change(&mut app, &f, true);
        assert!(app.audio_edit.file_undo.is_empty());
        record_sel_change(&mut app, &f, false);
        assert_eq!(app.audio_edit.file_undo.len(), 1);
        assert!(file_undo(&mut app, false));
        assert_eq!(app.audio_edit.sel, Some((0, 10)));
        assert!(file_undo(&mut app, true));
        assert_eq!(app.audio_edit.sel, Some((5, 20)));
        // the setting off: not recorded
        app.logic_settings.0.insert(FE_SEL_UNDO.into(), "0".into());
        app.audio_edit.sel = None;
        record_sel_change(&mut app, &f, false);
        assert_eq!(app.audio_edit.file_undo.len(), 1);
    }

    #[test]
    fn solo_tool_option_drag_extends_the_selection() {
        assert_eq!(solo_selection(None, 500, 200), (200, 500));
        assert_eq!(solo_selection(Some((100, 300)), 250, 900), (100, 900));
        assert_eq!(solo_selection(Some((5, 5)), 10, 20), (10, 20));
    }
}
