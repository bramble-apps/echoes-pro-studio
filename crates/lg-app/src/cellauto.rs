//! Live Loops cell automation, as Logic's Cell Editor: each cell has its own Volume and Pan
//! curves (cell ticks), edited in the Cell Editor's automation lane (Show/Hide Automation button,
//! the Automation pop-up, Cycle Through), played while the cell plays (the engine's track lines
//! for that time), and marked in the grid by an Automation symbol in the cell's lower-right
//! corner.

/// A cell's automation: lane values 0..1 at cell ticks, sorted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Auto {
    pub volume: Vec<(u32, f32)>,
    pub pan: Vec<(u32, f32)>,
}

/// The parameters a cell's lane can show (the Automation pop-up).
pub const PARAMS: [&str; 2] = ["Volume", "Pan"];

impl Auto {
    pub fn is_empty(&self) -> bool {
        self.volume.is_empty() && self.pan.is_empty()
    }
    pub fn lane(&self, p: usize) -> &Vec<(u32, f32)> {
        if p == 1 { &self.pan } else { &self.volume }
    }
    pub fn lane_mut(&mut self, p: usize) -> &mut Vec<(u32, f32)> {
        if p == 1 { &mut self.pan } else { &mut self.volume }
    }
}

/// The lanes a cell's Automation pop-up offers: Volume (0), Pan (1), then each MIDI controller
/// the cell's MIDI data has (2 + number).
pub fn params(events: &[lg_core::events::Control]) -> Vec<usize> {
    let mut ccs: Vec<usize> = events.iter().filter(|e| e.kind & 0xF0 == 0xB0).map(|e| 2 + e.number as usize).collect();
    ccs.sort_unstable();
    ccs.dedup();
    let mut v = vec![0, 1];
    v.extend(ccs);
    v
}

/// A lane's name in the pop-up.
pub fn param_name(p: usize) -> String {
    match p {
        0 | 1 => PARAMS[p].to_string(),
        n => format!("{} (CC {})", crate::evlist::cc_name((n - 2) as u8), n - 2),
    }
}

/// A MIDI controller's values as a lane (cell ticks, 0..1).
pub fn cc_lane(events: &[lg_core::events::Control], n: u8) -> Vec<(u32, f32)> {
    let mut v: Vec<(u32, f32)> = events.iter().filter(|e| e.kind & 0xF0 == 0xB0 && e.number == n).map(|e| (e.pos, e.value as f32 / 127.0)).collect();
    v.sort_by_key(|q| q.0);
    v
}

/// A MIDI controller's events set from an edited lane (channel kept from the first one).
pub fn set_cc_lane(events: &mut Vec<lg_core::events::Control>, n: u8, lane: &[(u32, f32)]) {
    let ch = events.iter().find(|e| e.kind & 0xF0 == 0xB0 && e.number == n).map_or(0, |e| e.channel);
    events.retain(|e| !(e.kind & 0xF0 == 0xB0 && e.number == n));
    events.extend(lane.iter().map(|&(pos, v)| lg_core::events::Control { kind: 0xB0, channel: ch, pos, number: n, value: (v.clamp(0.0, 1.0) * 127.0).round() as u8 }));
    events.sort_by_key(|e| e.pos);
}

/// Automation/MIDI Cycle Through: the next lane after `p` with data (automation curves, then
/// the cell's MIDI controllers), else `p`.
pub fn cycle_all(a: &Auto, events: &[lg_core::events::Control], p: usize) -> usize {
    let ps = params(events);
    let has = |q: usize| if q < 2 { !a.lane(q).is_empty() } else { !cc_lane(events, (q - 2) as u8).is_empty() };
    let i = ps.iter().position(|&q| q == p).unwrap_or(0);
    (1..=ps.len()).map(|k| ps[(i + k) % ps.len()]).find(|&q| has(q)).unwrap_or(p)
}

/// A lane value as the engine's: Volume a gain (0.8 ≈ unity at 0 dB, top +3.9 dB), Pan -1..1.
pub fn engine_value(p: usize, v: f32) -> f32 {
    if p == 1 { v.clamp(0.0, 1.0) * 2.0 - 1.0 } else { v.clamp(0.0, 1.0) * 1.25 }
}

/// Cycle Through: the next parameter after `p` that has a curve (else `p`).
pub fn cycle(a: &Auto, p: usize) -> usize {
    (1..=PARAMS.len()).map(|k| (p + k) % PARAMS.len()).find(|&q| !a.lane(q).is_empty()).unwrap_or(p)
}

