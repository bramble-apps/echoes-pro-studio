//! The Arpeggiator's Pattern pop-up (Grid mode): supplied grid patterns (Studio's own), the
//! user's saved ones (Save Pattern as… with a name field, Save / Cancel), Delete User Pattern,
//! Previous / Next Pattern buttons, and "Custom" shown once the grid differs from the pattern
//! loaded. Supplied patterns can't be overwritten: saving one asks for a new name. A pattern is
//! the grid's steps and its length; user patterns live in
//! ~/.config/bramble-studio/arpeggiator-patterns.

use lg_dsp::midifx::arp::{DATA, GRID_LEN, STEPS, STEP_FLOATS};

/// The patterns shipped with Studio: (name, steps as (on, velocity, length %, tie, chord)).
fn supplied_steps(name: &str) -> Option<Vec<[f32; 5]>> {
    let on = |v: f32, l: f32| [1.0, v, l, 0.0, 0.0];
    let off = [0.0, 100.0, 100.0, 0.0, 0.0];
    let tie = [1.0, 100.0, 100.0, 1.0, 0.0];
    let chord = |v: f32| [1.0, v, 90.0, 0.0, 1.0];
    Some(match name {
        "Straight 16ths" => vec![on(100.0, 90.0); 16],
        "Accent on the Beat" => (0..16).map(|i| on(if i % 4 == 0 { 120.0 } else { 70.0 }, 80.0)).collect(),
        "Offbeat Push" => (0..16).map(|i| if i % 2 == 0 { off } else { on(110.0, 70.0) }).collect(),
        "Gallop" => (0..16).map(|i| if i % 4 == 1 { off } else { on(if i % 4 == 0 { 115.0 } else { 85.0 }, 60.0) }).collect(),
        "Long and Short" => (0..8).map(|i| if i % 2 == 0 { on(110.0, 100.0) } else { tie }).chain((0..8).map(|_| on(80.0, 40.0))).collect(),
        "Chord Stabs" => (0..16).map(|i| if i % 4 == 0 { chord(120.0) } else if i % 4 == 2 { on(80.0, 50.0) } else { off }).collect(),
        "Eighths Staccato" => (0..8).map(|_| on(100.0, 30.0)).collect(),
        _ => return None,
    })
}

pub const SUPPLIED: [&str; 7] = ["Straight 16ths", "Accent on the Beat", "Offbeat Push", "Gallop", "Long and Short", "Chord Stabs", "Eighths Staccato"];

thread_local! {
    /// Tests: the folder instead of the user's.
    static TEST_DIR: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn dir() -> Option<std::path::PathBuf> {
    if let Some(d) = TEST_DIR.with(|t| t.borrow().clone()) {
        return Some(d);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("bramble-studio").join("arpeggiator-patterns"))
}

/// The grid as a pattern: its length, then every step's floats.
pub fn of(values: &[f32]) -> Vec<f32> {
    let mut p = vec![values.get(GRID_LEN as usize).copied().unwrap_or(16.0)];
    p.extend((0..STEPS * STEP_FLOATS).map(|i| values.get(DATA + i).copied().unwrap_or(0.0)));
    p
}

/// A pattern into the grid.
pub fn apply(values: &mut [f32], pat: &[f32]) {
    if let (Some(len), Some(x)) = (pat.first(), values.get_mut(GRID_LEN as usize)) {
        *x = *len;
    }
    for (i, v) in pat.iter().skip(1).enumerate().take(STEPS * STEP_FLOATS) {
        if let Some(x) = values.get_mut(DATA + i) {
            *x = *v;
        }
    }
}

fn supplied(name: &str) -> Option<Vec<f32>> {
    let steps = supplied_steps(name)?;
    let mut p = vec![steps.len() as f32];
    for s in 0..STEPS {
        p.extend(steps.get(s).copied().unwrap_or([1.0, 100.0, 100.0, 0.0, 0.0]));
    }
    Some(p)
}

/// The user's saved patterns, by name.
pub fn user() -> Vec<String> {
    let Some(d) = dir() else { return Vec::new() };
    let mut v: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned())).filter(|n| !n.is_empty()).collect();
    v.sort();
    v
}

/// Every pattern in the menu's order: supplied, then the user's.
pub fn all() -> Vec<String> {
    SUPPLIED.iter().map(|s| s.to_string()).chain(user()).collect()
}

pub fn load(name: &str) -> Option<Vec<f32>> {
    if let Some(p) = supplied(name) {
        return Some(p);
    }
    let t = std::fs::read_to_string(dir()?.join(format!("{name}.txt"))).ok()?;
    let p: Vec<f32> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    (p.len() == 1 + STEPS * STEP_FLOATS).then_some(p)
}

/// Saves a user pattern; false for a supplied pattern's name (those can't be overwritten).
pub fn save(name: &str, pat: &[f32]) -> bool {
    let name = name.trim().replace('/', "-");
    if name.is_empty() || SUPPLIED.contains(&name.as_str()) || name == "Custom" {
        return false;
    }
    let Some(d) = dir() else { return false };
    let _ = std::fs::create_dir_all(&d);
    let body: Vec<String> = pat.iter().map(|v| format!("{v}")).collect();
    std::fs::write(d.join(format!("{name}.txt")), body.join(" ")).is_ok()
}

