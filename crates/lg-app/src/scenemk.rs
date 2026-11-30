//! Scene markers in the Marker List: Options ▸ Convert to Standard Marker / Convert to Scene
//! Marker, and the clock icon scene markers show.

use lg_core::markers::Marker;
use lg_core::timeline::Map;

use crate::app::App;

pub const COMMANDS: &[&str] = &["Convert to Standard Marker", "Convert to Scene Marker"];

/// A scene marker becomes a normal marker ("Scene 3" → "Marker 3"; its time lock stays).
pub fn to_standard(m: &mut Marker) -> bool {
    if !m.is_scene() {
        return false;
    }
    m.1 = format!("Marker {}", m.1.trim_start_matches("Scene ").trim());
    true
}

/// A normal marker becomes a scene marker: SMPTE-locked at its time, named "Scene …".
pub fn to_scene(m: &mut Marker, map: &Map) -> bool {
    if m.is_scene() {
        return false;
    }
    m.2.lock = Some(m.2.lock.unwrap_or_else(|| map.secs_at(m.0 as f64)));
    let rest = m.1.strip_prefix("Marker ").unwrap_or(&m.1).trim().to_string();
    m.1 = format!("Scene {}", if rest.is_empty() { "1".to_string() } else { rest });
    true
}

pub fn command(app: &mut App, name: &str) -> bool {
    if !COMMANDS.contains(&name) {
        return false;
    }
    let ks = crate::markers::targets(app);
    if ks.is_empty() {
        return false;
    }
    app.checkpoint(name);
    let map = crate::markers::map(app);
    for k in ks {
        if let Some(m) = app.markers.get_mut(k) {
            if name == COMMANDS[0] {
                to_standard(m);
            } else {
                to_scene(m, &map);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_scene_and_standard() {
        let map = Map::tempo(120.0);
        let mut m = Marker::new(3840, "Marker 2");
        assert!(to_scene(&mut m, &map));
        assert!(m.is_scene());
        assert_eq!(m.1, "Scene 2");
        assert!((m.2.lock.unwrap() - 2.0).abs() < 1e-6);
        assert!(!to_scene(&mut m, &map));
        assert!(to_standard(&mut m));
        assert!(!m.is_scene());
        assert_eq!(m.1, "Marker 2");
    }
}
