//! Instrument objects of the Environment at work on the tracks routed to them: Staff Style for
//! new regions (Auto leaves the pick to the Score, by the notes' pitch range), No Transpose,
//! the Articulation Set parameter, a multi-instrument subchannel's track list name, and the
//! Track inspector's channel choosing the subchannel. (Model: lg_core::envmore.)

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use lg_core::environment::{Kind, Obj};
use lg_notation as nt;

use crate::app::App;

/// The object a track plays through and its subchannel (0: not a multi-instrument's).
pub fn route(app: &App, t: usize) -> Option<(&Obj, u8)> {
    let o = app.hub.env.track_obj.get(&t).and_then(|id| app.hub.env.env.obj(*id))?;
    if !matches!(o.kind, Kind::Instrument | Kind::MultiInstrument | Kind::MappedInstrument) {
        return None;
    }
    Some((o, app.hub.envx.track_sub.get(&t).copied().filter(|_| o.kind == Kind::MultiInstrument).unwrap_or(0)))
}

/// The object's parameter for this route (a subchannel's own value, else the object's).
fn param(o: &Obj, sub: u8, key: &str) -> i32 {
    if sub > 0 { o.p(&format!("s{sub}.{key}")) } else { o.p(key) }
}

/// Does the instrument object the track plays through have No Transpose (regions ignore their
/// transposition when played)?
pub fn object_no_transpose(app: &App, t: usize) -> bool {
    route(app, t).is_some_and(|(o, sub)| param(o, sub, "notrans") != 0)
}

/// The staff style new regions on a track get (None: Auto): the track's own Staff Style, else
/// its instrument object's.
pub fn staff_style(app: &App, t: usize) -> Option<&'static str> {
    let own = app.project.as_ref()?.tracks.get(t).and_then(|tr| lg_core::envmore::staff_style_of_track(&tr.extra.set.midi.staff_style));
    own.or_else(|| route(app, t).and_then(|(o, sub)| lg_core::envmore::staff_style_of_choice(param(o, sub, "staff"))))
}

/// The style Auto picks for notes: by their pitch range (treble, bass or the grand staff).
pub fn auto_style(pitches: &[u8], piano: bool) -> &'static str {
    nt::StaffStyle::auto(pitches, piano).name
}

/// The names a MIDI channel strip's Program pop-up lists for `bank`: the multi-instrument's
/// program names of that bank (its bank 0's when that bank has none), else None (General MIDI).
pub fn program_names(app: &App, t: usize, bank: usize) -> Option<Vec<String>> {
    let (o, sub) = route(app, t)?;
    program_list(o, sub, bank)
}

/// `program_names` for an object (multi-instruments with named programs only).
pub fn program_list(o: &Obj, sub: u8, bank: usize) -> Option<Vec<String>> {
    if o.kind != Kind::MultiInstrument || !o.texts.keys().any(|k| k.starts_with("progs")) && !(sub == 10 && o.on("gmdrums")) {
        return None;
    }
    Some((0..128).map(|k| o.sub_program_name(sub, bank, k)).collect())
}

/// The text the track list shows for a track routed to a multi-instrument subchannel (a track
/// never renamed; None: its own name).
pub fn list_name(app: &App, t: usize) -> Option<String> {
    let tr = app.project.as_ref()?.tracks.get(t)?;
    if tr.extra.set.renamed {
        return None;
    }
    let (o, sub) = route(app, t)?;
    (sub > 0).then(|| o.track_list_name(sub))
}

/// The Track inspector's channel changed: a track on a multi-instrument moves to that subchannel.
pub fn channel_changed(app: &mut App, t: usize, ch: u8) {
    let Some((o, _)) = route(app, t) else { return };
    if o.kind != Kind::MultiInstrument || !(1..=16).contains(&ch) {
        return;
    }
    let name = o.name.clone();
    app.hub.envx.track_sub.insert(t, ch);
    app.tell(format!("Track {} plays through “{name}” channel {ch}", t + 1));
}

/// The note names of the mapped instrument a track plays through, by key (None: the track is not
/// routed to one).
pub fn mapped_names(app: &App, t: usize) -> Option<Vec<String>> {
    let (o, _) = route(app, t).filter(|(o, _)| o.kind == Kind::MappedInstrument)?;
    Some((0..128u8).map(|n| o.map_row(n).name).collect())
}

/// The glyph of an object's Icon (1-based into the track icon palette; 0: none).
pub fn icon_glyph(icon: u16) -> Option<&'static str> {
    (icon as usize).checked_sub(1).and_then(|k| crate::trackhdr::ICONS.get(k)).map(|x| x.1)
}

