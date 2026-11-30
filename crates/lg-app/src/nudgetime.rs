//! More of Logic's editing key commands (Logic Pro 13): Nudge Region/Event Position by time
//! (SMPTE Frame, 1/2 SMPTE Frame, 5 SMPTE Frames, SMPTE Bit, Sample, 1 ms, 10 ms) and by
//! Division, Delete and Select Next Region/Event, Find Original of Alias.
//!
//! A time nudge moves each selected region (or, in the Piano Roll, each selected note) by that
//! much time where it is, through the tempo changes; regions with a locked position stay.

use crate::app::{App, Bottom};

pub const COMMANDS: &[&str] = &[
    "Nudge Region/Event Position Right by Division",
    "Nudge Region/Event Position Left by Division",
    "Nudge Region/Event Position Right by SMPTE Frame",
    "Nudge Region/Event Position Left by SMPTE Frame",
    "Nudge Region/Event Position Right by 1/2 SMPTE Frame",
    "Nudge Region/Event Position Left by 1/2 SMPTE Frame",
    "Nudge Region/Event Position Right by 5 SMPTE Frames",
    "Nudge Region/Event Position Left by 5 SMPTE Frames",
    "Nudge Region/Event Position Right by SMPTE Bit",
    "Nudge Region/Event Position Left by SMPTE Bit",
    "Nudge Region/Event Position Right by Sample",
    "Nudge Region/Event Position Left by Sample",
    "Nudge Region/Event Position Right by 1 ms",
    "Nudge Region/Event Position Left by 1 ms",
    "Nudge Region/Event Position Right by 10 ms",
    "Nudge Region/Event Position Left by 10 ms",
    "Delete and Select Next Region/Event",
    "Find Original of Alias",
];

/// A time nudge's length in seconds (`fps` frames a second, `rate` samples a second), None
/// for a unit that isn't a time.
pub fn unit_seconds(unit: &str, fps: f64, rate: f64) -> Option<f64> {
    let fps = if fps > 0.0 { fps } else { 25.0 };
    Some(match unit {
        "SMPTE Frame" => 1.0 / fps,
        "1/2 SMPTE Frame" => 0.5 / fps,
        "5 SMPTE Frames" => 5.0 / fps,
        // (Logic: 80 bits a frame)
        "SMPTE Bit" => 1.0 / (fps * 80.0),
        "Sample" => 1.0 / rate.max(1.0),
        "1 ms" => 0.001,
        "10 ms" => 0.01,
        _ => return None,
    })
}

/// `pos` moved by `secs` of time (negative: earlier), in ticks, never before 0.
pub(crate) fn moved(app: &App, pos: u32, secs: f64) -> u32 {
    let s = app.seconds_at(pos as f64) + secs;
    crate::smarttempo::tick_at(app, s.max(0.0)).round().max(0.0) as u32
}

pub fn command(app: &mut App, name: &str) -> bool {
    if let Some(rest) = name.strip_prefix("Nudge Region/Event Position ") {
        let (right, unit) = match (rest.strip_prefix("Right by "), rest.strip_prefix("Left by ")) {
            (Some(u), _) => (true, u),
            (_, Some(u)) => (false, u),
            _ => return false,
        };
        if unit == "Division" {
            let d = (app.bar_ticks() / app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32) / 4).max(1) as i64;
            return nudge(app, |_, pos| (pos as i64 + if right { d } else { -d }).max(0) as u32);
        }
        let (_, fps, _) = crate::projsettings::smpte_real(&app.proj);
        let rate = app.project.as_ref().map_or(48_000, |p| p.sample_rate.max(1)) as f64;
        let Some(secs) = unit_seconds(unit, fps, rate) else { return false };
        let secs = if right { secs } else { -secs };
        return nudge(app, |app, pos| moved(app, pos, secs));
    }
    match name {
        "Delete and Select Next Region/Event" => delete_and_select_next(app),
        "Find Original of Alias" => crate::arranging::command(app, "Select Original Region"),
        _ => false,
    }
}