pub fn delete(name: &str) -> bool {
    if SUPPLIED.contains(&name) {
        return false;
    }
    dir().is_some_and(|d| std::fs::remove_file(d.join(format!("{name}.txt"))).is_ok())
}

/// The pattern after (`step` 1) or before (-1) `current` in the menu, wrapping.
pub fn step(current: Option<&str>, step: i32) -> Option<String> {
    let list = all();
    if list.is_empty() {
        return None;
    }
    let i = current.and_then(|c| list.iter().position(|n| n == c));
    let n = list.len() as i32;
    let j = match i {
        Some(i) => (i as i32 + step).rem_euclid(n),
        None => if step > 0 { 0 } else { n - 1 },
    };
    Some(list[j as usize].clone())
}

/// What the window keeps: the pattern loaded, and the Save Pattern as… name field.
#[derive(Clone, Default)]
struct Ui {
    loaded: Option<(String, Vec<f32>)>,
    naming: Option<String>,
}

/// The pattern row under the Live / Grid switch. Returns an undo name when the grid changed.
pub fn bar(ui: &mut egui::Ui, values: &mut [f32]) -> Option<&'static str> {
    let key = egui::Id::new("arp-pattern-ui");
    let mut st: Ui = ui.data(|d| d.get_temp::<Ui>(key)).unwrap_or_default();
    let now = of(values);
    // "Custom": the grid differs from what was loaded (or nothing was)
    let custom = st.loaded.as_ref().is_none_or(|(_, p)| *p != now);
    let cur = if custom { "Custom".to_string() } else { st.loaded.as_ref().map(|l| l.0.clone()).unwrap_or_default() };
    let mut changed = None;
    let mut pick: Option<String> = None;
    ui.horizontal(|ui| {
        ui.label("Pattern");
        egui::ComboBox::from_id_salt("arp-pattern").selected_text(&cur).width(170.0).show_ui(ui, |ui| {
            if custom {
                let _ = ui.selectable_label(true, "Custom");
                ui.separator();
            }
            for n in SUPPLIED {
                if ui.selectable_label(cur == n, n).clicked() {
                    pick = Some(n.to_string());
                }
            }
            let u = user();
            if !u.is_empty() {
                ui.separator();
            }
            for n in u {
                if ui.selectable_label(cur == n, &n).clicked() {
                    pick = Some(n);
                }
            }
            ui.separator();
            if ui.button("Save Pattern as…").clicked() {
                st.naming = Some(String::new());
            }
            let user_loaded = !custom && st.loaded.as_ref().is_some_and(|l| !SUPPLIED.contains(&l.0.as_str()));
            if ui.add_enabled(user_loaded, egui::Button::new("Delete User Pattern")).clicked() {
                if let Some((n, _)) = st.loaded.take() {
                    delete(&n);
                }
            }
        });
        if ui.small_button("◀").on_hover_text("Previous Pattern").clicked() {
            pick = step(st.loaded.as_ref().map(|l| l.0.as_str()), -1);
        }
        if ui.small_button("▶").on_hover_text("Next Pattern").clicked() {
            pick = step(st.loaded.as_ref().map(|l| l.0.as_str()), 1);
        }
    });
    if let Some(name) = st.naming.as_mut() {
        let mut close = false;
        ui.horizontal(|ui| {
            let te = ui.add(egui::TextEdit::singleline(name).hint_text("Pattern name").desired_width(160.0));
            crate::widgets::focus_once(ui, &te);
            let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Save").clicked() || enter {
                let n = name.trim().to_string();
                if save(&n, &now) {
                    st.loaded = Some((n, now.clone()));
                    close = true;
                }
            }
            if ui.button("Cancel").clicked() {
                close = true;
            }
        });
        if close {
            st.naming = None;
        }
    }
    if let Some(n) = pick {
        if let Some(p) = load(&n) {
            apply(values, &p);
            st.loaded = Some((n, p));
            changed = Some("Arpeggiator Pattern");
        }
    }
    ui.data_mut(|d| d.insert_temp(key, st));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_load_save_and_step() {
        let tmp = std::env::temp_dir().join(format!("arppat-{}", std::process::id()));
        TEST_DIR.with(|t| *t.borrow_mut() = Some(tmp.clone()));
        let mut v = lg_dsp::midifx::defaults("Arpeggiator");
        let p = load("Offbeat Push").unwrap();
        apply(&mut v, &p);
        assert_eq!(of(&v), p);
        assert_eq!(v[DATA], 0.0);
        assert_eq!(v[DATA + STEP_FLOATS], 1.0);
        // supplied patterns can't be overwritten
        assert!(!save("Gallop", &p));
        assert!(save("Mine", &p));
        assert_eq!(load("Mine").unwrap(), p);
        assert_eq!(all().last().map(|s| s.as_str()), Some("Mine"));
        assert_eq!(step(Some("Mine"), 1).as_deref(), Some(SUPPLIED[0]));
        assert_eq!(step(Some(SUPPLIED[0]), -1).as_deref(), Some("Mine"));
        assert!(delete("Mine") && load("Mine").is_none());
        assert!(!delete("Gallop"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
