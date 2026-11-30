//! Alchemy's Perform controls as modulation sources: the shortcut-menu commands Logic offers on a
//! Perform knob, envelope knob or XY pad axis (Delete Modulation, Swap With, Auto Assign, Invert
//! Knob) and the automatic labels (the name of the control's first modulation target).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use lg_synth::alchemy_mod::{code, decode, route, K_PERF, PERF_SOURCES, ROUTES, RT_DEPTH, RT_SRC, RT_TARGET};

use crate::alchemyrack::{self as rack, g, Ix, St};
use crate::synthui::Pane;

/// A command picked in a Perform control's shortcut menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Remove the routing (pool entry n).
    Delete(usize),
    /// Exchange every modulation assignment with Perform control j.
    Swap(usize),
    /// Route the control to the selected modulation target.
    AutoAssign,
    /// Swap the range of the control's targets (each depth negated).
    Invert,
}

/// The pool entries Perform control k (0–15) modulates.
pub fn routes_from(p: &Pane, ix: &Ix, k: usize) -> Vec<usize> {
    (0..ROUTES).filter(|&n| g(p, ix, route(n, RT_TARGET)) > 0.5 && decode(g(p, ix, route(n, RT_SRC))) == (K_PERF, k)).collect()
}

/// The control's automatic label: its first target's name (None: not assigned).
pub fn label(p: &Pane, ix: &Ix, k: usize) -> Option<String> {
    routes_from(p, ix, k).first().map(|&n| rack::target_name(p, ix, g(p, ix, route(n, RT_TARGET)).round() as u32))
}

/// The typed name of a name slot (alchemy_names; "" when none).
pub fn custom(p: &Pane, ix: &Ix, slot: usize) -> String {
    lg_synth::alchemy_names::read(&|i| g(p, ix, i), slot)
}

/// Perform control k's shown name: the typed one, else the automatic one (its first target's
/// name), else `default`. Auto Assign never touches a typed name; clearing the text brings the
/// automatic names back.
pub fn shown_name(p: &Pane, ix: &Ix, k: usize, default: &str) -> String {
    let c = custom(p, ix, k);
    if !c.is_empty() { c } else { label(p, ix, k).unwrap_or_else(|| default.to_string()) }
}

/// A name that double-clicking turns into a text field (Enter or clicking away keeps it, Escape
/// cancels; an empty text clears the typed name). `shown` is what is drawn in `r`.
pub fn name_field(p: &mut Pane, st: &mut St, slot: usize, r: egui::Rect, shown: &str, size: f32, col: egui::Color32, align: egui::Align2, current: &str) {
    let editing = st.rename.as_ref().is_some_and(|e| e.0 == slot);
    if !editing {
        let at = match align {
            egui::Align2::LEFT_CENTER => r.left_center(),
            _ => r.center(),
        };
        p.ui.painter().text(at, align, shown, crate::look::regular(size), col);
        let resp = p.ui.interact(r, egui::Id::unique(("alch-name", p.t, slot)), egui::Sense::click());
        if resp.double_clicked() {
            st.rename = Some((slot, current.to_string()));
        }
        return;
    }
    let Some((_, buf)) = st.rename.as_mut() else { return };
    let te = p.ui.put(r, egui::TextEdit::singleline(buf).font(crate::look::regular(size)).horizontal_align(egui::Align::Center));
    if !te.has_focus() && !te.lost_focus() {
        te.request_focus();
    }
    let esc = p.ui.input(|i| i.key_pressed(egui::Key::Escape));
    if esc {
        st.rename = None;
    } else if te.lost_focus() {
        let text = buf.trim().to_string();
        for (id, v) in lg_synth::alchemy_names::encode(slot, &text) {
            p.put(id, v);
        }
        st.rename = None;
    }
}

/// Shows the commands for control k; `axis` is " X" / " Y" on an XY pad, else empty.
pub fn items(ui: &mut egui::Ui, p: &Pane, ix: &Ix, st: &St, k: usize, axis: &str, out: &mut Option<(usize, Act)>) {
    let rs = routes_from(p, ix, k);
    ui.add_enabled_ui(!rs.is_empty(), |ui| {
        ui.menu_button_fit(format!("Delete Modulation{axis}"), |ui| {
            for &n in &rs {
                let t = rack::target_name(p, ix, g(p, ix, route(n, RT_TARGET)).round() as u32);
                if ui.button(t).clicked() {
                    *out = Some((k, Act::Delete(n)));
                    ui.close();
                }
            }
        });
    });
    ui.menu_button_fit(format!("Swap{axis} With"), |ui| {
        for (j, n) in PERF_SOURCES.iter().enumerate().filter(|&(j, _)| j != k) {
            let shown = label(p, ix, j).map(|l| format!("{n} ({l})")).unwrap_or_else(|| n.to_string());
            if ui.button(shown).clicked() {
                *out = Some((k, Act::Swap(j)));
                ui.close();
            }
        }
    });
    let can = st.target > 0 && rack::modulatable(p, ix, st.target) && !rs.iter().any(|&n| g(p, ix, route(n, RT_TARGET)).round() as u32 == st.target);
    if ui.add_enabled(can, egui::Button::new(format!("Auto Assign{axis}"))).clicked() {
        *out = Some((k, Act::AutoAssign));
        ui.close();
    }
    if ui.add_enabled(!rs.is_empty(), egui::Button::new(format!("Invert Knob{axis}"))).clicked() {
        *out = Some((k, Act::Invert));
        ui.close();
    }
}

