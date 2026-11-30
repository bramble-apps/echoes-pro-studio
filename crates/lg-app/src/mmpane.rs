//! A Multi Mono plug-in window's extended header (channel buttons, Couple, More) and its
//! Configuration pane (a surround field of speaker icons, each with its channel letter, a Link
//! pop-up menu and a blue Effect On/Off button). Works on the window's parameter list, so the
//! windows of native mono, stereo and surround plug-ins (no MM_PANE parameter) get neither.

use eframe::egui;
use egui::{pos2, vec2, Color32, Rect};
use lg_dsp::surround::{position, Ch, Format};
use lg_dsp::Param;
use lg_fx::surround::{LINKS, MM_COUPLE, MM_LINK, MM_MORE, MM_ON, MM_PANE};

use crate::look;

/// Whether the window's plug-in runs Multi Mono (it has the Channel / Couple controls).
pub fn is_multi_mono(params: &[Param]) -> bool {
    params.iter().any(|p| p.id == MM_PANE)
}

/// The speaker icons' places in a unit square (centre 0.5, 0.5) for these channels.
pub fn field_places(chans: &[Ch]) -> Vec<(f32, f32)> {
    let fmt = Format::of_channels(chans);
    chans
        .iter()
        .enumerate()
        .map(|(k, c)| match fmt {
            Some(f) => {
                let (az, el) = position(f, *c);
                let r = if *c == Ch::Lfe { 0.12 } else { 0.42 * (el.to_radians()).cos().max(0.5) };
                let a = az.to_radians();
                (0.5 + r * a.sin(), 0.5 - r * a.cos() + if *c == Ch::Lfe { 0.18 } else { 0.0 })
            }
            None => (0.1 + 0.8 * (k as f32 + 0.5) / chans.len().max(1) as f32, 0.5),
        })
        .collect()
}

/// The body's parameters without the ones the header shows (Channel, Couple).
pub fn without_header_controls(params: Vec<Param>, values: Vec<f32>, texts: Vec<Option<String>>) -> (Vec<Param>, Vec<f32>, Vec<Option<String>>) {
    if !is_multi_mono(&params) {
        return (params, values, texts);
    }
    let keep: Vec<bool> = params.iter().map(|p| p.id != MM_PANE && p.id != MM_COUPLE).collect();
    let pick = |i: usize| keep.get(i).copied().unwrap_or(true);
    let params = params.into_iter().enumerate().filter(|(i, _)| pick(*i)).map(|x| x.1).collect();
    let values = values.into_iter().enumerate().filter(|(i, _)| pick(*i)).map(|x| x.1).collect();
    let texts = texts.into_iter().enumerate().filter(|(i, _)| pick(*i)).map(|x| x.1).collect();
    (params, values, texts)
}

/// The channels of the window's Multi Mono layout with their Link menu and effect state.
pub fn speakers(params: &[Param], values: &[f32]) -> Vec<(Ch, u32, usize, bool)> {
    let val = |id: u32| params.iter().position(|p| p.id == id).and_then(|i| values.get(i)).copied();
    let mut out = Vec::new();
    for p in params.iter().filter(|p| (MM_LINK..MM_LINK + 17).contains(&p.id)) {
        let label = p.name.trim_end_matches(" Link");
        if let Some(c) = Ch::from_label(label) {
            let k = (p.id - MM_LINK) as usize;
            out.push((c, k as u32, val(p.id).unwrap_or(0.0).round() as usize, val(MM_ON + k as u32).unwrap_or(1.0) > 0.5));
        }
    }
    out
}

/// Draws the extended header; true when More is on (the Configuration pane replaces the
/// effects pane). Edits go to `set` as (parameter id, value).
pub fn header(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) -> bool {
    if !is_multi_mono(params) {
        return false;
    }
    let val = |id: u32| params.iter().position(|p| p.id == id).and_then(|i| values.get(i)).copied().unwrap_or(0.0);
    let (pane, couple, more) = (val(MM_PANE).round() as usize, val(MM_COUPLE) > 0.5, val(MM_MORE) > 0.5);
    let choices = params.iter().find(|p| p.id == MM_PANE).map_or(&[][..], |p| p.choices);
    ui.horizontal_wrapped(|ui| {
        for (i, label) in choices.iter().enumerate() {
            if ui.add(egui::Button::selectable(i == pane && !more, *label)).clicked() {
                set.push((MM_PANE, i as f32));
                set.push((MM_MORE, 0.0));
            }
        }
        ui.add_space(8.0);
        if ui.add(egui::Button::selectable(couple, "Couple")).clicked() {
            set.push((MM_COUPLE, (!couple) as u8 as f32));
        }
        if ui.add(egui::Button::selectable(more, "More")).clicked() {
            set.push((MM_MORE, (!more) as u8 as f32));
        }
    });
    if more {
        config_pane(ui, params, values, set);
    }
    more
}

/// The Configuration pane.
pub fn config_pane(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    let sp = speakers(params, values);
    let chans: Vec<Ch> = sp.iter().map(|s| s.0).collect();
    let places = field_places(&chans);
    let size = vec2(ui.available_width().max(320.0).min(520.0), 330.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 6.0, look::pane_bg());
    for (i, (c, k, link, on)) in sp.iter().enumerate() {
        let (x, y) = places[i];
        let centre = pos2(rect.left() + x * rect.width(), rect.top() + y * (rect.height() - 40.0) + 20.0);
        let cell = Rect::from_center_size(centre, vec2(64.0, 66.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::top_down(egui::Align::Center)));
        child.spacing_mut().item_spacing.y = 1.0;
        child.label(egui::RichText::new(c.label()).strong().size(12.0));
        let mut l = *link;
        egui::ComboBox::from_id_salt(("mm-link", *k)).width(54.0).selected_text(LINKS[(*link).min(5)]).show_ui(&mut child, |ui| {
            for (n, name) in LINKS.iter().enumerate() {
                ui.selectable_value(&mut l, n, *name);
            }
        });
        if l != *link {
            set.push((MM_LINK + k, l as f32));
        }
        // Effect On/Off: blue while the channel's effect is active
        let b = if *on { egui::Button::new(egui::RichText::new("On").color(Color32::WHITE)).fill(look::accent()) } else { egui::Button::new("Off") };
        if child.add_sized(vec2(54.0, 18.0), b).clicked() {
            set.push((MM_ON + k, (!on) as u8 as f32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::Plugin;

    #[test]
    fn a_multi_mono_window_has_the_extended_header_and_a_speaker_field() {
        let mut m = lg_fx::surround::MultiMono::new(Box::new(|| lg_fx::by_logic_name("Gain", 48000.0))).unwrap();
        m.configure(Format::S51.channels());
        let params = m.params().to_vec();
        let values: Vec<f32> = params.iter().map(|p| m.get(p.id)).collect();
        assert!(is_multi_mono(&params));
        let sp = speakers(&params, &values);
        assert_eq!(sp.len(), 6);
        assert!(sp.iter().all(|s| s.3), "every channel's effect starts on");
        // a native plug-in has no extended header
        let g = lg_fx::by_logic_name("Gain", 48000.0).unwrap();
        assert!(!is_multi_mono(g.params()));
        // the field puts C in front, Ls behind-left
        let places = field_places(Format::S51.channels());
        let at = |c: Ch| places[Format::S51.index(c).unwrap()];
        assert!(at(Ch::C).1 < at(Ch::Ls).1 && at(Ch::Ls).0 < at(Ch::Rs).0);
    }
}
