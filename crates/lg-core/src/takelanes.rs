//! Take regions (Logic's "Edit take regions"): a take lane can hold several regions. The
//! Scissors split a take region on its lane (Option: repeated cuts at the same interval to its
//! end), Slice at Comp Section Borders cuts the take regions where the comp's sections begin and
//! end, the Trim tool moves a take region's start or end, the Junction tool moves the border
//! between two take regions that meet (one lengthens, the other shortens: no silence). Take
//! regions drag within their lane, to another lane (a lane left empty goes) or onto the folder
//! (over the active take: a new lane; elsewhere: into the active take's lane), always as No
//! Overlap: what they land on is cut away under them.
//!
//! Also the take folders as text, kept with the project (the app's project settings file).

use crate::project::{AudioRef, Region};
use crate::regparams::{cut_at, Frames};
use crate::takes::{Active, Comp, Section, TakeFolder};

/// Where a dragged take region goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// A take lane.
    Lane(usize),
    /// The folder itself (its row on the track).
    Folder,
}

impl TakeFolder {
    /// The take region of lane `k` at tick `at`: its index in `lane(k)`.
    pub fn take_region_at(&self, k: usize, at: u32) -> Option<usize> {
        self.lane(k).iter().position(|r| r.start <= at && at < r.start + r.length)
    }

    /// The Scissors on lane `k` at `at`: the take region there split in two on the same lane;
    /// `repeat` (Option): cut again every (at - region start) ticks to its end.
    pub fn cut_take(&mut self, k: usize, at: u32, repeat: bool, frames: Frames) -> bool {
        let mut v = self.lane(k);
        let Some(i) = v.iter().position(|r| r.start < at && at < r.start + r.length) else { return false };
        let step = at - v[i].start;
        let end = v[i].start + v[i].length;
        let mut cuts = vec![at];
        if repeat {
            let mut c = at + step;
            while c < end {
                cuts.push(c);
                c += step;
            }
        }
        let mut cur = v.remove(i);
        let mut out = Vec::new();
        for c in cuts {
            if let Some(right) = cut_at(&mut cur, c, frames) {
                out.push(std::mem::replace(&mut cur, right));
            }
        }
        out.push(cur);
        v.extend(out);
        self.set_lane(k, v)
    }

    /// Slice at Comp Section Borders: every take region cut where a section of what plays
    /// begins or ends inside it.
    pub fn slice_at_comp_borders(&mut self, frames: Frames) -> bool {
        let mut borders: Vec<u32> = self.active_sections().iter().flat_map(|s| [s.start, s.end]).collect();
        borders.sort_unstable();
        borders.dedup();
        let mut any = false;
        for k in 0..self.takes.len() {
            let mut v = Vec::new();
            for mut r in self.lane(k) {
                for &b in &borders {
                    if let Some(right) = cut_at(&mut r, b, frames) {
                        v.push(std::mem::replace(&mut r, right));
                        any = true;
                    }
                }
                v.push(r);
            }
            self.set_lane(k, v);
        }
        any
    }

    /// The Trim tool on take region `i` of lane `k`: its start (`left`) or end to `to`, kept
    /// off its neighbours on the lane; an audio take region can't start before its file.
    pub fn trim_take(&mut self, k: usize, i: usize, left: bool, to: u32, frames: Frames) -> bool {
        let mut v = self.lane(k);
        let Some(r) = v.get(i).cloned() else { return false };
        let end = r.start + r.length;
        if left {
            let lo = if i > 0 { v[i - 1].start + v[i - 1].length } else { 0 };
            let to = earliest_start(&r, to.clamp(lo, end - 1), frames);
            move_start(&mut v[i], to, frames);
        } else {
            let hi = v.get(i + 1).map_or(u32::MAX, |n| n.start);
            v[i].length = to.clamp(r.start + 1, hi) - r.start;
        }
        self.set_lane(k, v)
    }

