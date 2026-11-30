//! The surround format indicator: a small square with a dot for each ear-level speaker at its
//! position (front at the top), no dots for height speakers; shown with the format's name by
//! audio files recorded in surround (Project Audio Browser's Info column) and regions.

use eframe::egui::{self, pos2, Color32, Painter, Rect};
use lg_dsp::surround::{position, Ch, Format};

/// The format a file of `channels` channels is, preferring the project's surround format when
/// it has that many channels (a 7.1 and a 5.1.2 file both have eight).
pub fn format_of_channels(channels: usize, project: Format) -> Option<Format> {
    if channels < 4 {
        return None;
    }
    if project.n() == channels {
        return Some(project);
    }
    [Format::Quad, Format::S51, Format::S61, Format::S71, Format::S512, Format::S514, Format::S712, Format::S714]
        .into_iter()
        .find(|f| f.n() == channels)
}

/// The dots' places in the unit square for the format: ear-level speakers only.
pub fn dots(f: Format) -> Vec<(Ch, f32, f32)> {
    f.channels()
        .iter()
        .filter(|c| !c.height() && **c != Ch::Lfe)
        .map(|c| {
            let (az, _) = position(f, *c);
            let a = az.to_radians();
            (*c, 0.5 + 0.38 * a.sin(), 0.5 - 0.38 * a.cos())
        })
        .collect()
}

/// Draws the indicator in a square of `size` centred on `at`.
pub fn paint(p: &Painter, at: egui::Pos2, size: f32, f: Format, color: Color32) {
    let r = Rect::from_center_size(at, egui::vec2(size, size));
    p.rect_stroke(r, 2.0, egui::Stroke::new(1.0, color), egui::StrokeKind::Inside);
    for (_, x, y) in dots(f) {
        p.circle_filled(pos2(r.left() + x * size, r.top() + y * size), (size * 0.07).max(0.9), color);
    }
}

/// The format's name next to the indicator ("5.1").
pub fn label(f: Format) -> &'static str {
    f.short()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indicator_has_ear_level_dots_only() {
        // 5.1: L C R Ls Rs (no LFE dot); 7.1.4: the four height speakers add nothing
        assert_eq!(dots(Format::S51).len(), 5);
        assert_eq!(dots(Format::S714).len(), dots(Format::S71).len());
        // front at the top, surrounds below the middle
        let d = dots(Format::S51);
        let y = |c: Ch| d.iter().find(|x| x.0 == c).unwrap().2;
        assert!(y(Ch::C) < 0.5 && y(Ch::Ls) > 0.5);
        assert_eq!(format_of_channels(6, Format::S51), Some(Format::S51));
        assert_eq!(format_of_channels(8, Format::S512), Some(Format::S512));
        assert_eq!(format_of_channels(8, Format::S51), Some(Format::S71));
        assert_eq!(format_of_channels(2, Format::S51), None);
    }
}
