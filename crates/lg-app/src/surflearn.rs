//! Learn Assignment for the last-touched parameter (guide: Assign and delete controllers in Easy
//! view; Class pop-up menu parameters): after a parameter is moved in the Mixer or a plug-in
//! window, Logic Pro ▸ Control Surfaces ▸ Learn Assignment for “<parameter>” learns the next
//! controller message for exactly that parameter of that channel strip (Class Channel Strip,
//! pinned to the track; a plug-in parameter is addressed by its plug-in slot and parameter, the
//! Parameter field that only Learn sets). Plug-in parameters move between their minimum and
//! maximum as the controller goes from 0 to 1.

use std::cell::RefCell;

use lg_core::ctrlsurf::{Class, Strip, StripParam};

use crate::app::App;
use crate::automation::{self, Key};

// The parameter last moved: track, parameter.
// (the UI thread's; each test thread keeps its own)
thread_local! {
    static LAST: RefCell<Option<(usize, StripParam)>> = const { RefCell::new(None) };
}

/// The automation slot of an assignment's plug-in (0 = the instrument, n = insert n).
pub fn slot_of(insert: u8) -> u32 {
    if insert == 0 { 2 } else { insert as u32 + 2 }
}

/// The channel strip parameter an automation key stands for (Volume, Pan, Mute, Solo, plug-in
/// parameters).
pub fn param_of(key: Key) -> Option<StripParam> {
    match key.plugin {
        None => match key.param {
            automation::VOLUME => Some(StripParam::Volume),
            automation::PAN => Some(StripParam::Pan),
            automation::MUTE => Some(StripParam::Mute),
            automation::SOLO => Some(StripParam::Solo),
            _ => None,
        },
        Some((slot, id)) if slot >= 2 && slot < 2 + 256 && id < 65536 => Some(StripParam::Plugin((slot - 2) as u8, id as u16)),
        _ => None,
    }
}

/// The plug-in (name, its parameters and values, index among the strip's inserts) a parameter
/// lives in.
fn plugin(app: &App, t: usize, insert: u8) -> Option<(String, Vec<lg_dsp::Param>, Vec<f32>, Option<usize>)> {
    if insert == 0 {
        let name = app.project.as_ref()?.tracks.get(t)?.plugins.iter().find(|u| u.slot == 2).map(|u| u.name.clone()).unwrap_or_else(|| "Instrument".into());
        let (p, v) = app.engine.lock().ok()?.instrument_params(t)?;
        return Some((name, p, v, None));
    }
    let k = crate::mixstate::inserts(app, t).iter().position(|u| u.slot == slot_of(insert))?;
    let (name, p, v) = crate::pluginwin::effect_state_pub(app, t, k)?;
    Some((name, p, v, Some(k)))
}

/// The name Learn Assignment shows for a parameter.
pub fn name_of(app: &App, t: usize, p: &StripParam) -> String {
    match p {
        StripParam::Plugin(i, id) => plugin(app, t, *i).and_then(|(_, ps, _, _)| ps.iter().find(|x| x.id == *id as u32).map(|x| x.name.to_string())).unwrap_or_else(|| p.name()),
        _ => p.name(),
    }
}

/// A parameter moved (automation::record_key and plug-in windows report every move).
pub fn touched(app: &App, t: usize, key: Key) {
    if key.rel {
        return;
    }
    let _ = app;
    let Some(p) = param_of(key) else { return };
    LAST.with(|l| *l.borrow_mut() = Some((t, p)));
}

pub fn last() -> Option<(usize, StripParam)> {
    LAST.with(|l| l.borrow().clone())
}

#[cfg(test)]
pub fn clear() {
    LAST.with(|l| *l.borrow_mut() = None);
}

/// "Learn Assignment for “…”" with the last-touched parameter's name.
pub fn menu_label(app: &App, label: &str) -> Option<String> {
    if !label.starts_with("Learn Assignment for") {
        return None;
    }
    last().map(|(t, p)| format!("Learn Assignment for “{}”", name_of(app, t, &p)))
}

/// The class Learn gives the next controller: the last-touched parameter of its track.
pub fn learn_class() -> Option<Class> {
    last().map(|(t, p)| Class::Strip { strip: Strip::Pinned(t as i32), param: p })
}

/// A plug-in parameter's value 0–1.
pub fn value(app: &App, t: usize, insert: u8, id: u16) -> f32 {
    let Some((_, ps, vs, _)) = plugin(app, t, insert) else { return 0.0 };
    let Some(i) = ps.iter().position(|p| p.id == id as u32) else { return 0.0 };
    let p = &ps[i];
    ((vs[i] - p.min) / (p.max - p.min).max(1e-9)).clamp(0.0, 1.0)
}