/// Editing a lane: a click adds a point (or, on one within `tol` ticks, sets its value); a
/// double-click on one removes it. Kept sorted. True when it changed.
pub fn edit(lane: &mut Vec<(u32, f32)>, at: u32, v: f32, tol: u32, remove: bool) -> bool {
    let v = v.clamp(0.0, 1.0);
    match lane.iter().position(|p| p.0.abs_diff(at) <= tol) {
        Some(i) if remove => {
            lane.remove(i);
            true
        }
        Some(i) => {
            let changed = lane[i].1 != v;
            lane[i].1 = v;
            changed
        }
        None if remove => false,
        None => {
            let i = lane.partition_point(|p| p.0 < at);
            lane.insert(i, (at, v));
            true
        }
    }
}

/// A cell's curve as engine points (song ticks) for `from..to`: the cell started at `start`,
/// repeats every `period` ticks when looped (else plays once), until `stop`.
pub fn window(points: &[(u32, f32)], p: usize, start: u32, period: u32, looped: bool, stop: Option<u32>, from: u32, to: u32) -> Vec<(u32, f32)> {
    if points.is_empty() || period == 0 {
        return Vec::new();
    }
    let end = stop.unwrap_or(u32::MAX).min(to);
    let mut out = Vec::new();
    let first = if looped && from > start { (from - start) / period } else { 0 };
    let mut k = first;
    loop {
        let base = start as u64 + k as u64 * period as u64;
        if base >= end as u64 || (!looped && k > 0) {
            break;
        }
        for &(t, v) in points.iter().filter(|q| q.0 < period) {
            let at = base + t as u64;
            if at < end as u64 {
                out.push((at as u32, engine_value(p, v)));
            }
        }
        k += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_edits_and_cycle_through() {
        let mut a = Auto::default();
        assert!(a.is_empty());
        assert!(edit(&mut a.volume, 960, 0.5, 20, false));
        assert!(edit(&mut a.volume, 0, 1.0, 20, false));
        assert_eq!(a.volume, vec![(0, 1.0), (960, 0.5)]);
        assert!(edit(&mut a.volume, 970, 0.25, 20, false), "on a point: its value");
        assert_eq!(a.volume[1], (960, 0.25));
        assert!(edit(&mut a.volume, 950, 0.0, 20, true));
        assert_eq!(a.volume.len(), 1);
        assert_eq!(cycle(&a, 0), 0, "only Volume has a curve");
        a.pan.push((0, 0.5));
        assert_eq!(cycle(&a, 0), 1);
        assert_eq!(cycle(&a, 1), 0);
    }

    #[test]
    fn cycle_through_includes_midi_controller_data() {
        let ev = |pos, number, value| lg_core::events::Control { kind: 0xB0, channel: 2, pos, number, value };
        let mut events = vec![ev(0, 1, 0), ev(960, 1, 127), ev(0, 11, 64)];
        assert_eq!(params(&events), vec![0, 1, 3, 13]);
        assert!(param_name(3).contains("CC 1"));
        let mut a = Auto::default();
        a.volume.push((0, 0.5));
        assert_eq!(cycle_all(&a, &events, 0), 3, "Volume, then the Modulation data");
        assert_eq!(cycle_all(&a, &events, 3), 13);
        assert_eq!(cycle_all(&a, &events, 13), 0, "round to Volume (Pan has no curve)");
        assert_eq!(cc_lane(&events, 1), vec![(0, 0.0), (960, 1.0)]);
        set_cc_lane(&mut events, 1, &[(480, 0.5)]);
        assert_eq!(cc_lane(&events, 1).len(), 1);
        assert!(events.iter().any(|e| e.number == 1 && e.value == 64 && e.channel == 2));
    }

    #[test]
    fn curves_repeat_with_the_loop_in_song_ticks() {
        let pts = vec![(0, 0.8), (960, 0.0)];
        // started at 3840, a 1920-tick loop, window 3840..9600: three repetitions
        let w = window(&pts, 0, 3840, 1920, true, None, 3840, 9600);
        assert_eq!(w.iter().map(|p| p.0).collect::<Vec<_>>(), vec![3840, 4800, 5760, 6720, 7680, 8640]);
        assert!((w[0].1 - 1.0).abs() < 1e-6 && w[1].1 == 0.0);
        // not looped: once; stopped: nothing after the stop
        assert_eq!(window(&pts, 0, 0, 1920, false, None, 0, 9600).len(), 2);
        let w = window(&pts, 1, 0, 1920, true, Some(1000), 0, 9600);
        assert_eq!(w.iter().map(|p| p.0).collect::<Vec<_>>(), vec![0, 960]);
        assert!((w[0].1 - 0.6).abs() < 1e-5 && w[1].1 == -1.0);
    }
}