    /// The Junction tool on the border after take region `i` of lane `k` (it meets the next
    /// one): the border moves to `to`, one region lengthening as the other shortens.
    pub fn junction(&mut self, k: usize, i: usize, to: u32, frames: Frames) -> bool {
        let mut v = self.lane(k);
        if i + 1 >= v.len() || v[i].start + v[i].length != v[i + 1].start {
            return false;
        }
        let (a, b) = (v[i].start, v[i + 1].start + v[i + 1].length);
        let to = earliest_start(&v[i + 1], to.clamp(a + 1, b - 1), frames);
        v[i].length = to - a;
        move_start(&mut v[i + 1], to, frames);
        self.set_lane(k, v)
    }

    /// Take region `i` of lane `k` dragged by `d` ticks to `dest`. It lands as No Overlap
    /// (what it covers is cut out of the regions there), a lane left empty goes, and on the
    /// folder it makes a new lane where it overlaps the active take, else joins that take's
    /// lane. The lane it ends on.
    pub fn move_take(&mut self, k: usize, i: usize, d: i64, dest: Drop, frames: Frames) -> Option<usize> {
        let mut v = self.lane(k);
        if i >= v.len() {
            return None;
        }
        let mut r = v.remove(i);
        let mv = |x: u32| (x as i64 + d).max(0) as u32;
        r.start = mv(r.start);
        for n in &mut r.notes {
            n.pos = mv(n.pos);
        }
        let (a, b) = (r.start, r.start + r.length);
        let active_lane = match self.active {
            Active::Take(t) => Some(t),
            Active::Comp(_) => self.pieces().iter().find(|s| s.start < b && s.end > a).or(self.pieces().first()).map(|s| s.take),
        };
        let mut dest = match dest {
            Drop::Lane(j) if j < self.takes.len() => j,
            Drop::Lane(_) => k,
            Drop::Folder => match active_lane {
                Some(t) if !self.lane(t).iter().any(|o| o.start < b && o.start + o.length > a) && t != k => t,
                _ => usize::MAX,
            },
        };
        // (the source lane first: it may go)
        if dest == k {
            v = carve(v, a, b, frames);
            v.push(r);
            self.set_lane(k, v);
            self.grow();
            return Some(k);
        }
        if !self.set_lane(k, v) {
            self.remove_lane(k);
            if dest != usize::MAX && dest > k {
                dest -= 1;
            }
        }
        if dest == usize::MAX {
            let n = self.takes.len() + 1;
            let mut r = r;
            r.name = format!("Take {}", self.takes.iter().filter_map(|t| t.name.strip_prefix("Take ")?.parse::<usize>().ok()).max().unwrap_or(n - 1) + 1);
            self.takes.push(r);
            self.grow();
            return Some(self.takes.len() - 1);
        }
        let mut w = carve(self.lane(dest), a, b, frames);
        w.push(r);
        self.set_lane(dest, w);
        self.grow();
        Some(dest)
    }

    /// The folder holds all its take regions.
    fn grow(&mut self) {
        let all: Vec<(u32, u32)> = self.takes.iter().chain(self.more.iter().map(|m| &m.1)).map(|r| (r.start, r.start + r.length)).collect();
        let (Some(a), Some(b)) = (all.iter().map(|x| x.0).min(), all.iter().map(|x| x.1).max()) else { return };
        let end = self.end().max(b);
        self.start = self.start.min(a);
        self.length = end - self.start;
    }
}

/// The earliest start at or after `to` an audio region can have (its file begins
/// `audio_offset` frames before its start); MIDI: `to`.
fn earliest_start(r: &Region, to: u32, frames: Frames) -> u32 {
    if r.audio.is_none() || to >= r.start || frames(to, r.start) <= r.props.audio_offset {
        return to;
    }
    let (mut lo, mut hi) = (to, r.start);
    while lo + 1 < hi {
        let m = lo + (hi - lo) / 2;
        if frames(m, r.start) <= r.props.audio_offset { hi = m } else { lo = m }
    }
    hi
}

/// A region's start moved to `to`, its end kept (audio: the file offset follows).
fn move_start(r: &mut Region, to: u32, frames: Frames) {
    let end = r.start + r.length;
    if r.audio.is_some() {
        if to > r.start {
            r.props.audio_offset += frames(r.start, to);
        } else {
            r.props.audio_offset = r.props.audio_offset.saturating_sub(frames(to, r.start));
        }
    }
    r.start = to;
    r.length = end - to;
}

