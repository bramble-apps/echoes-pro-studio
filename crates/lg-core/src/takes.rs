//! Take folders (Logic's cycle and overlapping recordings): a range on a track holding several
//! takes of the same passage, one of them (or a comp of sections from several) playing.
//!
//! The folder plays its active take or comp: the app turns `pieces()` into the regions on the
//! track (audio: each piece a region on its take's file, offset into it; MIDI: the take's notes
//! in the piece's range). Comps are lists of sections in time order, each from one take; Quick
//! Swipe Comping (`swipe`) puts a take's range into the active comp, as dragging over a take
//! lane does in Logic.

use crate::project::Region;

/// The Scissors on a take folder: the folder and all its takes cut at `at` (song ticks), as
/// two folders on the same track. Each half keeps the takes that reach into it (whole: what lies
/// outside the half stays hidden, as trimmed audio does) and its comps' sections inside it; the
/// half plays what the folder played there. None when `at` isn't inside the folder.
pub fn split_folder(f: &TakeFolder, at: u32) -> Option<(TakeFolder, TakeFolder)> {
    if at <= f.start || at >= f.end() {
        return None;
    }
    let half = |a: u32, b: u32| -> TakeFolder {
        let keep: Vec<usize> = (0..f.takes.len()).filter(|&k| { let (s, e) = f.lane_span(k); s < b && e > a }).collect();
        let map = |k: usize| keep.iter().position(|&x| x == k);
        let comps = f
            .comps
            .iter()
            .map(|c| Comp {
                name: c.name.clone(),
                sections: c.sections.iter().filter_map(|s| {
                    let (x, y) = (s.start.max(a), s.end.min(b));
                    (y > x).then_some(())?;
                    Some(Section { start: x, end: y, take: map(s.take)? })
                }).collect(),
            })
            .collect();
        let active = match f.active {
            Active::Take(k) => Active::Take(map(k).unwrap_or(0)),
            Active::Comp(c) => Active::Comp(c),
        };
        let more = f.more.iter().filter_map(|(k, r)| Some((map(*k)?, r.clone()))).collect();
        TakeFolder { track: f.track, name: f.name.clone(), start: a, length: b - a, takes: keep.iter().map(|&k| f.takes[k].clone()).collect(), comps, active, expanded: f.expanded, more }
    };
    Some((half(f.start, at), half(at, f.end())))
}

/// One part of a comp: [start, end) in song ticks, from take `take`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub start: u32,
    pub end: u32,
    pub take: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comp {
    pub name: String,
    pub sections: Vec<Section>,
}

/// What the folder plays: one whole take, or a comp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    Take(usize),
    Comp(usize),
}

#[derive(Clone, Debug)]
pub struct TakeFolder {
    /// The track (index in the project) the folder is on.
    pub track: usize,
    pub name: String,
    pub start: u32,
    pub length: u32,
    /// The takes in recording order ("Take 1", "Take 2"…), each a whole region.
    pub takes: Vec<Region>,
    pub comps: Vec<Comp>,
    pub active: Active,
    /// Opened (the take lanes shown under the folder).
    pub expanded: bool,
    /// The take lanes' other take regions: (lane, region). Lane k holds `takes[k]` (its
    /// earliest region, which names the take) and these; the Scissors, Junction edits and drags
    /// between lanes make them (Logic's take regions).
    pub more: Vec<(usize, Region)>,
}

impl TakeFolder {
    /// A folder made of its first take.
    pub fn new(track: usize, name: &str, mut first: Region) -> TakeFolder {
        first.name = "Take 1".into();
        TakeFolder { track, name: name.to_string(), start: first.start, length: first.length, takes: vec![first], comps: Vec::new(), active: Active::Take(0), expanded: false, more: Vec::new() }
    }

    pub fn end(&self) -> u32 {
        self.start + self.length
    }

    /// MIDI takes (no audio file).
    pub fn is_midi(&self) -> bool {
        self.takes.iter().all(|t| t.audio.is_none())
    }

    pub fn overlaps(&self, start: u32, end: u32) -> bool {
        start < self.end() && end > self.start
    }

