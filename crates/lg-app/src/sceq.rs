//! Smart Controls ▸ EQ, as Logic's: the Channel EQ of the strip the Smart Controls show (the
//! track, or the Stereo Out in Master view, or the aux chosen in the Master Effects pop-up),
//! drawn and edited by the very view of the Channel EQ plug-in window (eqview.rs, laid out
//! compact): band buttons, the display with its analyzer, band points to drag (frequency / gain;
//! the wheel or Ctrl-Alt for Q), the parameter table, Analyzer / Q-Couple / HQ / Processing and
//! Gain. The processing is the same lg-fx Channel EQ: a track's is its EQ slot (app.eqs, shown in
//! the Mixer's EQ thumbnail and the plug-in window); an aux's or the Stereo Out's is a Channel EQ
//! insert. A strip without one gets it on the first edit, as in Logic. Each gesture is one step
//! on the Mixer's undo list, which Ctrl+Z over the pane takes back.

use egui::Rect;
use lg_dsp::Plugin;

use crate::app::App;
use crate::mixstate;
use crate::smartcontrols::View;

const NAME: &str = "Channel EQ";

/// What the EQ view edits: the parameters, their values now, the analyzer, whether the strip
/// has the EQ yet (and for an insert, its slot).
pub struct Source {
    pub params: Vec<lg_dsp::Param>,
    pub values: Vec<f32>,
    pub analyzer: Vec<f32>,
    pub exists: bool,
    pub slot: Option<usize>,
}

fn defaults() -> (Vec<lg_dsp::Param>, Vec<f32>) {
    let fx = crate::eq::Params::default().unit();
    let params = fx.params().to_vec();
    let values = params.iter().map(|p| crate::eq::Params::default().value(p.id)).collect();
    (params, values)
}

/// The topmost Channel EQ insert of strip `s`.
fn insert_slot(app: &App, s: usize) -> Option<usize> {
    mixstate::inserts(app, s).iter().position(|u| u.name == NAME)
}

pub fn source(app: &App, v: View) -> Source {
    if let View::Track(t) = v {
        let p = app.eqs.get(&t).copied();
        let unit = p.unwrap_or_default().unit();
        let params = unit.params().to_vec();
        let values = params.iter().map(|q| p.unwrap_or_default().value(q.id)).collect();
        let analyzer = app.engine.lock().map(|e| e.eq_analyzer(t)).unwrap_or_default();
        return Source { params, values, analyzer, exists: p.is_some(), slot: None };
    }
    let s = v.strip();
    let Some(k) = insert_slot(app, s) else {
        let (params, values) = defaults();
        return Source { params, values, analyzer: Vec::new(), exists: false, slot: None };
    };
    let fs = crate::mixer::fx_strip(s);
    let running = app.engine.lock().ok().and_then(|e| e.effect_params(fs, k).map(|pv| (pv, e.effect_readouts(fs, k, "analyzer").1)));
    let ((params, values), analyzer) = running.unwrap_or_else(|| {
        let mut fx = lg_fx::channel_eq::ChannelEq::new(crate::audio::rate() as f32);
        if let Some(u) = mixstate::inserts(app, s).get(k)
            && !u.params.is_empty()
        {
            fx.load_floats(&u.params);
        }
        let params = fx.params().to_vec();
        let values = params.iter().map(|p| fx.get(p.id)).collect();
        ((params, values), Vec::new())
    });
    Source { params, values, analyzer, exists: true, slot: Some(k) }
}