/// Sets a plug-in parameter from 0–1.
pub fn set(app: &mut App, t: usize, insert: u8, id: u16, v: f32) {
    let Some((_, ps, _, k)) = plugin(app, t, insert) else { return };
    let Some(p) = ps.iter().find(|p| p.id == id as u32) else { return };
    let x = p.min + (p.max - p.min) * v.clamp(0.0, 1.0);
    let x = if p.unit == lg_dsp::Unit::OnOff || !p.choices.is_empty() { x.round() } else { x };
    if let Ok(mut e) = app.engine.lock() {
        match k {
            None => e.set_instrument_param(t, id as u32, x),
            Some(k) => e.set_effect_param(crate::mixer::fx_strip(t), k, id as u32, x),
        }
    }
    match k {
        None => crate::hosting::mark_changed(crate::hosting::Slot::Inst(t)),
        Some(k) => crate::mixstate::edit_inserts(app, t, |list| {
            if let Some(u) = list.get_mut(k) {
                let i = id as usize;
                if u.params.len() <= i {
                    u.params.resize(i + 1, 0.0);
                }
                u.params[i] = x;
            }
        }),
    }
    app.dirty = true;
}

// ---- pinned assignments belong to their project ----

/// Is the assignment pinned to a track (its track header controls or a plug-in instance's
/// parameters)? Those are kept with the project, the others with the app.
pub fn is_pinned(a: &lg_core::ctrlsurf::Assignment) -> bool {
    matches!(a.class, Class::Strip { strip: Strip::Pinned(_), .. })
}

/// Where a project's pinned assignments are kept (next to its other Studio settings).
pub fn pins_path(project: &std::path::Path) -> Option<std::path::PathBuf> {
    let side = crate::hosting::sidecar_path(project)?;
    Some(side.parent()?.parent()?.join("control-surface-pins").join(side.file_name()?))
}

/// The pinned assignments as saved text (one line each).
pub fn pins_text(list: &[lg_core::ctrlsurf::Assignment]) -> String {
    list.iter().filter(|a| is_pinned(a)).map(|a| format!("a\t{}\n", a.to_line())).collect()
}

/// Swaps the pinned assignments in `a` for those in `text` (the project's).
pub fn replace_pins(a: &mut lg_core::ctrlsurf::Assignments, text: &str) {
    a.list.retain(|x| !is_pinned(x));
    let loaded = lg_core::ctrlsurf::Assignments::from_text(&format!("bramble-assignments 1\n{text}"));
    a.list.extend(loaded.list.into_iter().filter(is_pinned));
}

fn write_pins(path: &std::path::Path, list: &[lg_core::ctrlsurf::Assignment]) {
    let text = pins_text(list);
    if text.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, text);
}

/// Each frame: when another project has opened, the previous project's pinned assignments are
/// written and the new project's loaded (a project without any has none). Assignments pinned
/// before this existed, still in the app's file, move into the first project opened.
pub fn sync_pins(app: &mut App) {
    if std::env::var_os("LG_SNAP").is_some() {
        return;
    }
    let cur = app.file.as_ref().and_then(|(p, _)| pins_path(p));
    let last = app.hub.surf.ext.pins_file.clone();
    if last.as_ref() == Some(&cur) {
        return;
    }
    sync_pins_to(app, last, cur);
}

pub(crate) fn sync_pins_to(app: &mut App, last: Option<Option<std::path::PathBuf>>, cur: Option<std::path::PathBuf>) {
    let a = &mut app.hub.surf.assign;
    if let Some(Some(old)) = &last {
        write_pins(old, &a.list);
    }
    match (&last, &cur) {
        // (first look: legacy pins stay until a project has its own)
        (None, Some(p)) | (Some(None), Some(p)) => match std::fs::read_to_string(p) {
            Ok(t) => replace_pins(a, &t),
            Err(_) => write_pins(p, &a.list),
        },
        (None, None) | (Some(None), None) => {}
        (Some(Some(_)), Some(p)) => replace_pins(a, &std::fs::read_to_string(p).unwrap_or_default()),
        (Some(Some(_)), None) => replace_pins(a, ""),
    }
    app.hub.surf.ext.pins_file = Some(cur);
    app.hub.surf.dirty_at = Some(std::time::Instant::now());
}