    /// A new take (the latest recording): the folder grows to hold it and plays it, as Logic.
    /// A take shorter than the folder (a punch) plays over what played before: a new comp of
    /// the two.
    pub fn add_take(&mut self, mut r: Region) -> usize {
        let before = self.pieces();
        let (a, b) = (r.start, r.start + r.length);
        let end = self.end().max(b);
        self.start = self.start.min(a);
        self.length = end - self.start;
        r.name = format!("Take {}", self.next_take_number());
        self.takes.push(r);
        let k = self.takes.len() - 1;
        let covered = before.iter().all(|s| s.start >= a && s.end <= b);
        if covered {
            self.active = Active::Take(k);
        } else {
            let sections = put(&before, Section { start: a, end: b, take: k });
            let name = self.next_comp_name();
            self.comps.push(Comp { name, sections });
            self.active = Active::Comp(self.comps.len() - 1);
        }
        k
    }

    fn next_take_number(&self) -> usize {
        self.takes.iter().filter_map(|t| t.name.strip_prefix("Take ")?.parse::<usize>().ok()).max().unwrap_or(0) + 1
    }

    /// The next comp name: Comp A, Comp B…
    fn next_comp_name(&self) -> String {
        for i in 0..26u8 {
            let n = format!("Comp {}", (b'A' + i) as char);
            if !self.comps.iter().any(|c| c.name == n) {
                return n;
            }
        }
        format!("Comp {}", self.comps.len() + 1)
    }

    /// The name of what plays (a take's or a comp's).
    pub fn active_name(&self) -> String {
        match self.active {
            Active::Take(k) => self.takes.get(k).map_or(String::new(), |t| t.name.clone()),
            Active::Comp(c) => self.comps.get(c).map_or(String::new(), |c| c.name.clone()),
        }
    }

    /// The sections that play now (a whole take is one section over its own range).
    pub fn active_sections(&self) -> Vec<Section> {
        match self.active {
            Active::Take(k) if k < self.takes.len() => { let (a, b) = self.lane_span(k); vec![Section { start: a, end: b, take: k }] }
            Active::Take(_) => Vec::new(),
            Active::Comp(c) => self.comps.get(c).map(|c| c.sections.clone()).unwrap_or_default(),
        }
    }

    /// What plays, as pieces of takes (section order), clipped to the folder and the takes.
    /// A section over a gap between a lane's take regions plays silence there.
    pub fn pieces(&self) -> Vec<Section> {
        let mut out = Vec::new();
        for s in self.active_sections() {
            for t in self.lane(s.take) {
                let a = s.start.max(t.start).max(self.start);
                let b = s.end.min(t.start + t.length).min(self.end());
                if b > a {
                    out.push(Section { start: a, end: b, take: s.take });
                }
            }
        }
        out
    }

    /// Lane `k`'s take regions in time order (`takes[k]` and those in `more`).
    pub fn lane(&self, k: usize) -> Vec<Region> {
        let mut v: Vec<Region> = self.takes.get(k).cloned().into_iter().chain(self.more.iter().filter(|m| m.0 == k).map(|m| m.1.clone())).collect();
        v.sort_by_key(|r| r.start);
        v
    }

    /// From lane `k`'s first take region's start to its last one's end.
    pub fn lane_span(&self, k: usize) -> (u32, u32) {
        let v = self.lane(k);
        (v.iter().map(|r| r.start).min().unwrap_or(0), v.iter().map(|r| r.start + r.length).max().unwrap_or(0))
    }

    /// The take region a piece plays from (the one of its lane holding its start).
    pub fn source(&self, s: Section) -> Option<Region> {
        let v = self.lane(s.take);
        v.iter().find(|r| r.start <= s.start && s.start < r.start + r.length).or(v.first()).cloned()
    }

    /// Lane `k`'s take regions replaced by `regs` (the earliest keeps the take's name, in
    /// `takes[k]`). False when `regs` is empty: the caller removes the lane.
    pub fn set_lane(&mut self, k: usize, mut regs: Vec<Region>) -> bool {
        regs.retain(|r| r.length > 0);
        regs.sort_by_key(|r| r.start);
        if regs.is_empty() || k >= self.takes.len() {
            return false;
        }
        let name = self.takes[k].name.clone();
        self.more.retain(|m| m.0 != k);
        let mut it = regs.into_iter();
        let mut first = it.next().unwrap();
        first.name = name.clone();
        self.takes[k] = first;
        for mut r in it {
            r.name = name.clone();
            self.more.push((k, r));
        }
        true
    }

