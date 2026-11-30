//! Pedalboard's drags: a pedal in the Pedal area dragged left or right takes a new place, dragged
//! down out of the area is removed; a pedal dragged from the Pedal Browser into the area is
//! inserted left, right or between the pedals, or replaces the pedal it is dropped on.

use egui::{Pos2, Rect};

/// Where a drag ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    None,
    /// Insert before the pedal at this position of the chain (the chain's length: at the end).
    Insert(usize),
    /// Replace the pedal at this position.
    Replace(usize),
    /// Move the dragged pedal to this position.
    Move(usize),
    Remove,
}

/// How many of the pedals come before the pointer (reading order: earlier rows, then left of
/// it in its row).
fn before(pt: Pos2, rects: &[Rect]) -> usize {
    rects.iter().filter(|r| r.max.y <= pt.y || (r.min.y <= pt.y && r.center().x < pt.x)).count()
}

/// A Browser pedal dropped at `pt`: the middle of a pedal replaces it, its left or right
/// quarter inserts next to it, empty space of the area inserts at the pointer's place.
pub fn from_browser(pt: Pos2, area: Rect, rects: &[Rect]) -> Drop {
    if !area.contains(pt) {
        return Drop::None;
    }
    for (i, r) in rects.iter().enumerate() {
        if r.contains(pt) {
            let q = r.width() / 4.0;
            return if pt.x < r.min.x + q {
                Drop::Insert(i)
            } else if pt.x > r.max.x - q {
                Drop::Insert(i + 1)
            } else {
                Drop::Replace(i)
            };
        }
    }
    Drop::Insert(before(pt, rects))
}

/// The pedal `from` of the area dropped at `pt`: well below the pedals removes it, else it takes
/// the place of the pedal under (or nearest) the pointer.
pub fn within_area(pt: Pos2, rects: &[Rect], from: usize) -> Drop {
    let Some(bottom) = rects.iter().map(|r| r.max.y).reduce(f32::max) else { return Drop::None };
    if pt.y > bottom + 18.0 {
        return Drop::Remove;
    }
    let mut to = before(pt, rects);
    if to > from {
        to -= 1;
    }
    let to = to.min(rects.len().saturating_sub(1));
    if to == from { Drop::None } else { Drop::Move(to) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    fn row(n: usize) -> Vec<Rect> {
        (0..n).map(|i| Rect::from_min_size(pos2(10.0 + 100.0 * i as f32, 0.0), vec2(90.0, 20.0))).collect()
    }

    #[test]
    fn browser_drops_insert_or_replace() {
        let rects = row(3);
        let area = Rect::from_min_max(pos2(0.0, -10.0), pos2(400.0, 60.0));
        assert_eq!(from_browser(pos2(155.0, 10.0), area, &rects), Drop::Replace(1));
        assert_eq!(from_browser(pos2(112.0, 10.0), area, &rects), Drop::Insert(1));
        assert_eq!(from_browser(pos2(195.0, 10.0), area, &rects), Drop::Insert(2));
        assert_eq!(from_browser(pos2(350.0, 10.0), area, &rects), Drop::Insert(3));
        assert_eq!(from_browser(pos2(5.0, 10.0), area, &rects), Drop::Insert(0));
        assert_eq!(from_browser(pos2(155.0, 200.0), area, &rects), Drop::None);
    }

    #[test]
    fn pedal_area_drags_move_or_remove() {
        let rects = row(3);
        assert_eq!(within_area(pos2(260.0, 10.0), &rects, 0), Drop::Move(2));
        assert_eq!(within_area(pos2(20.0, 10.0), &rects, 2), Drop::Move(0));
        assert_eq!(within_area(pos2(30.0, 10.0), &rects, 0), Drop::None);
        assert_eq!(within_area(pos2(150.0, 60.0), &rects, 1), Drop::Remove);
    }
}
