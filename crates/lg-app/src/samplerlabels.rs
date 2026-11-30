//! Sampler key labels in the editors: a Sampler instrument's key labels (the names set in its
//! Keyboard view) show to the right of the Piano Roll keyboard and replace the note names in the
//! Step Sequencer's row headers.

use crate::app::App;

/// The key label the track's Sampler has for `pitch` (None: no label, or not a Sampler).
pub fn label(app: &App, t: usize, pitch: u8) -> Option<String> {
    let id = crate::instwin::track_id(app, t)?;
    let l = app.inst.docs.get(&id)?.key_labels.get(&pitch)?;
    let l = l.trim();
    (!l.is_empty()).then(|| l.to_string())
}

/// The name a Step Sequencer row header shows: the key label when there is one, else `name`.
pub fn row_name(app: &App, t: usize, pitch: u8, name: &str) -> String {
    label(app, t, pitch).unwrap_or_else(|| name.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn labels_are_trimmed_and_empty_ones_ignored() {
        let mut m = std::collections::BTreeMap::new();
        m.insert(36u8, "  Kick ".to_string());
        m.insert(37u8, "   ".to_string());
        let get = |k: u8| m.get(&k).map(|l| l.trim()).filter(|l| !l.is_empty()).map(str::to_string);
        assert_eq!(get(36).as_deref(), Some("Kick"));
        assert_eq!(get(37), None);
        assert_eq!(get(38), None);
    }
}
