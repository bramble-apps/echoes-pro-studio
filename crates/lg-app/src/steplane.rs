//! Step Editor lanes, part 2: Convert Lane (the dialog with source and target parameters and the
//! quantize checkbox), moving and copying steps between lanes (Finger tool, Option-Shift drag,
//! Cut / Copy / Paste, nudging), Meta lanes, automatic lane names, Auto Define and Create
//! Multiple Lanes' All button.
//!
//! Moving, copying or converting keeps an event's value but makes it the target lane's event
//! type (a note becomes a controller whose value is the velocity, and back).

use egui::{Align2, Context};
use lg_core::events::{Control, Note};
use lg_core::Region;

use crate::app::App;
use crate::focus::Area;
use crate::stepedit::{self, hit, Ev, Lane};

pub const COMMANDS: &[&str] = &[
    "Copy", "Cut", "Paste",
    "Nudge Region/Event Position Right by Nudge Value", "Nudge Region/Event Position Left by Nudge Value",
    "Nudge Region/Event Position Right by Tick", "Nudge Region/Event Position Left by Tick",
    "Nudge Region/Event Position Right by Division", "Nudge Region/Event Position Left by Division",
    "Nudge Region/Event Position Right by Beat", "Nudge Region/Event Position Left by Beat",
    "Nudge Region/Event Position Right by Bar", "Nudge Region/Event Position Left by Bar",
    "Nudge Region/Event Position Right by SMPTE Frame", "Nudge Region/Event Position Left by SMPTE Frame",
    "Nudge Region/Event Position Right by 1/2 SMPTE Frame", "Nudge Region/Event Position Left by 1/2 SMPTE Frame",
    "Nudge Region/Event Position Right by 5 SMPTE Frames", "Nudge Region/Event Position Left by 5 SMPTE Frames",
    "Nudge Region/Event Position Right by SMPTE Bit", "Nudge Region/Event Position Left by SMPTE Bit",
    "Nudge Region/Event Position Right by Sample", "Nudge Region/Event Position Left by Sample",
    "Nudge Region/Event Position Right by 1 ms", "Nudge Region/Event Position Left by 1 ms",
    "Nudge Region/Event Position Right by 10 ms", "Nudge Region/Event Position Left by 10 ms",
];

/// The Meta lanes' First Data Byte pop-up: the meta functions Studio knows.
pub const META_NUMBERS: [u8; 5] = [crate::evsysex::SEND_BYTE, crate::evsysex::SCREENSET, crate::evsysex::PROJECT_SELECT, crate::evsysex::MAPSET_VALUE, crate::evsysex::MAPSET_POSITION];

/// The grids the Convert dialog offers (ticks, 960 to the quarter).
pub const GRIDS: [(&str, u32); 6] = [("1/4 Note", 960), ("1/8 Note", 480), ("1/16 Note", 240), ("1/32 Note", 120), ("1/64 Note", 60), ("1/128 Note", 30)];

pub fn grid_name(g: u32) -> String {
    GRIDS.iter().find(|x| x.1 == g).map_or_else(|| format!("{g} ticks"), |x| x.0.to_string())
}

/// A Lane inspector's lane name when the lane has no name of its own: a named controller's or
/// meta function's name, a mapped instrument's note name, a pressure / program type's name.
pub fn auto_name(l: &Lane, mapped: Option<&[String]>, drums: bool) -> String {
    match l.status {
        0x90 => mapped
            .and_then(|m| m.get(l.pitch as usize).cloned())
            .filter(|n| !n.is_empty())
            .or_else(|| drums.then(|| crate::stepseq::drum_name(l.pitch).map(str::to_string)).flatten())
            .unwrap_or_else(|| crate::app::note_name(l.pitch)),
        0xB0 => match crate::evlist::cc_name(l.pitch) {
            "" => format!("Controller {}", l.pitch),
            n => n.to_string(),
        },
        0xFF => crate::evsysex::meta_name(l.pitch),
        0xD0 => "Channel Pressure".into(),
        0xA0 => format!("{} Pressure", crate::app::note_name(l.pitch)),
        0xC0 => "Program".into(),
        0xE0 => "Pitch Bend".into(),
        _ => l.name.clone(),
    }
}

/// Whether a lane's name is one Studio gave it (so a change of type or number renames it).
fn is_auto(l: &Lane, mapped: Option<&[String]>) -> bool {
    l.name.is_empty() || l.name == auto_name(l, mapped, false) || l.name == auto_name(l, mapped, true) || l.name.starts_with("Controller ") || l.name.starts_with("Meta Event ")
}

/// Changes a lane's Status (Meta lanes start on Project Select), renaming it when its name was
/// automatic.
pub fn set_status(l: &mut Lane, v: u8, mapped: Option<&[String]>) {
    let auto = is_auto(l, mapped);
    l.status = v;
    if v == 0xFF && !META_NUMBERS.contains(&l.pitch) {
        l.pitch = crate::evsysex::PROJECT_SELECT;
    }
    if matches!(v, 0xB0 | 0xFF) {
        l.use_number = true;
    }
    if l.status != 0x90 && l.pen == 1 {
        l.pen = 0;
    }
    if auto {
        l.name = auto_name(l, mapped, false);
    }
}

/// Changes a lane's First Data Byte, renaming it when its name was automatic.
pub fn set_number(l: &mut Lane, n: u8, mapped: Option<&[String]>, drums: bool) {
    let auto = is_auto(l, mapped) || (drums && l.status == 0x90);
    l.pitch = n.min(127);
    if auto {
        l.name = auto_name(l, mapped, drums);
    }
}

/// Dragging the value beside Status vertically: every 8 points moves one event type (up: the
/// next). `acc` keeps the part of a step not yet made.
pub fn drag_status(acc: &mut f32, dy: f32, cur: usize, n: usize) -> usize {
    *acc -= dy;
    let k = (*acc / 8.0).trunc();
    *acc -= k * 8.0;
    (cur as i32 + k as i32).clamp(0, n as i32 - 1) as usize
}

