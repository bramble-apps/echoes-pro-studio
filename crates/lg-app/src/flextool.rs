//! Flex Time in the Tracks area, as Logic's:
//! - The Flex tool: basic Flex Time editing without Flex view. The first click on a region of a
//!   track with Flex off runs transient detection and turns Flex on with the algorithm that
//!   suits the audio (`auto_mode`: Monophonic for single-note material, Slicing for percussive,
//!   Polyphonic for chords and mixes). Dragging adds three markers (on the transient under the
//!   pointer or at the click, and on the transients before and after) and moves the middle one,
//!   compressing and expanding the audio between it and the outer two; it is bounded by them,
//!   and dragging past one moves that one on to the next transient (flexedit::cross_extend).
//!   Dragging inside a marquee selection adds four markers (its edges and the transients outside
//!   them) and moves the selected audio: the parts outside it stretch, the audio inside does not.
//! - With Flex view shown and the Pointer tool on a Flex track: a click in the upper half adds
//!   one marker, in the lower half three, as in the Audio Track Editor.
//! - While a marker is dragged over another track's audio region, that region's transients are
//!   snap points: a yellow guideline shows on the one under the pointer and the marker snaps to
//!   it on release.
//! - Track Flex on: the track's regions show their transient markers (flex::draw_region's
//!   markers in orange, the transients in grey).

use egui::{Color32, Rect, Response, Stroke};
use lg_audio::flex::{Mode, TimeMap};

use crate::app::App;
use crate::audioedit;

#[derive(Clone, Copy, Debug)]
enum Moving {
    One { src: usize, index: Option<usize> },
    Pair { a: usize, b: usize, d0: f64, d1: f64, x0: f32 },
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    t: usize,
    r: usize,
    moving: Moving,
    /// A transient on another track's region the marker snaps to on release (screen x).
    snap: Option<f32>,
}

#[derive(Clone, Default)]
struct Store {
    /// Flex shown in the Audio Track Editor on a track with Flex off: the track to ask about.
    ask: Option<usize>,
    drag: Option<Drag>,
    /// The audio regions drawn last frame (track, region, rect): other tracks' snap points.
    shown: Vec<(usize, usize, Rect)>,
    shown_next: Vec<(usize, usize, Rect)>,
    frame: u64,
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut Store) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Store>(egui::Id::new("lg-flextool"))))
}

/// The algorithm Flex Time - Automatic picks for this audio (mono samples): Monophonic when the
/// loud parts are clearly periodic (one pitch at a time), Slicing when they aren't and the level
/// comes in bursts (drums, percussion), else Polyphonic (chords, mixes).
pub fn auto_mode(mono: &[f32], rate: u32) -> Mode {
    let (clarity, crest) = analyse(mono, rate);
    if clarity >= 0.9 {
        Mode::Monophonic
    } else if clarity < 0.6 && crest > 2.0 {
        Mode::Slicing
    } else {
        Mode::Polyphonic
    }
}

