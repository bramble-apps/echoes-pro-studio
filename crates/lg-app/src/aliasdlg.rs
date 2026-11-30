//! Logic's alias questions (Logic Pro 13, "Create aliases of MIDI regions"):
//! - deleting an original that has aliases asks Cancel / Convert / Keep: Convert turns the
//!   aliases into real copies, Keep deletes the original and leaves orphan aliases;
//! - double-clicking an alias asks whether to create and edit a real copy, or edit the
//!   original.

use lg_core::regions;

use crate::app::App;

#[derive(Clone, Debug, PartialEq)]
enum Ask {
    /// The originals (their ids) about to be deleted with their aliases left.
    Delete(Vec<u64>),
    /// The alias double-clicked.
    Open(usize, usize),
}

fn key() -> egui::Id {
    egui::Id::new("lg-alias-ask")
}

thread_local! {
    /// A delete the question answered: runs without asking again.
    static ANSWERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The originals among `sel` with aliases outside `sel` (their ids).
pub fn originals_with_aliases(tracks: &[lg_core::Track], sel: &[(usize, usize)]) -> Vec<u64> {
    let mut out = Vec::new();
    for &(t, r) in sel {
        let Some(rg) = tracks.get(t).and_then(|tr| tr.regions.get(r)) else { continue };
        if rg.ext.id == 0 || regions::is_alias(rg) {
            continue;
        }
        if regions::aliases_of(tracks, rg.ext.id).iter().any(|a| !sel.contains(a)) && !out.contains(&rg.ext.id) {
            out.push(rg.ext.id);
        }
    }
    out
}

/// Before the selected regions are deleted: true when that waits for the question.
pub fn intercept_delete(app: &mut App) -> bool {
    if ANSWERED.with(|a| a.get()) {
        return false;
    }
    let sel = app.region_selection();
    let Some(p) = app.project.as_ref() else { return false };
    let ids = originals_with_aliases(&p.tracks, &sel);
    if ids.is_empty() {
        return false;
    }
    app.ctx.data_mut(|d| d.insert_temp(key(), Ask::Delete(ids)));
    true
}

/// A double-click on a region: true when it's an alias (the question opens instead).
pub fn intercept_open(app: &mut App, t: usize, r: usize) -> bool {
    let alias = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_some_and(regions::is_alias);
    if alias {
        app.ctx.data_mut(|d| d.insert_temp(key(), Ask::Open(t, r)));
    }
    alias
}

fn run_delete(app: &mut App, ctx: &egui::Context) {
    ANSWERED.with(|a| a.set(true));
    app.command(ctx, "Delete");
    ANSWERED.with(|a| a.set(false));
}

pub fn frame(app: &mut App, ctx: &egui::Context) {
    let Some(ask) = ctx.data(|d| d.get_temp::<Ask>(key())) else { return };
    let mut done = false;
    egui::Window::new("alias-ask").title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.set_max_width(360.0);
        match &ask {
            Ask::Delete(ids) => {
                ui.label(egui::RichText::new("The region you are deleting has aliases.").strong());
                ui.label("Convert makes the aliases real copies of it; Keep leaves them as aliases without an original.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        done = true;
                    }
                    if ui.button("Keep").clicked() {
                        done = true;
                        run_delete(app, ctx);
                    }
                    if ui.button("Convert").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        done = true;
                        app.checkpoint("Convert Aliases");
                        if let Some(p) = app.project.as_mut() {
                            for &id in ids {
                                regions::before_delete_original(&mut p.tracks, id, true);
                            }
                        }
                        run_delete(app, ctx);
                    }
                });
            }
            Ask::Open(t, r) => {
                let (t, r) = (*t, *r);
                ui.label(egui::RichText::new("This region is an alias.").strong());
                ui.label("Do you want to create and edit a real copy, or edit the original?");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        done = true;
                    }
                    if ui.button("Edit Original").clicked() {
                        done = true;
                        let id = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|x| x.ext.alias_of);
                        if let Some(o) = id.and_then(|id| regions::original_of(&app.project.as_ref()?.tracks, id)) {
                            app.select_regions(vec![o]);
                            open_editor(app, ctx, o.0, o.1);
                        } else {
                            app.tell("The original of this alias was deleted (an orphan alias)");
                        }
                    }
                    if ui.button("Create Real Copy").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        done = true;
                        app.checkpoint("Convert Alias to a Region Copy");
                        if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                            regions::convert_to_copy(rg);
                        }
                        app.after_edit();
                        app.select_regions(vec![(t, r)]);
                        open_editor(app, ctx, t, r);
                    }
                });
            }
        }
    });
    if done {
        ctx.data_mut(|d| d.remove::<Ask>(key()));
    }
}

fn open_editor(app: &mut App, ctx: &egui::Context, t: usize, r: usize) {
    app.bottom = crate::app::Bottom::PianoRoll;
    crate::prefs::open_midi_region(app, ctx);
    app.center_roll(t, r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_an_original_with_aliases_asks() {
        let mut app = crate::tm::test_app();
        let (t, r) = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|x| x.audio.is_none()).map(|r| (t, r))).unwrap();
        let p = app.project.as_mut().unwrap();
        let mut next = regions::max_id(&p.tracks) + 1;
        let orig = &mut p.tracks[t].regions[r];
        let start = orig.start + orig.length;
        let a = regions::make_alias(orig, start, &mut next);
        p.tracks[t].regions.push(a);
        let ak = p.tracks[t].regions.len() - 1;
        app.select_regions(vec![(t, r)]);
        assert!(intercept_delete(&mut app), "asks");
        assert!(app.ctx.data(|d| d.get_temp::<Ask>(key())).is_some());
        // the alias selected too: nothing to ask
        app.select_regions(vec![(t, r), (t, ak)]);
        assert!(!intercept_delete(&mut app));
        // a double-click on the alias asks; on the original it doesn't
        assert!(intercept_open(&mut app, t, ak));
        assert!(!intercept_open(&mut app, t, r));
    }
}