/// The Status value as a vertical drag handle; the new index when it moved.
pub fn status_drag(ui: &mut egui::Ui, cur: usize, names: &[&str]) -> Option<usize> {
    let r = ui.add(egui::Label::new(egui::RichText::new(format!("{} ↕", names[cur])).strong()).sense(egui::Sense::drag()));
    let r = r.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text("Drag up or down to choose the event type");
    let id = r.id.with("acc");
    let mut acc: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    if r.dragged() {
        let n = drag_status(&mut acc, r.drag_delta().y, cur, names.len());
        ui.data_mut(|d| d.insert_temp(id, acc));
        return (n != cur).then_some(n);
    }
    ui.data_mut(|d| d.insert_temp(id, 0.0f32));
    None
}

/// The notes of the track's mapped instrument, by key (None: the track isn't routed to one).
pub fn mapped_names(app: &App) -> Option<Vec<String>> {
    let (t, _) = app.selected_region?;
    let obj = app.hub.env.track_obj.get(&t).and_then(|id| app.hub.env.env.obj(*id)).filter(|o| o.kind == lg_core::environment::Kind::MappedInstrument)?;
    Some((0..128u8).map(|n| obj.map_row(n).name).collect())
}

/// Renaming a note lane renames that key in the track's mapped instrument.
pub fn rename_mapped_note(app: &mut App, pitch: u8, name: &str) -> bool {
    let Some((t, _)) = app.selected_region else { return false };
    let Some(id) = app.hub.env.track_obj.get(&t).copied() else { return false };
    let Some(o) = app.hub.env.env.obj_mut(id).filter(|o| o.kind == lg_core::environment::Kind::MappedInstrument) else { return false };
    let mut r = o.map_row(pitch);
    r.name = name.chars().take(12).collect();
    o.set_map_row(pitch, &r);
    true
}

// ---- moving, copying and converting steps -------------------------------------------------

/// What an event keeps when it becomes another type.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub value: u8,
    /// A note's length.
    pub len: Option<u32>,
    pub ch: u8,
    /// A note's pitch or a controller's number.
    pub number: u8,
    /// Ticks after its step's place (the lane's Delay not counted).
    pub off: i64,
}

/// A step's clipboard entry: lane, ticks after the first step, its event.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipStep {
    pub lane: usize,
    pub rel: u32,
    pub item: Item,
}

fn item_of(rg: &Region, ev: Ev, from: &Lane, cell: u32) -> Item {
    let base = cell as i64 + from.delay as i64;
    match ev {
        Ev::Note(i) => {
            let n = &rg.notes[i];
            Item { value: n.velocity, len: Some(n.len), ch: n.channel, number: n.pitch, off: n.pos as i64 - base }
        }
        Ev::Ctl(i) => {
            let e = &rg.ext.events[i];
            Item { value: e.value, len: None, ch: e.channel, number: e.number, off: (rg.start + e.pos) as i64 - base }
        }
    }
}

fn numbered(status: u8) -> bool {
    matches!(status, 0xB0 | 0xA0 | 0xFF)
}

/// Makes the event `it` as a step of lane `to` whose place is `cell` (song ticks): the target's
/// type, the value kept.
fn put(rg: &mut Region, to: &Lane, cell: u32, it: &Item, grid: u32) {
    let at = (cell as i64 + to.delay as i64 + it.off).max(0) as u32;
    let ch = to.channel.unwrap_or(it.ch);
    if to.status == 0x90 {
        let pitch = if to.use_number { to.pitch } else { it.number };
        let len = it.len.unwrap_or(if to.len > 0 { to.len } else { stepedit::lane_grid(to, grid) });
        rg.notes.push(Note { channel: ch, pitch, velocity: it.value.max(1), pos: at, len, muted: false });
    } else {
        let number = if numbered(to.status) { if to.use_number { to.pitch } else { it.number } } else { 0 };
        rg.ext.events.push(Control { kind: to.status, channel: ch, pos: at.saturating_sub(rg.start), number, value: it.value.min(127) });
    }
}

fn finish(rg: &mut Region) {
    rg.notes.sort_by_key(|n| (n.pos, n.pitch));
    rg.ext.events.sort_by_key(|e| e.pos);
}

fn remove(rg: &mut Region, evs: &[Ev]) {
    let mut notes: Vec<usize> = evs.iter().filter_map(|e| if let Ev::Note(i) = e { Some(*i) } else { None }).collect();
    let mut ctls: Vec<usize> = evs.iter().filter_map(|e| if let Ev::Ctl(i) = e { Some(*i) } else { None }).collect();
    notes.sort_unstable_by(|a, b| b.cmp(a));
    notes.dedup();
    ctls.sort_unstable_by(|a, b| b.cmp(a));
    ctls.dedup();
    for i in notes {
        rg.notes.remove(i);
    }
    for i in ctls {
        rg.ext.events.remove(i);
    }
}

/// The events behind the steps (lane, step position), each once.
fn gather(rg: &Region, lanes: &[Lane], steps: &[(usize, u32)], grid: u32) -> Vec<(usize, u32, Ev)> {
    let mut out: Vec<(usize, u32, Ev)> = Vec::new();
    for &(k, q) in steps {
        if let Some((ev, _)) = lanes.get(k).and_then(|l| hit(l, rg, q, stepedit::lane_grid(l, grid))) {
            if !out.iter().any(|o| o.2 == ev) {
                out.push((k, q, ev));
            }
        }
    }
    out
}

