//! The Score Editor's display levels (Logic: the Display Level button, double-clicking a staff
//! to show only its track, double-clicking the background to show every software instrument
//! track) and the key commands added with them.

use crate::app::App;
use crate::score::State;

/// Logic command names handled here and in edit.rs (the Division / length nudges).
pub const COMMANDS: &[&str] = &[
    "Nudge Region/Event Position Right by Division",
    "Nudge Region/Event Position Left by Division",
    "Nudge Region/Event Length Right by Tick",
    "Nudge Region/Event Length Left by Tick",
    "Nudge Region/Event Length Right by Division",
    "Nudge Region/Event Length Left by Division",
    "Nudge Region/Event Length Right by Beat",
    "Nudge Region/Event Length Left by Beat",
    "Nudge Region/Event Length Right by Bar",
    "Nudge Region/Event Length Left by Bar",
];

thread_local! {
    static IN_MENU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Set while the Score's own local menus run (their Show Global Tracks is the Score's).
pub fn in_score_menu(on: bool) {
    IN_MENU.with(|c| c.set(on));
}

/// The Score's View menu items handled here (global tracks of its own).
pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    let _ = app;
    if !IN_MENU.with(|c| c.get()) {
        return false;
    }
    match name {
        "Show Global Tracks" => crate::score::with_state(ctx, |s| s.globals = !s.globals),
        "Configure Global Tracks…" => crate::score::with_state(ctx, |s| s.globals_config = true),
        _ => return false,
    }
    true
}

/// The Score View menu's Page Display Options (and Go to Page…): only in Page view.
pub fn enabled(app: &App, label: &str) -> Option<bool> {
    if !IN_MENU.with(|c| c.get()) || !matches!(label, "Show Margins" | "Show Pages in Pairs" | "Show Page Rulers" | "Go to Page…") {
        return None;
    }
    Some(crate::score::state(&app.ctx).view == crate::score::View::Page)
}

pub fn checked(app: &App, label: &str) -> Option<bool> {
    (IN_MENU.with(|c| c.get()) && label == "Show Global Tracks").then(|| crate::score::state(&app.ctx).globals)
}

/// The Score's global tracks, in the order they show.
pub const GLOBAL_KINDS: [&str; 3] = ["Marker", "Signature", "Tempo"];
const GLOBAL_H: f32 = 18.0;

/// The height of the Score's global track strip (0 when hidden).
pub fn globals_height(st: &State) -> f32 {
    if !st.globals {
        return 0.0;
    }
    st.global_kinds.count_ones() as f32 * GLOBAL_H
}

/// Draws the Score's global tracks into `r` (headers in the left `head_w`), times at `x_of`.
pub fn draw_globals(app: &App, p: &egui::Painter, st: &State, r: egui::Rect, head_w: f32, x_of: &dyn Fn(u32) -> f32) {
    use egui::{pos2, Align2, Stroke};
    let Some(pr) = app.project.as_ref() else { return };
    p.rect_filled(r, 0.0, crate::look::header_bg());
    let mut y = r.min.y;
    for (k, name) in GLOBAL_KINDS.iter().enumerate() {
        if st.global_kinds & (1 << k) == 0 {
            continue;
        }
        let row = egui::Rect::from_min_max(pos2(r.min.x, y), pos2(r.max.x, y + GLOBAL_H));
        p.hline(row.x_range(), row.max.y - 0.5, Stroke::new(1.0, crate::look::line()));
        let font = crate::look::regular(11.0);
        let items: Vec<(u32, String)> = match k {
            0 => pr.markers.iter().map(|m| (m.0, m.1.clone())).collect(),
            1 => {
                let mut v = vec![(0, format!("{}/{}  {}", pr.signature.0, pr.signature.1, pr.key))];
                v.extend(pr.score.keys.iter().map(|x| (x.0, crate::score::key_name(x.1))));
                v
            }
            _ => pr.tempo_map.iter().map(|(t, bpm)| (*t, format!("{bpm:.2}"))).collect(),
        };
        let lane = p.with_clip_rect(egui::Rect::from_min_max(pos2(r.min.x + head_w, row.min.y), row.max));
        for (t, text) in items {
            let x = x_of(t);
            lane.vline(x, row.min.y + 2.0..=row.max.y - 2.0, Stroke::new(1.0, crate::look::text_dim()));
            lane.text(pos2(x + 3.0, row.center().y), Align2::LEFT_CENTER, text, font.clone(), crate::look::text());
        }
        if head_w > 0.0 {
            p.text(pos2(r.min.x + 6.0, row.center().y), Align2::LEFT_CENTER, *name, crate::look::semibold(11.0), crate::look::text_dim());
        }
        y += GLOBAL_H;
    }
}

