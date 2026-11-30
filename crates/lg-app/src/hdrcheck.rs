//! LG_HDR_RECTS=/path.json (checks): the Tracks area writes, every frame, each track row's rect
//! and the rects of its header's controls (and of the text drawn in them), so a smoke check can
//! assert that no two controls overlap, that nothing passes the row and that no text is clipped.

use egui::Rect;
use std::cell::RefCell;
use std::sync::OnceLock;

thread_local! {
    static ROWS: RefCell<Vec<(usize, Rect)>> = const { RefCell::new(Vec::new()) };
    static WIDGETS: RefCell<Vec<(usize, String, Rect)>> = const { RefCell::new(Vec::new()) };
    static TEXTS: RefCell<Vec<(usize, String, Rect, Rect)>> = const { RefCell::new(Vec::new()) };
    static CUTS: RefCell<Vec<(usize, String)>> = const { RefCell::new(Vec::new()) };
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LG_HDR_RECTS").is_some())
}

/// A frame starts: forget the last one's rects.
pub fn begin() {
    if on() {
        ROWS.with(|r| r.borrow_mut().clear());
        WIDGETS.with(|r| r.borrow_mut().clear());
        TEXTS.with(|r| r.borrow_mut().clear());
        CUTS.with(|r| r.borrow_mut().clear());
    }
}

pub fn row(t: usize, r: Rect) {
    if on() {
        ROWS.with(|v| v.borrow_mut().push((t, r)));
    }
}

/// A control of track `t`'s header.
pub fn note(t: usize, name: &str, r: Rect) {
    if on() && r.width() > 0.0 {
        WIDGETS.with(|v| v.borrow_mut().push((t, name.to_string(), r)));
    }
}

/// Text drawn (`ink`) in a control's box.
pub fn note_text(t: usize, name: &str, ink: Rect, bx: Rect) {
    if on() {
        TEXTS.with(|v| v.borrow_mut().push((t, name.to_string(), ink, bx)));
    }
}

/// A control's text cut short with "…" (the smoke check fails on a cut parameter name).
pub fn cut(t: usize, name: &str) {
    if on() {
        CUTS.with(|v| v.borrow_mut().push((t, name.to_string())));
    }
}

/// The problems in one header: controls overlapping, a control outside its row, text wider than
/// its box. (Rects are in points; half a point of slack.)
pub fn problems(row: Rect, widgets: &[(String, Rect)], texts: &[(String, Rect, Rect)]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, (a, ra)) in widgets.iter().enumerate() {
        if !row.expand(0.5).contains_rect(*ra) {
            out.push(format!("{a} outside its row"));
        }
        for (b, rb) in &widgets[i + 1..] {
            if ra.shrink(0.5).intersects(rb.shrink(0.5)) {
                out.push(format!("{a} overlaps {b}"));
            }
        }
    }
    for (n, ink, bx) in texts {
        if ink.min.x < bx.min.x - 0.5 || ink.max.x > bx.max.x + 0.5 {
            out.push(format!("{n} text clipped"));
        }
    }
    out
}

/// A frame ends: write the rects (JSON) when LG_HDR_RECTS is set.
pub fn flush(show_automation: bool) {
    let Some(path) = std::env::var_os("LG_HDR_RECTS") else { return };
    let r4 = |r: &Rect| format!("[{:.2},{:.2},{:.2},{:.2}]", r.min.x, r.min.y, r.max.x, r.max.y);
    let rows = ROWS.with(|v| v.borrow().clone());
    let widgets = WIDGETS.with(|v| v.borrow().clone());
    let texts = TEXTS.with(|v| v.borrow().clone());
    let mut s = format!("{{\"automation\":{show_automation},\"rows\":[");
    s += &rows.iter().map(|(t, r)| format!("[{t},{}]", r4(r))).collect::<Vec<_>>().join(",");
    s += "],\"widgets\":[";
    s += &widgets.iter().map(|(t, n, r)| format!("[{t},\"{n}\",{}]", r4(r))).collect::<Vec<_>>().join(",");
    s += "],\"texts\":[";
    s += &texts.iter().map(|(t, n, a, b)| format!("[{t},\"{n}\",{},{}]", r4(a), r4(b))).collect::<Vec<_>>().join(",");
    s += "],\"cut\":[";
    s += &CUTS.with(|v| v.borrow().iter().map(|(t, n)| format!("[{t},\"{n}\"]")).collect::<Vec<_>>().join(","));
    s += "],\"problems\":[";
    let mut probs = Vec::new();
    for (t, r) in &rows {
        let w: Vec<(String, Rect)> = widgets.iter().filter(|x| x.0 == *t).map(|x| (x.1.clone(), x.2)).collect();
        let tx: Vec<(String, Rect, Rect)> = texts.iter().filter(|x| x.0 == *t).map(|x| (x.1.clone(), x.2, x.3)).collect();
        for p in problems(*r, &w, &tx) {
            probs.push(format!("\"track {t}: {p}\""));
        }
    }
    s += &probs.join(",");
    s += "]}\n";
    let _ = std::fs::write(path, s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Rect};

    #[test]
    fn finds_overlaps_clipping_and_strays() {
        let row = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 99.0));
        let a = Rect::from_min_max(pos2(10.0, 10.0), pos2(50.0, 30.0));
        let b = Rect::from_min_max(pos2(50.0, 10.0), pos2(90.0, 30.0));
        assert!(problems(row, &[("a".into(), a), ("b".into(), b)], &[]).is_empty(), "touching edges are fine");
        let c = Rect::from_min_max(pos2(40.0, 10.0), pos2(90.0, 30.0));
        assert_eq!(problems(row, &[("a".into(), a), ("c".into(), c)], &[]), vec!["a overlaps c".to_string()]);
        let d = Rect::from_min_max(pos2(280.0, 10.0), pos2(310.0, 30.0));
        assert_eq!(problems(row, &[("d".into(), d)], &[]), vec!["d outside its row".to_string()]);
        let ink = Rect::from_min_max(pos2(12.0, 12.0), pos2(60.0, 28.0));
        assert_eq!(problems(row, &[], &[("a".into(), ink, a)]), vec!["a text clipped".to_string()]);
    }
}