/// Moves (or, with `copy`, copies) steps `dk` lanes and `dp` ticks: each keeps its value and
/// becomes its new lane's event type. Returns where the steps are now (lane, position).
pub fn move_steps(rg: &mut Region, lanes: &[Lane], steps: &[(usize, u32)], dk: i64, dp: i64, copy: bool, grid: u32) -> Vec<(usize, u32)> {
    let grid = grid.max(1);
    let got = gather(rg, lanes, steps, grid);
    let items: Vec<(usize, u32, Item)> = got.iter().map(|&(k, q, ev)| (k, q, item_of(rg, ev, &lanes[k], q))).collect();
    if !copy {
        remove(rg, &got.iter().map(|g| g.2).collect::<Vec<_>>());
    }
    let mut placed = Vec::new();
    for (k, q, it) in items {
        let nk = k as i64 + dk;
        if nk < 0 || nk as usize >= lanes.len() {
            continue;
        }
        let nq = (q as i64 + dp).max(rg.start as i64) as u32;
        put(rg, &lanes[nk as usize], nq, &it, grid);
        placed.push((nk as usize, nq));
    }
    finish(rg);
    placed
}

/// Every event on lane `l` (any position).
fn all_on(rg: &Region, l: &Lane) -> Vec<Ev> {
    let ch = |c: u8| l.channel.is_none_or(|x| x == c);
    if l.status == 0x90 {
        return rg.notes.iter().enumerate().filter(|(_, n)| (!l.use_number || n.pitch == l.pitch) && ch(n.channel)).map(|(i, _)| Ev::Note(i)).collect();
    }
    let by_number = l.use_number && numbered(l.status);
    rg.ext.events.iter().enumerate().filter(|(_, e)| e.kind == l.status && (!by_number || e.number == l.pitch) && ch(e.channel)).map(|(i, _)| Ev::Ctl(i)).collect()
}

/// Lanes ▸ Convert Lane: every event on `from` becomes an event of lane `to` (its type, data
/// byte, channel and Delay), values kept. With `quant` (a grid in ticks) the step positions are
/// quantized to that grid first, the target's Delay added after. Returns how many were converted.
pub fn convert_lane(rg: &mut Region, from: &Lane, to: &Lane, quant: Option<u32>, grid: u32) -> usize {
    let grid = grid.max(1);
    let evs = all_on(rg, from);
    let items: Vec<(u32, Item)> = evs
        .iter()
        .map(|&ev| {
            let pos = match ev {
                Ev::Note(i) => rg.notes[i].pos as i64,
                Ev::Ctl(i) => (rg.start + rg.ext.events[i].pos) as i64,
            };
            let rel = (pos - from.delay as i64 - rg.start as i64).max(0);
            match quant {
                Some(q) => {
                    let q = q.max(1) as i64;
                    let cell = rg.start + ((rel + q / 2) / q * q) as u32;
                    let mut it = item_of(rg, ev, from, cell);
                    it.off = 0;
                    (cell, it)
                }
                None => {
                    let cell = rg.start + (rel / grid as i64 * grid as i64) as u32;
                    (cell, item_of(rg, ev, from, cell))
                }
            }
        })
        .collect();
    remove(rg, &evs);
    let n = items.len();
    for (cell, it) in items {
        put(rg, to, cell, &it, quant.unwrap_or(grid));
    }
    finish(rg);
    n
}

/// Moves the steps' events by `to(position)` (song ticks), keeping their lanes: the nudge key
/// commands. Returns the steps' new places.
pub fn shift_steps(rg: &mut Region, lanes: &[Lane], steps: &[(usize, u32)], grid: u32, to: impl Fn(u32) -> u32) -> Vec<(usize, u32)> {
    let grid = grid.max(1);
    let mut out = Vec::new();
    for (k, q, ev) in gather(rg, lanes, steps, grid) {
        let d = lanes[k].delay as i64;
        let pos = match ev {
            Ev::Note(i) => {
                let n = &mut rg.notes[i];
                n.pos = to(n.pos);
                n.pos
            }
            Ev::Ctl(i) => {
                let e = &mut rg.ext.events[i];
                let song = to(rg.start + e.pos);
                e.pos = song.saturating_sub(rg.start);
                song
            }
        };
        let _ = q;
        let rel = (pos as i64 - d - rg.start as i64).max(0) as u32;
        out.push((k, rg.start + rel / grid * grid));
    }
    finish(rg);
    out
}

/// The clipboard for steps: lane, distance from the first step, event.
pub fn copy_steps(rg: &Region, lanes: &[Lane], steps: &[(usize, u32)], grid: u32) -> Vec<ClipStep> {
    let got = gather(rg, lanes, steps, grid.max(1));
    let first = got.iter().map(|g| g.1).min().unwrap_or(0);
    got.iter().map(|&(k, q, ev)| ClipStep { lane: k, rel: q - first, item: item_of(rg, ev, &lanes[k], q) }).collect()
}

/// Pastes the clipboard with its first step at `at` (song ticks, snapped to the grid), on the
/// lanes it came from, values as they were. Returns the new steps.
pub fn paste_steps(rg: &mut Region, lanes: &[Lane], clip: &[ClipStep], at: u32, grid: u32) -> Vec<(usize, u32)> {
    let grid = grid.max(1);
    let at = rg.start + at.saturating_sub(rg.start) / grid * grid;
    let mut out = Vec::new();
    for c in clip {
        if let Some(l) = lanes.get(c.lane) {
            put(rg, l, at + c.rel, &c.item, grid);
            out.push((c.lane, at + c.rel));
        }
    }
    finish(rg);
    out
}

// ---- lanes from events (Auto Define, Create Multiple Lanes' All) -----------------------------

/// A lane for an event type: Note (key `number`), Control / P-Press / Meta (number), the others.
pub fn lane_for(status: u8, number: u8, mapped: Option<&[String]>, drums: bool) -> Lane {
    let mut l = stepedit::lane(number, drums);
    l.status = status;
    l.use_number = status == 0x90 || numbered(status);
    if status != 0x90 {
        l.pitch = if numbered(status) { number } else { 0 };
    }
    l.name = auto_name(&l, mapped, drums);
    l
}

/// Whether lane `l` is the one for this event type.
pub fn lane_matches(l: &Lane, status: u8, number: u8) -> bool {
    l.status == status && (!numbered(status) && status != 0x90 || !l.use_number || l.pitch == number)
}

