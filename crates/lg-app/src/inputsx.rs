//! Settings ▸ MIDI ▸ Inputs beyond the ports present now: an "Auto Sampler" input listed while an
//! audio track has the Auto Sampler plug-in in an effect slot, and ports remembered from before
//! but not connected now, listed grayed out; selecting one and pressing Delete removes it from the
//! list.

use crate::app::App;
use std::collections::HashMap;

pub const AUTO_SAMPLER: &str = "Auto Sampler";
const PREFIX: &str = "MIDI / Inputs / port: ";

/// Whether any channel strip has the Auto Sampler plug-in in an effect slot.
pub fn auto_sampler_in_use(app: &App) -> bool {
    crate::mixstate::all_strips(app).into_iter().any(|s| crate::mixstate::inserts(app, s).iter().any(|u| u.name == AUTO_SAMPLER))
}

/// The rows of the table: the ports now, the remembered ports that aren't there (sorted), then the
/// Auto Sampler input when it applies.
pub fn rows(present: &[String], auto_sampler: bool, v: &HashMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = present.to_vec();
    let mut gone: Vec<String> = v.keys().filter_map(|k| k.strip_prefix(PREFIX)).filter(|n| *n != AUTO_SAMPLER && !present.iter().any(|p| p == n)).map(str::to_string).collect();
    gone.sort();
    out.extend(gone);
    if auto_sampler {
        out.push(AUTO_SAMPLER.to_string());
    }
    out
}

/// Whether a listed row is grayed out: a remembered port that is not connected.
pub fn grayed(present: &[String], name: &str) -> bool {
    name != AUTO_SAMPLER && !present.iter().any(|p| p == name)
}

/// Delete on a selected grayed-out row: forgets the port. Whether it was removed.
pub fn delete(present: &[String], v: &mut HashMap<String, String>, name: &str) -> bool {
    grayed(present, name) && v.remove(&format!("{PREFIX}{name}")).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(kv: &[(&str, &str)]) -> HashMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn absent_ports_are_listed_grayed_and_delete_removes_them() {
        let present = vec!["Keystation 49".to_string()];
        let mut v = vals(&[("MIDI / Inputs / port: Old Pad", "0"), ("MIDI / Inputs / port: Keystation 49", "1")]);
        assert_eq!(rows(&present, false, &v), vec!["Keystation 49", "Old Pad"]);
        assert!(grayed(&present, "Old Pad") && !grayed(&present, "Keystation 49"));
        assert!(!delete(&present, &mut v, "Keystation 49"), "a connected port can't be deleted");
        assert!(delete(&present, &mut v, "Old Pad"));
        assert_eq!(rows(&present, false, &v), vec!["Keystation 49"]);
    }

    #[test]
    fn the_auto_sampler_input_follows_the_plug_in() {
        let v = vals(&[]);
        assert_eq!(rows(&[], true, &v), vec![AUTO_SAMPLER]);
        assert!(rows(&[], false, &v).is_empty());
        assert!(!grayed(&[], AUTO_SAMPLER));
        let app = crate::tm::test_app();
        assert!(!auto_sampler_in_use(&app), "the demo song has no Auto Sampler");
    }
}
