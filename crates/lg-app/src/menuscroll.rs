//! Long menus fit the screen as macOS draws them: the menu is clamped to the screen, and when its items
//! don't fit, a scroll-arrow strip (▲ / ▼) sits at the top and/or bottom edge; hovering a strip scrolls
//! the menu (faster near its outer edge), and the mouse wheel scrolls it too. No scroll bar.

use egui::{Rect, Ui};

/// Gap kept between a menu and the screen edge (macOS keeps ~5 pt).
pub const MARGIN: f32 = 5.0;
/// Height of a scroll-arrow strip (macOS: one menu row's worth, ~18 pt).
pub const ARROW_H: f32 = 18.0;
/// Hover-scroll speed, points per second.
const SPEED: f32 = 360.0;

/// The tallest a menu whose top is at `top` may be on a screen `screen`: down to the screen's bottom edge;
/// if that leaves less than half the screen, the whole screen height (the popup area then shifts up).
pub fn max_height(screen: Rect, top: f32) -> f32 {
    let below = screen.bottom() - MARGIN - top;
    let whole = screen.height() - 2.0 * MARGIN;
    if below >= whole * 0.5 { below } else { whole }.max(ARROW_H * 3.0)
}

/// Which arrow strips show for `content` points of items in a `view`-high menu scrolled by `offset`.
pub fn arrows(content: f32, view: f32, offset: f32) -> (bool, bool) {
    if content <= view + 0.5 {
        return (false, false);
    }
    (offset > 0.5, offset < content - view - 0.5)
}

/// Shows a menu's items in `ui`, clamped to the screen with macOS scroll arrows when they don't fit.
pub fn fit<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    // rows as macOS (Logic) spaces a menu's: 22 pt a row at 13 pt text, no gap between them (the
    // suite's control spacing made them 30 pt, issue 11); larger text (Large menu font) keeps
    // the same few points around it
    let text_h = ui.text_style_height(&egui::TextStyle::Button);
    let row = (text_h + 6.0).max(22.0).round();
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = row;
    ui.spacing_mut().button_padding.y = ((row - text_h) / 2.0).max(1.0);
    // (once per popup layer and pass: a menu whose items are already fitted adds them plainly)
    let mark = egui::Id::new(("menuscroll-layer", ui.layer_id())).with(ui.ctx().cumulative_pass_nr());
    if ui.ctx().data(|d| d.get_temp::<bool>(mark)).is_some() {
        return add(ui);
    }
    ui.ctx().data_mut(|d| d.insert_temp(mark, true));
    let screen = ui.ctx().content_rect();
    let top = ui.min_rect().top();
    // (the popup's own frame below the items counts too: a menu a few points taller than the
    // room below was pushed up by egui, over the menu bar title that opened it; issue 11)
    let frame = ui.spacing().menu_margin.bottom as f32 + ui.visuals().window_stroke.width + 1.0;
    let max_h = (max_height(screen, top) - frame).max(ARROW_H * 3.0);
    // The popup's Ui is only as tall as its area was last frame, and a scroll area never grows past
    // the space it's given, so without this a menu stays condensed even with room below it.
    ui.set_max_height(max_h);
    let id = ui.id().with("menuscroll");
    let pending: Option<f32> = ui.ctx().data(|d| d.get_temp(id));
    let mut sa = egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(max_h)
        .auto_shrink([true, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(off) = pending {
        sa = sa.vertical_scroll_offset(off);
        ui.ctx().data_mut(|d| d.remove::<f32>(id));
    }
    let out = sa.show(ui, add);
    let view = out.inner_rect;
    let content = out.content_size.y;
    let offset = out.state.offset().y;
    let (up, down) = arrows(content, view.height(), offset);
    if !(up || down) {
        return out.inner;
    }
    let dt = ui.input(|i| i.stable_dt).min(0.05);
    let bg = ui.visuals().window_fill;
    let fg = ui.visuals().text_color();
    let mut new_off = None;
    for (show, at_top) in [(up, true), (down, false)] {
        if !show {
            continue;
        }
        let r = if at_top {
            Rect::from_min_size(view.min, egui::vec2(view.width(), ARROW_H))
        } else {
            Rect::from_min_size(egui::pos2(view.min.x, view.max.y - ARROW_H), egui::vec2(view.width(), ARROW_H))
        };
        // the strip covers the items under it and takes their hover/clicks
        let resp = ui.interact(r, id.with(at_top), egui::Sense::click());
        ui.painter().rect_filled(r, 0.0, bg);
        let c = r.center();
        let (a, b) = if at_top { (-3.5, 3.0) } else { (3.5, -3.0) };
        ui.painter().add(egui::Shape::convex_polygon(
            vec![egui::pos2(c.x, c.y + a), egui::pos2(c.x + 5.0, c.y + b), egui::pos2(c.x - 5.0, c.y + b)],
            fg,
            egui::Stroke::NONE,
        ));
        if resp.hovered() {
            let step = SPEED * dt;
            let o = if at_top { (offset - step).max(0.0) } else { (offset + step).min(content - view.height()) };
            new_off = Some(o);
        }
    }
    if let Some(o) = new_off {
        ui.ctx().data_mut(|d| d.insert_temp(id, o));
        ui.ctx().request_repaint();
    }
    out.inner
}

/// Every menu and pop-up in lg-app goes through these (the source test below fails on a bare
/// `menu_button` / `context_menu` / `Popup::…show`), so none can run off the screen.
pub trait UiFit {
    fn menu_button_fit<'a, R>(&mut self, atoms: impl egui::IntoAtoms<'a>, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>>;
}

impl UiFit for Ui {
    #[allow(clippy::disallowed_methods)]
    fn menu_button_fit<'a, R>(&mut self, atoms: impl egui::IntoAtoms<'a>, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>> {
        self.menu_button(atoms, |ui| fit(ui, add))
    }
}

pub trait ResponseFit {
    fn context_menu_fit(&self, add: impl FnOnce(&mut Ui)) -> Option<egui::InnerResponse<()>>;
}

impl ResponseFit for egui::Response {
    fn context_menu_fit(&self, add: impl FnOnce(&mut Ui)) -> Option<egui::InnerResponse<()>> {
        self.context_menu(|ui| fit(ui, add))
    }
}

pub trait PopupFit {
    fn show_fit<R>(self, add: impl FnOnce(&mut Ui) -> R) -> Option<egui::InnerResponse<R>>;
}

impl PopupFit for egui::Popup<'_> {
    fn show_fit<R>(self, add: impl FnOnce(&mut Ui) -> R) -> Option<egui::InnerResponse<R>> {
        self.show(|ui| fit(ui, add))
    }
}