/// Moves the selected notes (in the Piano Roll) or regions to `to(app, position)`.
fn nudge(app: &mut App, to: impl Fn(&App, u32) -> u32) -> bool {
    if app.bottom == Bottom::PianoRoll && !app.selected_notes.is_empty() {
        let Some((t, r)) = app.selected_region else { return false };
        let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return false };
        let new: Vec<(usize, u32)> = app.selected_notes.iter().filter_map(|&i| rg.notes.get(i).map(|n| (i, to(app, n.pos)))).collect();
        app.checkpoint("Nudge");
        if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
            for (i, pos) in new {
                if let Some(n) = x.notes.get_mut(i) {
                    n.pos = pos;
                }
            }
        }
        app.after_edit();
        return true;
    }
    let sel = app.region_selection();
    if sel.is_empty() {
        return false;
    }
    let plan: Vec<(usize, usize, u32)> = sel.iter().filter_map(|&(t, r)| app.project.as_ref()?.tracks.get(t)?.regions.get(r).map(|x| (t, r, to(app, x.start)))).collect();
    app.checkpoint("Nudge");
    if let Some(p) = app.project.as_mut() {
        for (t, r, start) in plan {
            if let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
                if crate::regionparams::locked(rg) {
                    continue;
                }
                let d = start as i64 - rg.start as i64;
                rg.start = start;
                for n in &mut rg.notes {
                    n.pos = (n.pos as i64 + d).max(0) as u32;
                }
            }
        }
    }
    app.after_edit();
    true
}

/// The event (index) after the selection's last, by position: `items` are (position, index)
/// and `sel` the selected indexes; with its index after the selected ones are removed.
pub fn next_after(items: &[(u32, usize)], sel: &[usize]) -> Option<usize> {
    let last = items.iter().filter(|x| sel.contains(&x.1)).map(|x| (x.0, x.1)).max()?;
    let next = items.iter().filter(|x| !sel.contains(&x.1) && (x.0, x.1) > last).min()?;
    Some(next.1 - sel.iter().filter(|&&s| s < next.1).count())
}

fn delete_and_select_next(app: &mut App) -> bool {
    let ctx = app.ctx.clone();
    if app.bottom == Bottom::PianoRoll && !app.selected_notes.is_empty() {
        let Some((t, r)) = app.selected_region else { return false };
        let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return false };
        let items: Vec<(u32, usize)> = rg.notes.iter().enumerate().map(|(i, n)| (n.pos, i)).collect();
        let next = next_after(&items, &app.selected_notes);
        let sel = app.selected_notes.clone();
        app.checkpoint("Delete");
        if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
            let mut k = 0;
            x.notes.retain(|_| {
                k += 1;
                !sel.contains(&(k - 1))
            });
        }
        app.selected_notes = next.into_iter().collect();
        app.after_edit();
        return true;
    }
    let sel = app.region_selection();
    let Some(&(t, _)) = sel.last() else { return false };
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)).cloned() else { return false };
    let on_track: Vec<usize> = sel.iter().filter(|x| x.0 == t).map(|x| x.1).collect();
    let items: Vec<(u32, usize)> = tr.regions.iter().enumerate().map(|(i, x)| (x.start, i)).collect();
    let next = next_after(&items, &on_track);
    app.command(&ctx, "Delete");
    if let Some(n) = next {
        app.select_regions(vec![(t, n)]);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_units() {
        assert_eq!(unit_seconds("SMPTE Frame", 25.0, 48_000.0), Some(0.04));
        assert_eq!(unit_seconds("1/2 SMPTE Frame", 25.0, 48_000.0), Some(0.02));
        assert!((unit_seconds("5 SMPTE Frames", 30.0, 48_000.0).unwrap() - 1.0 / 6.0).abs() < 1e-9);
        assert!((unit_seconds("SMPTE Bit", 25.0, 48_000.0).unwrap() - 0.0005).abs() < 1e-9);
        assert_eq!(unit_seconds("Sample", 25.0, 48_000.0), Some(1.0 / 48_000.0));
        assert_eq!(unit_seconds("10 ms", 25.0, 48_000.0), Some(0.01));
        assert_eq!(unit_seconds("Bar", 25.0, 48_000.0), None);
    }

    #[test]
    fn next_event_after_the_selection() {
        let items = [(0, 0), (100, 1), (200, 2), (300, 3)];
        assert_eq!(next_after(&items, &[1]), Some(1), "event 2 becomes 1");
        assert_eq!(next_after(&items, &[0, 1]), Some(0));
        assert_eq!(next_after(&items, &[3]), None);
    }

    #[test]
    fn nudge_by_ten_ms_and_by_frame() {
        let mut app = crate::tm::test_app();
        let (t, r) = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| (!tr.regions.is_empty()).then_some((t, 0))).unwrap();
        app.bottom = Bottom::None;
        app.select_regions(vec![(t, r)]);
        let start = app.project.as_ref().unwrap().tracks[t].regions[r].start;
        assert!(command(&mut app, "Nudge Region/Event Position Right by 10 ms"));
        let after = app.project.as_ref().unwrap().tracks[t].regions[r].start;
        let secs = app.seconds_at(after as f64) - app.seconds_at(start as f64);
        assert!((secs - 0.01).abs() < 0.002, "{secs}");
        assert!(command(&mut app, "Nudge Region/Event Position Left by 10 ms"));
        assert!(app.project.as_ref().unwrap().tracks[t].regions[r].start.abs_diff(start) <= 1);
    }
}
