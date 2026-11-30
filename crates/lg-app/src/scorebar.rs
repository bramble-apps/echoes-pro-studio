//! The Score Editor's menu bar: MIDI In (step input, shared with the Piano Roll), MIDI Out
//! (notes heard as they're added or selected: the Score's own switch), left of the Display
//! Level, Link and Catch buttons (scoretools.rs), in the Piano Roll's order. `follow`: Catch
//! in Linear view pages to the playhead.

use egui::{pos2, vec2, Color32, Rect, Sense};

use crate::app::App;
use crate::look;

pub const COMMANDS: &[&str] = &[];

const H: f32 = 24.0;
const W: f32 = 30.0;
const GAP: f32 = 8.5;

/// Draws the two buttons from `x`; the x after them.
pub fn buttons(app: &mut App, ui: &mut egui::Ui, bar: Rect, x: f32) -> f32 {
    let y = bar.center().y;
    // (room for the rest of the bar first: the buttons leave when it is narrow)
    if bar.max.x - x < 2.0 * (W + GAP) + 300.0 {
        return x;
    }
    let id = ui.scope_id().with("sc-bar");
    let r_in = Rect::from_min_size(pos2(x, y - H / 2.0), vec2(W, H));
    crate::roll8::in_button(app, ui, r_in, id);
    let r_out = Rect::from_min_size(pos2(r_in.max.x + GAP, y - H / 2.0), vec2(W, H));
    let on = crate::scorevel::midi_out(&app.proj);
    let resp = ui.interact(r_out, id.with("midi-out"), Sense::click()).on_hover_text("MIDI Out: notes you add or select are heard");
    if resp.clicked() {
        crate::scorevel::set_midi_out(app, !on);
    }
    let on = crate::scorevel::midi_out(&app.proj);
    let p = ui.painter();
    p.rect_filled(r_out, 6.0, if on { look::accent() } else if resp.hovered() { look::button_on() } else { look::group_bg() });
    crate::glyphs::paint(p, r_out, crate::glyphs::ph::SPEAKER_HIGH, 16.0, if on { Color32::WHITE } else { look::text() });
    r_out.max.x + GAP
}

/// Catch in Linear view: the first bar shown (`scroll_x`, in bars) after following the playhead
/// at `bar` (in bars) when it has left the `shown` bars.
pub fn follow(scroll_x: f32, shown: f32, bar: f32) -> f32 {
    if bar < scroll_x || bar > scroll_x + (shown - 0.25).max(0.5) {
        (bar.floor()).max(0.0)
    } else {
        scroll_x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_catch_pages_to_the_playhead() {
        // 4 bars shown from bar 2: the playhead at bar 3.5 stays, at 6.2 the view jumps there
        assert_eq!(follow(2.0, 4.0, 3.5), 2.0);
        assert_eq!(follow(2.0, 4.0, 6.2), 6.0);
        // played from before the view: back to it
        assert_eq!(follow(2.0, 4.0, 0.4), 0.0);
    }
}