#[cfg(test)]
mod tests {
    /// No bare menu call left anywhere in lg-app's sources.
    #[test]
    fn every_menu_in_lg_app_is_fitted() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut bad = Vec::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "rs") || p.ends_with("menuscroll.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            for (n, l) in text.lines().enumerate() {
                let popup_show = l.contains("Popup::") && l.contains(".show(");
                if l.contains(".menu_button(") || l.contains(".context_menu(") || popup_show {
                    bad.push(format!("{}:{}", p.display(), n + 1));
                }
            }
        }
        assert!(bad.is_empty(), "unfitted menus: {bad:?}");
    }

    use super::*;

    /// Issue 11: a long menu from the menu bar on a short window opened over its own title (the
    /// File title couldn't be clicked again to close it).
    #[test]
    fn a_menu_bar_menu_never_covers_the_bar() {
        use super::UiFit as _;
        let ctx = egui::Context::default();
        kn_ui::theme::apply(&ctx);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 420.0));
        let mut title = Rect::NOTHING;
        let mut menu = Rect::NOTHING;
        let mut rows = (Rect::NOTHING, Rect::NOTHING);
        for f in 0..8 {
            let mut input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            // click the title once, then hold the pointer on it
            let at = if title.is_positive() { title.center() } else { egui::pos2(20.0, 10.0) };
            input.events.push(egui::Event::PointerMoved(at));
            if f == 1 {
                input.events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
            }
            if f == 2 {
                input.events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            }
            std::mem::forget(ctx.run_ui(input, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    let r = ui.menu_button_fit("File", |ui| {
                        fit(ui, |ui| {
                            for i in 0..60 {
                                let r = ui.button(format!("Item {i}")).rect;
                                if i == 0 {
                                    rows.0 = r;
                                } else if i == 1 {
                                    rows.1 = r;
                                }
                            }
                        });
                    });
                    title = r.response.rect;
                });
            }));
            menu = ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id)).fold(Rect::NOTHING, |a, b| a.union(b)));
        }
        assert!(menu.is_positive(), "the menu opened");
        assert!(menu.top() >= title.bottom() - 1.0, "menu {menu:?} over its title {title:?}");
        assert!(menu.bottom() <= screen.bottom(), "and on the screen");
        // rows a macOS menu's 22 pt apart (Logic's), not the suite's roomier control spacing
        let pitch = rows.1.top() - rows.0.top();
        eprintln!("menu row pitch {pitch}");
        assert!((20.0..=23.0).contains(&pitch), "row pitch {pitch}");
    }

    #[test]
    fn long_menu_is_clamped_on_screen() {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        // a menu-bar menu opening under the 24 pt bar may run to 5 pt above the bottom
        let h = max_height(screen, 24.0);
        assert!(24.0 + h <= 800.0 - MARGIN + 0.01);
        // a context menu opened near the bottom may use the whole screen (egui shifts it up)
        assert!((max_height(screen, 760.0) - (800.0 - 2.0 * MARGIN)).abs() < 0.01);
    }

    #[test]
    fn arrows_show_only_where_items_are_hidden() {
        assert_eq!(arrows(300.0, 400.0, 0.0), (false, false));
        assert_eq!(arrows(900.0, 400.0, 0.0), (false, true));
        assert_eq!(arrows(900.0, 400.0, 200.0), (true, true));
        assert_eq!(arrows(900.0, 400.0, 500.0), (true, false));
    }
}