/// Configure Global Tracks for the Score: which of its global tracks show.
pub fn config_window(ctx: &egui::Context, st: &mut State) {
    if !st.globals_config {
        return;
    }
    let mut open = true;
    egui::Window::new("Score Global Tracks").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        for (k, name) in GLOBAL_KINDS.iter().enumerate() {
            let mut on = st.global_kinds & (1 << k) != 0;
            if ui.checkbox(&mut on, *name).changed() {
                st.global_kinds ^= 1 << k;
            }
        }
    });
    st.globals_config = open;
}

/// Whether the Score shows the top level (every software instrument track) already.
pub fn at_top(st: &State) -> bool {
    st.all_level || st.explode_folders
}

/// The Display Level button: up a level, from the shown region's track to every software
/// instrument track (a score set chosen is left for All Instruments).
pub fn up(_app: &mut App, st: &mut State) {
    if at_top(st) {
        return;
    }
    st.all_level = true;
    st.set = None;
    st.score_set = None;
}

/// Down to one track: only `t` shows, its region at `tick` (else its first MIDI region)
/// selected.
pub fn to_track(app: &mut App, st: &mut State, t: usize, tick: u32) {
    let Some(track) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return };
    let midi = |r: &lg_core::Region| r.audio.is_none();
    let Some(rix) = track.regions.iter().position(|r| midi(r) && tick >= r.start && tick < r.start + r.length).or_else(|| track.regions.iter().position(midi)) else { return };
    st.all_level = false;
    st.explode_folders = false;
    st.set = None;
    st.score_set = None;
    app.selected_track = Some(t);
    app.selected_region = Some((t, rix));
    app.selected_regions = vec![(t, rix)];
    app.selected_notes.clear();
    if st.link == 0 {
        st.pinned = Some((t, rix));
    }
}

/// A Pointer double-click in the Score: `hit` is the staff under it (its track and the time),
/// `shown` how many tracks show. On a staff among several: that track alone; on the background
/// with one track showing: every software instrument track. True when it was taken.
pub fn double_click(app: &mut App, st: &mut State, shown: usize, hit: Option<(usize, u32)>) -> bool {
    match hit {
        Some((t, tick)) if shown > 1 => {
            to_track(app, st, t, tick);
            true
        }
        None if shown <= 1 && !at_top(st) => {
            up(app, st);
            true
        }
        _ => false,
    }
}

/// The tracks a Region inspector change goes to: `t` and the tracks of the other selected
/// MIDI regions.
pub fn param_tracks(app: &App, t: usize) -> Vec<usize> {
    let mut v = vec![t];
    let midi = |x: usize| app.project.as_ref().and_then(|p| p.tracks.get(x)).is_some_and(|tr| tr.kind != lg_core::TrackKind::Audio);
    for &(x, _) in &app.selected_regions {
        if !v.contains(&x) && midi(x) {
            v.push(x);
        }
    }
    v
}

/// Whether a parameter's value differs among the tracks (Logic's asterisk).
pub fn differs(app: &App, tracks: &[usize], f: &dyn Fn(&App, usize) -> String) -> bool {
    let mut vals = tracks.iter().map(|&t| f(app, t));
    let Some(first) = vals.next() else { return false };
    vals.any(|v| v != first)
}

/// A region parameter set on every one of `tracks` (one undo step).
pub fn region_param_all(app: &mut App, tracks: &[usize], what: &str, f: impl Fn(&mut lg_core::score::TrackScore)) {
    let ids: Vec<u64> = tracks.iter().filter_map(|&t| app.project.as_ref()?.tracks.get(t).map(|t| t.extra.id)).collect();
    app.checkpoint(what);
    if let Some(p) = app.project.as_mut() {
        for id in ids {
            f(p.score.track_mut(id));
        }
    }
    app.after_edit();
}

/// The selected MIDI regions the Region inspector's Style goes to (the track's own when none).
pub fn style_regions(app: &App, t: usize) -> Vec<(usize, usize)> {
    let midi = |x: &(usize, usize)| app.project.as_ref().and_then(|p| p.tracks.get(x.0)?.regions.get(x.1)).is_some_and(|r| r.audio.is_none());
    let mut v: Vec<(usize, usize)> = app.selected_regions.iter().copied().filter(midi).collect();
    if let Some(r) = app.selected_region.filter(|r| r.0 == t && midi(r)) {
        if !v.contains(&r) {
            v.insert(0, r);
        }
    }
    v
}

