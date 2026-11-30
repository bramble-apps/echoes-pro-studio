//! Several score symbols selected at once on the Score canvas, as Logic's: Shift-click adds a
//! symbol to the selection (or takes it out), Edit ▸ Select Similar Objects selects every symbol
//! of the selected one's kind on its staff, Delete removes them all, and Align Object Positions
//! with several selected sets them to the first one's vertical / horizontal positions.

use crate::app::App;
use crate::score;

pub const COMMANDS: &[&str] = &["Select Similar Objects"];

/// The selected symbols: the main one first, then the ones Shift-click added.
pub fn all(st: &score::State) -> Vec<(u64, usize)> {
    let mut v: Vec<(u64, usize)> = st.sel_symbol.into_iter().collect();
    v.extend(st.sel_more.iter().copied().filter(|x| Some(*x) != st.sel_symbol));
    v
}

pub fn is_selected(st: &score::State, s: (u64, usize)) -> bool {
    st.sel_symbol == Some(s) || st.sel_more.contains(&s)
}

/// A click on a symbol (Shift: adds it, or takes it out).
pub fn click(st: &mut score::State, s: (u64, usize), shift: bool) {
    if !shift {
        st.sel_symbol = Some(s);
        st.sel_more.clear();
        return;
    }
    if is_selected(st, s) {
        st.sel_more.retain(|x| *x != s);
        if st.sel_symbol == Some(s) {
            st.sel_symbol = st.sel_more.first().copied();
            if !st.sel_more.is_empty() {
                st.sel_more.remove(0);
            }
        }
    } else if st.sel_symbol.is_none() {
        st.sel_symbol = Some(s);
    } else {
        st.sel_more.push(s);
    }
}

/// A rubber band over symbols (Linear view's lyric objects): those become the selection
/// (Shift: added to it).
pub fn band(st: &mut score::State, hit: &[(u64, usize)], shift: bool) {
    if !shift {
        st.sel_symbol = None;
        st.sel_more.clear();
    }
    for &s in hit {
        if !is_selected(st, s) {
            click(st, s, true);
        }
    }
}

/// Removes symbols (by index on their tracks), highest index first; returns them.
pub fn delete(sc: &mut lg_core::score::Score, sel: &[(u64, usize)]) -> Vec<(u64, lg_core::score::Symbol)> {
    let mut v = sel.to_vec();
    v.sort_by(|a, b| b.cmp(a));
    v.dedup();
    let mut out = Vec::new();
    for (tid, i) in v {
        let ts = sc.track_mut(tid);
        if i < ts.symbols.len() {
            out.push((tid, ts.symbols.remove(i)));
        }
    }
    out
}

/// Align Object Positions on several selected symbols: each takes the first one's vertical
/// (mode 1), horizontal (2) or both (3) positions. Returns how many changed.
pub fn align(sc: &mut lg_core::score::Score, sel: &[(u64, usize)], mode: u8) -> usize {
    let Some(&(t0, i0)) = sel.first() else { return 0 };
    let Some(src) = sc.track(t0).and_then(|ts| ts.symbols.get(i0).cloned()) else { return 0 };
    let mut n = 0;
    for &(t, i) in &sel[1..] {
        if let Some(x) = sc.track_mut(t).symbols.get_mut(i) {
            if mode & 1 != 0 {
                x.dy = src.dy;
            }
            if mode & 2 != 0 {
                x.dx = src.dx;
            }
            n += 1;
        }
    }
    n
}

/// Select Similar Objects: every symbol of the selected one's kind on its track.
pub fn similar(sc: &lg_core::score::Score, s: (u64, usize)) -> Vec<(u64, usize)> {
    let Some(ts) = sc.track(s.0) else { return Vec::new() };
    let Some(k) = ts.symbols.get(s.1).map(|x| x.kind) else { return Vec::new() };
    ts.symbols.iter().enumerate().filter(|(_, x)| x.kind == k).map(|(i, _)| (s.0, i)).collect()
}

pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if name != "Select Similar Objects" {
        return false;
    }
    let st = score::state(ctx);
    let Some(s) = st.sel_symbol else { return false };
    let v = app.project.as_ref().map_or(Vec::new(), |p| similar(&p.score, s));
    score::with_state(ctx, |st| {
        st.sel_symbol = v.first().copied();
        st.sel_more = v.iter().skip(1).copied().collect();
    });
    true
}

/// Several selected: Delete removes them all (one undo step). True when it did.
pub fn delete_selected(app: &mut App, ctx: &egui::Context) -> bool {
    let st = score::state(ctx);
    let sel = all(&st);
    if sel.len() < 2 {
        return false;
    }
    app.checkpoint("Delete");
    let gone = app.project.as_mut().map_or(Vec::new(), |p| delete(&mut p.score, &sel));
    for (tid, s) in gone {
        crate::scoremeaning::deleted(app, tid, &s);
    }
    score::with_state(ctx, |st| {
        st.sel_symbol = None;
        st.sel_more.clear();
    });
    app.after_edit();
    true
}

/// Several selected: Align Object Positions aligns them to the first. True when it did.
pub fn align_selected(app: &mut App, ctx: &egui::Context, mode: u8) -> bool {
    let sel = all(&score::state(ctx));
    if sel.len() < 2 {
        return false;
    }
    app.checkpoint("Align Object Positions");
    if let Some(p) = app.project.as_mut() {
        align(&mut p.score, &sel, mode);
    }
    app.after_edit();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_selects_several_lyrics() {
        let mut st = score::State::default();
        band(&mut st, &[(7, 1), (7, 2), (7, 3)], false);
        assert_eq!(all(&st), vec![(7, 1), (7, 2), (7, 3)]);
        band(&mut st, &[(7, 5)], true);
        assert_eq!(all(&st).len(), 4);
        band(&mut st, &[(7, 5)], false);
        assert_eq!(all(&st), vec![(7, 5)]);
    }
    use lg_core::score::{Score, Symbol, SymbolKind};

    #[test]
    fn several_score_symbols() {
        let mut sc = Score::default();
        let ts = sc.track_mut(1);
        for (k, kind) in [SymbolKind::Lyric, SymbolKind::Dynamic, SymbolKind::Lyric, SymbolKind::Lyric].into_iter().enumerate() {
            ts.symbols.push(Symbol { tick: k as u32 * 480, kind, dy: k as i16 * 3, dx: k as i16, ..Default::default() });
        }
        let mut st = score::State::default();
        click(&mut st, (1, 0), false);
        click(&mut st, (1, 2), true);
        click(&mut st, (1, 3), true);
        assert_eq!(all(&st), vec![(1, 0), (1, 2), (1, 3)]);
        click(&mut st, (1, 2), true);
        assert_eq!(all(&st), vec![(1, 0), (1, 3)]);
        assert_eq!(similar(&sc, (1, 0)), vec![(1, 0), (1, 2), (1, 3)]);
        assert_eq!(align(&mut sc, &[(1, 0), (1, 2), (1, 3)], 1), 2);
        assert!(sc.track(1).unwrap().symbols.iter().filter(|s| s.kind == SymbolKind::Lyric).all(|s| s.dy == 0));
        assert_eq!(sc.track(1).unwrap().symbols[3].dx, 3, "vertical only");
        let gone = delete(&mut sc, &[(1, 0), (1, 3)]);
        assert_eq!(gone.len(), 2);
        assert_eq!(sc.track(1).unwrap().symbols.len(), 2);
    }
}
