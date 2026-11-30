//! The Tempo track's multiple selection, as Logic's: Shift-click adds points, a Control-drag
//! over the track encloses the points in its time range, and dragging one of several selected
//! points drags them all together (in time or in tempo, one axis per drag).

/// A group drag in progress: the tempo points and curves before it, and the points it moves.
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub base: Vec<(u32, f64)>,
    pub curves: Vec<(u32, i8)>,
    pub sel: Vec<u32>,
}

/// The tempo points after moving the selected ones (`sel`, ticks) by `dt` ticks and `dbpm`.
/// The first point (tick 0) keeps its place in time; a moved point replaces an unselected one
/// it lands on; tempos stay within 5…990. Returns the points and where the selection went.
pub fn shift_points(base: &[(u32, f64)], sel: &[u32], dt: i64, dbpm: f64) -> (Vec<(u32, f64)>, Vec<u32>) {
    let moved: Vec<(u32, f64)> = base
        .iter()
        .filter(|p| sel.contains(&p.0))
        .map(|&(t, b)| (if t == 0 { 0 } else { (t as i64 + dt).max(1) as u32 }, (b + dbpm).clamp(5.0, 990.0)))
        .collect();
    let mut out: Vec<(u32, f64)> = base.iter().copied().filter(|p| !sel.contains(&p.0) && !moved.iter().any(|m| m.0 == p.0)).collect();
    out.extend(moved.iter().copied());
    out.sort_by_key(|p| p.0);
    out.dedup_by_key(|p| p.0);
    (out, moved.into_iter().map(|m| m.0).collect())
}

/// The curves follow their points (a curve is keyed by the point it starts at).
pub fn shift_curves(curves: &[(u32, i8)], sel: &[u32], dt: i64) -> Vec<(u32, i8)> {
    curves.iter().map(|&(t, c)| if sel.contains(&t) && t > 0 { ((t as i64 + dt).max(1) as u32, c) } else { (t, c) }).collect()
}

/// A Control-drag's selection: the points from `a` to `b` (ticks, either order).
pub fn points_between(points: &[(u32, f64)], a: u32, b: u32) -> Vec<u32> {
    let (lo, hi) = (a.min(b), a.max(b));
    points.iter().map(|p| p.0).filter(|t| (lo..=hi).contains(t)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_points_move_together() {
        let base = [(0, 120.0), (960, 100.0), (1920, 90.0), (3840, 80.0)];
        let (pts, sel) = shift_points(&base, &[960, 1920], 480, 0.0);
        assert_eq!(pts, vec![(0, 120.0), (1440, 100.0), (2400, 90.0), (3840, 80.0)]);
        assert_eq!(sel, vec![1440, 2400]);
        // in tempo, with the first point: it stays at 0
        let (pts, _) = shift_points(&base, &[0, 960], 960, 10.0);
        assert_eq!(pts[0], (0, 130.0));
        assert!(pts.contains(&(1920, 110.0)));
        assert!(!pts.contains(&(1920, 90.0)), "a moved point replaces the one it lands on");
        assert_eq!(points_between(&base, 2000, 900), vec![960, 1920]);
        assert_eq!(shift_curves(&[(960, 20), (3840, -5)], &[960], 480), vec![(1440, 20), (3840, -5)]);
    }
}
