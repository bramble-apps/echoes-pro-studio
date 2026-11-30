//! Live Loops cells holding several regions, as Logic's: a track's regions copied into one cell
//! (Copy to Live Loops Scene with several regions of a track selected) keep their own extent,
//! name, audio file and automation inside the cell. MIDI parts' notes stay in the cell's note
//! list (the parts mark which region they belong to); audio parts each play their own file at
//! their place in every loop pass. The Cell Editor shows the regions' borders, a click on one
//! selects it for editing, and the automation lane edits that region's own curves.
//! Saved in the Live Loops side file (cellkinds.rs) with the cells' automation.

use std::path::PathBuf;

/// One region inside a cell: its start and length (cell ticks), name, audio file (audio cells)
/// and automation (part ticks).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub start: u32,
    pub length: u32,
    pub name: String,
    pub audio: Option<PathBuf>,
    pub auto: crate::cellauto::Auto,
}

impl Part {
    pub fn end(&self) -> u32 {
        self.start + self.length
    }
}

/// The parts of a cell made from several regions (start, length, name, audio file), placed from
/// the earliest region's start.
pub fn from_regions(regions: &[&lg_core::Region]) -> Vec<Part> {
    let a = regions.iter().map(|r| r.start).min().unwrap_or(0);
    let mut v: Vec<Part> = regions.iter().map(|r| Part { start: r.start - a, length: r.length.max(1), name: r.name.clone(), audio: r.audio.as_ref().map(|x| x.file.clone()), auto: Default::default() }).collect();
    v.sort_by_key(|p| p.start);
    v
}

/// The part under cell tick `t` (the last one starting at or before it that still covers it).
pub fn at(parts: &[Part], t: u32) -> Option<usize> {
    parts.iter().rposition(|p| t >= p.start && t < p.end())
}

/// An audio part's share of the cell's play pieces (song tick, cell from, cell to): where it
/// plays and which of its own ticks.
pub fn part_ranges(pieces: &[(u32, u32, u32)], p: &Part) -> Vec<(u32, u32, u32)> {
    pieces
        .iter()
        .filter_map(|&(at, cf, ct)| {
            let a = cf.max(p.start);
            let b = ct.min(p.end());
            (b > a).then(|| (at + (a - cf), a - p.start, b - p.start))
        })
        .collect()
}

/// The cell's automation as one curve per parameter (cell ticks): each part's own points moved
/// to its place; a cell without parts keeps its own.
pub fn merged_auto(cell_auto: &crate::cellauto::Auto, parts: &[Part]) -> crate::cellauto::Auto {
    if parts.iter().all(|p| p.auto.is_empty()) {
        return cell_auto.clone();
    }
    let mut out = crate::cellauto::Auto::default();
    for p in parts {
        for k in 0..crate::cellauto::PARAMS.len() {
            out.lane_mut(k).extend(p.auto.lane(k).iter().filter(|q| q.0 < p.length).map(|&(t, v)| (t + p.start, v)));
        }
    }
    out.volume.sort_by_key(|q| q.0);
    out.pan.sort_by_key(|q| q.0);
    out
}

// ---- the side file: "parts" and "auto" lines (cellkinds.rs) ----------------------------------

fn lane_text(l: &[(u32, f32)]) -> String {
    l.iter().map(|(t, v)| format!("{t},{v}")).collect::<Vec<_>>().join(";")
}

fn lane_parse(s: &str) -> Vec<(u32, f32)> {
    s.split(';').filter_map(|q| {
        let (t, v) = q.split_once(',')?;
        Some((t.parse().ok()?, v.parse().ok()?))
    }).collect()
}

/// A cell's MIDI controller data as one side-file field.
pub fn events_text(v: &[lg_core::events::Control]) -> String {
    v.iter().map(|e| format!("{},{},{},{},{}", e.pos, e.kind, e.channel, e.number, e.value)).collect::<Vec<_>>().join(";")
}