/// Auto Define: the lane for an event type, made when the Lane Set has none; otherwise the
/// existing lane (never a duplicate). Returns its index and whether it was just made.
pub fn define_lane(lanes: &mut Vec<Lane>, after: Option<usize>, status: u8, number: u8, mapped: Option<&[String]>, drums: bool) -> (usize, bool) {
    if let Some(k) = lanes.iter().position(|l| lane_matches(l, status, number)) {
        return (k, false);
    }
    let at = after.map_or(lanes.len(), |k| (k + 1).min(lanes.len()));
    lanes.insert(at, lane_for(status, number, mapped, drums));
    (at, true)
}

/// Create Multiple Lanes ▸ All: a lane for every event type in the region the Lane Set lacks
/// (notes by key from the highest, then the other types).
pub fn all_event_lanes(rg: &Region, lanes: &[Lane], mapped: Option<&[String]>, drums: bool) -> Vec<Lane> {
    let mut want: Vec<(u8, u8)> = rg.notes.iter().map(|n| (0x90u8, n.pitch)).collect();
    want.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    let mut other: Vec<(u8, u8)> = rg.ext.events.iter().map(|e| (e.kind, if numbered(e.kind) { e.number } else { 0 })).collect();
    other.sort_unstable();
    want.extend(other);
    want.dedup();
    let mut out: Vec<Lane> = Vec::new();
    for (s, n) in want {
        if !lanes.iter().chain(out.iter()).any(|l| lane_matches(l, s, n)) {
            out.push(lane_for(s, n, mapped, drums));
        }
    }
    out
}

/// The event types the selection holds: notes (0x90, key) and Event List events (kind, number).
pub fn selection_types(rg: &Region, notes: &[usize], events: &[usize]) -> Vec<(u8, u8)> {
    let mut v: Vec<(u8, u8)> = notes.iter().filter_map(|&i| rg.notes.get(i)).map(|n| (0x90, n.pitch)).collect();
    v.extend(events.iter().filter_map(|&i| rg.ext.events.get(i)).map(|e| (e.kind, if numbered(e.kind) { e.number } else { 0 })));
    v.sort_unstable();
    v.dedup();
    v
}

/// A new lane made from the selected one (Create Lane, Create Multiple Lanes): its parameters
/// copied; a Note lane moves a key down (or takes `key`).
pub fn new_lane_like(sel: Option<&Lane>, key: Option<u8>, mapped: Option<&[String]>, drums: bool) -> Lane {
    let mut n = match sel {
        Some(l) => Lane { hihat: false, ..l.clone() },
        None => stepedit::lane(key.unwrap_or(60), drums),
    };
    if let Some(p) = key {
        n.status = 0x90;
        n.use_number = true;
        n.pitch = p;
    } else if sel.is_some() && n.status == 0x90 {
        n.pitch = n.pitch.saturating_sub(1);
    }
    n.name = auto_name(&n, mapped, drums);
    n
}

// ---- the Convert Lane dialog -------------------------------------------------------------

/// Convert Lane…: the source lane's parameters (left) and the target's (right, starting equal).
#[derive(Clone, Debug)]
pub struct ConvertDlg {
    pub k: usize,
    pub from: Lane,
    pub to: Lane,
    pub grid_from: u32,
    pub grid_to: u32,
    pub quant: bool,
}

pub fn open_convert(ctx: &Context) {
    let g = stepedit::state(ctx).grid;
    let grid = if g == 0 { 240 } else { g };
    let sel = stepedit::lanes_mut(ctx, |l, sel| sel.first().and_then(|&k| l.get(k).cloned().map(|x| (k, x))));
    if let Some((k, l)) = sel {
        let grid = stepedit::lane_grid(&l, grid);
        stepedit::with(ctx, |s| s.convert = Some(ConvertDlg { k, from: l.clone(), to: l, grid_from: grid, grid_to: grid, quant: false }));
    }
}

fn status_name(s: u8) -> &'static str {
    stepedit::STATUS.iter().find(|x| x.1 == s).map_or("?", |x| x.0)
}

fn data1_text(l: &Lane) -> String {
    if !l.use_number || !matches!(l.status, 0x90 | 0xB0 | 0xA0 | 0xC0 | 0xFF) {
        return "Off".into();
    }
    match l.status {
        0x90 | 0xA0 => crate::app::note_name(l.pitch),
        0xFF => crate::evsysex::meta_name(l.pitch),
        _ => l.pitch.to_string(),
    }
}

