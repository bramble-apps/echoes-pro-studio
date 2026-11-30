//! MIDI Transform sets across projects: Import Project Settings can bring another project's
//! Transform Sets (a "Transform Sets" checkbox in the import window). The sets keep their names
//! and are appended to the end of the Presets list (the first free user slots).

use std::path::Path;

use lg_core::transform::{Transform, TransformBank};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// The pane's name in the import window.
pub const PANE: &str = "Transform Sets";

/// The Transform sets another project keeps (its sidecar file), in slot order.
pub fn sets_of(project: &Path) -> Vec<Transform> {
    let Some(text) = crate::hosting::sidecar_path(project).and_then(|f| std::fs::read_to_string(f).ok()) else { return Vec::new() };
    TransformBank::from_lines(&text).map(|b| b.slots.into_iter().flatten().collect()).unwrap_or_default()
}

/// Appends `sets` (names kept) to `slots` in the first free places; the number that fit.
pub fn append(slots: &mut Vec<Option<Transform>>, sets: Vec<Transform>) -> usize {
    let mut n = 0;
    // after the last set in use (the Presets list shows the sets in slot order)
    let from = slots.iter().rposition(|s| s.is_some()).map_or(0, |i| i + 1);
    for t in sets {
        match slots.iter().skip(from).position(|s| s.is_none()).map(|i| i + from).or_else(|| slots.iter().position(|s| s.is_none())) {
            Some(i) => slots[i] = Some(t),
            None => break,
        }
        n += 1;
    }
    n
}

pub fn import(app: &mut App, sets: Vec<Transform>) {
    if sets.is_empty() {
        return;
    }
    let total = sets.len();
    let n = append(&mut app.midi.user_presets, sets);
    if n < total {
        app.tell(format!("Only {n} of {total} Transform sets fit (30 user sets)"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_sets_go_to_the_end_with_their_names() {
        let mut slots: Vec<Option<Transform>> = vec![None; 30];
        slots[0] = Some(Transform::new("mine"));
        slots[2] = Some(Transform::new("also"));
        let n = append(&mut slots, vec![Transform::new("A"), Transform::new("B")]);
        assert_eq!(n, 2);
        let names: Vec<String> = TransformBank { slots }.entries().into_iter().rev().take(4).collect();
        assert_eq!(names, ["B", "A", "also", "mine"]);
    }
}