/// The median periodicity (normalised autocorrelation peak, 50–1000 Hz) of the loud frames, and
/// the level's crest (loudest short-frame RMS over the mean) of the first 20 s.
fn analyse(mono: &[f32], rate: u32) -> (f32, f32) {
    let step = (rate as usize / 11_025).max(1);
    let x: Vec<f32> = mono.iter().take(rate as usize * 20).step_by(step).copied().collect();
    let sr = rate as f32 / step as f32;
    const N: usize = 1024;
    let (lo, hi) = ((sr / 1000.0) as usize, ((sr / 50.0) as usize).min(N / 2));
    let frames: Vec<&[f32]> = x.chunks_exact(N).collect();
    let rms: Vec<f32> = frames.iter().map(|f| (f.iter().map(|v| v * v).sum::<f32>() / N as f32).sqrt()).collect();
    let peak = rms.iter().copied().fold(0.0, f32::max);
    if peak <= 1e-5 || hi <= lo {
        return (0.0, 0.0);
    }
    // (frames within 30 dB of the loudest)
    let loud: Vec<usize> = (0..frames.len()).filter(|&i| rms[i] > peak * 0.03).collect();
    let mut cl: Vec<f32> = loud.iter().map(|&i| {
        let f = frames[i];
        let e0: f32 = f.iter().map(|v| v * v).sum();
        (lo.max(1)..hi).map(|lag| {
            let (a, b) = (&f[..N - lag], &f[lag..]);
            let num: f32 = a.iter().zip(b).map(|(p, q)| p * q).sum();
            let den = (a.iter().map(|v| v * v).sum::<f32>() * b.iter().map(|v| v * v).sum::<f32>()).sqrt().max(e0 * 1e-6);
            num / den
        }).fold(0.0, f32::max)
    }).collect();
    cl.sort_by(|a, b| a.total_cmp(b));
    let clarity = cl.get(cl.len() / 2).copied().unwrap_or(0.0);
    // (the level in short frames, ~23 ms: hits stand out from their decay)
    let env: Vec<f32> = x.chunks_exact(256).map(|f| (f.iter().map(|v| v * v).sum::<f32>() / 256.0).sqrt()).collect();
    let epeak = env.iter().copied().fold(0.0, f32::max);
    let mean = env.iter().sum::<f32>() / env.len().max(1) as f32;
    (clarity, epeak / mean.max(1e-9))
}

/// The algorithm for a track turned on the first time: from its first audio region's audio.
pub fn auto_for_track(app: &mut App, t: usize) -> Mode {
    let file = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.iter().find_map(|r| r.audio.as_ref().map(|a| a.file.clone())));
    let Some(file) = file else { return Mode::Polyphonic };
    let Some(l) = audioedit::loaded(app, &file) else { return Mode::Polyphonic };
    let ch = l.audio.channels.max(1);
    let mono: Vec<f32> = l.audio.data.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
    let rate = l.audio.rate;
    // (and the transients, so the regions show them)
    audioedit::transients_of(app, &file);
    auto_mode(&mono, rate)
}

/// Turns Flex on for a track whose Flex is off: the first time with the automatic algorithm.
/// (The caller makes the undo step.)
pub fn turn_on(app: &mut App, t: usize) {
    let f = crate::flex::track(app, t);
    if f.on {
        return;
    }
    let mode = if app.flex.tracks.contains_key(&t) { f.mode } else { auto_for_track(app, t) };
    app.flex.tracks.insert(t, crate::flex::TrackFlex { on: true, mode, ..f });
}

/// A region's geometry: (file, rate, destination frames, offset, flex markers, transients from
/// the region's start in source frames).
fn geom(app: &mut App, t: usize, r: usize) -> Option<(f64, Vec<(usize, usize)>, Vec<usize>)> {
    let rg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.clone();
    let file = rg.audio.as_ref()?.file.clone();
    let rate = audioedit::loaded(app, &file)?.audio.rate as f64;
    let x = audioedit::extras(app, t, r);
    let frames = (app.seconds_at((rg.start + rg.length) as f64) - app.seconds_at(rg.start as f64)) * rate;
    if frames <= 0.0 {
        return None;
    }
    let src_end = x.offset + TimeMap::new(&x.flex).src(frames).max(0.0) as usize;
    let trs = audioedit::transients_of(app, &file).into_iter().filter(|&f| f > x.offset && f < src_end).map(|f| f - x.offset).collect();
    Some((frames, x.flex, trs))
}

/// The transients of a region on screen (x), through its flex markers.
fn screen_transients(app: &mut App, t: usize, r: usize, rr: Rect) -> Vec<f32> {
    let Some((frames, flex, trs)) = geom(app, t, r) else { return Vec::new() };
    let map = TimeMap::new(&flex);
    trs.iter().map(|&s| rr.min.x + (map.dst(s as f64) / frames) as f32 * rr.width()).collect()
}

/// The nearest x in `xs` to `x` within `reach` points.
pub fn nearest(xs: &[f32], x: f32, reach: f32) -> Option<f32> {
    xs.iter().copied().filter(|v| (v - x).abs() <= reach).min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
}