/// [a, b) cut out of the regions (No Overlap).
fn carve(v: Vec<Region>, a: u32, b: u32, frames: Frames) -> Vec<Region> {
    let mut out = Vec::new();
    for mut r in v {
        let e = r.start + r.length;
        if e <= a || r.start >= b {
            out.push(r);
            continue;
        }
        if r.start < a {
            let mut left = r.clone();
            left.length = a - left.start;
            left.notes.retain(|n| n.pos < a);
            out.push(left);
        }
        if e > b {
            if r.start < b {
                move_start(&mut r, b, frames);
                r.notes.retain(|n| n.pos >= b);
            }
            out.push(r);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// saved as text

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn region_lines(out: &mut String, lane: usize, r: &Region) {
    let (file, secs) = r.audio.as_ref().map_or((String::new(), 0.0), |a| (a.file.to_string_lossy().into_owned(), a.seconds));
    out.push_str(&format!("R\t{lane}\t{}\t{}\t{}\t{}\t{secs}\t{}\t{}\n", r.start, r.length, r.muted as u8, r.props.audio_offset, clean(&r.name), clean(&file)));
    if !r.notes.is_empty() {
        let n: Vec<String> = r.notes.iter().map(|n| format!("{}:{}:{}:{}:{}:{}", n.channel, n.pitch, n.velocity, n.pos, n.len, n.muted as u8)).collect();
        out.push_str(&format!("N\t{}\n", n.join(" ")));
    }
}

/// The folders as text (one record per line).
pub fn to_text(folders: &[TakeFolder]) -> String {
    let mut out = String::new();
    for f in folders {
        let act = match f.active {
            Active::Take(k) => format!("T{k}"),
            Active::Comp(c) => format!("C{c}"),
        };
        out.push_str(&format!("F\t{}\t{}\t{}\t{act}\t{}\t{}\n", f.track, f.start, f.length, f.expanded as u8, clean(&f.name)));
        for (k, t) in f.takes.iter().enumerate() {
            region_lines(&mut out, k, t);
        }
        for (k, r) in &f.more {
            region_lines(&mut out, *k, r);
        }
        for c in &f.comps {
            let s: Vec<String> = c.sections.iter().map(|s| format!("{}:{}:{}", s.start, s.end, s.take)).collect();
            out.push_str(&format!("C\t{}\t{}\n", clean(&c.name), s.join(" ")));
        }
    }
    out
}

/// Folders read back from `to_text` (bad lines skipped).
pub fn from_text(text: &str) -> Vec<TakeFolder> {
    let mut out: Vec<TakeFolder> = Vec::new();
    // (the lane of the last region, to put its notes on)
    let mut last: Option<(usize, bool)> = None;
    for line in text.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        match c.first().copied() {
            Some("F") if c.len() >= 7 => {
                let num = |i: usize| c[i].parse::<u32>().unwrap_or(0);
                let active = match (c[4].get(..1), c[4].get(1..).and_then(|x| x.parse().ok())) {
                    (Some("C"), Some(n)) => Active::Comp(n),
                    (_, Some(n)) => Active::Take(n),
                    _ => Active::Take(0),
                };
                out.push(TakeFolder { track: c[1].parse().unwrap_or(0), name: c[6].to_string(), start: num(2), length: num(3), takes: Vec::new(), comps: Vec::new(), active, expanded: c[5] == "1", more: Vec::new() });
                last = None;
            }
            Some("R") if c.len() >= 9 => {
                let Some(f) = out.last_mut() else { continue };
                let lane: usize = c[1].parse().unwrap_or(0);
                let mut r = Region { name: c[7].to_string(), start: c[2].parse().unwrap_or(0), length: c[3].parse().unwrap_or(1), notes: Vec::new(), audio: None, muted: c[4] == "1", source: None, origin: None, props: Default::default(), ext: Default::default() };
                r.props.audio_offset = c[5].parse().unwrap_or(0);
                if !c[8].is_empty() {
                    r.audio = Some(AudioRef { file: c[8].into(), seconds: c[6].parse().unwrap_or(0.0) });
                }
                if lane == f.takes.len() {
                    f.takes.push(r);
                    last = Some((lane, true));
                } else if lane < f.takes.len() {
                    f.more.push((lane, r));
                    last = Some((f.more.len() - 1, false));
                }
            }
            Some("N") if c.len() >= 2 => {
                let (Some(f), Some((i, main))) = (out.last_mut(), last) else { continue };
                let notes = c[1].split(' ').filter_map(|n| {
                    let v: Vec<u32> = n.split(':').filter_map(|x| x.parse().ok()).collect();
                    (v.len() == 6).then(|| crate::events::Note { channel: v[0] as u8, pitch: v[1] as u8, velocity: v[2] as u8, pos: v[3], len: v[4], muted: v[5] == 1 })
                });
                let r = if main { f.takes.get_mut(i) } else { f.more.get_mut(i).map(|m| &mut m.1) };
                if let Some(r) = r {
                    r.notes = notes.collect();
                }
            }
            Some("C") if c.len() >= 3 => {
                let Some(f) = out.last_mut() else { continue };
                let sections = c[2].split(' ').filter_map(|s| {
                    let v: Vec<u32> = s.split(':').filter_map(|x| x.parse().ok()).collect();
                    (v.len() == 3).then(|| Section { start: v[0], end: v[1], take: v[2] as usize })
                }).collect();
                f.comps.push(Comp { name: c[1].to_string(), sections });
            }
            _ => {}
        }
    }
    out.retain(|f| !f.takes.is_empty());
    for f in &mut out {
        let n = f.takes.len();
        f.more.retain(|m| m.0 < n);
        for c in &mut f.comps {
            c.sections.retain(|s| s.take < n);
        }
        let ok = match f.active {
            Active::Take(k) => k < n,
            Active::Comp(c) => c < f.comps.len(),
        };
        if !ok {
            f.active = Active::Take(0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Note;

    fn audio(start: u32, length: u32) -> Region {
        Region { name: "Audio".into(), start, length, notes: Vec::new(), audio: Some(AudioRef { file: "/x/a.wav".into(), seconds: 10.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    // (1 tick = 10 frames)
    fn fr(a: u32, b: u32) -> u32 {
        (b - a) * 10
    }

    fn folder() -> TakeFolder {
        let mut f = TakeFolder::new(0, "Vox", audio(0, 3840));
        f.add_take(audio(0, 3840));
        f
    }

    #[test]
    fn scissors_split_a_take_region_on_its_lane() {
        let mut f = folder();
        assert!(f.cut_take(1, 1000, false, &fr));
        let v = f.lane(1);
        assert_eq!(v.iter().map(|r| (r.start, r.length, r.props.audio_offset)).collect::<Vec<_>>(), vec![(0, 1000, 0), (1000, 2840, 10_000)]);
        assert_eq!(v[1].name, "Take 2", "the parts keep the take's name");
        assert_eq!(f.lane(0).len(), 1, "the other takes stay whole");
        // what plays is the same
        assert_eq!(f.pieces().iter().map(|s| (s.start, s.end)).collect::<Vec<_>>(), vec![(0, 1000), (1000, 3840)]);
        assert_eq!(f.source(f.pieces()[1]).unwrap().props.audio_offset, 10_000);
        // Option: repeated cuts at the same interval
        let mut g = folder();
        assert!(g.cut_take(0, 1000, true, &fr));
        assert_eq!(g.lane(0).iter().map(|r| r.start).collect::<Vec<_>>(), vec![0, 1000, 2000, 3000]);
    }

    #[test]
    fn slice_at_comp_borders_and_swipes_over_parts() {
        let mut f = folder();
        f.swipe(0, 1000, 2000);
        assert!(f.slice_at_comp_borders(&fr));
        assert_eq!(f.lane(0).iter().map(|r| r.start).collect::<Vec<_>>(), vec![0, 1000, 2000]);
        assert_eq!(f.lane(1).iter().map(|r| r.start).collect::<Vec<_>>(), vec![0, 1000, 2000]);
        // a gap on a lane plays silence
        f.trim_take(0, 1, false, 1500, &fr);
        f.swipe(0, 0, 3840);
        assert_eq!(f.pieces().iter().map(|s| (s.start, s.end)).collect::<Vec<_>>(), vec![(0, 1000), (1000, 1500), (2000, 3840)]);
    }

    #[test]
    fn trim_and_junction_edits() {
        let mut f = folder();
        f.cut_take(1, 1000, false, &fr);
        // junction: the border moves, no gap
        assert!(f.junction(1, 0, 1500, &fr));
        let v = f.lane(1);
        assert_eq!((v[0].length, v[1].start, v[1].length, v[1].props.audio_offset), (1500, 1500, 2340, 15_000));
        assert!(f.junction(1, 0, 400, &fr));
        assert_eq!((f.lane(1)[0].length, f.lane(1)[1].start, f.lane(1)[1].props.audio_offset), (400, 400, 4000));
        // trim: the start can't go before the neighbour, nor an audio region before its file
        assert!(f.trim_take(1, 1, true, 100, &fr));
        assert_eq!(f.lane(1)[1].start, 400);
        f.trim_take(1, 0, false, 200, &fr);
        assert!(f.trim_take(1, 1, true, 100, &fr));
        assert_eq!((f.lane(1)[1].start, f.lane(1)[1].props.audio_offset), (200, 2000));
        assert!(f.trim_take(1, 1, true, 3000, &fr));
        assert_eq!(f.lane(1)[1].start, 3000);
        assert!(f.trim_take(0, 0, false, 2000, &fr));
        assert_eq!(f.lane(0)[0].length, 2000);
        assert!(!f.junction(0, 0, 10, &fr), "no border there");
    }

    #[test]
    fn drags_between_lanes_and_onto_the_folder() {
        let mut f = folder();
        f.cut_take(0, 1920, false, &fr);
        // within its lane, No Overlap: the left part is cut under it
        assert_eq!(f.move_take(0, 1, -920, Drop::Lane(0), &fr), Some(0));
        assert_eq!(f.lane(0).iter().map(|r| (r.start, r.length)).collect::<Vec<_>>(), vec![(0, 1000), (1000, 1920)]);
        // to another lane: moved; lane 0's last part to lane 1, then lane 0's first: it goes
        f.move_take(0, 1, 0, Drop::Lane(1), &fr);
        assert_eq!(f.lane(1).iter().map(|r| (r.start, r.length)).collect::<Vec<_>>(), vec![(0, 1000), (1000, 1920), (2920, 920)]);
        assert_eq!(f.move_take(0, 0, 0, Drop::Lane(1), &fr), Some(0), "lane 0 left empty went");
        assert_eq!(f.takes.len(), 1);
        assert_eq!(f.lane(0).len(), 3);
        // onto the folder where it overlaps the active take: a new lane
        let mut g = folder();
        g.select(Active::Take(1));
        g.cut_take(0, 1920, false, &fr);
        assert_eq!(g.move_take(0, 1, 0, Drop::Folder, &fr), Some(2));
        assert_eq!(g.takes[2].name, "Take 3");
        // not overlapping the active take: into its lane
        let mut h = TakeFolder::new(0, "Vox", audio(0, 1920));
        h.add_take(audio(1920, 1920));
        h.select(Active::Take(0));
        assert_eq!(h.move_take(1, 0, 0, Drop::Folder, &fr), Some(0));
        assert_eq!(h.takes.len(), 1);
        assert_eq!(h.lane(0).len(), 2);
    }

    #[test]
    fn folders_save_and_read_back() {
        let mut f = folder();
        f.cut_take(1, 1000, false, &fr);
        f.swipe(1, 1200, 2400);
        let mut m = TakeFolder::new(3, "Keys", Region { notes: vec![Note { channel: 1, pitch: 60, velocity: 90, pos: 10, len: 100, muted: false }], audio: None, ..audio(0, 960) });
        m.expanded = true;
        let text = to_text(&[f.clone(), m]);
        let back = from_text(&text);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].lane(1).iter().map(|r| (r.start, r.props.audio_offset)).collect::<Vec<_>>(), f.lane(1).iter().map(|r| (r.start, r.props.audio_offset)).collect::<Vec<_>>());
        assert_eq!(back[0].comps, f.comps);
        assert_eq!(back[0].active, f.active);
        assert_eq!(back[0].pieces(), f.pieces());
        assert_eq!((back[1].track, back[1].expanded, back[1].takes[0].notes.len()), (3, true, 1));
        assert!(back[1].is_midi());
    }
}
