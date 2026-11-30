//! Small Score Editor behaviours (R28): the Event inspector's staff count, Diatonic Insert
//! following the Scale Quantize pop-up's key, the Insert Defaults channel on polyphonic staffs,
//! text added to several staffs at once, a forced visible triplet from a hidden number, and a
//! space typed in a chord symbol.

use lg_core::score::TupletText;

/// The commands this file runs (none: every behaviour here is a gesture or a setting).
pub const COMMANDS: &[&str] = &[];

/// Whether a bar sign can be selected: only endings, segno and coda; repeat signs and special
/// bar lines go with the Eraser alone.
pub fn bar_selectable(k: lg_core::score::BarKind) -> bool {
    use lg_core::score::BarKind as B;
    matches!(k, B::Ending1 | B::Ending2 | B::Segno | B::Coda)
}

/// The staffs a first / second ending shows over: the top one and every staff whose bar lines
/// aren't connected to the staff above (`joined_to_next[k]`: staff k's bar lines run down to k+1).
pub fn ending_staffs(joined_to_next: &[bool]) -> Vec<usize> {
    (0..joined_to_next.len()).filter(|&k| k == 0 || !joined_to_next[k - 1]).collect()
}

/// How many different staffs (tracks) the selected regions lie on.
pub fn staffs_selected(regions: &[(usize, usize)]) -> usize {
    let mut t: Vec<usize> = regions.iter().map(|r| r.0).collect();
    t.sort_unstable();
    t.dedup();
    t.len()
}

/// The Event inspector's top line: the selected symbol, notes, or (several staffs' regions
/// selected, no event) the number of selected staffs.
pub fn event_title(symbol: bool, notes: usize, staffs: usize) -> String {
    if symbol {
        "1 Text selected".into()
    } else if notes == 1 {
        "1 Note selected".into()
    } else if notes > 1 {
        format!("{notes} Notes selected")
    } else if staffs > 1 {
        format!("{staffs} Staffs selected")
    } else {
        String::new()
    }
}

/// The egui memory slot of the Scale Quantize pop-up's chosen key (Score inspector).
pub fn scale_key_id() -> egui::Id {
    egui::Id::new("lg-score-scale-q-key")
}

/// The key Diatonic Insert follows: the one chosen in the Scale Quantize pop-up, else the project's.
pub fn pick_key(chosen: Option<String>, project: &str) -> String {
    chosen.filter(|k| !k.is_empty()).unwrap_or_else(|| project.to_string())
}

pub fn diatonic_key(ctx: &egui::Context, project: &str) -> String {
    pick_key(ctx.data(|d| d.get_temp::<String>(scale_key_id())), project)
}

/// Without Explode Polyphony, a note added to a polyphonic staff takes the Insert Defaults
/// channel (0-based) when one of the style's voices uses it.
pub fn default_voice_channel(voice_channels: impl IntoIterator<Item = u8>, default_channel: u8) -> Option<u8> {
    voice_channels.into_iter().any(|c| c == default_channel.wrapping_add(1) && (1..=16).contains(&c)).then_some(default_channel)
}

/// The other staffs a text added to track `t` goes to as well (those of the selected regions).
pub fn extra_text_tracks(selected: &[(usize, usize)], t: usize) -> Vec<usize> {
    if !selected.iter().any(|r| r.0 == t) {
        return Vec::new();
    }
    let mut v: Vec<usize> = selected.iter().map(|r| r.0).filter(|&x| x != t).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The Tuplet window's start for a hidden automatic triplet number (bracketed): a forced,
/// visible triplet of the notes' value (an eighth when unknown).
pub fn forced_triplet(n: u8, of: u8, base: u8) -> TupletText {
    TupletText { n: n.max(1), of: of.max(1), base: if base == 0 { 8 } else { base }, flags: 0 }
}

/// A space typed in a chord symbol adds horizontal space between the root and the extension:
/// (root, extension with its spaces). None when there is no space after the root.
pub fn split_at_space(main: &str) -> Option<(String, String)> {
    let i = main.find(' ').filter(|&i| i > 0)?;
    Some((main[..i].to_string(), main[i..].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_show_over_unconnected_staffs() {
        // three staffs: the first two connected, the third apart
        assert_eq!(ending_staffs(&[true, false, false]), vec![0, 2]);
        assert_eq!(ending_staffs(&[true, true]), vec![0]);
        assert_eq!(ending_staffs(&[false, false, false]), vec![0, 1, 2]);
    }

    #[test]
    fn only_eraser_takes_repeat_signs() {
        use lg_core::score::BarKind as B;
        assert!(!bar_selectable(B::RepeatStart) && !bar_selectable(B::Repeat2) && !bar_selectable(B::Final) && !bar_selectable(B::Double));
        assert!(bar_selectable(B::Ending1) && bar_selectable(B::Coda));
    }

    #[test]
    fn event_line_counts_staffs() {
        assert_eq!(staffs_selected(&[(0, 0), (2, 1), (2, 3)]), 2);
        assert_eq!(event_title(false, 0, 3), "3 Staffs selected");
        assert_eq!(event_title(false, 0, 1), "");
        assert_eq!(event_title(false, 2, 3), "2 Notes selected");
        assert_eq!(event_title(true, 0, 3), "1 Text selected");
    }

    #[test]
    fn diatonic_follows_the_pop_up() {
        assert_eq!(pick_key(Some("D major".into()), "C major"), "D major");
        assert_eq!(pick_key(None, "C major"), "C major");
        assert_eq!(lg_notation::Key::parse(&pick_key(Some("D major".into()), "C major")).fifths, 2);
    }

    #[test]
    fn insert_defaults_channel_when_a_voice_uses_it() {
        assert_eq!(default_voice_channel([1, 2], 1), Some(1));
        assert_eq!(default_voice_channel([1, 2], 5), None);
        assert_eq!(default_voice_channel([0, 0], 0), None);
    }

    #[test]
    fn text_goes_to_every_selected_staff() {
        assert_eq!(extra_text_tracks(&[(0, 0), (1, 0), (3, 2), (3, 4)], 1), vec![0, 3]);
        assert!(extra_text_tracks(&[(0, 0)], 0).is_empty());
        assert!(extra_text_tracks(&[(0, 0), (1, 0)], 5).is_empty());
    }

    #[test]
    fn hidden_triplet_becomes_forced_visible() {
        let t = forced_triplet(3, 2, 0);
        assert_eq!((t.n, t.of, t.base, t.flags), (3, 2, 8, 0));
    }

    #[test]
    fn chord_space_splits_root_and_extension() {
        assert_eq!(split_at_space("Cm 7"), Some(("Cm".into(), " 7".into())));
        assert_eq!(split_at_space("C7"), None);
    }
}
