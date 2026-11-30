//! Per-view page layout of the Score: manual line / page breaks and the local staff margins
//! (set with the Layout tool). Logic keeps them per score set and per extracted part, so each
//! view has its own; "All Instruments" keeps the original `Score::breaks`.

use crate::score::{Break, Score};
use std::collections::BTreeMap;

/// Which view's layout is being read or edited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutKey {
    /// All Instruments (or any unsaved selection of several instruments).
    #[default]
    All,
    /// A saved score set (index into `Score::sets`).
    Set(usize),
    /// One extracted part (its track's id).
    Part(u64),
}

/// A view's own breaks and local margins. A margin is keyed by the bar its system starts with:
/// (left, right) offsets in staff spaces from the page margins (0 = aligned with them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetLayout {
    pub breaks: BTreeMap<u32, Break>,
    pub margins: BTreeMap<u32, (f32, f32)>,
}

static EMPTY_BREAKS: BTreeMap<u32, Break> = BTreeMap::new();
static EMPTY_MARGINS: BTreeMap<u32, (f32, f32)> = BTreeMap::new();

fn scope(k: LayoutKey, index_of: &dyn Fn(u64) -> Option<usize>) -> Option<String> {
    Some(match k {
        LayoutKey::All => "a".to_string(),
        LayoutKey::Set(i) => format!("s{i}"),
        LayoutKey::Part(t) => format!("p{}", index_of(t)?),
    })
}

impl Score {
    /// The breaks of the view being shown (`active_layout`).
    pub fn breaks_view(&self) -> &BTreeMap<u32, Break> {
        match self.active_layout {
            LayoutKey::Set(i) if i < self.sets.len() => &self.sets[i].layout.breaks,
            LayoutKey::Part(t) if self.part_layouts.contains_key(&t) => &self.part_layouts[&t].breaks,
            LayoutKey::Part(_) => &EMPTY_BREAKS,
            _ => &self.breaks,
        }
    }
    pub fn breaks_edit(&mut self) -> &mut BTreeMap<u32, Break> {
        match self.active_layout {
            LayoutKey::Set(i) if i < self.sets.len() => &mut self.sets[i].layout.breaks,
            LayoutKey::Part(t) => &mut self.part_layouts.entry(t).or_default().breaks,
            _ => &mut self.breaks,
        }
    }
    /// The local margins of the view being shown.
    pub fn margins_view(&self) -> &BTreeMap<u32, (f32, f32)> {
        match self.active_layout {
            LayoutKey::Set(i) if i < self.sets.len() => &self.sets[i].layout.margins,
            LayoutKey::Part(t) if self.part_layouts.contains_key(&t) => &self.part_layouts[&t].margins,
            LayoutKey::Part(_) => &EMPTY_MARGINS,
            _ => &self.margins,
        }
    }
    pub fn margins_edit(&mut self) -> &mut BTreeMap<u32, (f32, f32)> {
        match self.active_layout {
            LayoutKey::Set(i) if i < self.sets.len() => &mut self.sets[i].layout.margins,
            LayoutKey::Part(t) => &mut self.part_layouts.entry(t).or_default().margins,
            _ => &mut self.margins,
        }
    }

    /// The layouts as lines of the score text: tracks by their index.
    pub fn layout_lines(&self, index_of: &dyn Fn(u64) -> Option<usize>) -> String {
        let mut out = String::new();
        let mut put = |k: LayoutKey, l: &SetLayout| {
            let Some(sc) = scope(k, index_of) else { return };
            for (bar, b) in &l.breaks {
                if k != LayoutKey::All {
                    out += &format!("slbrk\t{sc}\t{bar}\t{}\n", b.name());
                }
            }
            for (bar, (a, z)) in &l.margins {
                out += &format!("slmar\t{sc}\t{bar}\t{a}\t{z}\n");
            }
        };
        put(LayoutKey::All, &SetLayout { breaks: BTreeMap::new(), margins: self.margins.clone() });
        for (i, s) in self.sets.iter().enumerate() {
            put(LayoutKey::Set(i), &s.layout);
        }
        for (t, l) in &self.part_layouts {
            put(LayoutKey::Part(*t), l);
        }
        out
    }

    /// One `layout_lines` line (false when it isn't one).
    pub fn read_layout_line(&mut self, w: &[&str], id_of: &dyn Fn(usize) -> Option<u64>) -> bool {
        let (is_brk, n) = match w.first().copied() {
            Some("slbrk") => (true, 4),
            Some("slmar") => (false, 5),
            _ => return false,
        };
        if w.len() < n {
            return true;
        }
        let key = match w[1].split_at(1) {
            ("a", _) => LayoutKey::All,
            ("s", i) => match i.parse::<usize>() {
                Ok(i) if i < self.sets.len() => LayoutKey::Set(i),
                _ => return true,
            },
            ("p", i) => match i.parse::<usize>().ok().and_then(id_of) {
                Some(t) => LayoutKey::Part(t),
                None => return true,
            },
            _ => return true,
        };
        let bar: u32 = w[2].parse().unwrap_or(0);
        let saved = std::mem::replace(&mut self.active_layout, key);
        if is_brk {
            if let Some(b) = Break::from_name(w[3]) {
                self.breaks_edit().insert(bar, b);
            }
        } else {
            let f = |s: &str| s.parse::<f32>().unwrap_or(0.0);
            self.margins_edit().insert(bar, (f(w[3]), f(w[4])));
        }
        self.active_layout = saved;
        true
    }
}