/// Applies the view's edits; `step`: the first edit of a gesture (an undo step; on a strip
/// without a Channel EQ it inserts one first).
pub fn apply(app: &mut App, v: View, set: &[(u32, f32)], step: bool) {
    if set.is_empty() {
        return;
    }
    let src_exists = match v {
        View::Track(t) => app.eqs.contains_key(&t),
        _ => insert_slot(app, v.strip()).is_some(),
    };
    if step {
        mixstate::checkpoint(app, if src_exists { NAME } else { "Insert Channel EQ" });
    }
    match v {
        View::Track(t) => {
            let mut p = app.eqs.get(&t).copied().unwrap_or_default();
            for (id, x) in set {
                p.set_value(*id, *x);
            }
            app.eqs.insert(t, p);
            if src_exists {
                if let Ok(mut e) = app.engine.lock()
                    && let Some(tr) = e.tracks.get_mut(t)
                {
                    tr.eq = Some(p);
                }
            } else {
                app.load_engine();
            }
            app.dirty = true;
        }
        _ => {
            let s = v.strip();
            if !src_exists {
                // (in the next free slot, as Logic and the Master view's EQ button: scmaster.rs)
                mixstate::edit_inserts(app, s, |list| list.push(mixstate::new_plugin(NAME)));
                app.load_engine();
            }
            let Some(k) = insert_slot(app, s) else { return };
            for (id, x) in set {
                crate::smartcontrols::set_target(app, v, crate::smartcontrols::Target::Effect(k, *id), *x);
            }
        }
    }
}

/// Headless checks, before the view is chosen: LG_SC_MASTER shows Master.
pub fn env_pre(app: &mut App) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if std::env::var_os("LG_SC_MASTER").is_some() {
        ONCE.call_once(|| app.sc.master = true);
    }
}

/// Headless checks: LG_SC_INSERT=<plug-in>[,<plug-in>] inserts effects on the shown strip;
/// LG_SC_LAYOUT=<layout> picks the layout; LG_SC_EQ shows the EQ view ("id=value,…" in it edits
/// the EQ once first).
pub fn env_hook(app: &mut App, v: View) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let var = |k: &str| std::env::var_os(k).map(|s| s.to_string_lossy().to_string());
    let (ins, lay, eq) = (var("LG_SC_INSERT"), var("LG_SC_LAYOUT"), var("LG_SC_EQ"));
    if ins.is_none() && lay.is_none() && eq.is_none() {
        return;
    }
    ONCE.call_once(|| {
        if let Some(list) = ins {
            mixstate::edit_inserts(app, v.strip(), |l| l.extend(list.split(',').map(|n| mixstate::new_plugin(n.trim()))));
            app.load_engine();
            app.sc.screens.remove(&v);
        }
        if let Some(l) = lay
            && let Some(i) = crate::smartcontrols::LAYOUTS.iter().position(|x| x.0 == l)
        {
            let controls = crate::smartcontrols::default_controls(app, v, i);
            app.sc.screens.insert(v, crate::smartcontrols::Screen { layout: i, controls, ..Default::default() });
        }
        if let Some(s) = eq {
            app.sc.eq_view = true;
            let set: Vec<(u32, f32)> = s.split(',').filter_map(|kv| {
                let (k, x) = kv.split_once('=')?;
                Some((k.trim().parse().ok()?, x.trim().parse().ok()?))
            }).collect();
            apply(app, v, &set, true);
        }
    });
}

/// The EQ view in `r` for view `v` (one undo step per gesture).
pub fn show(app: &mut App, ui: &mut egui::Ui, r: Rect, v: View) {
    let src = source(app, v);
    let mut set = Vec::new();
    // (its own band selection, apart from the plug-in window's)
    crate::eqview::view_in(ui, r, &src.params, &src.values, &src.analyzer, (usize::MAX - 1, v.strip()), &mut set);
    let down = ui.input(|i| i.pointer.any_down());
    let step = !app.sc.eq_gesture;
    if !set.is_empty() {
        apply(app, v, &set, step);
        app.sc.eq_gesture = down || scrolling(ui);
    } else if !down && !scrolling(ui) {
        app.sc.eq_gesture = false;
    }
    if !src.analyzer.is_empty() {
        ui.ctx().request_repaint();
    }
}

/// A wheel gesture (Q on a band, fine steps on the fields) still going.
fn scrolling(ui: &egui::Ui) -> bool {
    ui.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO)
}

