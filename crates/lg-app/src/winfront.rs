//! Window menu ▸ Open Mixer / Open Score Editor / Open Main Window: choosing a window of a type
//! that is open but behind other windows brings it forward; when one of that type is already in
//! front, another of that type opens (the types that open several windows).

use egui::{Context, Id, LayerId, Order};

use crate::app::App;

pub const COMMANDS: &[&str] = &["Open Mixer", "Open Score Editor", "Open Main Window"];

#[derive(Debug, PartialEq)]
pub enum Choice {
    /// None of the type is open (or one is already in front): open another.
    OpenAnother,
    /// One is open behind others: bring this one forward.
    Raise(LayerId),
}

/// `layers`: the floating windows from back to front; `mine`: the type's windows.
pub fn decide(layers: &[LayerId], mine: &[LayerId]) -> Choice {
    let Some(frontmost) = layers.iter().rev().find(|l| mine.contains(l)) else { return Choice::OpenAnother };
    match layers.last() {
        Some(top) if top == frontmost => Choice::OpenAnother,
        _ => Choice::Raise(*frontmost),
    }
}

fn layer(id: Id) -> LayerId {
    LayerId::new(Order::Middle, id)
}

/// The window layers of the type a command opens.
fn windows_of(app: &App, ctx: &Context, name: &str) -> Vec<LayerId> {
    match name {
        "Open Mixer" | "Open Mixer…" => app.mixwins.list.iter().map(|m| layer(Id::new(("mixer-window", m.id)))).collect(),
        "Open Score Editor" | "Open Score Editor…" => crate::scorewin::wins(ctx).score.iter().map(|w| layer(Id::new(("lg-score-window", w.id)))).collect(),
        "Open Main Window" | "Open Main Window…" => crate::trackswin::ids().into_iter().map(|n| layer(Id::new(("second-tracks-window", n)))).collect(),
        _ => Vec::new(),
    }
}

/// A Window menu item (or its key): true when it only brought a window forward.
pub fn command(app: &mut App, ctx: &Context, name: &str) -> bool {
    let mine = windows_of(app, ctx, name);
    if mine.is_empty() {
        return false;
    }
    // (the floating windows, back to front; a window the pointer-less frame hides is left out)
    let layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().filter(|l| l.order == Order::Middle && m.areas().is_visible(l)).collect());
    match decide(&layers, &mine) {
        Choice::Raise(l) => {
            ctx.move_to_top(l);
            true
        }
        Choice::OpenAnother => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(n: u32) -> LayerId {
        layer(Id::new(("w", n)))
    }

    #[test]
    fn a_window_behind_others_comes_forward() {
        assert_eq!(decide(&[l(1), l(2), l(3)], &[l(1)]), Choice::Raise(l(1)));
        // (several of the type: the one nearest the front)
        assert_eq!(decide(&[l(1), l(2), l(3)], &[l(1), l(2)]), Choice::Raise(l(2)));
    }

    #[test]
    fn one_already_in_front_opens_another() {
        assert_eq!(decide(&[l(1), l(2), l(3)], &[l(1), l(3)]), Choice::OpenAnother);
    }

    #[test]
    fn none_open_opens_one() {
        assert_eq!(decide(&[l(1), l(2)], &[]), Choice::OpenAnother);
    }

    #[test]
    fn a_mixer_window_not_drawn_yet_is_not_raised() {
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        assert!(!command(&mut app, &ctx, "Open Mixer"), "none open: the normal command opens one");
        crate::mixwins::open(&mut app);
        // (not drawn yet, so not in the layers: the type counts as not in front)
        assert!(!command(&mut app, &ctx, "Open Mixer"));
    }
}