    /// Take lane `k` goes, with its regions; the comps lose its sections (later lanes
    /// renumbered). False when no lane is left.
    pub fn remove_lane(&mut self, k: usize) -> bool {
        if k >= self.takes.len() {
            return !self.takes.is_empty();
        }
        self.takes.remove(k);
        self.more.retain(|m| m.0 != k);
        for m in &mut self.more {
            if m.0 > k {
                m.0 -= 1;
            }
        }
        for c in &mut self.comps {
            c.sections.retain(|s| s.take != k);
            for s in &mut c.sections {
                if s.take > k {
                    s.take -= 1;
                }
            }
        }
        self.comps.retain(|c| !c.sections.is_empty());
        if self.takes.is_empty() {
            return false;
        }
        self.active = match self.active {
            Active::Take(a) if a == k => Active::Take(k.min(self.takes.len() - 1)),
            Active::Take(a) if a > k => Active::Take(a - 1),
            Active::Comp(c) if c >= self.comps.len() => if self.comps.is_empty() { Active::Take(0) } else { Active::Comp(self.comps.len() - 1) },
            a => a,
        };
        true
    }

    /// Quick Swipe Comping: take `take` plays over [from, to). From a whole take a new comp
    /// begins (Logic: "Comp A"), made of that take, then the swipe goes into it.
    pub fn swipe(&mut self, take: usize, from: u32, to: u32) {
        if take >= self.takes.len() {
            return;
        }
        let (ls, le) = self.lane_span(take);
        let (a, b) = (from.min(to).max(ls), from.max(to).min(le));
        if b <= a {
            return;
        }
        let c = match self.active {
            Active::Comp(c) if c < self.comps.len() => c,
            _ => {
                let sections = self.active_sections();
                let name = self.next_comp_name();
                self.comps.push(Comp { name, sections });
                self.comps.len() - 1
            }
        };
        self.active = Active::Comp(c);
        let secs = &mut self.comps[c].sections;
        *secs = put(secs, Section { start: a, end: b, take });
    }

    /// Clicking a take: the whole take plays (Logic: the take becomes active).
    pub fn select(&mut self, a: Active) {
        let ok = match a {
            Active::Take(k) => k < self.takes.len(),
            Active::Comp(c) => c < self.comps.len(),
        };
        if ok {
            self.active = a;
        }
    }

    /// Create New Comp: a copy of what plays, as a new comp, playing.
    /// Packed from regions one after another: the comps made while adding them become one
    /// automatic comp (the last, holding every section), named Comp A.
    pub fn single_comp(&mut self) {
        if self.comps.len() > 1 {
            let mut last = self.comps.pop().unwrap_or(Comp { name: String::new(), sections: Vec::new() });
            last.name = "Comp A".into();
            self.comps = vec![last];
            self.active = Active::Comp(0);
        }
    }

    pub fn new_comp(&mut self) -> usize {
        let sections = self.active_sections();
        let name = self.next_comp_name();
        self.comps.push(Comp { name, sections });
        self.active = Active::Comp(self.comps.len() - 1);
        self.comps.len() - 1
    }

    /// Duplicate Comp: the active comp saved again as a new comp in the list, which plays (a
    /// whole take: as Create New Comp).
    pub fn duplicate_comp(&mut self) -> usize {
        self.new_comp()
    }

    /// Delete All Other Comps: only the active comp stays (Logic offers it with more than one
    /// comp and a comp active; otherwise nothing happens).
    pub fn delete_other_comps(&mut self) -> bool {
        let Active::Comp(c) = self.active else { return false };
        if self.comps.len() < 2 || c >= self.comps.len() {
            return false;
        }
        let keep = self.comps.swap_remove(c);
        self.comps = vec![keep];
        self.active = Active::Comp(0);
        true
    }

    /// Delete All Other Comps is available: more than one comp, one of them active.
    pub fn can_delete_other_comps(&self) -> bool {
        matches!(self.active, Active::Comp(c) if c < self.comps.len()) && self.comps.len() > 1
    }

    /// Takes then comps, the order Select Next / Previous Take or Comp goes through.
    fn order(&self) -> Vec<Active> {
        (0..self.takes.len()).map(Active::Take).chain((0..self.comps.len()).map(Active::Comp)).collect()
    }

    pub fn step(&mut self, forward: bool) {
        let o = self.order();
        if o.is_empty() {
            return;
        }
        let i = o.iter().position(|x| *x == self.active).unwrap_or(0);
        let n = o.len();
        self.active = o[if forward { (i + 1) % n } else { (i + n - 1) % n }];
    }

