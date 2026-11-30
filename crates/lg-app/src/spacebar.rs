//! Space Designer's parameter bars: a horizontal row of numeric fields under the main display.
//! The selected view's values come first (in the filter view the main filter parameters, On /
//! Mode / Resonance, sit at the right end); the global parameters follow, with IR Offset the
//! first of them. Every number is a field: drag it vertically to change it, double-click to
//! type a value (Option-click for the default).

use egui::{Align2, Rect, Sense, pos2, vec2};
use lg_dsp::{Param, Unit};
use lg_fx::space_convolver::{FILTER, F_MODE, F_RES, IR_OFFSET, view_of};

use crate::look;

const CELL_W: f32 = 112.0;
const CELL_H: f32 = 40.0;

/// The ids of the view's parameter bar, left to right: the view's own parameters, the main filter
/// ones last (so they land at the right end) in the filter view.
pub fn view_bar_ids(ids: &[u32], view: usize) -> Vec<u32> {
    let main = [FILTER, F_MODE, F_RES];
    let mut v: Vec<u32> = ids.iter().copied().filter(|id| view_of(*id) == Some(view) && !(view == 1 && main.contains(id))).collect();
    if view == 1 {
        v.extend(main.iter().copied().filter(|id| ids.contains(id)));
    }
    v
}

/// The ids of the global parameters, IR Offset first.
pub fn global_bar_ids(ids: &[u32]) -> Vec<u32> {
    let mut v: Vec<u32> = ids.iter().copied().filter(|id| view_of(*id).is_none()).collect();
    if let Some(i) = v.iter().position(|id| *id == IR_OFFSET) {
        v.remove(i);
        v.insert(0, IR_OFFSET);
    }
    v
}

/// One bar of fields; the parameters changed.
pub fn bar(ui: &mut egui::Ui, params: &[Param], values: &[f32], ids: &[u32], title: &str, salt: &str) -> Vec<(u32, f32)> {
    let mut set = Vec::new();
    if ids.is_empty() {
        return set;
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(title).font(look::semibold(11.0)).color(look::text_dim()));
    let w = ui.available_width();
    let per = ((w / CELL_W).floor() as usize).max(1);
    let rows = ids.len().div_ceil(per);
    let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * CELL_H), Sense::hover());
    let p = ui.painter().clone();
    for (n, id) in ids.iter().enumerate() {
        let Some(i) = params.iter().position(|q| q.id == *id) else { continue };
        let (prm, v) = (&params[i], values[i]);
        let (col, row) = (n % per, n / per);
        let cell = Rect::from_min_size(area.min + vec2(col as f32 * CELL_W, row as f32 * CELL_H), vec2(CELL_W - 6.0, CELL_H - 4.0));
        p.rect_filled(cell, 4.0, look::group_bg());
        p.text(pos2(cell.min.x + 6.0, cell.min.y + 8.0), Align2::LEFT_CENTER, prm.name, look::regular(9.5), look::text_dim());
        let field = Rect::from_min_max(pos2(cell.min.x + 2.0, cell.min.y + 15.0), pos2(cell.max.x - 2.0, cell.max.y - 1.0));
        let fid = ui.scope_id().with((salt, "sd-bar", prm.id));
        match prm.unit {
            Unit::Menu => {
                if let Some(k) = crate::widgets::choice_slot(ui, field, fid, v.round().max(0.0) as usize, prm.choices) {
                    set.push((prm.id, k as f32));
                }
            }
            Unit::OnOff => {
                let mut on = v >= 0.5;
                if crate::widgets::check_slot(ui, field, fid, &mut on) {
                    set.push((prm.id, if on { 1.0 } else { 0.0 }));
                }
            }
            _ => {
                let mut nv = v;
                let step = field_step(prm);
                let shown = |x: f32| crate::pluginwin::fmt(prm, x);
                if ui.input(|i| i.modifiers.alt)
                    && ui.interact(field, fid.with("alt"), Sense::click()).clicked()
                {
                    set.push((prm.id, prm.default));
                } else if crate::widgets::value_slot(ui, field, fid, &mut nv, prm.min, prm.max, prm.default, step, &shown) {
                    set.push((prm.id, nv));
                }
            }
        }
    }
    set
}

/// The Direction Mixer's window: fields in a bar. The Low / High direction and spread matter only
/// with Split on; Crossover is a field: drag it vertically or double-click and type.
pub fn direction_mixer(ui: &mut egui::Ui, params: &[Param], values: &[f32]) -> Vec<(u32, f32)> {
    let split = params.iter().position(|p| p.name == "Split").is_some_and(|i| values[i] >= 0.5);
    let ids: Vec<u32> = params.iter().filter(|p| !p.hidden && (split || !(p.name.ends_with(" Low") || p.name.ends_with(" High")))).map(|p| p.id).collect();
    bar(ui, params, values, &ids, "Direction Mixer", "dm")
}

/// A drag step for a field: about a three-hundredth of its range.
fn field_step(p: &Param) -> f32 {
    ((p.max - p.min) / 300.0).max(1e-4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ir_offset_leads_the_global_bar_and_filter_params_end_the_filter_bar() {
        let all: Vec<u32> = lg_fx::by_logic_name("Space Designer", 48000.0).unwrap().params().iter().map(|p| p.id).collect();
        let g = global_bar_ids(&all);
        assert_eq!(g.first(), Some(&IR_OFFSET));
        assert!(g.iter().all(|id| view_of(*id).is_none()));
        let f = view_bar_ids(&all, 1);
        assert_eq!(&f[f.len() - 3..], &[FILTER, F_MODE, F_RES]);
        assert!(f.len() > 3);
        // no filter parameter in the volume view's bar
        assert!(view_bar_ids(&all, 0).iter().all(|id| view_of(*id) == Some(0)));
    }
}