/// What the Layout tool does to a view's line breaks when a bar is dragged. `starts` are the
/// first bars of the shown systems (ascending, absolute bar numbers); `li` is the system the
/// bar is in. Dragging a bar down starts a new system with it (`bar` must not be its system's
/// first bar); dragging a system's first bar up (`bar == starts[li]`, `li > 0`) keeps it on the
/// system before (a No Line Break). Without `keep_later` the manual line breaks below are
/// deleted so the rest reflows; with it (Option) every later system keeps its first bar.
pub fn move_bar(breaks: &mut BTreeMap<u32, Break>, starts: &[u32], li: usize, bar: u32, down: bool, keep_later: bool) -> bool {
    let Some(&s0) = starts.get(li) else { return false };
    let manual = |k: &Break| matches!(k, Break::Line | Break::NoLine);
    if down {
        if bar <= s0 {
            return false;
        }
        if !keep_later {
            breaks.retain(|b, k| *b <= bar || !manual(k));
        } else {
            // the system after takes the bar in: its old start is no longer a line start
            if let Some(&n) = starts.get(li + 1) {
                if breaks.get(&n) == Some(&Break::Line) {
                    breaks.remove(&n);
                }
            }
            for &s in starts.iter().skip(li + 2) {
                breaks.entry(s).and_modify(|k| if manual(k) { *k = Break::Line }).or_insert(Break::Line);
            }
        }
        breaks.insert(bar, Break::Line);
        true
    } else {
        if bar != s0 || li == 0 {
            return false;
        }
        if !keep_later {
            breaks.retain(|b, k| *b <= bar || !manual(k));
        } else {
            let next = starts.get(li + 1).copied();
            if next.map_or(true, |n| bar + 1 < n) {
                breaks.entry(bar + 1).and_modify(|k| if manual(k) { *k = Break::Line }).or_insert(Break::Line);
            }
            for &s in starts.iter().skip(li + 1) {
                breaks.entry(s).and_modify(|k| if manual(k) { *k = Break::Line }).or_insert(Break::Line);
            }
        }
        breaks.insert(bar, Break::NoLine);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::ScoreSet;

    #[test]
    fn breaks_are_kept_per_score_set_and_part() {
        let mut s = Score::default();
        s.sets.push(ScoreSet::new("Winds", &[5]));
        s.breaks.insert(3, Break::Line);
        s.active_layout = LayoutKey::Set(0);
        assert!(s.breaks_view().is_empty());
        s.breaks_edit().insert(7, Break::Page);
        s.margins_edit().insert(7, (1.5, -0.5));
        s.active_layout = LayoutKey::Part(5);
        s.breaks_edit().insert(9, Break::Line);
        s.active_layout = LayoutKey::All;
        assert_eq!(s.breaks_view().len(), 1);
        assert!(s.margins_view().is_empty());
        let t = s.to_text(|id| (id == 5).then_some(0));
        let mut b = Score::default();
        assert!(b.apply_text(&t, |i| (i == 0).then_some(5)));
        assert_eq!(b.breaks.get(&3), Some(&Break::Line));
        assert_eq!(b.sets[0].layout.breaks.get(&7), Some(&Break::Page));
        assert_eq!(b.sets[0].layout.margins.get(&7), Some(&(1.5, -0.5)));
        assert_eq!(b.part_layouts[&5].breaks.get(&9), Some(&Break::Line));
    }

    #[test]
    fn moving_bars_between_systems() {
        // systems start at bars 0, 4, 8
        let starts = [0, 4, 8];
        let mut b = BTreeMap::from([(4, Break::Line), (8, Break::Line), (12, Break::Page)]);
        // bar 3 down: a line break there; the later manual line breaks go, the page break stays
        assert!(move_bar(&mut b, &starts, 0, 3, true, false));
        assert_eq!(b, BTreeMap::from([(3, Break::Line), (12, Break::Page)]));
        // with Option: the later systems keep their first bars
        let mut b = BTreeMap::from([(4, Break::Line), (8, Break::Line)]);
        assert!(move_bar(&mut b, &starts, 0, 3, true, true));
        assert_eq!(b, BTreeMap::from([(3, Break::Line), (8, Break::Line)]));
        // a system's first bar can't be dragged down, only a later one up
        assert!(!move_bar(&mut b, &starts, 1, 4, true, false));
        assert!(!move_bar(&mut b, &starts, 1, 5, false, false));
        // bar 4 up: it stays on the system before
        let mut b = BTreeMap::from([(4, Break::Line), (8, Break::Line)]);
        assert!(move_bar(&mut b, &starts, 1, 4, false, false));
        assert_eq!(b, BTreeMap::from([(4, Break::NoLine)]));
        let mut b = BTreeMap::from([(4, Break::Line), (8, Break::Line)]);
        assert!(move_bar(&mut b, &starts, 1, 4, false, true));
        assert_eq!(b, BTreeMap::from([(4, Break::NoLine), (5, Break::Line), (8, Break::Line)]));
        // the first system has nothing before it
        assert!(!move_bar(&mut b, &starts, 0, 0, false, false));
    }
}