/// Gives `regions` a staff style of their own ("" = back to their track's), one undo step.
pub fn set_region_style(app: &mut App, regions: &[(usize, usize)], name: &str) {
    let keys: Vec<(u64, u32)> = regions.iter().filter_map(|&(t, r)| {
        let tr = app.project.as_ref()?.tracks.get(t)?;
        Some((tr.extra.id, tr.regions.get(r)?.start))
    }).collect();
    if keys.is_empty() {
        return;
    }
    app.checkpoint("Region Staff Style");
    if let Some(p) = app.project.as_mut() {
        for (id, start) in keys {
            let m = &mut p.score.track_mut(id).region_styles;
            if name.is_empty() {
                m.remove(&start);
            } else {
                m.insert(start, name.to_string());
            }
        }
    }
    app.after_edit();
}

/// A new lyric's Vertical Pos: below the lowest verse already at its note (a further verse),
/// else the height of the verse being entered, else the default.
pub fn verse_dy(there: &[i16], entering: Option<i16>) -> i16 {
    match there.iter().min() {
        Some(&low) => low - 25,
        None => entering.unwrap_or(0),
    }
}

/// Shift-Tab in lyric entry: where the next tied part of the note sounding at `tick` starts
/// (its next bar line), if the note goes on past it.
pub fn next_tied(notes: &[(u32, u32)], tick: u32, bar: u32) -> Option<u32> {
    let bar = bar.max(1);
    let (pos, len) = notes.iter().copied().filter(|n| n.0 <= tick && n.0 + n.1 > tick).max_by_key(|n| n.0 + n.1)?;
    let next = (tick / bar + 1) * bar;
    (next < pos + len).then_some(next)
}

/// Shift-click on the cycle strip: whether the left Trim tool (the cycle's start) applies —
/// the border nearer `t`, or with Option the other one.
pub fn cycle_trim_left(t: u32, cycle: (u32, u32), option: bool) -> bool {
    let nearer_left = t.abs_diff(cycle.0) <= t.abs_diff(cycle.1);
    nearer_left != option
}

/// The Scale Quantize pop-up's keys: every major and minor key.
pub fn scale_keys() -> Vec<String> {
    let roots = ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
    let mut v: Vec<String> = roots.iter().map(|r| format!("{r} major")).collect();
    v.extend(roots.iter().map(|r| format!("{r} minor")));
    v
}

/// Where a lyric dropped at `tick` (on the display grid) goes: the start of the note in that
/// grid step, else the grid position.
pub fn lyric_tick(note_starts: &[u32], tick: u32, grid: u32) -> u32 {
    let g = grid.max(1);
    note_starts.iter().copied().filter(|&p| p / g * g == tick).min().unwrap_or(tick)
}

/// The Score's paste position: the playhead quantized down to the LCD division.
pub fn paste_at(pos: u32, division: u32) -> u32 {
    pos / division.max(1) * division.max(1)
}

