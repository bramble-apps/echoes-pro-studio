//! Score Editor: Command-click on an empty area of a staff offers Create MIDI Region, a new
//! empty one-bar MIDI region on that staff's track at the clicked bar (Logic's "Add notes to a
//! score": regions for new notes made from the score itself).

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// An empty one-bar MIDI region on track `t` at the bar holding `tick`, unless a MIDI region
/// already covers that tick; the new region's index.
pub fn create_region(p: &mut lg_core::Project, t: usize, tick: u32, bar: u32) -> Option<usize> {
    let bar = bar.max(1);
    let tr = p.tracks.get_mut(t)?;
    if tr.kind == lg_core::TrackKind::Audio || tr.regions.iter().any(|r| r.audio.is_none() && tick >= r.start && tick < r.start + r.length) {
        return None;
    }
    let at = tick / bar * bar;
    let name = tr.name.clone();
    tr.regions.push(lg_core::Region { name, start: at, length: bar, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
    Some(tr.regions.len() - 1)
}

/// The Create MIDI Region menu at a Command-click (track, tick, where); closes on a choice or
/// a click elsewhere.
pub fn create_menu(app: &mut App, ctx: &egui::Context, at: &mut Option<(usize, u32, egui::Pos2)>) {
    let Some((t, tick, pos)) = *at else { return };
    let free = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind != lg_core::TrackKind::Audio && !tr.regions.iter().any(|r| r.audio.is_none() && tick >= r.start && tick < r.start + r.length));
    let mut chosen = false;
    let area = egui::Area::new(egui::Id::unique("lg-score-create-region")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            if ui.add_enabled(free, egui::Button::new("Create MIDI Region").frame(false)).clicked() {
                chosen = true;
            }
        });
    });
    if chosen {
        let bar = app.bar_ticks();
        app.checkpoint("Create MIDI Region");
        let made = app.project.as_mut().and_then(|p| create_region(p, t, tick, bar));
        if let Some(r) = made {
            app.select_regions(vec![(t, r)]);
            app.after_edit();
        }
        *at = None;
    } else if ctx.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default()) && !ctx.input(|i| i.modifiers.command) {
        *at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_command_click_creates_an_empty_bar_region_only_where_none_is() {
        let mut p = lg_core::Project::default();
        p.tracks.push(lg_core::Track { name: "Piano".into(), kind: lg_core::TrackKind::Instrument, channel: 0, row: 0, regions: Vec::new(), volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() });
        let bar = 3840;
        let r = create_region(&mut p, 0, bar * 2 + 100, bar).unwrap();
        let rg = &p.tracks[0].regions[r];
        assert_eq!((rg.start, rg.length, rg.notes.len(), rg.name.as_str()), (bar * 2, bar, 0, "Piano"));
        // (a region already there: nothing new)
        assert!(create_region(&mut p, 0, bar * 2 + 900, bar).is_none());
        assert_eq!(p.tracks[0].regions.len(), 1);
    }

    #[test]
    fn notes_added_to_an_exploded_staff_take_its_voice_channel() {
        let mut def = lg_core::staffstyle::StaffStyleDef::default();
        def.voices = vec![lg_core::staffstyle::VoiceDef { channel: 3, ..Default::default() }, lg_core::staffstyle::VoiceDef::default()];
        assert_eq!(crate::score::exploded_channel(Some(0), &def), Some(2));
        // (a voice taking every channel, or a staff not exploded: the note keeps its channel)
        assert_eq!(crate::score::exploded_channel(Some(1), &def), None);
        assert_eq!(crate::score::exploded_channel(None, &def), None);
    }
}