    pub fn rename_active(&mut self, name: &str) {
        match self.active {
            Active::Take(k) => {
                if let Some(t) = self.takes.get_mut(k) {
                    t.name = name.to_string();
                }
            }
            Active::Comp(c) => {
                if let Some(c) = self.comps.get_mut(c) {
                    c.name = name.to_string();
                }
            }
        }
    }

    /// Delete Take or Comp: what plays goes. A deleted take leaves every comp (its sections
    /// gone, later takes renumbered in them). False when no take is left (the folder goes).
    pub fn delete_active(&mut self) -> bool {
        match self.active {
            Active::Take(k) if k < self.takes.len() => {
                if !self.remove_lane(k) {
                    return false;
                }
                self.active = Active::Take(k.min(self.takes.len() - 1));
            }
            Active::Comp(c) if c < self.comps.len() => {
                self.comps.remove(c);
                self.active = if c > 0 { Active::Comp(c - 1) } else { Active::Take(self.takes.len().saturating_sub(1)) };
            }
            _ => {}
        }
        true
    }

    /// Duplicate Active MIDI Take: the take that plays (for a comp, its first section's) copied
    /// as the newest take.
    pub fn duplicate_take(&mut self) -> Option<usize> {
        let k = self.active_sections().first()?.take;
        let mut lane = self.lane(k).into_iter();
        let first = lane.next()?;
        let n = self.add_take(first);
        for r in lane {
            self.more.push((n, r));
        }
        Some(n)
    }

    /// Create New Empty MIDI Take: a take over the whole folder without notes.
    pub fn empty_take(&mut self) -> usize {
        let mut r = self.takes[0].clone();
        r.start = self.start;
        r.length = self.length;
        r.notes.clear();
        r.audio = None;
        self.add_take(r)
    }

    /// Trim to Active Comp Sections: the folder shrinks to what plays.
    pub fn trim_to_active(&mut self) {
        let p = self.pieces();
        if let (Some(a), Some(b)) = (p.iter().map(|s| s.start).min(), p.iter().map(|s| s.end).max()) {
            self.start = a;
            self.length = b - a;
        }
    }

    /// Moves the folder and everything in it by `d` ticks.
    pub fn shift(&mut self, d: i64) {
        let mv = |x: u32| (x as i64 + d).max(0) as u32;
        self.start = mv(self.start);
        for t in self.takes.iter_mut().chain(self.more.iter_mut().map(|m| &mut m.1)) {
            t.start = mv(t.start);
            for n in &mut t.notes {
                n.pos = mv(n.pos);
            }
        }
        for c in &mut self.comps {
            for s in &mut c.sections {
                s.start = mv(s.start);
                s.end = mv(s.end);
            }
        }
    }

    /// A MIDI piece as a region: the take's notes that start in it (cut to its end).
    pub fn midi_region(&self, s: Section, name: &str) -> Region {
        let t = &self.source(s).unwrap_or_else(|| self.takes[s.take].clone());
        let mut r = t.clone();
        r.name = name.to_string();
        r.start = s.start;
        r.length = s.end - s.start;
        r.source = None;
        r.origin = t.source.or(t.origin);
        r.notes = t.notes.iter().filter(|n| n.pos >= s.start && n.pos < s.end).map(|n| {
            let mut n = *n;
            n.len = n.len.min(s.end - n.pos).max(1);
            n
        }).collect();
        r
    }
}

/// `new` written over `secs`: what it covers is cut out of the others, adjacent sections of the
/// same take joined, in time order.
pub fn put(secs: &[Section], new: Section) -> Vec<Section> {
    let mut out = Vec::new();
    for s in secs {
        if s.end <= new.start || s.start >= new.end {
            out.push(*s);
            continue;
        }
        if s.start < new.start {
            out.push(Section { start: s.start, end: new.start, take: s.take });
        }
        if s.end > new.end {
            out.push(Section { start: new.end, end: s.end, take: s.take });
        }
    }
    out.push(new);
    out.sort_by_key(|s| s.start);
    let mut joined: Vec<Section> = Vec::new();
    for s in out.into_iter().filter(|s| s.end > s.start) {
        match joined.last_mut() {
            Some(l) if l.take == s.take && l.end == s.start => l.end = s.end,
            _ => joined.push(s),
        }
    }
    joined
}