/// The Icon of the object a track plays through: the track's icon in the main window (when it
/// has none of its own chosen).
pub fn object_icon(app: &App, t: usize) -> Option<&'static str> {
    app.hub.env.track_obj.get(&t).and_then(|id| app.hub.env.env.obj(*id)).and_then(|o| icon_glyph(o.icon))
}

/// The Icon button of the Object inspector: the icon, and a click opens the palette to change it.
pub fn icon_button(ui: &mut egui::Ui, salt: usize, icon: &mut u16) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 22.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.inactive.bg_fill);
    match icon_glyph(*icon) {
        Some(g) => crate::glyphs::paint(ui.painter(), rect, g, 15.0, ui.visuals().text_color()),
        None => {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "–", egui::FontId::proportional(13.0), ui.visuals().weak_text_color());
        }
    }
    let resp = resp.on_hover_text("Click to choose the Icon");
    egui::Popup::menu(&resp).id(egui::Id::new(("env-icon-pop", salt))).show_fit(|ui| {
        ui.set_min_width(240.0);
        if ui.selectable_label(*icon == 0, "No Icon").clicked() {
            *icon = 0;
            ui.close();
        }
        egui::Grid::new(("env-icon-grid", salt)).spacing(egui::vec2(2.0, 2.0)).show(ui, |ui| {
            for (k, (name, g)) in crate::trackhdr::ICONS.iter().enumerate() {
                let (r, rr) = ui.allocate_exact_size(egui::vec2(28.0, 26.0), egui::Sense::click());
                if *icon as usize == k + 1 || rr.hovered() {
                    ui.painter().rect_filled(r, 3.0, ui.visuals().widgets.hovered.bg_fill);
                }
                crate::glyphs::paint(ui.painter(), r, g, 16.0, ui.visuals().text_color());
                if rr.on_hover_text(*name).clicked() {
                    *icon = k as u16 + 1;
                    ui.close();
                }
                if k % 8 == 7 {
                    ui.end_row();
                }
            }
        });
    });
}

/// The Articulation Set an instrument object names ("" None), given to the track.
pub fn object_artic_set(o: &Obj) -> &str {
    o.texts.get("artset").map_or("", |s| s.as_str())
}

/// The note events a routed track's region playback makes between two playhead positions (and
/// the note-offs of what sounds when the song stops or jumps back): (track, status, pitch, velocity).
pub fn region_step(notes: &[(usize, Vec<(u32, u32, u8, u8)>)], on: &mut Vec<(usize, u8, u32)>, from: f64, to: f64, playing: bool, jumped: bool) -> Vec<(usize, u8, u8, u8)> {
    let mut out = Vec::new();
    if !playing || jumped {
        out.extend(on.drain(..).map(|(t, p, _)| (t, 0x80, p, 0)));
    }
    if !playing {
        return out;
    }
    let from = if jumped { to - 1.0 } else { from };
    for (t, list) in notes {
        let a = list.partition_point(|n| (n.0 as f64) < from.max(0.0));
        for n in list[a..].iter().take_while(|n| (n.0 as f64) < to) {
            out.push((*t, 0x90, n.2, n.3));
            on.push((*t, n.2, n.1));
        }
    }
    let mut still = Vec::new();
    for (t, p, end) in on.drain(..) {
        if end as f64 <= to {
            out.push((t, 0x80, p, 0));
        } else {
            still.push((t, p, end));
        }
    }
    *on = still;
    out
}

/// Each frame: the MIDI regions of tracks routed to Environment objects play into them as the
/// playhead passes, mixed with whatever arrives live (the live events reach the same object).
pub fn region_play(app: &mut App, ctx: &egui::Context) {
    let playing = app.playing();
    let pos = app.position();
    let notes = app.hub.envx.region_notes.lock().map(|g| g.clone()).unwrap_or_default();
    let (from, jumped) = (app.hub.envx.region_pos, pos < app.hub.envx.region_pos);
    let mut on = std::mem::take(&mut app.hub.envx.region_on);
    let evs = region_step(&notes, &mut on, from, pos, playing, jumped);
    app.hub.envx.region_on = on;
    app.hub.envx.region_pos = pos;
    for (t, st, pitch, vel) in evs {
        let Some(&id) = app.hub.env.track_obj.get(&t) else { continue };
        let ch = app.hub.envx.track_sub.get(&t).map_or(0, |n| n - 1);
        let ev = lg_core::environment::Ev::new(st, ch, pitch, vel);
        let c = crate::envwin::clock(app);
        let outs = app.hub.env.env.deliver(id, ev, c);
        crate::envwin::dispatch(app, ctx, outs);
    }
}