/// The open project's pinned assignments written (after an edit of the assignments).
pub fn save_pins(app: &App) {
    if std::env::var_os("LG_SNAP").is_some() {
        return;
    }
    if let Some(Some(p)) = &app.hub.surf.ext.pins_file {
        write_pins(p, &app.hub.surf.assign.list);
    }
}

// ---- a release message learned for a key or key command ----

/// What a message in Learn is, for a key or key command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// A press (or any other message): learned as usual.
    Press,
    /// The release of the button whose press was just learned: nothing new.
    ReleaseOfPress,
    /// A release with no press before it (the button was held when Learn was clicked): the
    /// assignment gets the release message.
    LoneRelease,
}

/// Classifies a learned message. Only a key or key command assignment learns releases.
pub fn phase(app: &mut App, bytes: &[u8]) -> Phase {
    let s = &mut app.hub.surf;
    if !(matches!(s.learn_class, Class::KeyCommand(_) | Class::Key(_)) || s.ll_learn) || bytes.len() < 3 {
        return Phase::Press;
    }
    let kind = bytes[0] & 0xF0;
    if !matches!(kind, 0x80 | 0x90 | 0xB0) {
        return Phase::Press;
    }
    // (a note-off and a note-on of one note are the same button)
    let id = (if kind == 0xB0 { 0xB0 } else { 0x90 }, bytes[0] & 0x0F, bytes[1]);
    let release = kind == 0x80 || bytes[2] == 0;
    if !release {
        s.ext.pressed = Some(id);
        return Phase::Press;
    }
    if s.ext.pressed.take() == Some(id) {
        Phase::ReleaseOfPress
    } else {
        LONE.with(|l| *l.borrow_mut() = true);
        Phase::LoneRelease
    }
}

/// A newly learned assignment made from a lone release message: a note-on with velocity 0 or a
/// controller at 0 triggers only at that value (a note-off, whatever its velocity).
pub fn as_release(a: &mut lg_core::ctrlsurf::Assignment, bytes: &[u8]) {
    let lone = LONE.with(|l| l.replace(false));
    if !lone || !matches!(a.class, Class::KeyCommand(_) | Class::Key(_)) {
        return;
    }
    a.value_mode = lg_core::ctrlsurf::ValueMode::Direct;
    if bytes[0] & 0xF0 != 0x80 {
        a.only = true;
        a.min = 0;
        a.max = 0;
    }
}

/// Does a key or key command assignment run for this incoming value? A release assignment runs
/// at its release value only; the others as their Value Mode says (Toggle: not at 0).
pub fn fires(a: &lg_core::ctrlsurf::Assignment, v: i32) -> bool {
    if a.only {
        return v == a.min || v == a.max;
    }
    v != 0 || a.value_mode != lg_core::ctrlsurf::ValueMode::Toggle
}

thread_local! {
    static LONE: RefCell<bool> = const { RefCell::new(false) };
}

// ---- the buttons of a supported surface as editable assignments ----

/// The Mackie Control buttons that run a command: note, Mackie's name for the button, the key
/// command, Key Repeat (Rewind and Forward repeat while held).
pub const MCU_BUTTONS: [(u8, &str, &str, bool); 17] = [
    (lg_core::ctrlsurf::mcu::F1, "F1", "Recall Screenset 1", false),
    (lg_core::ctrlsurf::mcu::F1 + 1, "F2", "Recall Screenset 2", false),
    (lg_core::ctrlsurf::mcu::F1 + 2, "F3", "Recall Screenset 3", false),
    (lg_core::ctrlsurf::mcu::F1 + 3, "F4", "Recall Screenset 4", false),
    (lg_core::ctrlsurf::mcu::F1 + 4, "F5", "Recall Screenset 5", false),
    (lg_core::ctrlsurf::mcu::F1 + 5, "F6", "Recall Screenset 6", false),
    (lg_core::ctrlsurf::mcu::F1 + 6, "F7", "Recall Screenset 7", false),
    (lg_core::ctrlsurf::mcu::PLAY, "Play", "Play", false),
    (lg_core::ctrlsurf::mcu::STOP, "Stop", "Stop", false),
    (lg_core::ctrlsurf::mcu::RECORD, "Record", "Record", false),
    (lg_core::ctrlsurf::mcu::CYCLE, "Cycle", "Toggle Cycle Mode", false),
    (lg_core::ctrlsurf::mcu::CLICK, "Click", "Toggle Metronome Click", false),
    (lg_core::ctrlsurf::mcu::UNDO, "Undo", "Undo", false),
    (lg_core::ctrlsurf::mcu::SAVE, "Save", "Save", false),
    (lg_core::ctrlsurf::mcu::MARKER, "Marker", "Create Marker", false),
    (lg_core::ctrlsurf::mcu::REWIND, "Rewind", "Rewind", true),
    (lg_core::ctrlsurf::mcu::FORWARD, "Forward", "Forward", true),
];