/// Carries out a command on control k.
pub fn apply(p: &mut Pane, ix: &Ix, st: &St, k: usize, act: Act) {
    match act {
        Act::Delete(n) => rack::remove_route(p, ix, n),
        Act::Swap(j) => {
            let (a, b) = (routes_from(p, ix, k), routes_from(p, ix, j));
            for n in a {
                p.put(route(n, RT_SRC), code(K_PERF, j));
            }
            for n in b {
                p.put(route(n, RT_SRC), code(K_PERF, k));
            }
        }
        Act::AutoAssign => {
            if rack::add_route(p, ix, st.target, code(K_PERF, k)) {
                // the new routing at full depth, so the control does something at once
                if let Some(n) = routes_from(p, ix, k).into_iter().find(|&n| g(p, ix, route(n, RT_TARGET)).round() as u32 == st.target) {
                    p.put(route(n, RT_DEPTH), 1.0);
                }
            }
        }
        Act::Invert => {
            for n in routes_from(p, ix, k) {
                let d = g(p, ix, route(n, RT_DEPTH));
                p.put(route(n, RT_DEPTH), -d);
            }
        }
    }
}

/// The parameters Auto Assign picks for the eight knobs and four XY axes, most useful first
/// (Filter 1 Cutoff / Res / Drive, Filter 2 Cutoff / Res, Ser/Par, Morph All X / Y, LFO 1 Rate,
/// Master Glide, Master Pan, Filter 2 Drive); the envelope knobs get AHDSR 1's stages.
const AUTO_TARGETS: [u32; 12] = [85, 86, 87, 89, 90, 93, 75, 76, 100, 98, 95, 91];

/// The parameters most relevant to the preset as it is, most useful first: the filters that are
/// on, the morph (when a Morph Mode is set), what each sounding source's elements offer (granular
/// Size / Density / RTime, VA Symmetry / Detune, the spectral and additive Position), then the
/// sources' Vol and Tune; the fixed list's leftovers follow.
fn relevant_targets(p: &Pane, ix: &Ix) -> Vec<u32> {
    use lg_synth::alchemy_gran::{self as gr, id as gid};
    let on = |id: u32| g(p, ix, id) >= 0.5;
    let mut v: Vec<u32> = Vec::new();
    if on(364) {
        v.extend([85, 86, 87]);
    }
    if on(367) {
        v.extend([89, 90, 91]);
    }
    if g(p, ix, lg_synth::alchemy::MORPH).round() > 0.0 {
        v.extend([75, 76]);
    }
    for s in 0..4u32 {
        if !on(277 + s) {
            continue;
        }
        if on(313 + s) {
            v.extend([gid(s as usize, gr::SIZE), gid(s as usize, gr::DENSITY), gid(s as usize, gr::RTIME)]);
        }
        if on(297 + s) {
            v.extend([208 + s, 216 + s]);
        }
        if on(293 + s) || on(309 + s) {
            v.push(35 + s);
        }
    }
    for s in 0..4u32 {
        if on(277 + s) {
            v.extend([19 + s, 27 + s]);
        }
    }
    v.extend(AUTO_TARGETS);
    let mut seen = std::collections::HashSet::new();
    v.retain(|t| seen.insert(*t));
    v
}

fn env_targets() -> [u32; 4] {
    use lg_synth::alchemy_mod::{ahd, AH_A, AH_D, AH_R, AH_S};
    [ahd(0, AH_A), ahd(0, AH_D), ahd(0, AH_S), ahd(0, AH_R)]
}

/// Transform pad Auto Assign All (`all`) / Auto Assign Empty: routes Perform controls to
/// suitable parameters (half depth, the control at 0, so the sound stays as it is), then with
/// All makes snapshots 2–8 random variations of snapshot 1.
pub fn auto_assign(p: &mut Pane, ix: &Ix, all: bool, seed: u32) {
    use lg_synth::alchemy::snapv;
    let mut used: Vec<u32> = (0..16).flat_map(|k| routes_from(p, ix, k)).map(|n| g(p, ix, route(n, RT_TARGET)).round() as u32).collect();
    let mut pool = relevant_targets(p, ix).into_iter();
    for k in 0..16usize {
        if !routes_from(p, ix, k).is_empty() {
            if !all {
                continue;
            }
            for n in routes_from(p, ix, k) {
                rack::remove_route(p, ix, n);
            }
        }
        let t = if k >= 12 { Some(env_targets()[k - 12]) } else { pool.by_ref().find(|t| all || !used.contains(t)) };
        let Some(t) = t.filter(|&t| rack::modulatable(p, ix, t)) else { continue };
        if rack::add_route(p, ix, t, code(K_PERF, k))
            && let Some(n) = routes_from(p, ix, k).into_iter().find(|&n| g(p, ix, route(n, RT_TARGET)).round() as u32 == t)
        {
            p.put(route(n, RT_DEPTH), 0.5);
            p.put(lg_synth::alchemy::PERFORM_IDS[k], 0.0);
            p.put(snapv(0, k), 0.0);
            used.push(t);
        }
    }
    if all {
        let mut s = seed | 1;
        for n in 1..8 {
            for i in 0..16 {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let r = (s % 1000) as f32 / 999.0 - 0.5;
                let v = (g(p, ix, snapv(0, i)) + r * 0.5).clamp(0.0, 1.0);
                p.put(snapv(n, i), v);
            }
        }
    }
}