/// A track was routed to an object: it takes the object's Articulation Set.
pub fn route_changed(app: &mut App, t: usize) {
    app.load_engine();
    let Some((o, _)) = route(app, t) else { return };
    let name = object_artic_set(o).to_string();
    if name.is_empty() {
        return;
    }
    set_track_artic(app, t, &name);
}

fn set_track_artic(app: &mut App, t: usize, name: &str) {
    crate::artic::ensure_library(app);
    if name.is_empty() {
        app.artic.tracks.remove(&t);
        app.artic.cleared.insert(t);
    } else if let Some(s) = app.artic.library.iter().find(|s| s.name == name).cloned().or_else(|| crate::artic::studio_set(name)) {
        app.artic.cleared.remove(&t);
        app.artic.tracks.insert(t, s);
    } else {
        return;
    }
    app.load_engine();
}

/// The tracks that play through an object.
pub fn tracks_of(app: &App, id: lg_core::environment::Id) -> Vec<usize> {
    app.hub.env.track_obj.iter().filter(|(_, o)| **o == id).map(|(t, _)| *t).collect()
}

/// The Object inspector's Articulation Set row: choose a set (the object's tracks take it) or
/// edit one (on the selected or first track routed here). Returns true when the choice changed.
pub fn artic_row(app: &mut App, ui: &mut egui::Ui, o: &mut Obj, salt: usize) -> bool {
    crate::artic::ensure_library(app);
    ui.label("Articulation Set:");
    let cur = object_artic_set(o).to_string();
    let tracks = tracks_of(app, o.id);
    let mut pick: Option<String> = None;
    egui::ComboBox::from_id_salt(("env-artset", salt)).selected_text(if cur.is_empty() { "None" } else { cur.as_str() }).width(104.0).show_ui(ui, |ui| {
        if ui.selectable_label(cur.is_empty(), "None").clicked() {
            pick = Some(String::new());
        }
        for s in &app.artic.library {
            if ui.selectable_label(s.name == cur, &s.name).clicked() {
                pick = Some(s.name.clone());
            }
        }
        ui.separator();
        let target = app.selected_track.filter(|t| tracks.contains(t)).or_else(|| tracks.first().copied());
        if ui.add_enabled(target.is_some(), egui::Button::new("Edit…")).on_disabled_hover_text("Assign a track to this instrument first").clicked() {
            if let Some(t) = target {
                let set = app.artic.tracks.get(&t).cloned().unwrap_or_default();
                app.artic.editor = Some((t, set.clone(), set, 0));
            }
            ui.close();
        }
    });
    ui.end_row();
    let Some(name) = pick else { return false };
    if name == cur {
        return false;
    }
    if name.is_empty() {
        o.texts.remove("artset");
    } else {
        o.texts.insert("artset".into(), name.clone());
    }
    for t in tracks {
        set_track_artic(app, t, &name);
    }
    true
}