/// The assignments a Mackie Control on `port` is given (control name: the button's name on the
/// surface; Key Repeat where it applies, as the default key command assignments have it).
pub fn default_assignments(port: &str) -> Vec<lg_core::ctrlsurf::Assignment> {
    use lg_core::ctrlsurf::{Assignment, Tok};
    MCU_BUTTONS
        .iter()
        .map(|&(note, name, command, repeat)| {
            let mut a = Assignment::learned(port, vec![Tok::Byte(0x90), Tok::Byte(note), Tok::Lo7], Class::KeyCommand(command.into()));
            a.control_name = name.into();
            a.key_repeat = repeat;
            a
        })
        .collect()
}

/// Each frame: a Mackie Control seen for the first time gets its button assignments (a surface
/// added in Setup, or one found at start-up).
pub fn seed_defaults(app: &mut App) {
    let s = &mut app.hub.surf;
    let todo: Vec<String> = s.devices.iter().filter(|d| d.model == crate::surfaces::Model::MackieControl && !d.in_port.is_empty() && !s.ext.seeded.contains(&d.in_port)).map(|d| d.in_port.clone()).collect();
    for port in todo {
        s.assign.list.extend(default_assignments(&port));
        s.ext.seeded.insert(port);
        s.dirty_at = Some(std::time::Instant::now());
    }
}

