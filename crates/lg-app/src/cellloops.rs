//! Live Loops loop extraction, as Logic's audio cell shortcut menu ▸ Extract Loops: Set Optimal
//! Full Loop (the cell's own loop becomes its longest good loop), Extract Best 2-, 4- and 8-Bar
//! Loops and Extract Best Loops of Any Size (copies of the cell, each looping one of the best
//! loops, in the next empty cells to the right on the same track, up to 10), and Limit Loop
//! Points to Downbeats (on by default: loops start only on bar lines).
//!
//! A loop is good when the audio repeats across it: the score compares the cell's onset
//! envelope (16th-note steps) over the loop with the stretch after it, weighted by how much is
//! going on. Extraction isn't offered for empty cells, MIDI cells, cells under two bars, Apple
//! Loops (files carrying loop tempo metadata), or with several cells selected.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use crate::app::App;
use crate::liveloops::Cell;

#[allow(dead_code)]
pub const COMMANDS: &[&str] = &["Set Optimal Full Loop", "Extract Best 2-Bar Loops", "Extract Best 4-Bar Loops", "Extract Best 8-Bar Loops", "Extract Best Loops of Any Size", "Limit Loop Points to Downbeats"];

/// At most this many loops go into cells per extraction.
pub const MAX_LOOPS: usize = 10;

/// Limit Loop Points to Downbeats: off only when the user turned it off.
fn downbeats_only(app: &App) -> bool {
    !app.logic_settings.on(NOT_DOWNBEATS)
}
const NOT_DOWNBEATS: &str = "Live Loops / Extract Loops / Any beat";

/// The onset envelope of the audio in 16th steps over `steps` steps.
pub fn envelope(samples: &[f32], steps: usize) -> Vec<f32> {
    if steps == 0 || samples.is_empty() {
        return Vec::new();
    }
    let per = samples.len() as f64 / steps as f64;
    let mut prev = 0.0f32;
    (0..steps)
        .map(|i| {
            let a = (i as f64 * per) as usize;
            let b = (((i + 1) as f64 * per) as usize).min(samples.len()).max(a + 1);
            let e = (samples[a..b].iter().map(|x| x * x).sum::<f32>() / (b - a) as f32).sqrt();
            let onset = (e - prev).max(0.0) + e * 0.25;
            prev = e;
            onset
        })
        .collect()
}

/// How well a loop of `len` steps from `start` repeats (higher is better), 0 when it can't.
pub fn score(env: &[f32], start: usize, len: usize) -> f32 {
    if len == 0 || start + len > env.len() {
        return 0.0;
    }
    let a = &env[start..start + len];
    let energy = a.iter().sum::<f32>() / len as f32;
    // compare with what follows (or, at the end, with what came before)
    let b = if start + 2 * len <= env.len() {
        &env[start + len..start + 2 * len]
    } else if start >= len {
        &env[start - len..start]
    } else {
        return energy * 0.5;
    };
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    let sim = if na > 1e-9 && nb > 1e-9 { dot / (na * nb) } else { 0.0 };
    sim * (0.5 + energy.min(1.0))
}

/// The best loops (start step, length in steps), best first, without overlapping each other.
/// `lens`: loop lengths in bars; `bar`: steps per bar; starts on bar lines when `downbeats`,
/// else on beats.
pub fn best_loops(env: &[f32], bar: usize, lens: &[usize], downbeats: bool, max: usize) -> Vec<(usize, usize)> {
    let step = if downbeats { bar } else { (bar / 4).max(1) };
    let mut cands: Vec<(f32, usize, usize)> = Vec::new();
    for &l in lens {
        let len = l * bar;
        let mut s = 0;
        while s + len <= env.len() {
            cands.push((score(env, s, len), s, len));
            s += step;
        }
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.2.cmp(&a.2)));
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (sc, s, len) in cands {
        if sc <= 0.0 || out.len() >= max {
            continue;
        }
        if out.iter().all(|&(os, ol)| s + len <= os || s >= os + ol) {
            out.push((s, len));
        }
    }
    out
}

/// The longest good loop: the longest whole-bar loop (from two bars up) scoring at least 70 %
/// of the best two-bar loop, else the whole cell.
pub fn optimal_full_loop(env: &[f32], bar: usize, downbeats: bool) -> Option<(usize, usize)> {
    let bars = env.len() / bar.max(1);
    if bars < 2 {
        return None;
    }
    let base = best_loops(env, bar, &[2], downbeats, 1).first().map(|&(s, l)| score(env, s, l)).unwrap_or(0.0);
    for l in (2..=bars).rev() {
        if let Some(&(s, len)) = best_loops(env, bar, &[l], downbeats, 1).first()
            && (l == bars || score(env, s, len) >= base * 0.7)
        {
            return Some((s, len));
        }
    }
    None
}

fn is_apple_loop(path: &std::path::Path) -> bool {
    // (Apple Loops carry their tempo and beats in the file: a "basc" chunk in AIFF, uuid chunks
    // in CAF (aloops.rs), an "acid" chunk in WAV)
    crate::aloops::info(path).is_some() || std::fs::read(path).ok().is_some_and(|d| d.len() > 12 && d.windows(4).take(4096).any(|w| w == b"basc" || w == b"acid"))
}

/// Whether Extract Loops works for the cell (and why not).
pub fn available(app: &App, k: (usize, usize)) -> Result<(), &'static str> {
    if app.live_loops.selected.len() > 1 {
        return Err("several cells are selected");
    }
    let Some(c) = app.live_loops.cells.get(&k) else { return Err("the cell is empty") };
    let Some(path) = c.audio.as_ref() else { return Err("not an audio cell") };
    if c.length < 2 * app.bar_ticks() {
        return Err("the region is shorter than two bars");
    }
    if is_apple_loop(path) {
        return Err("Apple Loops can't be extracted from");
    }
    Ok(())
}