pub fn events_parse(s: &str) -> Vec<lg_core::events::Control> {
    s.split(';').filter_map(|q| {
        let w: Vec<&str> = q.split(',').collect();
        let [pos, kind, ch, num, val] = w.as_slice() else { return None };
        Some(lg_core::events::Control { pos: pos.parse().ok()?, kind: kind.parse().ok()?, channel: ch.parse().ok()?, number: num.parse().ok()?, value: val.parse().ok()? })
    }).collect()
}

pub fn auto_text(a: &crate::cellauto::Auto) -> String {
    format!("{}|{}", lane_text(&a.volume), lane_text(&a.pan))
}

pub fn auto_parse(s: &str) -> crate::cellauto::Auto {
    let (v, p) = s.split_once('|').unwrap_or((s, ""));
    crate::cellauto::Auto { volume: lane_parse(v), pan: lane_parse(p) }
}

/// A part as one side-file field: start, length, automation, audio file, name (tab-free).
pub fn part_text(p: &Part) -> String {
    let f = p.audio.as_ref().map_or(String::new(), |f| f.to_string_lossy().into_owned());
    format!("{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}", p.start, p.length, auto_text(&p.auto), f, p.name)
}

pub fn part_parse(s: &str) -> Option<Part> {
    let w: Vec<&str> = s.split('\u{1f}').collect();
    let [st, len, auto, f, name] = w.as_slice() else { return None };
    Some(Part { start: st.parse().ok()?, length: len.parse().ok()?, auto: auto_parse(auto), audio: (!f.is_empty()).then(|| PathBuf::from(f)), name: name.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rg(start: u32, len: u32, file: Option<&str>) -> lg_core::Region {
        lg_core::Region { name: format!("r{start}"), start, length: len, notes: Vec::new(), audio: file.map(|f| lg_core::project::AudioRef { file: f.into(), seconds: 1.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    #[test]
    fn parts_from_regions_and_hits() {
        let (a, b) = (rg(3840, 1920, Some("a.wav")), rg(7680, 960, Some("b.wav")));
        let v = from_regions(&[&b, &a]);
        assert_eq!(v.iter().map(|p| (p.start, p.length)).collect::<Vec<_>>(), vec![(0, 1920), (3840, 960)]);
        assert_eq!(v[1].audio.as_deref(), Some(std::path::Path::new("b.wav")));
        assert_eq!(at(&v, 100), Some(0));
        assert_eq!(at(&v, 2000), None);
        assert_eq!(at(&v, 4000), Some(1));
    }

    #[test]
    fn an_audio_part_plays_its_share_of_each_pass() {
        let p = Part { start: 960, length: 960, ..Default::default() };
        // two passes of a 3840-tick cell from song tick 0
        let pieces = vec![(0, 0, 3840), (3840, 0, 3840)];
        assert_eq!(part_ranges(&pieces, &p), vec![(960, 0, 960), (4800, 0, 960)]);
        // a pass starting inside the part (Play From): its rest
        assert_eq!(part_ranges(&[(0, 1440, 3840)], &p), vec![(0, 480, 960)]);
        assert!(part_ranges(&[(0, 2000, 3840)], &p).is_empty());
    }

    #[test]
    fn per_part_automation_and_the_side_file() {
        let mut p0 = Part { start: 0, length: 960, name: "A".into(), ..Default::default() };
        let mut p1 = Part { start: 1920, length: 960, name: "B b".into(), audio: Some("x/y.wav".into()), ..Default::default() };
        p0.auto.volume = vec![(0, 0.5)];
        p1.auto.volume = vec![(100, 1.0), (5000, 0.0)];
        let m = merged_auto(&Default::default(), &[p0.clone(), p1.clone()]);
        assert_eq!(m.volume, vec![(0, 0.5), (2020, 1.0)], "points past a part's end are left out");
        let mut own = crate::cellauto::Auto::default();
        own.pan = vec![(0, 0.2)];
        assert_eq!(merged_auto(&own, &[Part::default()]), own);
        for p in [p0, p1] {
            assert_eq!(part_parse(&part_text(&p)), Some(p));
        }
        let ev = vec![lg_core::events::Control { kind: 0xB0, channel: 1, pos: 480, number: 7, value: 100 }];
        assert_eq!(events_parse(&events_text(&ev)), ev);
    }
}