/// Marker `src` (source frame) moved to destination frame `dst` in `flex`: past a neighbouring
/// marker, that one moves on to the transient beyond it; then it stays between its neighbours.
/// Returns the markers and the moved one's index.
pub fn move_marker(flex: &[(usize, usize)], src: usize, index: Option<usize>, dst: usize, trs: &[usize]) -> (Vec<(usize, usize)>, Option<usize>) {
    let mut flex = flex.to_vec();
    if let Some(k) = index.filter(|k| *k < flex.len()) {
        crate::flexedit::cross_extend(&mut flex, k, dst, trs);
        flex.remove(k);
    }
    let lo = flex.iter().filter(|m| m.0 < src).map(|m| m.1 + 1).max().unwrap_or(1);
    let hi = flex.iter().filter(|m| m.0 > src).map(|m| m.1.saturating_sub(1)).min().unwrap_or(usize::MAX);
    flex.push((src, dst.clamp(lo, hi.max(lo))));
    flex.sort_by_key(|m| m.0);
    let k = flex.iter().position(|m| m.0 == src);
    (flex, k)
}

/// Both edges of a marquee moved by `dx` frames from where they were (d0, d1), between the outer
/// markers.
pub fn move_pair(flex: &mut [(usize, usize)], a: usize, b: usize, d0: f64, d1: f64, dx: f64) {
    let (Some(ka), Some(kb)) = (flex.iter().position(|m| m.0 == a), flex.iter().position(|m| m.0 == b)) else { return };
    let lo = if ka > 0 { flex[ka - 1].1 as f64 + 1.0 } else { 1.0 };
    let hi = flex.get(kb + 1).map_or(f64::MAX, |m| m.1 as f64 - 1.0);
    let dx = dx.clamp(lo - d0, hi - d1);
    flex[ka].1 = (d0 + dx).round().max(1.0) as usize;
    flex[kb].1 = (d1 + dx).round().max(flex[ka].1 as f64 + 1.0) as usize;
}