/// The dialog; OK converts the lane's events, one undo step.
pub fn convert_dialog(app: &mut App, ctx: &Context) {
    let Some(mut d) = stepedit::state(ctx).convert else { return };
    let mapped = mapped_names(app);
    let mut done: Option<bool> = None;
    egui::Window::new("Convert Lane").collapsible(false).resizable(false).show(ctx, |ui| {
        egui::Grid::new("se-convert").num_columns(3).spacing(egui::vec2(14.0, 6.0)).show(ui, |ui| {
            ui.label("");
            ui.label(egui::RichText::new("Lane").strong());
            ui.label(egui::RichText::new("To").strong());
            ui.end_row();
            ui.label("Status");
            ui.label(status_name(d.from.status));
            egui::ComboBox::from_id_salt("cv-status").selected_text(status_name(d.to.status)).width(90.0).show_ui(ui, |ui| {
                for (n, v) in stepedit::STATUS {
                    if ui.selectable_label(*v == d.to.status, *n).clicked() && *v != d.to.status {
                        set_status(&mut d.to, *v, mapped.as_deref());
                    }
                }
            });
            ui.end_row();
            ui.label("First Data Byte");
            ui.label(data1_text(&d.from));
            ui.add_enabled_ui(matches!(d.to.status, 0x90 | 0xB0 | 0xA0 | 0xC0 | 0xFF), |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.to.use_number, "");
                    let mut v = d.to.pitch as i32;
                    let pitch = matches!(d.to.status, 0x90 | 0xA0);
                    if ui.add_enabled(d.to.use_number, egui::DragValue::new(&mut v).range(0..=127).custom_formatter(move |x, _| if pitch { crate::app::note_name(x as u8) } else { format!("{x:.0}") })).changed() {
                        set_number(&mut d.to, v as u8, mapped.as_deref(), false);
                    }
                });
            });
            ui.end_row();
            ui.label("Channel");
            ui.label(d.from.channel.map_or("All".to_string(), |c| format!("{}", c + 1)));
            egui::ComboBox::from_id_salt("cv-ch").selected_text(d.to.channel.map_or("All".to_string(), |c| format!("{}", c + 1))).width(60.0).show_ui(ui, |ui| {
                if ui.selectable_label(d.to.channel.is_none(), "All").clicked() {
                    d.to.channel = None;
                }
                for c in 0..16u8 {
                    if ui.selectable_label(d.to.channel == Some(c), format!("{}", c + 1)).clicked() {
                        d.to.channel = Some(c);
                    }
                }
            });
            ui.end_row();
            ui.label("Delay");
            ui.label(format!("{} tk", d.from.delay));
            ui.add(egui::DragValue::new(&mut d.to.delay).range(-960..=960).suffix(" tk"));
            ui.end_row();
            ui.label("Grid");
            ui.label(grid_name(d.grid_from));
            egui::ComboBox::from_id_salt("cv-grid").selected_text(grid_name(d.grid_to)).width(90.0).show_ui(ui, |ui| {
                for (n, g) in GRIDS {
                    if ui.selectable_label(g == d.grid_to, n).clicked() {
                        d.grid_to = g;
                    }
                }
            });
            ui.end_row();
        });
        ui.checkbox(&mut d.quant, "Quantize Events").on_hover_text("Quantize the steps' positions to the target grid, including its Delay");
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(true);
            }
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = Some(false);
            }
        });
    });
    if done.is_none() {
        stepedit::with(ctx, |s| s.convert = Some(d));
        return;
    }
    stepedit::with(ctx, |s| s.convert = None);
    if done != Some(true) {
        return;
    }
    let Some((t, r, _)) = stepedit::region(app) else { return };
    app.checkpoint("Convert Lane");
    let quant = d.quant.then_some(d.grid_to);
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        convert_lane(rg, &d.from, &d.to, quant, d.grid_from);
    }
    let to = d.to.clone();
    stepedit::lanes_mut(ctx, |l, _| {
        if let Some(x) = l.get_mut(d.k) {
            *x = to;
        }
    });
    app.selected_notes.clear();
    stepedit::with(ctx, |s| s.sel_steps.clear());
    app.after_edit();
}

// ---- key commands and per-frame hooks -----------------------------------------------------

fn nudge_pos(app: &App, unit: &str, right: bool, pos: u32) -> u32 {
    let sig = app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32);
    let bar = app.bar_ticks();
    let beat = bar / sig;
    let ticks = match unit {
        "Nudge Value" => Some(crate::settings8::nudge_ticks(app)),
        "Tick" => Some(1),
        "Division" => Some((beat / 4).max(1)),
        "Beat" => Some(beat),
        "Bar" => Some(bar),
        _ => None,
    };
    if let Some(t) = ticks {
        return (pos as i64 + if right { t as i64 } else { -(t as i64) }).max(0) as u32;
    }
    let (_, fps, _) = crate::projsettings::smpte_real(&app.proj);
    let rate = app.project.as_ref().map_or(48_000, |p| p.sample_rate.max(1)) as f64;
    match crate::nudgetime::unit_seconds(unit, fps, rate) {
        Some(s) => crate::nudgetime::moved(app, pos, if right { s } else { -s }),
        None => pos,
    }
}

/// Cut, Copy, Paste and the position nudges with the selected steps and the Step Editor in key
/// focus. False when they don't apply (the other editors' handling goes on).
pub fn step_keys(app: &mut App, ctx: &Context, name: &str) -> bool {
    let nudge = name.strip_prefix("Nudge Region/Event Position ");
    if !(matches!(name, "Copy" | "Cut" | "Paste") || nudge.is_some()) || crate::focus::area(app) != Area::StepEditor {
        return false;
    }
    let st = stepedit::state(ctx);
    let Some((t, r, rg)) = stepedit::region(app).filter(|_| st.open) else { return false };
    let lanes = st.sets.get(st.set).map(|s| s.1.clone()).unwrap_or_default();
    let grid = if st.grid == 0 { 240 } else { st.grid };
    let set_sel = |app: &mut App, steps: Vec<(usize, u32)>| {
        if let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) {
            app.selected_notes = steps.iter().filter_map(|&(k, q)| match hit(lanes.get(k)?, rg, q, grid)? {
                (Ev::Note(i), _) => Some(i),
                _ => None,
            }).collect();
        }
        stepedit::with(ctx, |s| s.sel_steps = steps);
    };
    match name {
        "Copy" | "Cut" => {
            if st.sel_steps.is_empty() {
                return false;
            }
            let clip = copy_steps(&rg, &lanes, &st.sel_steps, grid);
            if clip.is_empty() {
                return false;
            }
            stepedit::with(ctx, |s| s.step_clip = clip);
            if name == "Cut" {
                app.checkpoint("Cut Steps");
                let steps = st.sel_steps.clone();
                if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                    let got = gather(x, &lanes, &steps, grid);
                    remove(x, &got.iter().map(|g| g.2).collect::<Vec<_>>());
                }
                set_sel(app, Vec::new());
                app.after_edit();
            }
            true
        }
        "Paste" => {
            if st.step_clip.is_empty() {
                return false;
            }
            app.checkpoint("Paste Steps");
            let at = app.position() as u32;
            let mut placed = Vec::new();
            if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                placed = paste_steps(x, &lanes, &st.step_clip, at, grid);
            }
            set_sel(app, placed);
            app.after_edit();
            true
        }
        _ => {
            let Some(rest) = nudge else { return false };
            let (right, unit) = match (rest.strip_prefix("Right by "), rest.strip_prefix("Left by ")) {
                (Some(u), _) => (true, u),
                (_, Some(u)) => (false, u),
                _ => return false,
            };
            if st.sel_steps.is_empty() {
                return false;
            }
            app.checkpoint("Nudge");
            let steps = st.sel_steps.clone();
            let mut placed = Vec::new();
            // (positions are computed from the project's tempo map before the region is borrowed)
            let positions: Vec<(u32, u32)> = rg.notes.iter().map(|n| n.pos).chain(rg.ext.events.iter().map(|e| rg.start + e.pos)).map(|p| (p, nudge_pos(app, unit, right, p))).collect();
            if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                placed = shift_steps(x, &lanes, &steps, grid, |p| positions.iter().find(|m| m.0 == p).map_or(p, |m| m.1));
            }
            set_sel(app, placed);
            app.after_edit();
            true
        }
    }
}

