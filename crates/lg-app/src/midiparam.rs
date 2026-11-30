//! "Learn Plug-in Parameter" for the MIDI plug-ins Modifier (Re-Assign To) and Modulator (LFO To,
//! Envelope To): the next parameter touched in the channel strip's instrument window becomes the
//! target, the plug-in then drives that parameter (as a fraction of its range) instead of a
//! controller. The target is stored in the plug-in's own values (parameter id + 1; 0 = none), so
//! it is saved with the project and the settings.

use std::sync::Mutex;

use lg_dsp::midifx::modu;

use crate::app::App;

/// Which target of a MIDI plug-in is being learned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    ModifierReassign,
    ModulatorLfo,
    ModulatorEnv,
    /// Scripter: a target parameter's menu (its index in the plug-in's values).
    ScripterTarget(usize),
}

impl Which {
    /// The index of the target in the plug-in's value vector.
    pub fn index(self) -> usize {
        match self {
            Which::ModifierReassign => 5,
            Which::ModulatorLfo => modu::LFO_PARAM as usize,
            Which::ModulatorEnv => modu::ENV_PARAM as usize,
            Which::ScripterTarget(i) => i,
        }
    }
    /// The value stored for plug-in parameter `id` (Scripter's target menus keep their MIDI CC
    /// entries below `TARGET_PARAM_BASE`).
    pub fn stored(self, id: u32) -> f32 {
        match self {
            Which::ScripterTarget(_) => lg_dsp::scripter::TARGET_PARAM_BASE + id as f32 + 1.0,
            _ => id as f32 + 1.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Learn {
    pub track: usize,
    pub slot: usize,
    pub which: Which,
}

static LEARN: Mutex<Option<Learn>> = Mutex::new(None);

pub fn begin(l: Learn) {
    *LEARN.lock().unwrap_or_else(|e| e.into_inner()) = Some(l);
}

pub fn cancel() {
    *LEARN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn current() -> Option<Learn> {
    *LEARN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The parameter id a learn on `track` takes from the changes a window just made (None: not
/// learning that track, or nothing changed).
pub fn pick(learn: Option<Learn>, track: usize, set: &[(u32, f32)]) -> Option<(Learn, u32)> {
    let l = learn.filter(|l| l.track == track)?;
    set.first().map(|&(id, _)| (l, id))
}

/// A window changed parameters of the instrument on `t`: when a plug-in parameter is being
/// learned for that strip, the first one touched becomes the target.
pub fn touched(app: &mut App, t: usize, set: &[(u32, f32)]) {
    let Some((l, id)) = pick(current(), t, set) else { return };
    cancel();
    crate::midifx::edit_slots(app, t, "Learn Plug-in Parameter", |slots| {
        if let Some(s) = slots.get_mut(l.slot) {
            let i = l.which.index();
            if s.values.len() <= i {
                s.values.resize(i + 1, 0.0);
            }
            s.values[i] = l.which.stored(id);
        }
    });
}

/// Clears a target.
pub fn clear(app: &mut App, t: usize, slot: usize, which: Which) {
    crate::midifx::edit_slots(app, t, "Clear Plug-in Parameter Target", |slots| {
        if let Some(s) = slots.get_mut(slot) {
            if let Some(x) = s.values.get_mut(which.index()) {
                *x = 0.0;
            }
        }
    });
}

/// The parameter a stored target names, as shown in the To field ("ES2: Cutoff 1").
pub fn target_text(app: &App, t: usize, target: f32) -> Option<String> {
    if target < 1.0 {
        return None;
    }
    let id = target as u32 - 1;
    let name = crate::instwin::values(app, t).and_then(|(p, _)| p.iter().find(|x| x.id == id).map(|x| x.name.to_string()))?;
    let plugin = app.instrument_for(t).unwrap_or_default();
    Some(format!("{plugin}: {name}"))
}

/// The value of a parameter at `frac` (0…1) across its range (menus and switches in steps).
pub fn value_at(p: &lg_dsp::Param, frac: f32) -> f32 {
    let v = p.min + frac.clamp(0.0, 1.0) * (p.max - p.min);
    if matches!(p.unit, lg_dsp::Unit::Menu | lg_dsp::Unit::OnOff) { v.round() } else { v }
}

/// A plug-in parameter message reaching track `t`'s instrument.
pub fn apply(e: &mut crate::audio::Engine, t: usize, id: u32, val: u16) {
    e.wake(t);
    let Some(ins) = e.units.get_mut(t).and_then(|u| u.instrument.as_mut()) else { return };
    let Some(p) = ins.params().iter().find(|p| p.id == id).cloned() else { return };
    ins.set(id, value_at(&p, val as f32 / 16383.0));
}

/// The Learn / Clear row under a MIDI plug-in's controls (Modifier, Modulator); `values` is the
/// plug-in's value vector.
pub fn row(app: &mut App, ui: &mut egui::Ui, t: usize, slot: usize, name: &str, values: &[f32]) {
    let targets: &[(Which, &str)] = match name {
        "Modifier" => &[(Which::ModifierReassign, "Re-Assign To")],
        "Modulator" => &[(Which::ModulatorLfo, "LFO To"), (Which::ModulatorEnv, "Envelope To")],
        _ => return,
    };
    ui.separator();
    for &(which, label) in targets {
        let target = values.get(which.index()).copied().unwrap_or(0.0);
        let learning = current() == Some(Learn { track: t, slot, which });
        ui.horizontal(|ui| {
            ui.label(label);
            let text = if learning { "Click a plug-in parameter…".to_string() } else { target_text(app, t, target).unwrap_or_else(|| "Controller".to_string()) };
            ui.label(text);
            if ui.add(egui::Button::selectable(learning, "Learn Plug-in Parameter")).on_hover_text("Then move a parameter in the instrument's window").clicked() {
                if learning {
                    cancel();
                } else {
                    begin(Learn { track: t, slot, which });
                }
            }
            if target >= 1.0 && ui.button("Clear").clicked() {
                clear(app, t, slot, which);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_parameter_touched_on_the_learning_strip_is_taken() {
        let l = Learn { track: 2, slot: 0, which: Which::ModulatorLfo };
        assert_eq!(pick(Some(l), 2, &[(9, 0.5), (4, 1.0)]), Some((l, 9)));
        assert_eq!(pick(Some(l), 1, &[(9, 0.5)]), None);
        assert_eq!(pick(None, 2, &[(9, 0.5)]), None);
        assert_eq!(pick(Some(l), 2, &[]), None);
    }

    #[test]
    fn targets_have_their_own_value_slots() {
        assert_eq!(Which::ModifierReassign.index(), 5);
        assert_eq!(Which::ModulatorLfo.index(), 26);
        assert_eq!(Which::ModulatorEnv.index(), 27);
    }

    #[test]
    fn a_fraction_maps_across_the_range_and_menus_round() {
        let p = lg_dsp::Param::new(1, "Cutoff", 20.0, 120.0, 60.0, lg_dsp::Unit::None);
        assert_eq!(value_at(&p, 0.0), 20.0);
        assert_eq!(value_at(&p, 1.0), 120.0);
        let m = lg_dsp::Param::menu(2, "Mode", &["a", "b", "c"], 0.0);
        assert_eq!(value_at(&m, 0.74), 1.0);
    }

    #[test]
    fn a_modulator_lfo_drives_a_plug_in_parameter_message() {
        use lg_dsp::midifx::{param_msg, Msg};
        assert_eq!(param_msg(0.0, 0.5), None);
        assert_eq!(param_msg(10.0, 1.0), Some(Msg::Param { id: 9, val: 16383 }));
        assert_eq!(param_msg(10.0, 0.0), Some(Msg::Param { id: 9, val: 0 }));
    }
}