/// The Tracks area's hook for an audio region (tracks.rs): the Flex tool, and Pointer clicks in
/// Flex view. Returns true when it took the press, so the region isn't moved.
pub fn region_ui(app: &mut App, ui: &egui::Ui, resp: &Response, rr: Rect, t: usize, r: usize) -> bool {
    let ctx = ui.ctx().clone();
    let is_audio = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_some_and(|g| g.audio.is_some());
    if !is_audio {
        return false;
    }
    // (the regions drawn this frame: snap points for the next)
    let frame = ctx.cumulative_frame_nr();
    with(&ctx, |s| {
        if s.frame != frame {
            s.shown = std::mem::take(&mut s.shown_next);
            s.frame = frame;
        }
        s.shown_next.push((t, r, rr));
    });
    let tool = app.tool;
    let flex_view = app.flex.show && tool == crate::edit::Tool::Pointer && crate::flex::track(app, t).on;
    let flex_tool = tool == crate::edit::Tool::Flex;
    let ours = with(&ctx, |s| s.drag.is_some_and(|d| d.t == t && d.r == r));
    if !(flex_tool || flex_view || ours) {
        return false;
    }
    if flex_tool && resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resp.drag_started() {
        let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) else { return false };
        // (Flex view with the Pointer: the region's name bar still moves the region)
        if !flex_tool && pp.y <= rr.min.y + 15.0 {
            return false;
        }
        crate::flex::checkpoint(app, "Flex Marker");
        if flex_tool {
            turn_on(app, t);
        }
        let Some((frames, flex, trs)) = geom(app, t, r) else { return true };
        let map = TimeMap::new(&flex);
        let dst_of_x = |x: f32| ((x - rr.min.x) / rr.width().max(1.0)) as f64 * frames;
        let at = map.src(dst_of_x(pp.x).clamp(0.0, frames)).round().max(0.0) as usize;
        let near = trs.iter().copied().find(|&s| ((rr.min.x + (map.dst(s as f64) / frames) as f32 * rr.width()) - pp.x).abs() < 4.0);
        // inside a marquee selection on this track: four markers, the selection moves
        let mq = app.ta.regions.marquee.as_ref().filter(|m| m.tracks.contains(&t)).map(|m| (m.from.min(m.to), m.from.max(m.to)));
        let rg_start = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map_or(0, |g| g.start);
        let rate = frames / (app.seconds_at(app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map_or(0, |g| g.start + g.length) as f64) - app.seconds_at(rg_start as f64)).max(1e-9);
        let src_of_tick = |app: &App, tk: u32| map.src(((app.seconds_at(tk as f64) - app.seconds_at(rg_start as f64)) * rate).clamp(0.0, frames)).round().max(0.0) as usize;
        let click_tick = rg_start as f64 + (pp.x - rr.min.x) as f64 / rr.width().max(1.0) as f64 * app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map_or(0, |g| g.length) as f64;
        let mq = mq.filter(|&(a, b)| click_tick >= a as f64 && click_tick <= b as f64).map(|(a, b)| (src_of_tick(app, a), src_of_tick(app, b)));
        let upper = flex_view && pp.y < rr.center().y;
        let (adds, moving) = match mq {
            Some((a, b)) if b > a + 4 => crate::flexedit::marquee_markers(&trs, a, b, at, true),
            _ => {
                let (v, c) = crate::flexedit::click_markers(&trs, at, near, upper);
                (v, vec![c])
            }
        };
        let mut nx = audioedit::extras(app, t, r);
        crate::flexedit::add_at(&mut nx.flex, &adds);
        let map = TimeMap::new(&nx.flex);
        let moving = match moving[..] {
            [a, b] => Some(Moving::Pair { a, b, d0: map.dst(a as f64), d1: map.dst(b as f64), x0: pp.x }),
            [c] => Some(Moving::One { src: c, index: nx.flex.iter().position(|m| m.0.abs_diff(c) < 2) }),
            _ => None,
        };
        audioedit::set_extras(app, t, r, nx);
        with(&ctx, |s| s.drag = moving.map(|moving| Drag { t, r, moving, snap: None }));
        app.after_edit();
        return true;
    }
    let Some(d) = with(&ctx, |s| s.drag).filter(|d| d.t == t && d.r == r) else { return flex_tool };
    let Some(pp) = ui.input(|i| i.pointer.interact_pos()) else { return true };
    let released = ui.input(|i| i.pointer.any_released() || !i.pointer.primary_down());
    let Some((frames, _, trs)) = geom(app, t, r) else { return true };
    let mut nx = audioedit::extras(app, t, r);
    let fpp = frames / rr.width().max(1.0) as f64;
    match d.moving {
        Moving::One { src, index } => {
            // over another track's audio region: its transients are snap points
            let others = with(&ctx, |s| s.shown.clone());
            let under = others.into_iter().find(|&(ot, _, orr)| ot != t && orr.contains(pp));
            let mut snap = None;
            if let Some((ot, or, orr)) = under {
                let xs = screen_transients(app, ot, or, orr);
                if let Some(x) = nearest(&xs, pp.x, 12.0) {
                    snap = Some(x);
                    let p = ui.painter().clone().with_layer_id(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("lg-flextool-guide")));
                    p.vline(x, orr.min.y..=orr.max.y, Stroke::new(1.5, Color32::from_rgb(0xf5, 0xd0, 0x2a)));
                }
            }
            let x = if released { snap.or(d.snap).unwrap_or(pp.x) } else { pp.x };
            let dst = (((x - rr.min.x) as f64 * fpp).clamp(0.0, frames)) as usize;
            let (flex, k) = move_marker(&nx.flex, src, index, dst.max(1), &trs);
            nx.flex = flex;
            audioedit::set_extras(app, t, r, nx);
            with(&ctx, |s| s.drag = Some(Drag { moving: Moving::One { src, index: k }, snap, ..d }));
        }
        Moving::Pair { a, b, d0, d1, x0 } => {
            move_pair(&mut nx.flex, a, b, d0, d1, (pp.x - x0) as f64 * fpp);
            audioedit::set_extras(app, t, r, nx);
        }
    }
    // the region's markers while dragging (also without Flex view)
    if !app.flex.show {
        let x = audioedit::extras(app, t, r);
        let p = ui.painter();
        for m in &x.flex {
            let px = rr.min.x + (m.1 as f64 / frames) as f32 * rr.width();
            p.vline(px, rr.min.y + 15.0..=rr.max.y, Stroke::new(1.2, Color32::from_rgb(0xf0, 0x9a, 0x2a)));
        }
    }
    if released {
        with(&ctx, |s| s.drag = None);
        app.after_edit();
    }
    true
}