/// Comp edits (Logic's "Edit comps"): the section of `secs` at tick `at`.
pub fn section_at(secs: &[Section], take: usize, at: u32) -> Option<usize> {
    secs.iter().position(|s| s.take == take && at >= s.start && at < s.end)
}

/// A section's edge dragged to `to`: its neighbour across that edge follows (no gap, no
/// overlap); `alone` (Shift): only this section changes, so it can only shorten, leaving
/// silence.
pub fn move_edge(secs: &[Section], k: usize, left: bool, to: u32, alone: bool) -> Vec<Section> {
    let mut v = secs.to_vec();
    let Some(s) = v.get(k).copied() else { return v };
    if left {
        let lo = if alone { s.start } else { v.iter().filter(|o| o.end <= s.start && o.take != usize::MAX).map(|o| o.start + 1).max().unwrap_or(0) };
        let to = to.clamp(lo, s.end - 1);
        // (the neighbour ending where this starts)
        if !alone {
            if let Some(n) = v.iter_mut().find(|o| o.end == s.start) {
                n.end = to.max(n.start + 1);
            } else if to < s.start {
                // (a gap before: extending eats into what plays there)
                v = put(&v, Section { start: to, end: s.start, take: s.take });
            }
        }
        if let Some(x) = v.iter_mut().find(|o| o.take == s.take && o.end == s.end) {
            x.start = to;
        }
    } else {
        let hi = if alone { s.end } else { v.iter().filter(|o| o.start >= s.end).map(|o| o.end - 1).min().unwrap_or(u32::MAX) };
        let to = to.clamp(s.start + 1, hi);
        if !alone {
            if let Some(n) = v.iter_mut().find(|o| o.start == s.end) {
                n.start = to.min(n.end - 1);
            } else if to > s.end {
                v = put(&v, Section { start: s.end, end: to, take: s.take });
            }
        }
        if let Some(x) = v.iter_mut().find(|o| o.take == s.take && o.start == s.start) {
            x.end = to;
        }
    }
    let v: Vec<Section> = v.into_iter().filter(|o| o.end > o.start).collect();
    put(&v, Section { start: 0, end: 0, take: usize::MAX }).into_iter().filter(|o| o.take != usize::MAX).collect()
}

/// A section moved by `d` ticks (dragging its middle): its neighbours lengthen or shorten to
/// meet it.
pub fn move_section(secs: &[Section], k: usize, d: i64) -> Vec<Section> {
    let Some(s) = secs.get(k).copied() else { return secs.to_vec() };
    let (a, b) = ((s.start as i64 + d).max(0) as u32, (s.end as i64 + d).max(1) as u32);
    let mut v: Vec<Section> = secs.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, o)| *o).collect();
    for o in &mut v {
        if o.end == s.start {
            o.end = a;
        }
        if o.start == s.end {
            o.start = b;
        }
    }
    let v: Vec<Section> = v.into_iter().filter(|o| o.end > o.start).collect();
    put(&v, Section { start: a, end: b, take: s.take })
}

/// Shift-click on a take selection: it leaves the comp (silence there).
pub fn remove_section(secs: &[Section], k: usize) -> Vec<Section> {
    secs.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, s)| *s).collect()
}