/// Transform pad Clear: bakes what the Perform controls add into their targets, removes their
/// routings and sets every control (and snapshot) to zero.
pub fn clear(p: &mut Pane, ix: &Ix) {
    use lg_synth::alchemy::{snapv, PERFORM_IDS};
    for k in 0..16usize {
        let v = g(p, ix, PERFORM_IDS[k]);
        for n in routes_from(p, ix, k) {
            let t = g(p, ix, route(n, RT_TARGET)).round() as u32;
            let d = g(p, ix, route(n, RT_DEPTH));
            if let Some(&i) = ix.0.get(&t) {
                let prm = &p.params[i];
                let (lo, hi) = (prm.min, prm.max);
                let base = g(p, ix, t);
                let baked = if lg_synth::alchemy_mod::is_volume(t) {
                    base * if d >= 0.0 { 1.0 + d * (v - 1.0) } else { 1.0 + d * v }
                } else {
                    base + d * v * (hi - lo)
                };
                p.put(t, baked.clamp(lo, hi));
            }
            rack::remove_route(p, ix, n);
        }
        p.put(PERFORM_IDS[k], 0.0);
        for s in 0..8 {
            p.put(snapv(s, k), 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_synth::alchemy::{snapv, PERFORM_IDS};

    /// Runs `f` on a Pane over Alchemy's default values; returns the changes it made.
    fn with_pane(vals: Vec<f32>, f: impl FnOnce(&mut Pane, &Ix)) -> Vec<(u32, f32)> {
        let params = lg_synth::alchemy::all_params().to_vec();
        let texts = vec![None; params.len()];
        let ix = Ix::new(&params);
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        let mut f = Some(f);
        let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut p = Pane { ui, o: egui::Pos2::ZERO, params: &params, vals: &vals, texts: &texts, set: Vec::new(), skin: crate::synthui::Skin::new(0, 0, 0), t: 0, actions: Vec::new() };
            if let Some(f) = f.take() {
                f(&mut p, &ix);
            }
            out = std::mem::take(&mut p.set);
        });
        full.textures_delta.clear();
        out
    }
    fn defaults() -> Vec<f32> {
        lg_synth::alchemy::all_params().iter().map(|p| p.default).collect()
    }
    fn last(set: &[(u32, f32)], id: u32) -> Option<f32> {
        set.iter().rev().find(|x| x.0 == id).map(|x| x.1)
    }

    #[test]
    fn auto_assign_swap_invert_delete_clear() {
        let set = with_pane(defaults(), |p, ix| {
            auto_assign(p, ix, false, 7);
            // control 1 → Filter 1 Cutoff, the envelope knobs → AHDSR 1
            assert_eq!(label(p, ix, 0).as_deref(), Some("Filter 1 Cutoff"));
            assert!(label(p, ix, 12).is_some());
            let st = St::default();
            apply(p, ix, &st, 0, Act::Swap(1));
            assert_eq!(label(p, ix, 1).as_deref(), Some("Filter 1 Cutoff"));
            assert_eq!(label(p, ix, 0).as_deref(), Some("Filter 1 Res"));
            let n = routes_from(p, ix, 1)[0];
            apply(p, ix, &st, 1, Act::Invert);
            assert_eq!(g(p, ix, route(n, RT_DEPTH)), -0.5);
            apply(p, ix, &st, 1, Act::Delete(n));
            assert!(routes_from(p, ix, 1).is_empty());
            // Clear: control 1 at 1.0 bakes +half the range of Filter 1 Res into it
            p.put(PERFORM_IDS[0], 1.0);
            clear(p, ix);
            assert!(routes_from(p, ix, 0).is_empty());
        });
        assert!((last(&set, 86).unwrap() - 0.7).abs() < 1e-5);
        assert_eq!(last(&set, PERFORM_IDS[0]), Some(0.0));
        assert_eq!(last(&set, snapv(3, 0)), Some(0.0));
    }

    #[test]
    fn auto_assign_all_makes_snapshot_variations() {
        let set = with_pane(defaults(), |p, ix| auto_assign(p, ix, true, 99));
        let differs = (1..8).any(|n| (0..16).any(|i| last(&set, snapv(n, i)).is_some_and(|v| v != 0.0)));
        assert!(differs);
    }
}