/// Show Flex turned on in the Audio Track Editor: when the track's Flex is off, ask whether to
/// turn it on.
pub fn ask_enable(app: &App, t: usize) {
    if !crate::flex::track(app, t).on {
        with(&app.ctx, |s| s.ask = Some(t));
    }
}

/// The question (toolbar::sheets draws it each frame).
pub fn ask_sheet(app: &mut App, ctx: &egui::Context) {
    let Some(t) = with(ctx, |s| s.ask) else { return };
    let name = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
    let mut answer = None;
    egui::Window::new("Flex").collapsible(false).resizable(false).title_bar(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0)).show(ctx, |ui| {
        ui.label(egui::RichText::new(format!("Flex is off for the track “{name}”.")).strong());
        ui.label("Do you want to turn on Flex for this track?");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                answer = Some(false);
            }
            if ui.button("Turn On").clicked() {
                answer = Some(true);
            }
        });
    });
    if let Some(yes) = answer {
        with(ctx, |s| s.ask = None);
        if yes {
            answer_yes(app, t);
        }
    }
}

/// "Turn On": Flex on for the track (one undo step).
pub fn answer_yes(app: &mut App, t: usize) {
    crate::flex::checkpoint(app, "Flex On/Off");
    turn_on(app, t);
    app.after_edit();
}

