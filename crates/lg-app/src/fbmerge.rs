//! Flashback Capture of a cycled performance: with the overlapping-MIDI choice Merge or Merge
//! Current Recording Only, only the last cycle pass's data is kept (the earlier passes are not
//! merged in); the other choices keep every pass (takes, tracks, alternatives).

use crate::recording::Overlap;
use lg_core::events::Note;

/// Whether this cycle recording choice keeps the last pass only.
pub fn last_pass_only(mode: Overlap) -> bool {
    matches!(mode, Overlap::Merge | Overlap::MergeCurrentOnly)
}

/// The passes (cycle pass number, its notes) as the choice keeps them.
pub fn keep(mode: Overlap, mut passes: Vec<(u32, Vec<Note>)>) -> Vec<(u32, Vec<Note>)> {
    if last_pass_only(mode) && passes.len() > 1 {
        passes.sort_by_key(|p| p.0);
        let last = passes.pop();
        return last.into_iter().collect();
    }
    passes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pos: u32) -> Note {
        Note { pos, len: 10, pitch: 60, velocity: 90, channel: 0, muted: false }
    }

    #[test]
    fn merge_keeps_only_the_last_cycle_the_other_choices_keep_all() {
        let passes = vec![(0, vec![note(0)]), (1, vec![note(5)]), (2, vec![note(9)])];
        for m in [Overlap::Merge, Overlap::MergeCurrentOnly] {
            let k = keep(m, passes.clone());
            assert_eq!(k.len(), 1);
            assert_eq!(k[0].1[0].pos, 9);
        }
        assert_eq!(keep(Overlap::TakeFolder, passes.clone()).len(), 3);
        assert_eq!(keep(Overlap::Merge, vec![(0, vec![note(0)])]).len(), 1);
    }
}