/// Ctrl+Z / Ctrl+Shift+Z over the Smart Controls' EQ view: the Mixer's undo list (its EQ edits).
pub fn undo_key(app: &mut App, redo: bool) -> bool {
    let shown = app.sc.eq_view && (app.sc.window || app.bottom == crate::app::Bottom::SmartControls);
    if !shown || !crate::focus::clicked_in(app, app.sc.rect) {
        return false;
    }
    if redo { mixstate::redo(app) } else { mixstate::undo(app) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_track() -> App {
        crate::tm::test_app()
    }

    #[test]
    fn first_edit_inserts_the_eq_and_undoes() {
        let mut app = app_with_track();
        assert!(app.project.as_ref().is_some_and(|p| !p.tracks.is_empty()));
        let v = View::Track(0);
        app.eqs.remove(&0);
        assert!(!source(&app, v).exists);
        // band 4 (index 3) gain to +6 dB: the strip gets its Channel EQ
        apply(&mut app, v, &[(14, 6.0)], true);
        assert_eq!(app.eqs.get(&0).map(|p| p.bands[3].gain), Some(6.0));
        let s = source(&app, v);
        assert!(s.exists && s.values[s.params.iter().position(|p| p.id == 14).unwrap()] == 6.0);
        // the same gesture goes on; then one undo takes the whole edit (and the insertion) back
        apply(&mut app, v, &[(14, 9.0)], false);
        assert_eq!(app.mix.undo.last().map(|u| u.0.as_str()), Some("Insert Channel EQ"));
        assert!(mixstate::undo(&mut app));
        assert!(!app.eqs.contains_key(&0));
    }

    #[test]
    fn smart_controls_pane_height() {
        use crate::app::{SC_HEAD_H, SC_MIN_H, SC_PCT, sc_height, sc_pct_for};
        // Logic's default: a third of the area (278 pt measured in its 923 pt window: 834 pt area)
        assert!((sc_height(SC_PCT, 834.0) - 278.0).abs() < 0.01);
        // the divider dragged up 150 pt: the share follows and gives the height back
        let h = sc_height(SC_PCT, 790.0) + 60.0;
        assert!((sc_height(sc_pct_for(h, 790.0), 790.0) - h).abs() < 0.01);
        // Logic's limits in its 834 pt area: 268 … 376 pt (scaled with the area); 90 pt of tracks left
        assert!((sc_height(1.0, 834.0) - 268.0).abs() < 0.01);
        assert!((sc_height(99.0, 834.0) - 376.0).abs() < 0.01);
        assert!((sc_height(99.0, 1200.0) - 1200.0 * crate::app::SC_MAX_FRAC).abs() < 0.01);
        assert!(sc_height(1.0, 400.0) >= SC_MIN_H.min(310.0) && sc_height(99.0, 400.0) <= 310.0);
        // dragged well below the minimum: closes (asked for 96 pt, as on the Mac); at 200 pt: clamps
        assert!(crate::app::sc_closes_at(96.0, 834.0) && !crate::app::sc_closes_at(200.0, 834.0));
        assert_eq!(SC_MIN_H, crate::eqview::sc_pane_height(crate::eqview::SC_EQ_MIN_SCALE, SC_HEAD_H));
    }

    #[test]
    fn master_view_uses_an_insert() {
        let mut app = app_with_track();
        app.mix.master.retain(|u| u.name != NAME);
        apply(&mut app, View::Master, &[(32, -3.0)], true);
        let k = insert_slot(&app, mixstate::MASTER).expect("a Channel EQ on the Stereo Out");
        assert_eq!(Some(k), crate::scmaster::eq_slot(&app));
        assert_eq!(mixstate::inserts(&app, mixstate::MASTER)[k].params.get(32).copied(), Some(-3.0));
        // a second edit edits the same insert
        apply(&mut app, View::Master, &[(32, -6.0)], true);
        assert_eq!(mixstate::inserts(&app, mixstate::MASTER).iter().filter(|u| u.name == NAME).count(), 1);
    }
}
