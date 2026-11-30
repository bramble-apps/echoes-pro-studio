//! Small automation / control surface rules kept as plain functions (so they are testable):
//! selection merging and point moves on an automation curve, and the control surface
//! group's All View fader bank.

/// Logic command names this file makes work (none of its own: the rules are reached through
/// the lanes' mouse editing and the Controller Assignments window).
pub const COMMANDS: &[&str] = &[];

/// A rubber-band selection's points joined to the selection already made (`additive`: Shift
/// held). Each band after the first may leave a gap, so one curve can hold several separate
/// ranges of selected points.
pub fn merge_selection(selected: &[usize], found: Vec<usize>, additive: bool) -> Vec<usize> {
    let mut w: Vec<usize> = if additive { selected.to_vec() } else { Vec::new() };
    for k in found {
        if !w.contains(&k) {
            w.push(k);
        }
    }
    w.sort_unstable();
    w
}

/// The separate runs of neighbouring selected points: (first, last) point index of each.
pub fn ranges(selected: &[usize]) -> Vec<(usize, usize)> {
    let mut s = selected.to_vec();
    s.sort_unstable();
    s.dedup();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for k in s {
        match out.last_mut() {
            Some(l) if l.1 + 1 == k => l.1 = k,
            _ => out.push((k, k)),
        }
    }
    out
}

/// The curve's points after the selected ones (`which`) moved `dt` ticks and `dv` values
/// (time clamped to `lo..=hi`). Points that are not selected, also those lying between
/// selected ones, stay exactly where they were.
pub fn move_selected(orig: &[(u32, u8)], which: &[usize], dt: f32, dv: f32, lo: u32, hi: u32) -> Vec<(u32, u8)> {
    let mut n = orig.to_vec();
    for &w in which {
        let Some(&(ot, ov)) = orig.get(w) else { continue };
        let nt = ((ot as f32 + dt).max(0.0) as u32).clamp(lo, hi.max(lo));
        n[w] = (nt, (ov as f32 + dv).round().clamp(0.0, 127.0) as u8);
    }
    n
}

/// The segments (k: between points k and k+1) drawn as selected: those between two selected
/// points, and the ones attached to a selected point on its outer side, beyond the range.
pub fn selected_segments(selected: &[usize], n: usize) -> Vec<usize> {
    (0..n.saturating_sub(1)).filter(|&k| selected.contains(&k) || selected.contains(&(k + 1))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_attached_to_selected_points_show_selected_beyond_the_range() {
        // points 2 and 3 selected of 6: the curves 1-2, 2-3 and 3-4 are selected
        assert_eq!(selected_segments(&[2, 3], 6), vec![1, 2, 3]);
        // at the ends there is only one side
        assert_eq!(selected_segments(&[0], 4), vec![0]);
        assert_eq!(selected_segments(&[3], 4), vec![2]);
        assert!(selected_segments(&[], 4).is_empty());
    }

    #[test]
    fn several_separate_ranges_can_be_selected_on_one_curve() {
        // a first band over points 1-2, then a Shift band over 5-6: two ranges
        let first = merge_selection(&[], vec![1, 2], false);
        let both = merge_selection(&first, vec![6, 5], true);
        assert_eq!(both, vec![1, 2, 5, 6]);
        assert_eq!(ranges(&both), vec![(1, 2), (5, 6)]);
        // without Shift the new band replaces the old
        assert_eq!(merge_selection(&both, vec![3], false), vec![3]);
    }

    #[test]
    fn unselected_points_inside_a_selection_range_stay() {
        let orig = [(0, 10), (100, 20), (200, 30), (300, 40), (400, 50)];
        // points 1 and 3 selected (2 left out between them)
        let n = move_selected(&orig, &[1, 3], 10.0, 5.0, 1, u32::MAX);
        assert_eq!(n[2], orig[2], "the unselected point between them is unaffected");
        assert_eq!((n[0], n[4]), (orig[0], orig[4]));
        assert_eq!(n[1], (110, 25));
        assert_eq!(n[3], (310, 45));
    }

    #[test]
    fn multiply_four_direct_button_sets_write_mode() {
        use lg_core::ctrlsurf::{parse_msg, Assignment, Class, Strip, StripParam, ValueMode};
        let mut app = crate::tm::test_app();
        let mut a = Assignment::learned("P", parse_msg("90 20"), Class::Strip { strip: Strip::Index(0), param: StripParam::Automation });
        a.multiply = 4.0;
        a.value_mode = ValueMode::Direct;
        // a button press is the value 1: 1 x 4.00 is the fifth mode, Write
        crate::surfaces::run_on_track(&mut app, 0, &StripParam::Automation, &a, 1);
        assert_eq!(app.auto_mode.get(&0), Some(&crate::automation::AutoMode::Write));
    }
}