/// Track Flex on: the region's transients as grey lines (flex::draw_region draws the markers).
pub fn draw_transients(app: &App, p: &egui::Painter, rr: Rect, t: usize, r: usize) {
    if !app.flex.show || !crate::flex::track(app, t).on {
        return;
    }
    let Some(rg) = app.project.as_ref().and_then(|pp| pp.tracks.get(t)?.regions.get(r)) else { return };
    let Some(a) = &rg.audio else { return };
    let Some(l) = audioedit::loaded_ref(app, &a.file) else { return };
    let Some(trs) = &l.transients else { return };
    let rate = l.audio.rate as f64;
    let x = audioedit::extras(app, t, r);
    let frames = (app.seconds_at((rg.start + rg.length) as f64) - app.seconds_at(rg.start as f64)) * rate;
    if frames <= 0.0 {
        return;
    }
    let map = TimeMap::new(&x.flex);
    let src_end = x.offset + map.src(frames).max(0.0) as usize;
    let col = Color32::from_gray(0x9a).gamma_multiply(0.7);
    for &f in trs.iter().filter(|&&f| f > x.offset && f < src_end) {
        let px = rr.min.x + (map.dst((f - x.offset) as f64) / frames) as f32 * rr.width();
        p.vline(px, rr.min.y + 15.0..=rr.min.y + 15.0 + (rr.height() - 15.0) * 0.35, Stroke::new(1.0, col));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, secs: f32, rate: u32) -> Vec<f32> {
        (0..(secs * rate as f32) as usize).map(|i| (i as f32 / rate as f32 * f * std::f32::consts::TAU).sin() * 0.5).collect()
    }

    #[test]
    fn automatic_picks_by_material() {
        let rate = 44_100;
        // one pitch at a time: Monophonic
        let mut mel = sine(220.0, 1.0, rate);
        mel.extend(sine(330.0, 1.0, rate));
        assert_eq!(auto_mode(&mel, rate), Mode::Monophonic);
        // noise bursts that die away: Slicing
        let mut seed = 1u32;
        let mut drums = Vec::new();
        for _ in 0..8 {
            for i in 0..rate as usize / 4 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let n = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
                drums.push(n * (-(i as f32) / 1500.0).exp());
            }
        }
        assert_eq!(auto_mode(&drums, rate), Mode::Slicing);
        // a chord (equal-tempered C major): Polyphonic
        let chord: Vec<f32> = (0..rate as usize * 2).map(|i| {
            let s = i as f32 / rate as f32;
            [261.63f32, 329.63, 392.0, 493.88].iter().map(|f| (s * f * std::f32::consts::TAU).sin() * 0.2).sum()
        }).collect();
        assert_eq!(auto_mode(&chord, rate), Mode::Polyphonic);
        assert_eq!(auto_mode(&vec![0.0; 10_000], rate), Mode::Polyphonic);
    }

    #[test]
    fn flex_tool_drag_is_bounded_and_extends() {
        let trs = [1000, 2000, 3000, 4000];
        // a drag from the transient at 2000: three markers, the middle one moves
        let (adds, c) = crate::flexedit::click_markers(&trs, 2010, Some(2000), false);
        assert_eq!((adds.clone(), c), (vec![1000, 2000, 3000], 2000));
        let mut flex = Vec::new();
        crate::flexedit::add_at(&mut flex, &adds);
        assert_eq!(flex, vec![(1000, 1000), (2000, 2000), (3000, 3000)]);
        // moved right: compresses 2000..3000, expands 1000..2000
        let (f2, k) = move_marker(&flex, 2000, Some(1), 2500, &trs);
        assert_eq!(f2, vec![(1000, 1000), (2000, 2500), (3000, 3000)]);
        assert_eq!(k, Some(1));
        // away from a transient: at the click and the transients either side
        let (adds, c) = crate::flexedit::click_markers(&trs, 2500, None, false);
        assert_eq!((adds, c), (vec![2000, 2500, 3000], 2500));
        // past the outer marker: that one moves on to the next transient, the drag goes on
        let (f3, k) = move_marker(&flex, 2000, Some(1), 3100, &trs);
        assert_eq!(k, Some(1));
        assert!(f3[1].1 > 3000 && f3.iter().any(|m| m.0 == 4000), "{f3:?}");
    }

    #[test]
    fn marquee_drag_moves_the_selection_unstretched() {
        let trs = [1000, 2000, 3000, 4000];
        let (adds, moving) = crate::flexedit::marquee_markers(&trs, 1500, 2500, 2000, true);
        assert_eq!(adds, vec![1000, 1500, 2500, 3000]);
        let mut flex = Vec::new();
        crate::flexedit::add_at(&mut flex, &adds);
        move_pair(&mut flex, moving[0], moving[1], 1500.0, 2500.0, 200.0);
        // outside stretched (1000..1500 now 700 long, 2500..3000 now 300), inside unchanged
        assert_eq!(flex, vec![(1000, 1000), (1500, 1700), (2500, 2700), (3000, 3000)]);
        // bounded by the outer markers
        move_pair(&mut flex, 1500, 2500, 1500.0, 2500.0, 5000.0);
        assert_eq!(flex[2].1, 2999);
    }

    #[test]
    fn showing_flex_on_a_flex_off_track_asks() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        p.tracks.push(lg_core::Track::new("Audio", lg_core::TrackKind::Audio));
        app.after_edit();
        let ctx = app.ctx.clone();
        ask_enable(&app, 0);
        assert_eq!(with(&ctx, |s| s.ask), Some(0));
        answer_yes(&mut app, 0);
        assert!(crate::flex::track(&app, 0).on);
        // (no region to analyse: Polyphonic)
        assert_eq!(crate::flex::track(&app, 0).mode, Mode::Polyphonic);
        with(&ctx, |s| s.ask = None);
        ask_enable(&app, 0);
        assert_eq!(with(&ctx, |s| s.ask), None, "already on: nothing to ask");
    }

    #[test]
    fn snaps_to_the_nearest_transient_in_reach() {
        assert_eq!(nearest(&[10.0, 50.0, 58.0], 55.0, 12.0), Some(58.0));
        assert_eq!(nearest(&[10.0], 55.0, 12.0), None);
    }
}