/// The cell's envelope in 16th steps and the steps per bar.
fn analyse(app: &App, c: &Cell) -> Option<(Vec<f32>, usize)> {
    let a = lg_synth::wav::read_audio(c.audio.as_ref()?).ok()?;
    let frames = a.channels.first()?.len();
    let mono: Vec<f32> = (0..frames).map(|i| a.channels.iter().map(|ch| ch.get(i).copied().unwrap_or(0.0)).sum::<f32>() / a.channels.len() as f32).collect();
    let bar = app.bar_ticks().max(1);
    let sixteenth = (bar / 16).max(1) as usize;
    let steps = c.length as usize / sixteenth;
    Some((envelope(&mono, steps), (bar as usize / sixteenth).max(1)))
}

/// The submenu, under the cell's shortcut menu.
pub fn menu(app: &mut App, ui: &mut egui::Ui, k: (usize, usize)) {
    let ok = available(app, k);
    ui.menu_button_fit("Extract Loops", |ui| {
        let tip = ok.err().unwrap_or("");
        for c in ["Set Optimal Full Loop", "Extract Best 2-Bar Loops", "Extract Best 4-Bar Loops", "Extract Best 8-Bar Loops", "Extract Best Loops of Any Size"] {
            if ui.add_enabled(ok.is_ok(), egui::Button::new(c)).on_disabled_hover_text(tip).clicked() {
                crate::cellinsp::undoable(app, c, |app| command(app, k, c));
                ui.close();
            }
        }
        ui.separator();
        let on = downbeats_only(app);
        if ui.add(egui::Button::selectable(on, "Limit Loop Points to Downbeats")).clicked() {
            app.logic_settings.0.insert(NOT_DOWNBEATS.to_string(), if on { "1" } else { "0" }.to_string());
            app.logic_settings.save();
            ui.close();
        }
    });
}

/// Runs an Extract Loops command on cell `k`.
pub fn command(app: &mut App, k: (usize, usize), name: &str) -> bool {
    if available(app, k).is_err() {
        return false;
    }
    let Some(cell) = app.live_loops.cells.get(&k).cloned() else { return false };
    let Some((env, bar)) = analyse(app, &cell) else { return false };
    let tick = (app.bar_ticks() as usize / bar).max(1) as u32;
    let down = downbeats_only(app);
    if name == "Set Optimal Full Loop" {
        let Some((s, len)) = optimal_full_loop(&env, bar, down) else { return false };
        if let Some(c) = app.live_loops.cells.get_mut(&k) {
            c.loop_start = s as u32 * tick;
            c.loop_len = Some(len as u32 * tick);
            c.start = None;
        }
        app.dirty = true;
        return true;
    }
    let lens: Vec<usize> = match name {
        "Extract Best 2-Bar Loops" => vec![2],
        "Extract Best 4-Bar Loops" => vec![4],
        "Extract Best 8-Bar Loops" => vec![8],
        "Extract Best Loops of Any Size" => vec![1, 2, 4, 8, 16],
        _ => return false,
    };
    let loops = best_loops(&env, bar, &lens, down, MAX_LOOPS);
    if loops.is_empty() {
        app.tell("Extract Loops: no loop of that length in the cell".to_string());
        return false;
    }
    // into the next empty cells to the right, on the same track (new scenes if needed)
    let (t, mut sc) = k;
    for (i, (s, len)) in loops.into_iter().enumerate() {
        sc += 1;
        while app.live_loops.cells.contains_key(&(t, sc)) {
            sc += 1;
        }
        if sc >= app.live_loops.scenes {
            app.live_loops.scenes = sc + 1;
        }
        let mut c = cell.clone();
        c.loop_start = s as u32 * tick;
        c.loop_len = Some(len as u32 * tick);
        c.start = None;
        c.origin = None;
        c.name = format!("{} {}", if cell.name.is_empty() { "Loop" } else { cell.name.as_str() }, i + 1);
        app.live_loops.cells.insert((t, sc), c);
    }
    app.dirty = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A beat that repeats every bar (16 steps), with a different bar 5.
    fn env(bars: usize) -> Vec<f32> {
        (0..bars * 16).map(|i| if (i / 16) == 4 { 0.3 } else if i % 4 == 0 { 1.0 } else { 0.1 }).collect()
    }

    #[test]
    fn best_loops_start_on_downbeats_and_dont_overlap() {
        let e = env(16);
        let l = best_loops(&e, 16, &[2], true, MAX_LOOPS);
        assert!(!l.is_empty() && l.len() <= MAX_LOOPS);
        assert!(l.iter().all(|&(s, len)| s % 16 == 0 && len == 32));
        for (i, a) in l.iter().enumerate() {
            for b in &l[i + 1..] {
                assert!(a.0 + a.1 <= b.0 || b.0 + b.1 <= a.0);
            }
        }
        // any beat: starts on beats too
        let any = best_loops(&e, 16, &[1], false, 40);
        assert!(any.iter().any(|&(s, _)| s % 16 != 0) || any.len() == 16);
        // the odd bar isn't in the best loop
        assert!(!(l[0].0..l[0].0 + l[0].1).contains(&(4 * 16)));
    }

    #[test]
    fn optimal_full_loop_is_long() {
        let e = env(8);
        let (s, len) = optimal_full_loop(&e, 16, true).unwrap();
        assert!(len >= 32 && s + len <= e.len());
        assert!(optimal_full_loop(&env(1), 16, true).is_none());
    }
}