/// Does the Mackie button `note` of device `d` run its assignment (instead of a built-in
/// action)? True once the surface has been given its assignments: a button whose assignment was
/// changed or deleted no longer does what it did.
pub fn is_default_button(app: &App, d: usize, note: u8) -> bool {
    let s = &app.hub.surf;
    s.devices.get(d).is_some_and(|dev| s.ext.seeded.contains(&dev.in_port)) && MCU_BUTTONS.iter().any(|b| b.0 == note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_touched_parameter_is_learned() {
        assert_eq!(param_of(Key::channel(automation::VOLUME)), Some(StripParam::Volume));
        assert_eq!(param_of(Key::channel(automation::PAN)), Some(StripParam::Pan));
        assert_eq!(param_of(Key::plugin(2, 5)), Some(StripParam::Plugin(0, 5)));
        assert_eq!(param_of(Key::plugin(4, 7)), Some(StripParam::Plugin(2, 7)));
        assert_eq!(slot_of(0), 2);
        assert_eq!(slot_of(2), 4);
        let app = crate::tm::test_app();
        clear();
        assert_eq!(menu_label(&app, "Learn Assignment for “Solo”"), None);
        touched(&app, 1, Key::channel(automation::PAN));
        assert_eq!(menu_label(&app, "Learn Assignment for “Solo”").as_deref(), Some("Learn Assignment for “Pan”"));
        assert_eq!(learn_class(), Some(Class::Strip { strip: Strip::Pinned(1), param: StripParam::Pan }));
        // relative (trim) curves don't count
        touched(&app, 0, Key { rel: true, ..Key::channel(automation::VOLUME) });
        assert_eq!(learn_class(), Some(Class::Strip { strip: Strip::Pinned(1), param: StripParam::Pan }));
        clear();
    }

    #[test]
    fn pinned_assignments_are_saved_with_the_project_and_work_only_there() {
        use lg_core::ctrlsurf::{parse_msg, Assignment};
        let dir = std::env::temp_dir().join(format!("lg-pins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (pa, pb) = (dir.join("a.txt"), dir.join("b.txt"));
        let mut app = crate::tm::test_app();
        let pinned = Assignment::learned("p", parse_msg("B0 10 xx"), Class::Strip { strip: Strip::Pinned(1), param: StripParam::Pan });
        let plain = Assignment::learned("p", parse_msg("B0 11 xx"), Class::Strip { strip: Strip::Selected, param: StripParam::Volume });
        app.hub.surf.assign.list = vec![plain.clone(), pinned.clone()];
        // project A opens (nothing saved for it yet: the pin is kept and written)
        sync_pins_to(&mut app, Some(None), Some(pa.clone()));
        assert!(pa.exists());
        // project B opens: A's pin written, B has none, the unpinned assignment stays
        sync_pins_to(&mut app, Some(Some(pa.clone())), Some(pb.clone()));
        assert_eq!(app.hub.surf.assign.list.len(), 1);
        assert!(!is_pinned(&app.hub.surf.assign.list[0]));
        // a pin made in B stays out of A
        let b_pin = Assignment::learned("p", parse_msg("B0 12 xx"), Class::Strip { strip: Strip::Pinned(0), param: StripParam::Volume });
        app.hub.surf.assign.list.push(b_pin);
        sync_pins_to(&mut app, Some(Some(pb.clone())), Some(pa.clone()));
        assert_eq!(app.hub.surf.assign.list.iter().filter(|a| is_pinned(a)).count(), 1);
        assert!(app.hub.surf.assign.list.iter().any(|a| a.class == pinned.class));
        // the text is only the pinned ones
        assert_eq!(pins_text(&app.hub.surf.assign.list).lines().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_release_message_is_learned_by_holding_the_button_while_clicking_learn() {
        let ctx = egui::Context::default();
        let mut app = crate::tm::test_app();
        let s = &mut app.hub.surf;
        s.loaded = true;
        s.ignore_notes = false;
        s.learn = true;
        s.learn_class = Class::KeyCommand("Play".into());
        s.assign.list.clear();
        // the button is held when Learn is clicked: the first message is its release
        crate::surfaces::midi_in(&mut app, &ctx, 99, &[0x90, 60, 0]);
        let list = &app.hub.surf.assign.list;
        assert_eq!(list.len(), 1);
        assert!(list[0].only && list[0].min == 0 && list[0].max == 0);
        assert!(fires(&list[0], 0));
        assert!(!fires(&list[0], 127), "the press doesn't run a release assignment");
        // a press then its release: one ordinary assignment, the release ignored
        crate::surfaces::midi_in(&mut app, &ctx, 99, &[0x90, 61, 127]);
        crate::surfaces::midi_in(&mut app, &ctx, 99, &[0x90, 61, 0]);
        let list = &app.hub.surf.assign.list;
        assert_eq!(list.len(), 2);
        assert!(!list[1].only && fires(&list[1], 127));
    }

    #[test]
    fn supported_surface_buttons_are_assignments_that_can_be_changed() {
        use crate::surfaces::{Device, Model};
        let ctx = egui::Context::default();
        let mut app = crate::tm::test_app();
        let s = &mut app.hub.surf;
        s.loaded = true;
        s.assign.list.clear();
        // (hermetic: no surfaces from the user's own setup)
        s.devices.clear();
        s.devices.push(Device { model: Model::MackieControl, in_port: "MCU".into(), out_port: String::new(), row: 0, col: 0, color: 0, version: String::new(), transport_click: false, touchless: false, backlight_min: 0, serial: String::new(), touch_sens: 3, light: Default::default() });
        seed_defaults(&mut app);
        let list = app.hub.surf.assign.list.clone();
        assert_eq!(list.len(), MCU_BUTTONS.len());
        // named as the surface names them, Rewind and Forward repeat while held
        let rew = list.iter().find(|a| a.control_name == "Rewind").unwrap();
        assert!(rew.key_repeat && list.iter().find(|a| a.control_name == "Forward").unwrap().key_repeat);
        assert!(!list.iter().find(|a| a.control_name == "Play").unwrap().key_repeat);
        // once only
        seed_defaults(&mut app);
        assert_eq!(app.hub.surf.assign.list.len(), MCU_BUTTONS.len());
        assert!(is_default_button(&app, 0, lg_core::ctrlsurf::mcu::PLAY));
        assert!(!is_default_button(&app, 0, lg_core::ctrlsurf::mcu::SHIFT));
        // Play pressed runs its assignment; reassigned to Stop-or-else, the button follows it
        assert!(!app.playing());
        crate::surfaces::mcu_press(&mut app, &ctx, 0, lg_core::ctrlsurf::mcu::PLAY);
        assert!(!app.playing(), "the built-in action stepped aside");
        crate::surfaces::assignments_test(&mut app, &ctx, "MCU", &[0x90, lg_core::ctrlsurf::mcu::PLAY, 127]);
        assert!(app.playing(), "the Play assignment runs");
        let i = app.hub.surf.assign.list.iter().position(|a| a.control_name == "Play").unwrap();
        app.hub.surf.assign.list[i].class = Class::KeyCommand("Stop".into());
        crate::surfaces::mcu_press(&mut app, &ctx, 0, lg_core::ctrlsurf::mcu::PLAY);
        crate::surfaces::assignments_test(&mut app, &ctx, "MCU", &[0x90, lg_core::ctrlsurf::mcu::PLAY, 127]);
        assert!(!app.playing(), "the Play button now stops");
    }
}