/// Shift-click on a take's header: with selections, the whole take leaves the comp; without,
/// it takes every part of [a, b) no other take plays.
pub fn header_shift_click(secs: &[Section], take: usize, a: u32, b: u32) -> Vec<Section> {
    if secs.iter().any(|s| s.take == take) {
        return secs.iter().filter(|s| s.take != take).copied().collect();
    }
    let mut v = secs.to_vec();
    let mut at = a;
    let mut sorted = secs.to_vec();
    sorted.sort_by_key(|s| s.start);
    for s in sorted.iter().chain(std::iter::once(&Section { start: b, end: b, take })) {
        if s.start > at && at < b {
            v.push(Section { start: at, end: s.start.min(b), take });
        }
        at = at.max(s.end);
    }
    v.sort_by_key(|s| s.start);
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn scissors_cut_a_folder_and_its_takes() {
        let r = |s: u32, l: u32| Region { name: String::new(), start: s, length: l, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        let mut f = TakeFolder::new(0, "F", r(0, 2000));
        f.add_take(r(0, 2000));
        f.add_take(r(1500, 500));
        f.comps.clear();
        f.comps.push(Comp { name: "Comp A".into(), sections: vec![Section { start: 0, end: 1200, take: 0 }, Section { start: 1200, end: 2000, take: 2 }] });
        f.active = Active::Comp(0);
        assert!(split_folder(&f, 0).is_none() && split_folder(&f, 2000).is_none());
        let (l, rt) = split_folder(&f, 1000).unwrap();
        assert_eq!((l.start, l.length, rt.start, rt.length), (0, 1000, 1000, 1000));
        assert_eq!(l.takes.len(), 2, "the third take starts after the cut");
        assert_eq!(rt.takes.len(), 3);
        assert_eq!(l.comps[0].sections, vec![Section { start: 0, end: 1000, take: 0 }]);
        assert_eq!(rt.comps[0].sections.len(), 2);
        assert_eq!(rt.pieces().iter().map(|s| (s.start, s.end)).collect::<Vec<_>>(), vec![(1000, 1200), (1500, 2000)]);
    }

    use super::*;

    fn sec(start: u32, end: u32, take: usize) -> Section {
        Section { start, end, take }
    }

    #[test]
    fn duplicate_comp_and_delete_all_other_comps() {
        let r = Region { name: "R".into(), start: 0, length: 960, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        let mut f = TakeFolder::new(0, "F", r);
        assert!(!f.can_delete_other_comps());
        f.new_comp();
        assert!(!f.can_delete_other_comps());
        let c = f.duplicate_comp();
        assert_eq!((c, f.comps.len(), f.active), (1, 2, Active::Comp(1)));
        assert_eq!(f.comps[0].sections, f.comps[1].sections);
        assert!(f.can_delete_other_comps());
        let keep = f.comps[1].name.clone();
        assert!(f.delete_other_comps());
        assert_eq!(f.comps.len(), 1);
        assert_eq!(f.comps[0].name, keep);
        assert_eq!(f.active, Active::Comp(0));
    }

    #[test]
    fn comp_edges_move_with_their_neighbours_or_alone() {
        let v = vec![sec(0, 100, 0), sec(100, 200, 1), sec(200, 300, 2)];
        // the middle one's right edge out: the next one shortens
        assert_eq!(move_edge(&v, 1, false, 250, false), vec![sec(0, 100, 0), sec(100, 250, 1), sec(250, 300, 2)]);
        // in: the next one extends (no gap)
        assert_eq!(move_edge(&v, 1, false, 150, false), vec![sec(0, 100, 0), sec(100, 150, 1), sec(150, 300, 2)]);
        // Shift: only it shortens, a gap
        assert_eq!(move_edge(&v, 1, false, 150, true), vec![sec(0, 100, 0), sec(100, 150, 1), sec(200, 300, 2)]);
        assert_eq!(move_edge(&v, 1, true, 50, true), vec![sec(0, 100, 0), sec(100, 200, 1), sec(200, 300, 2)]);
        // the middle moved: both neighbours meet it
        assert_eq!(move_section(&v, 1, 30), vec![sec(0, 130, 0), sec(130, 230, 1), sec(230, 300, 2)]);
        assert_eq!(remove_section(&v, 1), vec![sec(0, 100, 0), sec(200, 300, 2)]);
    }

    #[test]
    fn header_shift_clicks_remove_or_fill() {
        let v = vec![sec(0, 100, 0), sec(200, 300, 2)];
        assert_eq!(header_shift_click(&v, 0, 0, 300), vec![sec(200, 300, 2)]);
        assert_eq!(header_shift_click(&v, 1, 0, 400), vec![sec(0, 100, 0), sec(100, 200, 1), sec(200, 300, 2), sec(300, 400, 1)]);
    }
    use crate::events::Note;

    fn region(start: u32, length: u32) -> Region {
        Region { name: "Audio".into(), start, length, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    fn folder(n: usize) -> TakeFolder {
        let mut f = TakeFolder::new(0, "Audio", region(0, 3840));
        for _ in 1..n {
            f.add_take(region(0, 3840));
        }
        f
    }

    #[test]
    fn takes_are_numbered_and_the_newest_plays() {
        let mut f = folder(1);
        assert_eq!(f.takes[0].name, "Take 1");
        let k = f.add_take(region(0, 3840));
        assert_eq!(f.takes[k].name, "Take 2");
        assert_eq!(f.active, Active::Take(1));
        assert_eq!(f.active_name(), "Take 2");
        // a later, partly overlapping take: the folder grows; it plays over the take before
        f.add_take(region(1920, 3840));
        assert_eq!((f.start, f.end()), (0, 5760));
        assert_eq!(f.active_name(), "Comp A");
        assert_eq!(f.pieces(), vec![Section { start: 0, end: 1920, take: 1 }, Section { start: 1920, end: 5760, take: 2 }]);
    }

    #[test]
    fn a_swipe_makes_comp_a_from_the_take_that_played() {
        let mut f = folder(3);
        // Take 3 plays; swipe Take 1 over beat 2
        f.swipe(0, 960, 1920);
        assert_eq!(f.active, Active::Comp(0));
        assert_eq!(f.comps[0].name, "Comp A");
        assert_eq!(f.comps[0].sections, vec![Section { start: 0, end: 960, take: 2 }, Section { start: 960, end: 1920, take: 0 }, Section { start: 1920, end: 3840, take: 2 }]);
        // a second swipe into the same comp, joining with Take 1's section
        f.swipe(0, 1920, 2880);
        assert_eq!(f.comps.len(), 1);
        assert_eq!(f.comps[0].sections, vec![Section { start: 0, end: 960, take: 2 }, Section { start: 960, end: 2880, take: 0 }, Section { start: 2880, end: 3840, take: 2 }]);
        // swiping back the whole range: one section
        f.swipe(2, 0, 3840);
        assert_eq!(f.comps[0].sections, vec![Section { start: 0, end: 3840, take: 2 }]);
    }

    #[test]
    fn swipes_stay_inside_the_take() {
        let mut f = folder(1);
        f.add_take(region(1920, 960));
        f.select(Active::Take(0));
        f.swipe(1, 0, 3840);
        assert_eq!(f.pieces(), vec![Section { start: 0, end: 1920, take: 0 }, Section { start: 1920, end: 2880, take: 1 }, Section { start: 2880, end: 3840, take: 0 }]);
    }

    #[test]
    fn deleting_a_take_fixes_the_comps() {
        let mut f = folder(3);
        f.swipe(0, 0, 960);
        f.swipe(1, 960, 1920);
        f.select(Active::Take(0));
        assert!(f.delete_active());
        assert_eq!(f.takes.len(), 2);
        assert_eq!(f.comps[0].sections, vec![Section { start: 960, end: 1920, take: 0 }, Section { start: 1920, end: 3840, take: 1 }]);
        f.select(Active::Comp(0));
        assert!(f.delete_active());
        assert!(f.comps.is_empty());
        assert_eq!(f.active, Active::Take(1));
        f.select(Active::Take(0));
        assert!(f.delete_active());
        assert!(!f.delete_active());
    }

    #[test]
    fn next_and_previous_go_through_takes_then_comps() {
        let mut f = folder(2);
        f.new_comp();
        assert_eq!(f.active, Active::Comp(0));
        f.step(true);
        assert_eq!(f.active, Active::Take(0));
        f.step(false);
        assert_eq!(f.active, Active::Comp(0));
        f.step(false);
        assert_eq!(f.active, Active::Take(1));
    }

    #[test]
    fn midi_pieces_keep_their_notes() {
        let mut r = region(0, 3840);
        r.notes = vec![Note { channel: 0, pitch: 60, velocity: 100, pos: 0, len: 960, muted: false }, Note { channel: 0, pitch: 62, velocity: 100, pos: 1920, len: 2000, muted: false }];
        let f = TakeFolder::new(0, "Keys", r);
        let x = f.midi_region(Section { start: 1920, end: 3000, take: 0 }, "Take 1");
        assert_eq!(x.notes.len(), 1);
        assert_eq!(x.notes[0].len, 1080);
        assert_eq!((x.start, x.length), (1920, 1080));
    }

    #[test]
    fn shift_and_trim() {
        let mut f = folder(2);
        f.swipe(0, 960, 1920);
        f.comps[0].sections = vec![Section { start: 960, end: 1920, take: 0 }];
        f.trim_to_active();
        assert_eq!((f.start, f.length), (960, 960));
        f.shift(3840);
        assert_eq!(f.start, 4800);
        assert_eq!(f.takes[0].start, 3840);
        assert_eq!(f.comps[0].sections[0].start, 4800);
    }
}