/// Each frame: a region new on a track whose Staff Style is not Auto takes that style (the
/// Score's region style). Regions already there when a track is first seen keep theirs.
pub fn frame(app: &mut App) {
    let Some(p) = app.project.as_ref() else { return };
    let mut stamp: Vec<(u64, u32, &'static str)> = Vec::new();
    let mut seen = std::mem::take(&mut app.hub.envx.seen_regions);
    let ids: Vec<u64> = p.tracks.iter().map(|t| t.extra.id).collect();
    seen.retain(|k, _| ids.contains(k));
    for (t, tr) in p.tracks.iter().enumerate() {
        let starts: Vec<u32> = tr.regions.iter().filter(|r| r.audio.is_none()).map(|r| r.start).collect();
        let Some(known) = seen.get_mut(&tr.extra.id) else {
            seen.insert(tr.extra.id, starts.into_iter().collect());
            continue;
        };
        if starts.iter().all(|s| known.contains(s)) {
            continue;
        }
        let style = staff_style(app, t);
        for s in starts {
            if known.insert(s) {
                if let Some(style) = style {
                    if p.score.track(tr.extra.id).is_none_or(|ts| !ts.region_styles.contains_key(&s)) {
                        stamp.push((tr.extra.id, s, style));
                    }
                }
            }
        }
    }
    app.hub.envx.seen_regions = seen;
    if stamp.is_empty() {
        return;
    }
    if let Some(p) = app.project.as_mut() {
        for (id, start, style) in stamp {
            p.score.track_mut(id).region_styles.insert(start, style.to_string());
        }
    }
    app.dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_list_follows_the_bank() {
        let mut e = lg_core::environment::Env::new();
        let m = e.add(Kind::MultiInstrument, 3, 0.0, 0.0);
        let o = e.obj_mut(m).unwrap();
        assert!(program_list(o, 1, 0).is_none(), "no names: General MIDI");
        o.texts.insert("progs0".into(), (0..128).map(|k| format!("A{k}")).collect::<Vec<_>>().join("\n"));
        o.texts.insert("progs2".into(), (0..128).map(|k| format!("B{k}")).collect::<Vec<_>>().join("\n"));
        assert_eq!(program_list(o, 1, 0).unwrap()[5], "A5");
        assert_eq!(program_list(o, 1, 2).unwrap()[5], "B5", "bank 2 has its own names");
        assert_eq!(program_list(o, 1, 7).unwrap()[5], "A5", "an empty bank shows bank 0's");
    }
    use lg_core::environment::Kind;

    fn routed(app: &mut App, t: usize, kind: Kind) -> lg_core::environment::Id {
        let id = app.hub.env.env.add(kind, 3, 0.0, 0.0);
        app.hub.env.track_obj.insert(t, id);
        id
    }

    #[test]
    fn auto_picks_by_pitch_range() {
        assert_eq!(auto_style(&[72, 76, 79], false), "Treble");
        assert_eq!(auto_style(&[36, 40, 43], false), "Bass");
        assert_eq!(auto_style(&[30, 48, 72, 84], false), "Piano");
        let mut app = crate::tm::test_app();
        let id = routed(&mut app, 0, Kind::Instrument);
        assert_eq!(app.hub.env.env.obj(id).unwrap().p("staff"), 0, "Auto is the default");
        app.project.as_mut().unwrap().tracks[0].extra.set.midi.staff_style = "Auto".into();
        assert_eq!(staff_style(&app, 0), None);
    }

    #[test]
    fn new_regions_take_the_staff_style() {
        let mut app = crate::tm::test_app();
        let id = routed(&mut app, 0, Kind::Instrument);
        app.project.as_mut().unwrap().tracks[0].extra.set.midi.staff_style = "Auto".into();
        frame(&mut app);
        let tid = app.project.as_ref().unwrap().tracks[0].extra.id;
        // the instrument's Staff Style: Bass
        app.hub.env.env.obj_mut(id).unwrap().set("staff", 2);
        let mut r = app.project.as_ref().unwrap().tracks[0].regions[0].clone();
        r.start = 900_000;
        app.project.as_mut().unwrap().tracks[0].regions.push(r.clone());
        frame(&mut app);
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.score.track(tid).unwrap().region_styles.get(&900_000).map(|s| s.as_str()), Some("Bass"));
        assert!(!p.score.track(tid).is_some_and(|t| t.region_styles.contains_key(&p.tracks[0].regions[0].start)), "old regions keep theirs");
        // the track's own style wins over the object's
        app.project.as_mut().unwrap().tracks[0].extra.set.midi.staff_style = "Piano".into();
        r.start = 950_000;
        app.project.as_mut().unwrap().tracks[0].regions.push(r);
        frame(&mut app);
        assert_eq!(app.project.as_ref().unwrap().score.track(tid).unwrap().region_styles.get(&950_000).map(|s| s.as_str()), Some("Piano"));
    }

    #[test]
    fn the_piano_roll_gets_the_mapped_names() {
        let mut app = crate::tm::test_app();
        assert!(mapped_names(&app, 0).is_none());
        let id = routed(&mut app, 0, Kind::MappedInstrument);
        let mut r = app.hub.env.env.obj(id).unwrap().map_row(36);
        r.name = "Kick".into();
        app.hub.env.env.obj_mut(id).unwrap().set_map_row(36, &r);
        assert_eq!(mapped_names(&app, 0).unwrap()[36], "Kick");
        routed(&mut app, 1, Kind::Instrument);
        assert!(mapped_names(&app, 1).is_none());
    }

    #[test]
    fn object_icon_shows_on_the_tracks_through_it() {
        let mut app = crate::tm::test_app();
        let id = routed(&mut app, 0, Kind::Instrument);
        assert_eq!(object_icon(&app, 0), None);
        app.hub.env.env.obj_mut(id).unwrap().icon = 2;
        assert_eq!(object_icon(&app, 0), icon_glyph(2));
        assert!(icon_glyph(2).is_some() && icon_glyph(0).is_none() && icon_glyph(999).is_none());
    }

    #[test]
    fn region_playback_steps() {
        let notes = vec![(0usize, vec![(100u32, 200u32, 60u8, 90u8), (300, 400, 62, 80)])];
        let mut on = Vec::new();
        let a = region_step(&notes, &mut on, 0.0, 150.0, true, false);
        assert_eq!(a, vec![(0, 0x90, 60, 90)]);
        let b = region_step(&notes, &mut on, 150.0, 350.0, true, false);
        assert_eq!(b, vec![(0, 0x90, 62, 80), (0, 0x80, 60, 0)]);
        // stopped: what sounds is released
        assert_eq!(region_step(&notes, &mut on, 350.0, 350.0, false, false), vec![(0, 0x80, 62, 0)]);
        assert!(on.is_empty());
    }

    #[test]
    fn a_routed_track_plays_through_its_object() {
        let mut app = crate::tm::test_app();
        let id = routed(&mut app, 0, Kind::MappedInstrument);
        app.hub.env.env.obj_mut(id).unwrap().port = "*".into();
        app.load_engine();
        let n = app.hub.envx.region_notes.lock().unwrap().iter().find(|x| x.0 == 0).map(|x| x.1.len()).unwrap_or(0);
        assert!(n > 0, "the track's notes left the engine for the Environment");
        let c = crate::envwin::clock(&app);
        let outs = app.hub.env.env.deliver(id, lg_core::environment::Ev::note(0, 36, 100), c);
        assert!(outs.iter().any(|o| matches!(o, lg_core::environment::Out::Port { .. })));
        // an arpeggiator can be a track's destination too
        let a = app.hub.env.env.add(Kind::Arpeggiator, 3, 0.0, 0.0);
        assert!(app.hub.env.env.obj(a).unwrap().assignable);
    }

    #[test]
    fn track_no_transpose_ignores_region_transpose() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut tr = lg_core::Track::new("Inst", lg_core::TrackKind::Instrument);
        let notes = vec![lg_core::events::Note { channel: 0, pitch: 60, velocity: 90, pos: 0, len: 240, muted: false }];
        tr.regions.push(lg_core::Region { name: "r".into(), start: 0, length: 1920, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        tr.regions[0].props.transpose = 12;
        p.tracks.push(tr);
        app.after_edit();
        app.load_engine();
        assert_eq!(app.engine.lock().unwrap().tracks[0].notes[0].2, 72);
        app.track_props.entry(0).or_default().no_transpose = true;
        app.load_engine();
        assert_eq!(app.engine.lock().unwrap().tracks[0].notes[0].2, 60);
    }

    #[test]
    fn no_transpose_on_the_object() {
        let mut app = crate::tm::test_app();
        assert!(!object_no_transpose(&app, 0));
        let id = routed(&mut app, 0, Kind::Instrument);
        assert!(!object_no_transpose(&app, 0));
        app.hub.env.env.obj_mut(id).unwrap().set("notrans", 1);
        assert!(object_no_transpose(&app, 0));
    }

    #[test]
    fn channel_picks_the_subchannel_and_names_the_track() {
        let mut app = crate::tm::test_app();
        let id = routed(&mut app, 0, Kind::MultiInstrument);
        assert_eq!(list_name(&app, 0), None);
        channel_changed(&mut app, 0, 4);
        assert_eq!(app.hub.envx.track_sub.get(&0), Some(&4));
        let name = app.hub.env.env.obj(id).unwrap().name.clone();
        assert_eq!(list_name(&app, 0), Some(format!("{name} 4")));
        app.hub.env.env.obj_mut(id).unwrap().set("s4.prog_on", 1);
        assert!(list_name(&app, 0).unwrap().contains(" 4 "));
        // a track renamed by the user keeps its name; other kinds ignore the channel
        app.project.as_mut().unwrap().tracks[0].extra.set.renamed = true;
        assert_eq!(list_name(&app, 0), None);
        let k = routed(&mut app, 1, Kind::Instrument);
        let _ = k;
        channel_changed(&mut app, 1, 3);
        assert_eq!(app.hub.envx.track_sub.get(&1), None);
    }

    #[test]
    fn the_object_gives_its_tracks_the_articulation_set() {
        let mut app = crate::tm::test_app();
        let id = routed(&mut app, 0, Kind::Instrument);
        app.hub.env.env.obj_mut(id).unwrap().texts.insert("artset".into(), "Studio Strings".into());
        route_changed(&mut app, 0);
        assert_eq!(app.artic.tracks.get(&0).map(|s| s.name.as_str()), Some("Studio Strings"));
        set_track_artic(&mut app, 0, "");
        assert!(app.artic.tracks.get(&0).is_none());
    }
}
