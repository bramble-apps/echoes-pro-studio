//! The Event Float window's numeric editing (Logic's small floating window for the selected event
//! or region): type a new start position, length or name. Notes move by typing their position,
//! regions (from the Tracks area too: `open`) move with their notes and keep a locked position.

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// Opens the Event Float (from the Tracks area for a selected region, or the Piano Roll).
pub fn open(ctx: &egui::Context) {
    crate::evlist::open_float(ctx);
}

/// "bars beats divisions ticks" counted from 0 (a length) into ticks.
pub fn parse_len(text: &str, sig: (u8, u8)) -> Option<u32> {
    let beat = lg_core::events::PPQ * 4 / sig.1.max(1) as u32;
    let bar = beat * sig.0.max(1) as u32;
    let div = lg_core::events::PPQ / 4;
    let n: Vec<u32> = text.split(|c: char| c.is_whitespace() || c == '.' || c == ',').filter(|x| !x.is_empty()).map(|x| x.parse::<u32>()).collect::<Result<_, _>>().ok()?;
    if n.is_empty() || n.len() > 4 {
        return None;
    }
    let at = |k: usize| n.get(k).copied().unwrap_or(0);
    Some(at(0) * bar + at(1) * beat + at(2) * div + at(3))
}

/// Moves a region to `start` with its notes (a locked region stays).
pub fn move_region(rg: &mut lg_core::Region, start: u32) -> bool {
    if crate::regionparams::locked(rg) {
        return false;
    }
    let d = start as i64 - rg.start as i64;
    rg.start = start;
    for n in &mut rg.notes {
        n.pos = (n.pos as i64 + d).max(0) as u32;
    }
    true
}

/// Sets a region's length (at least a tick); the notes stay.
pub fn resize_region(rg: &mut lg_core::Region, len: u32) -> bool {
    if crate::regionparams::locked(rg) {
        return false;
    }
    rg.length = len.max(1);
    true
}

/// A one-line text box showing `current` until it is edited; Some(text) when Return (or leaving
/// the box) commits a changed text.
pub fn text_field(ui: &mut egui::Ui, key: &str, current: &str, width: f32) -> Option<String> {
    let id = ui.id().with(("evfloat", key));
    let mut buf: String = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.to_string());
    let editing = ui.data(|d| d.get_temp::<bool>(id.with("e"))).unwrap_or(false);
    if !editing {
        buf = current.to_string();
    }
    let resp = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(width).font(egui::TextStyle::Monospace));
    let focused = resp.has_focus();
    ui.data_mut(|d| {
        d.insert_temp(id, buf.clone());
        d.insert_temp(id.with("e"), focused);
    });
    if resp.lost_focus() && buf != current {
        ui.data_mut(|d| d.insert_temp(id.with("e"), false));
        return Some(buf);
    }
    None
}

/// The selected region as editable Start, Name and Length (the Event Float with no event picked).
pub fn region_line(app: &mut App, ui: &mut egui::Ui) {
    let Some((t, r)) = app.selected_region else { return };
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return };
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let (mut new_start, mut new_len, mut new_name) = (None, None, None);
    ui.horizontal(|ui| {
        if let Some(s) = text_field(ui, "rstart", &crate::app::bbdt(rg.start, sig), 110.0) {
            new_start = crate::eventedit::parse_position(&s, sig);
        }
        if let Some(s) = text_field(ui, "rname", &rg.name, 140.0) {
            new_name = Some(s);
        }
        if let Some(s) = text_field(ui, "rlen", &crate::app::bbdt_len(rg.length, sig), 110.0) {
            new_len = parse_len(&s, sig);
        }
    });
    if new_start.is_none() && new_len.is_none() && new_name.is_none() {
        return;
    }
    if crate::regionparams::locked(&rg) && (new_start.is_some() || new_len.is_some()) {
        app.tell("The region is locked");
        return;
    }
    app.checkpoint("Event Float");
    if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        if let Some(s) = new_start {
            move_region(x, s);
        }
        if let Some(l) = new_len {
            resize_region(x, l);
        }
        if let Some(n) = new_name {
            x.name = n;
        }
    }
    app.after_edit();
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    fn region() -> lg_core::Region {
        let mut rg = lg_core::Region { name: "r".into(), start: 3840, length: 7680, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        rg.notes.push(Note { pos: 3840, len: 960, pitch: 60, velocity: 100, channel: 0, muted: false });
        rg
    }

    #[test]
    fn lengths_parse() {
        assert_eq!(parse_len("1 0 0 0", (4, 4)), Some(3840));
        assert_eq!(parse_len("0 1 2 5", (4, 4)), Some(960 + 480 + 5));
        assert_eq!(parse_len("2", (3, 4)), Some(5760));
        assert_eq!(parse_len("x", (4, 4)), None);
        assert_eq!(parse_len("", (4, 4)), None);
    }

    #[test]
    fn region_moves_with_notes() {
        let mut rg = region();
        assert!(move_region(&mut rg, 7680));
        assert_eq!((rg.start, rg.notes[0].pos), (7680, 7680));
        assert!(resize_region(&mut rg, 0));
        assert_eq!(rg.length, 1);
        rg.props.locked = true;
        assert!(!move_region(&mut rg, 0));
    }
}
