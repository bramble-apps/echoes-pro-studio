//! Splitting a Session Player or Drummer region: each piece keeps the player's settings as its
//! own (edited apart in the Session Player Editor afterwards) and is performed anew, so a piece
//! that now ends at the cut gets the fill its Fills setting asks for there. The per-region data
//! kept by region index (players, Drummer parameters, region chords, patterns, hands) follow the
//! regions after the split one along.

use crate::app::App;
use std::collections::HashMap;

/// Region `r` of track `t` became `n` pieces at r..r+n: the keys of later regions move up by
/// n - 1 and every piece gets the split region's data.
pub fn shift_copy<V: Clone>(m: &mut HashMap<(usize, usize), V>, t: usize, r: usize, n: usize) {
    if n <= 1 {
        return;
    }
    let later: Vec<(usize, usize)> = m.keys().copied().filter(|&(tt, k)| tt == t && k > r).collect();
    let mut moved: Vec<((usize, usize), V)> = later.into_iter().filter_map(|key| m.remove(&key).map(|v| ((t, key.1 + n - 1), v))).collect();
    moved.sort_by_key(|x| x.0);
    m.extend(moved);
    if let Some(v) = m.get(&(t, r)).cloned() {
        for k in 1..n {
            m.insert((t, r + k), v.clone());
        }
    }
}

/// After a split: the player data follow, and each Session Player / Drummer piece is
/// performed anew.
pub fn after_split(app: &mut App, t: usize, r: usize, n: usize) {
    let player = app.players.contains_key(&(t, r));
    let drummer = app.drum_params.contains_key(&(t, r));
    shift_copy(&mut app.players, t, r, n);
    shift_copy(&mut app.drum_params, t, r, n);
    shift_copy(&mut app.spx.region_chords, t, r, n);
    shift_copy(&mut app.spx.patterns, t, r, n);
    shift_copy(&mut app.spx.hands, t, r, n);
    for k in r..r + n {
        if player {
            crate::players::regenerate(app, t, k);
        }
        if drummer {
            crate::drummer::regenerate(app, t, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_keys_move_and_pieces_copy() {
        let mut m: HashMap<(usize, usize), &str> = HashMap::new();
        m.insert((0, 1), "split");
        m.insert((0, 2), "after");
        m.insert((1, 2), "other track");
        shift_copy(&mut m, 0, 1, 3);
        assert_eq!(m.get(&(0, 1)), Some(&"split"));
        assert_eq!(m.get(&(0, 2)), Some(&"split"));
        assert_eq!(m.get(&(0, 3)), Some(&"split"));
        assert_eq!(m.get(&(0, 4)), Some(&"after"));
        assert_eq!(m.get(&(1, 2)), Some(&"other track"));
    }
}
