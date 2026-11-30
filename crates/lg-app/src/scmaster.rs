//! Smart Controls in Master view: the menu bar's EQ button shows the Channel EQ of the whole
//! project (the first Channel EQ on the Stereo Out, or the surround master in a surround project).
//! Its curve fills the pane; a click opens that Channel EQ's window, inserting one in the
//! master's next free slot when there is none.

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::look;
use crate::mixstate::{self, MASTER};

/// The master's Channel EQ slot.
pub fn eq_slot(app: &App) -> Option<usize> {
    mixstate::inserts(app, MASTER).iter().position(|u| u.name == "Channel EQ")
}

/// The master's Channel EQ curve settings (flat when there is none).
pub fn eq_params(app: &App) -> crate::eq::Params {
    eq_slot(app).and_then(|k| mixstate::inserts(app, MASTER).get(k).and_then(|u| crate::eq::Params::from_logic(&u.params))).unwrap_or_default()
}

/// Opens the master's Channel EQ (inserted first when the master has none); its slot.
pub fn open_eq(app: &mut App) -> usize {
    let k = match eq_slot(app) {
        Some(k) => k,
        None => {
            mixstate::checkpoint(app, "Insert Plug-in");
            mixstate::edit_inserts(app, MASTER, |v| v.push(mixstate::new_plugin("Channel EQ")));
            app.load_engine();
            mixstate::inserts(app, MASTER).len().saturating_sub(1)
        }
    };
    app.mix.fx_window = Some((MASTER, k));
    k
}

/// The EQ view of Master view: the curve in a dark box; a click opens the Channel EQ.
pub fn eq_view(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter();
    p.rect_filled(r, 6.0, look::lcd_bg());
    for k in 1..4 {
        let y = r.min.y + r.height() * k as f32 / 4.0;
        p.hline(r.x_range(), y, Stroke::new(1.0, Color32::from_white_alpha(14)));
    }
    let curve = eq_params(app);
    let pts: Vec<egui::Pos2> = (0..=120).map(|k| {
        let f = 20.0 * 1000f32.powf(k as f32 / 120.0);
        pos2(r.min.x + k as f32 / 120.0 * r.width(), r.center().y - crate::eq::response(&curve, f).clamp(-24.0, 24.0) / 24.0 * (r.height() / 2.0 - 6.0))
    }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.6, Color32::from_rgb(0x9c, 0xe0, 0xff))));
    let label = if eq_slot(app).is_some() { "Channel EQ (Master)" } else { "Channel EQ (Master): click to insert" };
    p.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, label, look::semibold(11.0), look::lcd_dim());
    if ui.interact(r, ui.scope_id().with("sc-master-eq"), Sense::click()).on_hover_text("Open the master's Channel EQ").clicked() {
        open_eq(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_eq_opens_or_inserts_the_channel_eq() {
        let mut app = crate::tm::test_app();
        app.mix.master.clear();
        assert!(eq_slot(&app).is_none());
        let k = open_eq(&mut app);
        assert_eq!(eq_slot(&app), Some(k), "inserted on the master");
        assert_eq!(app.mix.fx_window, Some((MASTER, k)));
        let n = mixstate::inserts(&app, MASTER).len();
        assert_eq!(open_eq(&mut app), k, "a second click opens the same one");
        assert_eq!(mixstate::inserts(&app, MASTER).len(), n);
    }
}