/// The headroom after dragging the score display's top edge by `dy` points (in staff spaces,
/// 0 to 40).
pub fn headroom_after(cur: f32, dy: f32, sp: f32) -> f32 {
    (cur + dy / sp.max(1.0)).clamp(0.0, 40.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app2() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for k in 0..2 {
            let mut t = lg_core::Track::new(&format!("T{k}"), lg_core::TrackKind::Instrument);
            t.extra.id = 20 + k as u64;
            for b in 0..2u32 {
                let mut r = lg_core::Region { name: "r".into(), start: b * 3840, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
                r.notes.push(lg_core::events::Note { channel: 0, pitch: 60, velocity: 100, pos: b * 3840, len: 480, muted: false });
                t.regions.push(r);
            }
            p.tracks.push(t);
        }
        app.programs = vec![0; 2];
        app.after_edit();
        app.selected_region = Some((0, 0));
        app
    }

    #[test]
    fn levels() {
        let mut app = app2();
        let mut st = State::default();
        // the background, one track shown: up to every instrument track
        assert!(double_click(&mut app, &mut st, 1, None));
        assert!(st.all_level);
        // (already at the top: nothing)
        assert!(!double_click(&mut app, &mut st, 2, None));
        // a staff among several: that track alone, the region at the click selected
        assert!(double_click(&mut app, &mut st, 2, Some((1, 4000))));
        assert!(!st.all_level);
        assert_eq!(app.selected_region, Some((1, 1)));
        // a staff with one track shown: the click is left for inserting
        assert!(!double_click(&mut app, &mut st, 1, Some((1, 10))));
        // the Display Level button
        up(&mut app, &mut st);
        assert!(at_top(&st));
        assert_eq!(headroom_after(0.0, 16.0, 8.0), 2.0);
        assert!(cycle_trim_left(100, (0, 3840), false));
        // 4.1.1.37 with 1/16 division pastes at 4.1.1.1
        assert_eq!(paste_at(3 * 3840 + 36, 240), 3 * 3840);
        assert_eq!(lyric_tick(&[0, 250, 960], 240, 240), 250);
        assert_eq!(lyric_tick(&[0, 960], 480, 240), 480);
        let keys = scale_keys();
        assert_eq!(keys.len(), 24);
        assert!(crate::pianoroll::scale_of(&keys[14])[5] && !crate::pianoroll::scale_of(&keys[14])[6]);
        assert!(!cycle_trim_left(100, (0, 3840), true));
        assert!(!cycle_trim_left(3000, (0, 3840), false));
        // the Score's global tracks: off by default, then each kind a row of its own
        assert_eq!(globals_height(&st), 0.0);
        st.globals = true;
        assert_eq!(globals_height(&st), 3.0 * GLOBAL_H);
        st.global_kinds = 0b001;
        assert_eq!(globals_height(&st), GLOBAL_H);
        // (the Score menu's item is the Score's; elsewhere it is left for the Tracks area)
        let ctx = app.ctx.clone();
        assert!(!command(&mut app, &ctx, "Show Global Tracks"));
        in_score_menu(true);
        assert!(command(&mut app, &ctx, "Show Global Tracks"));
        in_score_menu(false);
        assert!(crate::score::state(&ctx).globals);
        assert_eq!(headroom_after(1.0, -80.0, 8.0), 0.0);
    }

    #[test]
    fn several_regions_parameters() {
        let mut app = app2();
        app.selected_regions = vec![(0, 0), (1, 0)];
        let tracks = param_tracks(&app, 0);
        assert_eq!(tracks, vec![0, 1]);
        let q = |a: &App, t: usize| crate::score::quant_of(a, a.project.as_ref().unwrap().tracks[t].extra.id).0.to_string();
        assert!(!differs(&app, &tracks, &q));
        region_param_all(&mut app, &[1], "Quantize", |ts| ts.quantize = "8".into());
        assert!(differs(&app, &tracks, &q));
        region_param_all(&mut app, &tracks, "Quantize", |ts| ts.quantize = "4".into());
        assert!(!differs(&app, &tracks, &q));
    }

    #[test]
    fn lyric_verses_and_ties() {
        assert_eq!(verse_dy(&[], None), 0);
        assert_eq!(verse_dy(&[0], None), -25);
        assert_eq!(verse_dy(&[0, -25], None), -50);
        assert_eq!(verse_dy(&[], Some(-25)), -25);
        // a whole note from beat 3 ties over the bar line: Shift-Tab goes there
        assert_eq!(next_tied(&[(1920, 3840)], 1920, 3840), Some(3840));
        assert_eq!(next_tied(&[(0, 960)], 0, 3840), None);
    }

    #[test]
    fn region_staff_styles() {
        let mut app = app2();
        app.selected_region = Some((0, 1));
        app.selected_regions = vec![(0, 1)];
        let regions = style_regions(&app, 0);
        assert_eq!(regions, vec![(0, 1)]);
        set_region_style(&mut app, &regions, "Bass");
        let id = app.project.as_ref().unwrap().tracks[0].extra.id;
        // the second region has its own style, the first keeps the track's
        assert_eq!(crate::score::region_style(&app, id, 3840).map(|x| x.0.name), Some("Bass"));
        assert!(crate::score::region_style(&app, id, 0).is_none());
        set_region_style(&mut app, &regions, "");
        assert!(crate::score::region_style(&app, id, 3840).is_none());
    }

    #[test]
    fn length_and_division_nudges() {
        let mut app = app2();
        let ctx = app.ctx.clone();
        app.nav.division = 240;
        app.bottom = crate::app::Bottom::PianoRoll;
        app.selected_region = Some((0, 0));
        app.selected_notes = vec![0];
        assert!(app.edit_command(&ctx, "Nudge Region/Event Position Right by Division"));
        assert_eq!(app.project.as_ref().unwrap().tracks[0].regions[0].notes[0].pos, 240);
        assert!(app.edit_command(&ctx, "Nudge Region/Event Length Right by Beat"));
        assert_eq!(app.project.as_ref().unwrap().tracks[0].regions[0].notes[0].len, 480 + 960);
        assert!(app.edit_command(&ctx, "Nudge Region/Event Length Left by Tick"));
        assert_eq!(app.project.as_ref().unwrap().tracks[0].regions[0].notes[0].len, 480 + 959);
    }
}
