//! MIDI Meaning (Score project settings): each Part box dynamic and articulation can change
//! the notes it is attached to. Velocity is a value added to (or taken from) the note's
//! velocity, Length a percentage that shortens the note's playback length. New projects start
//! with velocity 0 and length 100 % (no effect). The change is made when the symbol is attached
//! (symbols attached before a setting changed keep what they did), it is real note data (the
//! Event inspector and the Event List show it, the score's notation doesn't change), and
//! deleting the symbol brings the note's original velocity and length back
//! (lg-core `TrackScore::meaning_*` remembers them and saves them with the score).

use crate::app::App;
use crate::projsettings::{set, Values};
use crate::score::{DYNAMICS, PART_ARTICS};
use lg_core::score::{Symbol, SymbolKind, ARTICULATIONS};

pub const PREFIX: &str = "Score / MIDI Meaning / ";

/// The symbols with a MIDI Meaning: (key, shown name): the dynamics, then the articulations.
pub fn symbols() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = DYNAMICS.iter().map(|d| (format!("dyn {d}"), d.to_string())).collect();
    for (k, a) in PART_ARTICS.iter().enumerate() {
        v.push((format!("art{k}"), ARTICULATIONS[*a].to_string()));
    }
    v
}

/// A symbol's (velocity offset, length percent) in the project's settings.
pub fn setting(v: &Values, key: &str) -> (i32, u32) {
    let vel = v.get(&format!("{PREFIX}{key} Velocity")).parse::<i32>().unwrap_or(0).clamp(-127, 127);
    let len = v.get(&format!("{PREFIX}{key} Length")).parse::<u32>().unwrap_or(100).clamp(1, 100);
    (vel, len)
}

/// The defaults of the MIDI Meaning keys (velocity 0, length 100 %).
pub fn default_of(k: &str) -> Option<&'static str> {
    let rest = k.strip_prefix(PREFIX)?;
    if rest.ends_with(" Velocity") {
        Some("0")
    } else if rest.ends_with(" Length") {
        Some("100")
    } else {
        None
    }
}

/// The MIDI Meaning sub-pane: a table of symbols with Velocity and Length.
pub fn pane(ui: &mut egui::Ui, v: &mut Values) {
    ui.label("Each symbol's Velocity is added to the notes it is attached to; Length shortens how long they play.");
    ui.label(egui::RichText::new("Changes apply to symbols attached afterwards; deleting a symbol puts the note back.").small().color(crate::look::text_dim()));
    egui::Grid::new("sc-meaning").num_columns(5).spacing([14.0, 4.0]).show(ui, |ui| {
        for (key, shown) in symbols() {
            ui.label(shown);
            let (vel, len) = setting(v, &key);
            let mut x = vel;
            if ui.add(egui::DragValue::new(&mut x).range(-127..=127).speed(0.5).prefix("Velocity ")).changed() {
                set(v, &format!("{PREFIX}{key} Velocity"), &x.to_string());
            }
            let mut l = len;
            if ui.add(egui::DragValue::new(&mut l).range(1..=100).speed(0.5).suffix(" %").prefix("Length ")).changed() {
                set(v, &format!("{PREFIX}{key} Length"), &l.to_string());
            }
            if ui.small_button("Reset").clicked() {
                set(v, &format!("{PREFIX}{key} Velocity"), "0");
                set(v, &format!("{PREFIX}{key} Length"), "100");
            }
            ui.end_row();
        }
    });
}

/// The track id and a closure-free handle on the selected notes.
fn target(app: &App, t: usize) -> Option<u64> {
    app.project.as_ref()?.tracks.get(t).map(|tr| tr.extra.id)
}

/// A dynamic `name` (index `d`) attached at `tick` on `staff` to the notes `idx` of region (t, r).
pub fn attach_dynamic(app: &mut App, t: usize, r: usize, idx: &[usize], d: usize, tick: u32, staff: u8) {
    let Some(id) = target(app, t) else { return };
    let (vel, len) = setting(&app.proj, &format!("dyn {}", DYNAMICS[d]));
    let owner = format!("dyn@{tick}@{staff}");
    let Some(p) = app.project.as_mut() else { return };
    let ts = p.score.track_mut(id);
    if let Some(region) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
        for &k in idx {
            if let Some(n) = region.notes.get_mut(k) {
                ts.meaning_attach(&owner, n, vel, len);
            }
        }
    }
}

/// Articulation `k` (Part box index) switched on or off for the notes `idx` of region (t, r).
pub fn articulation(app: &mut App, t: usize, r: usize, idx: &[usize], k: usize, on: bool) {
    let Some(id) = target(app, t) else { return };
    let (vel, len) = setting(&app.proj, &format!("art{k}"));
    let owner = format!("art{k}");
    let Some(p) = app.project.as_mut() else { return };
    let ts = p.score.track_mut(id);
    if let Some(region) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
        for &i in idx {
            if let Some(n) = region.notes.get_mut(i) {
                if on {
                    ts.meaning_attach(&owner, n, vel, len);
                } else {
                    ts.meaning_detach(&owner, n);
                }
            }
        }
    }
}

/// A symbol of track `id` was deleted: a dynamic gives the notes it changed their originals.
pub fn deleted(app: &mut App, id: u64, s: &Symbol) {
    if s.kind != SymbolKind::Dynamic {
        return;
    }
    let owner = format!("dyn@{}@{}", s.tick, s.staff);
    let Some(p) = app.project.as_mut() else { return };
    let keys = p.score.track(id).map(|ts| ts.meaning_notes(&owner)).unwrap_or_default();
    if keys.is_empty() {
        return;
    }
    let Some(ti) = p.tracks.iter().position(|t| t.extra.id == id) else { return };
    let ts = p.score.track_mut(id);
    for region in p.tracks[ti].regions.iter_mut() {
        for n in region.notes.iter_mut() {
            if keys.contains(&(n.pos, n.pitch)) {
                ts.meaning_detach(&owner, n);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_no_effect_and_settings_read_back() {
        let mut v = Values::default();
        assert_eq!(setting(&v, "dyn mf"), (0, 100));
        assert_eq!(setting(&v, "art0"), (0, 100));
        set(&mut v, &format!("{PREFIX}art0 Length"), "50");
        set(&mut v, &format!("{PREFIX}dyn ff Velocity"), "-20");
        assert_eq!(setting(&v, "art0"), (0, 50));
        assert_eq!(setting(&v, "dyn ff"), (-20, 100));
        assert_eq!(symbols().len(), DYNAMICS.len() + 10);
        assert!(symbols().iter().any(|(k, _)| k == "dyn sfz"));
        assert_eq!(default_of("Score / MIDI Meaning / dyn p Length"), Some("100"));
    }
}