/// Auto Define: when the selection (notes, Event List events) changes with Auto Define on, a
/// lane is added for each event type it holds that the Lane Set lacks; an existing lane is
/// scrolled into view instead.
pub fn auto_define(app: &mut App, ctx: &Context) {
    let st = stepedit::state(ctx);
    if !st.open || !st.auto_define {
        return;
    }
    let Some((_, _, rg)) = stepedit::region(app) else { return };
    let types = selection_types(&rg, &app.selected_notes, &crate::evlist::state(ctx).sel_ev);
    if types == st.auto_sig {
        return;
    }
    stepedit::with(ctx, |s| s.auto_sig = types.clone());
    if types.is_empty() {
        return;
    }
    let drums = stepedit::drum_region(app);
    let mapped = mapped_names(app);
    let mut last = None;
    stepedit::lanes_mut(ctx, |l, sel| {
        for &(s, n) in &types {
            last = Some(define_lane(l, sel.first().copied(), s, n, mapped.as_deref(), drums).0);
        }
    });
    if let Some(k) = last {
        stepedit::with(ctx, |s| s.scroll_lane = Some(k));
    }
}

/// Create Multiple Lanes ▸ All.
pub fn create_all(app: &mut App, ctx: &Context) {
    let Some((_, _, rg)) = stepedit::region(app) else { return };
    let drums = stepedit::drum_region(app);
    let mapped = mapped_names(app);
    stepedit::lanes_mut(ctx, |l, _| {
        let new = all_event_lanes(&rg, l, mapped.as_deref(), drums);
        l.extend(new);
    });
}

/// A finger drop: the selected steps (or the dragged one) move or copy to the lane and
/// position it was released on.
pub fn finger_drop(app: &mut App, ctx: &Context, src: (usize, u32), to: (usize, u32), copy: bool) {
    let st = stepedit::state(ctx);
    let Some((t, r, _)) = stepedit::region(app) else { return };
    let lanes = st.sets.get(st.set).map(|s| s.1.clone()).unwrap_or_default();
    let grid = if st.grid == 0 { 240 } else { st.grid };
    let (dk, dp) = (to.0 as i64 - src.0 as i64, to.1 as i64 - src.1 as i64);
    if dk == 0 && dp == 0 {
        return;
    }
    let steps = if st.sel_steps.contains(&src) { st.sel_steps.clone() } else { vec![src] };
    app.checkpoint(if copy { "Copy Steps" } else { "Move Steps" });
    let mut placed = Vec::new();
    if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        placed = move_steps(x, &lanes, &steps, dk, dp, copy, grid);
        app.selected_notes = placed.iter().filter_map(|&(k, q)| match hit(lanes.get(k)?, x, q, grid)? {
            (Ev::Note(i), _) => Some(i),
            _ => None,
        }).collect();
    }
    stepedit::with(ctx, |s| s.sel_steps = placed);
    app.after_edit();
}

/// The help tag while steps are dragged: position, event type and value.
pub fn help_tag(p: &egui::Painter, at: egui::Pos2, pos: String, lane: &Lane, value: u8) {
    p.text(at + egui::vec2(12.0, -12.0), Align2::LEFT_BOTTOM, format!("Position: {pos}   Event: {}   Value: {value}", status_name(lane.status)), crate::look::semibold(11.0), egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rg() -> Region {
        Region { name: "R".into(), start: 960, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    fn note_lane(p: u8) -> Lane {
        stepedit::lane(p, false)
    }

    fn cc_lane(n: u8) -> Lane {
        lane_for(0xB0, n, None, false)
    }

    #[test]
    fn convert_note_lane_to_controller_keeps_values() {
        let mut r = rg();
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 90, pos: 960, len: 100, muted: false });
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 50, pos: 1440, len: 100, muted: false });
        r.notes.push(Note { channel: 0, pitch: 38, velocity: 70, pos: 960, len: 100, muted: false });
        let n = convert_lane(&mut r, &note_lane(36), &cc_lane(11), None, 240);
        assert_eq!(n, 2);
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.ext.events.iter().map(|e| (e.kind, e.number, e.value, e.pos)).collect::<Vec<_>>(), [(0xB0, 11, 90, 0), (0xB0, 11, 50, 480)]);
        // and back: controller events become notes, the value the velocity
        let n = convert_lane(&mut r, &cc_lane(11), &note_lane(40), None, 240);
        assert_eq!(n, 2);
        assert!(r.ext.events.is_empty());
        assert_eq!(r.notes.iter().filter(|n| n.pitch == 40).map(|n| (n.velocity, n.pos)).collect::<Vec<_>>(), [(90, 960), (50, 1440)]);
    }

    #[test]
    fn convert_quantizes_to_target_grid_with_delay() {
        let mut r = rg();
        // 20 ticks late (lane Delay 0): to the nearest 1/16 (240); a note 130 late goes to 240
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 90, pos: 960 + 20, len: 100, muted: false });
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 80, pos: 960 + 240 + 130, len: 100, muted: false });
        let from = note_lane(36);
        let mut to = note_lane(36);
        to.delay = 10;
        convert_lane(&mut r, &from, &to, Some(240), 240);
        assert_eq!(r.notes.iter().map(|n| n.pos).collect::<Vec<_>>(), [960 + 10, 960 + 480 + 10]);
        // without the checkbox the positions stay (only the Delay change shows)
        let mut r = rg();
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 90, pos: 960 + 20, len: 100, muted: false });
        convert_lane(&mut r, &from, &to, None, 240);
        assert_eq!(r.notes[0].pos, 960 + 20 + 10);
        // a grid change alone (same lane) with quantize: positions snap to the new, coarser grid
        let mut r = rg();
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 90, pos: 960 + 250, len: 100, muted: false });
        convert_lane(&mut r, &from, &from, Some(480), 240);
        assert_eq!(r.notes[0].pos, 960 + 480);
    }

    #[test]
    fn moving_and_copying_steps_convert_to_the_target_lane_type() {
        let lanes = vec![note_lane(36), cc_lane(7), lane_for(0xFF, 49, None, false)];
        let mut r = rg();
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 99, pos: 960 + 240, len: 77, muted: false });
        // note lane -> controller lane, one step later: a copy keeps the note
        let placed = move_steps(&mut r, &lanes, &[(0, 960 + 240)], 1, 240, true, 240);
        assert_eq!(placed, [(1, 960 + 480)]);
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.ext.events.iter().map(|e| (e.kind, e.number, e.value, e.pos)).collect::<Vec<_>>(), [(0xB0, 7, 99, 480)]);
        // a move takes it from the controller lane to the Meta lane
        let placed = move_steps(&mut r, &lanes, &[(1, 960 + 480)], 1, 0, false, 240);
        assert_eq!(placed, [(2, 960 + 480)]);
        assert_eq!(r.ext.events.iter().map(|e| (e.kind, e.number, e.value)).collect::<Vec<_>>(), [(0xFF, 49, 99)]);
        // up to a note lane: a note again, the value its velocity, the pitch the lane's
        let placed = move_steps(&mut r, &lanes, &[(2, 960 + 480)], -2, 0, false, 240);
        assert_eq!(placed, [(0, 960 + 480)]);
        assert!(r.ext.events.is_empty());
        assert_eq!(r.notes.iter().map(|n| (n.pitch, n.velocity)).collect::<Vec<_>>(), [(36, 99), (36, 99)]);
        // a move off the lanes is dropped, not wrapped
        assert!(move_steps(&mut r, &lanes, &[(0, 960 + 240)], -1, 0, true, 240).is_empty());
    }

    #[test]
    fn clipboard_and_nudge() {
        let lanes = vec![note_lane(36), note_lane(38)];
        let mut r = rg();
        r.notes.push(Note { channel: 0, pitch: 36, velocity: 90, pos: 960 + 240, len: 50, muted: false });
        r.notes.push(Note { channel: 0, pitch: 38, velocity: 60, pos: 960 + 720, len: 50, muted: false });
        let clip = copy_steps(&r, &lanes, &[(0, 960 + 240), (1, 960 + 720)], 240);
        assert_eq!(clip.iter().map(|c| (c.lane, c.rel, c.item.value)).collect::<Vec<_>>(), [(0, 0, 90), (1, 480, 60)]);
        let placed = paste_steps(&mut r, &lanes, &clip, 960 + 1920 + 17, 240);
        assert_eq!(placed, [(0, 960 + 1920), (1, 960 + 1920 + 480)]);
        assert_eq!(r.notes.len(), 4);
        assert_eq!(r.notes.iter().filter(|n| n.pos >= 960 + 1920).map(|n| (n.pitch, n.velocity)).collect::<Vec<_>>(), [(36, 90), (38, 60)]);
        // nudging by 1 tick keeps the step; by a beat moves it to the cell a beat on
        let p = shift_steps(&mut r, &lanes, &[(0, 960 + 240)], 240, |x| x + 960);
        assert_eq!(p, [(0, 960 + 240 + 960)]);
        assert!(r.notes.iter().any(|n| n.pos == 960 + 240 + 960 && n.pitch == 36));
        let p = shift_steps(&mut r, &lanes, &[(0, 960 + 1200)], 240, |x| x - 1);
        assert_eq!(p, [(0, 960 + 960)]);
    }

    #[test]
    fn meta_lanes_show_and_make_meta_events() {
        let mut l = note_lane(60);
        set_status(&mut l, 0xFF, None);
        assert_eq!((l.status, l.pitch, l.name.as_str()), (0xFF, crate::evsysex::PROJECT_SELECT, "Project Select"));
        set_number(&mut l, crate::evsysex::SCREENSET, None, false);
        assert_eq!(l.name, "Screenset");
        let mut r = rg();
        let l = l.clone();
        // a step on the Meta lane is a meta event (Control kind 0xFF) with the beam as its value
        let lanes = vec![l];
        stepedit::apply_ops(&mut r, &lanes, &[(0, 960, Some(3), true)], 240);
        assert_eq!(r.ext.events, [Control { kind: 0xFF, channel: 0, pos: 0, number: 49, value: 3 }]);
        assert_eq!(hit(&lanes[0], &r, 960, 240).map(|x| x.1), Some(3));
        // another meta function doesn't show on the lane
        r.ext.events.push(Control { kind: 0xFF, channel: 0, pos: 240, number: 47, value: 9 });
        assert!(hit(&lanes[0], &r, 960 + 240, 240).is_none());
    }

    #[test]
    fn automatic_names() {
        assert_eq!(cc_lane(7).name, "Volume");
        assert_eq!(cc_lane(1).name, "Modulation");
        assert_eq!(cc_lane(3).name, "Controller 3");
        let mapped: Vec<String> = (0..128).map(|n| if n == 36 { "Big Kick".to_string() } else { String::new() }).collect();
        assert_eq!(lane_for(0x90, 36, Some(&mapped), false).name, "Big Kick");
        assert_eq!(lane_for(0x90, 37, Some(&mapped), false).name, crate::app::note_name(37));
        // changing a controller lane's number renames it while the name was automatic...
        let mut l = cc_lane(7);
        set_number(&mut l, 10, None, false);
        assert_eq!(l.name, "Pan");
        // ...but not once the user named it
        l.name = "My Pan".into();
        set_number(&mut l, 11, None, false);
        assert_eq!(l.name, "My Pan");
        let mut p = lane_for(0xD0, 0, None, false);
        assert_eq!(p.name, "Channel Pressure");
        set_status(&mut p, 0xC0, None);
        assert_eq!(p.name, "Program");
    }

    #[test]
    fn status_drag_chooses_the_type() {
        let mut acc = 0.0;
        // dragging up 8 points: the next type; down 16: two back
        assert_eq!(drag_status(&mut acc, -8.0, 1, 7), 2);
        let mut acc = 0.0;
        assert_eq!(drag_status(&mut acc, 16.0, 3, 7), 1);
        // a short drag adds up
        let mut acc = 0.0;
        assert_eq!(drag_status(&mut acc, -5.0, 0, 7), 0);
        assert_eq!(drag_status(&mut acc, -5.0, 0, 7), 1);
        // and stops at the ends
        let mut acc = 0.0;
        assert_eq!(drag_status(&mut acc, -800.0, 5, 7), 6);
        assert_eq!(drag_status(&mut acc, 8000.0, 5, 7), 0);
    }

    #[test]
    fn c_press_and_program_beam_is_the_first_data_byte() {
        let mut r = rg();
        for (kind, v) in [(0xD0u8, 77u8), (0xC0, 5)] {
            let mut l = note_lane(0);
            set_status(&mut l, kind, None);
            r.ext.events.push(Control { kind, channel: 0, pos: 0, number: 0, value: v });
            assert_eq!(hit(&l, &r, 960, 240).map(|x| x.1), Some(v), "{kind:X}");
        }
    }

    #[test]
    fn auto_define_never_duplicates() {
        let mut lanes = vec![note_lane(36), cc_lane(7), lane_for(0xD0, 0, None, false)];
        // an existing lane is returned, not made again
        assert_eq!(define_lane(&mut lanes, None, 0x90, 36, None, false), (0, false));
        assert_eq!(define_lane(&mut lanes, None, 0xB0, 7, None, false), (1, false));
        assert_eq!(define_lane(&mut lanes, None, 0xD0, 0, None, false), (2, false));
        assert_eq!(lanes.len(), 3);
        // a new type is added (after the selected lane)
        assert_eq!(define_lane(&mut lanes, Some(0), 0xB0, 74, None, false), (1, true));
        assert_eq!((lanes[1].status, lanes[1].pitch, lanes[1].name.as_str()), (0xB0, 74, "Cutoff"));
        assert_eq!(define_lane(&mut lanes, None, 0xB0, 74, None, false), (1, false));
        // the types a selection holds: a note, a controller and a program change
        let mut r = rg();
        r.notes.push(Note { channel: 0, pitch: 40, velocity: 90, pos: 960, len: 10, muted: false });
        r.ext.events.push(Control { kind: 0xB0, channel: 0, pos: 0, number: 1, value: 3 });
        r.ext.events.push(Control { kind: 0xC0, channel: 0, pos: 0, number: 0, value: 3 });
        assert_eq!(selection_types(&r, &[0], &[0, 1]), [(0x90, 40), (0xB0, 1), (0xC0, 0)]);
    }

    #[test]
    fn create_multiple_all_makes_a_lane_per_event_type() {
        let mut r = rg();
        for p in [60u8, 64, 60] {
            r.notes.push(Note { channel: 0, pitch: p, velocity: 90, pos: 960, len: 10, muted: false });
        }
        r.ext.events.push(Control { kind: 0xB0, channel: 0, pos: 0, number: 1, value: 3 });
        r.ext.events.push(Control { kind: 0xB0, channel: 0, pos: 10, number: 1, value: 4 });
        r.ext.events.push(Control { kind: 0xE0, channel: 0, pos: 0, number: 0, value: 64 });
        r.ext.events.push(Control { kind: 0xFF, channel: 0, pos: 0, number: 49, value: 2 });
        let have = vec![note_lane(64)];
        let new = all_event_lanes(&r, &have, None, false);
        assert_eq!(new.iter().map(|l| (l.status, l.pitch)).collect::<Vec<_>>(), [(0x90, 60), (0xB0, 1), (0xE0, 0), (0xFF, 49)]);
        assert_eq!(new[1].name, "Modulation");
        // run again with them present: nothing more
        let mut all = have.clone();
        all.extend(new);
        assert!(all_event_lanes(&r, &all, None, false).is_empty());
    }

    #[test]
    fn a_new_lane_copies_the_selected_lanes_parameters() {
        let mut sel = note_lane(40);
        sel.delay = 12;
        sel.len = 480;
        sel.channel = Some(3);
        sel.pen = 4;
        sel.framed = true;
        sel.fixed = 77;
        sel.hihat = true;
        let n = new_lane_like(Some(&sel), None, None, false);
        assert_eq!((n.pitch, n.delay, n.len, n.channel, n.pen, n.framed, n.fixed, n.hihat), (39, 12, 480, Some(3), 4, true, 77, false));
        // Auto Define from a selected note: its key
        let n = new_lane_like(Some(&sel), Some(55), None, false);
        assert_eq!((n.pitch, n.delay, n.name.as_str()), (55, 12, crate::app::note_name(55).as_str()));
        // a controller lane's copy keeps its number (to be changed)
        let c = cc_lane(7);
        let n = new_lane_like(Some(&c), None, None, false);
        assert_eq!((n.status, n.pitch), (0xB0, 7));
    }

    #[test]
    fn delete_lane_is_control_delete() {
        let keys = include_str!("../data/keys.txt");
        assert!(keys.lines().any(|l| l == "Step Editor\tDelete Lane\t⌃⌫"));
        assert!(!keys.lines().any(|l| l.starts_with("Step Editor\tDelete Lane\t⌘")));
    }
}
