//! Studio's look: light or dark (Logic is dark), the colour theme, liquid glass, the window's
//! title bar. Each app of the suite keeps its own (Studio's in ~/.config/bramble-studio/look.txt);
//! the first time, it starts from Keydeck's glass and title-bar settings, but dark.
//! Colours measured on Logic Pro 13's screenshots (ui-tracks-with-pianoroll.png, 2x).

use std::path::PathBuf;

use egui::{Color32, FontFamily, FontId};

/// Logic's blue for lit buttons (Browser's link / view buttons, the Event List's filter buttons,
/// Catch): #0666AF on win-tracks-1 and ui-event-list.png (dark).
pub const STUDIO_BLUE: u32 = 0x0666af;

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub color_theme: String,
    pub liquid_glass: bool,
    pub system_title_bar: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { dark: true, color_theme: "default".into(), liquid_glass: false, system_title_bar: cfg!(target_os = "macos") }
    }
}

fn config(app: &str, file: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join(app).join(file))
}

pub fn path() -> Option<PathBuf> {
    config("bramble-studio", "look.txt")
}

impl Look {
    pub fn load() -> Look {
        let mut l = Look::default();
        let own = path().and_then(|p| std::fs::read_to_string(p).ok());
        let seeded = own.is_none();
        let Some(text) = own.or_else(|| config("keydeck", "settings.txt").and_then(|p| std::fs::read_to_string(p).ok())) else { return l };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let on = v == "true";
            match k {
                "dark" if !seeded => l.dark = on,
                "color_theme" if !seeded => l.color_theme = v.to_string(),
                "liquid_glass" => l.liquid_glass = on,
                "system_title_bar" => l.system_title_bar = on,
                _ => {}
            }
        }
        l
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        let text = format!("dark={}\ncolor_theme={}\nliquid_glass={}\nsystem_title_bar={}\n", self.dark, self.color_theme, self.liquid_glass, self.system_title_bar);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, text);
    }

    pub fn apply(&self, ctx: &egui::Context) {
        kn_ui::theme::set_default_accent(STUDIO_BLUE);
        kn_ui::theme::set_color_theme(&self.color_theme);
        kn_ui::theme::apply_appearance(ctx, self.dark);
        use_sfera(ctx);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        let dark = self.dark;
        ctx.all_styles_mut(|s| {
            s.visuals.window_shadow = egui::Shadow { offset: [0, 10], blur: 36, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 50 }) };
            s.visuals.popup_shadow = egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if dark { 90 } else { 36 }) };
            for (style, font) in s.text_styles.iter_mut() {
                if *style == egui::TextStyle::Body || *style == egui::TextStyle::Button {
                    font.size = 13.0;
                }
            }
            s.spacing.scroll = egui::style::ScrollStyle::floating();
        });
        kn_ui::glass::set_enabled(self.liquid_glass);
    }
}

/// The interface's text fonts and the Score's music font (also outlined into printed PDFs).
pub static REGULAR: &[u8] = include_bytes!("../assets/fonts/sfera/Sfera-Regular.ttf");
pub static BOLD: &[u8] = include_bytes!("../assets/fonts/sfera/Sfera-Bold.ttf");
pub static BRAVURA: &[u8] = include_bytes!("../fonts/Bravura.otf");

/// SF Pro's metric match (Sfera, bundled with kn-render) first in the interface's families.
fn use_sfera(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    static SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/sfera/Sfera-Semibold.ttf");
    let at = |family: FontFamily| InsertFontFamily { family, priority: FontPriority::Highest };
    static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let g = GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.add_font(FontInsert::new(&format!("lg-sfera-{g}"), egui::FontData::from_static(REGULAR), vec![at(FontFamily::Proportional)]));
    ctx.add_font(FontInsert::new(&format!("lg-sfera-bold-{g}"), egui::FontData::from_static(BOLD), vec![at(FontFamily::Name("bold".into()))]));
    ctx.add_font(FontInsert::new(&format!("lg-sfera-semibold-{g}"), egui::FontData::from_static(SEMIBOLD), vec![at(FontFamily::Name("semibold".into()))]));
    // Bravura (SIL OFL 1.1, Steinberg): the Score's music symbols, by their SMuFL code points
    ctx.add_font(FontInsert::new(&format!("lg-bravura-{g}"), egui::FontData::from_static(BRAVURA), vec![at(FontFamily::Name("bravura".into()))]));
    // the Smart Controls panels' lettering only (scpanel.rs; OFL, assets/fonts): Pinyon Script for
    // the Generic Black / Wood script labels, Michroma for the Electric Piano capitals
    static PINYON: &[u8] = include_bytes!("../assets/fonts/pinyonscript/PinyonScript-Regular.ttf");
    static MICHROMA: &[u8] = include_bytes!("../assets/fonts/michroma/Michroma-Regular.ttf");
    ctx.add_font(FontInsert::new(&format!("lg-sc-script-{g}"), egui::FontData::from_static(PINYON), vec![at(FontFamily::Name("sc-script".into()))]));
    ctx.add_font(FontInsert::new(&format!("lg-sc-wide-{g}"), egui::FontData::from_static(MICHROMA), vec![at(FontFamily::Name("sc-wide".into()))]));
    // Marcellus SC: the Vintage B3 panel's engraved capitals
    static MARCELLUS: &[u8] = include_bytes!("../assets/fonts/marcellussc/MarcellusSC-Regular.ttf");
    ctx.add_font(FontInsert::new(&format!("lg-sc-caps-{g}"), egui::FontData::from_static(MARCELLUS), vec![at(FontFamily::Name("sc-caps".into()))]));
    // the icons (Phosphor + Tabler, MIT): glyphs.rs
    crate::glyphs::add(ctx, g);
}

/// The music font (Bravura) at `size`: SMuFL's em is the staff's height, four staff spaces.
pub fn music(size: f32) -> FontId {
    FontId::new(size, crate::scorefont::family())
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn dark() -> bool {
    !kn_ui::theme::is_light()
}

fn pick(d: u32, l: u32) -> Color32 {
    kn_ui::theme::rgb(if dark() { d } else { l })
}

/// Logic's track-header pills (M|S, R|I) and the volume groove: a tint over the row, so they
/// show on selected and plain rows alike.
pub fn header_pill() -> Color32 {
    if dark() { Color32::from_white_alpha(20) } else { Color32::from_black_alpha(18) }
}
pub fn header_groove() -> Color32 {
    if dark() { Color32::from_black_alpha(95) } else { Color32::from_black_alpha(30) }
}

/// The window's background (behind the panes).
pub fn window_bg() -> Color32 {
    pick(0x1c1c1e, 0xe9e9eb)
}
/// The control bar's band and title bar: one surface (#262626 on the Mac's window capture,
/// interactions/chrome/window-2x-library-open.png).
pub fn bar_bg() -> Color32 {
    pick(0x262626, 0xdedee0)
}
/// A group of control bar buttons (rounded capsule behind them).
pub fn group_bg() -> Color32 {
    pick(0x363636, 0xc8c8cc)
}
pub fn button_on() -> Color32 {
    pick(0x4f4f4f, 0xb0b0b6)
}
/// The LCD's black display.
pub fn lcd_bg() -> Color32 {
    pick(0x101010, 0x1a1a1c)
}
/// The LCD's digits (Logic: blue-white #C6D9E9) and its labels (BAR, BEAT, TEMPO: #576779),
/// measured on the Mac's lcd-0-idle.png.
pub fn lcd_text() -> Color32 {
    Color32::from_rgb(0xc6, 0xd9, 0xe9)
}
pub fn lcd_dim() -> Color32 {
    Color32::from_rgb(0x57, 0x67, 0x79)
}
/// Panes (Browser, Inspector, editors).
pub fn pane_bg() -> Color32 {
    pick(0x262626, 0xf2f2f4)
}
pub fn header_bg() -> Color32 {
    pick(0x2c2c2e, 0xe2e2e4)
}
/// Behind lists and wells (the Browser's results, the preview player): a list's first row.
pub fn lane_bg() -> Color32 {
    list_bg()
}

// ---- lists (measured on Logic 13 @2x: the Browser's results in win-tracks-1, ui-event-list,
// ui-signature-list, ui-project-audio, ui-key-commands-editor). Logic stripes its tables: row 0
// #191919, row 1 #141414, and the stripes go on under the last row.

/// A list's even rows (the first row is even) and the background under a list.
pub fn list_bg() -> Color32 {
    pick(0x191919, 0xffffff)
}
/// A list's odd rows.
pub fn list_stripe() -> Color32 {
    pick(0x141414, 0xf4f5f5)
}
/// Row `i`'s background: Logic's alternating rows.
pub fn list_row(i: usize) -> Color32 {
    if i % 2 == 0 { list_bg() } else { list_stripe() }
}
/// Paints row `i`'s background in `r`.
pub fn paint_list_row(p: &egui::Painter, r: egui::Rect, i: usize) {
    p.rect_filled(r, 0.0, list_row(i));
}
/// The striped rows of a list `h` points high from `top` (row `first` there) down to the bottom
/// of `area`: under a list's last row Logic keeps striping the empty space.
pub fn stripe_rows(p: &egui::Painter, area: egui::Rect, top: f32, h: f32, first: usize) {
    for (k, y) in stripe_spans(area.min.y, area.max.y, top, h) {
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(area.min.x, y.0), egui::pos2(area.max.x, y.1)), 0.0, list_row(first + k));
    }
}
/// In a list's `show_rows` closure, after its rows: the stripes on under the last row (`next`
/// is the index the next row would have).
pub fn stripe_after(ui: &egui::Ui, h: f32, next: usize) {
    stripe_rows(ui.painter(), ui.clip_rect(), ui.cursor().min.y, h, next);
}
/// The rows `stripe_rows` paints: (row offset from `top`, (y0, y1)) clipped to `y_min..y_max`.
pub fn stripe_spans(y_min: f32, y_max: f32, top: f32, h: f32) -> Vec<(usize, (f32, f32))> {
    if h <= 0.0 || y_max <= y_min {
        return Vec::new();
    }
    let k0 = ((y_min - top) / h).floor().max(0.0) as usize;
    let mut out = Vec::new();
    let mut k = k0;
    loop {
        let y0 = top + k as f32 * h;
        if y0 >= y_max {
            break;
        }
        let (a, b) = (y0.max(y_min), (y0 + h).min(y_max));
        if b > a {
            out.push((k, (a, b)));
        }
        k += 1;
    }
    out
}
/// A list's selected rows: Logic's dark blue (the Event List's selected event, #0A3B61); other
/// colour themes (and light mode, no Logic reference yet) their own colour over the list.
pub fn list_selected() -> Color32 {
    let default_theme = kn_ui::theme::tint(Color32::from_gray(0x80)) == Color32::from_gray(0x80) && accent() == kn_ui::theme::base_accent();
    if dark() && default_theme {
        return Color32::from_rgb(0x0a, 0x3b, 0x61);
    }
    mix(list_bg(), accent(), if dark() { 0.5 } else { 0.3 })
}
/// A list's column headers (ui-event-list / ui-signature-list: #1C1C1C) and their hairlines (#363636).
pub fn list_header() -> Color32 {
    pick(0x1c1c1c, 0xf2f2f2)
}

pub fn lane_alt() -> Color32 {
    pick(0x242426, 0xeaeaec)
}
pub fn track_header_bg() -> Color32 {
    pick(0x262626, 0xe4e4e6)
}
pub fn track_selected() -> Color32 {
    pick(0x404040, 0xcfd6e6)
}
pub fn line() -> Color32 {
    pick(0x363636, 0xc4c4c8)
}
pub fn grid_line() -> Color32 {
    pick(0x353535, 0xd8d8dc)
}
/// Text: Logic's labels are white at 85 % (#DCDCDC on its lists, #DEDEDE on panes); a custom
/// theme's `text` wins. Light mode keeps the suite's.
pub fn text() -> Color32 {
    if dark() { kn_ui::usertheme::color("text", pick(0xdedede, 0x1d1d1f)) } else { kn_ui::theme::TEXT() }
}
/// Secondary text: column headers, search placeholder, footers (#989898 measured).
pub fn text_dim() -> Color32 {
    if dark() { kn_ui::usertheme::color("text-dim", pick(0x989898, 0x6e6e73)) } else { kn_ui::theme::TEXT_DIM() }
}
pub fn accent() -> Color32 {
    kn_ui::theme::ACCENT()
}
pub fn playhead() -> Color32 {
    pick(0xe8e8ea, 0x202022)
}
/// Cycle area (Logic's yellow).
pub fn cycle() -> Color32 {
    Color32::from_rgb(0xd6, 0xb1, 0x2a)
}
pub fn record_red() -> Color32 {
    Color32::from_rgb(0xe8, 0x3b, 0x34)
}

/// A track's region colour by kind (Logic: software instruments green, audio blue, Drummer
/// yellow), and the darker / lighter tones regions are drawn in.
pub fn region_color(kind: lg_core::TrackKind) -> Color32 {
    // (measured on Logic's MIDI region body, ui-tracks-with-pianoroll.png: #4DA043)
    match kind {
        lg_core::TrackKind::Instrument => Color32::from_rgb(0x4d, 0xa0, 0x43),
        lg_core::TrackKind::Audio => Color32::from_rgb(0x3b, 0x82, 0xc9),
        lg_core::TrackKind::Drummer => Color32::from_rgb(0xd0, 0xa8, 0x2c),
    }
}

// ---- the Tracks area (measured on Logic 13 at @2x, win-tracks-1-instrument-track.png and
// ui-tracks-global-tracks-markers-tempo-signature.png; values in points / sRGB)

/// The track headers' column (and the empty space under the last header).
pub fn ta_header() -> Color32 {
    pick(0x262626, 0xe4e4e6)
}
/// The focused / selected track's header.
pub fn ta_header_selected() -> Color32 {
    pick(0x404040, 0xcfd6e6)
}
/// The line between headers (the selected header's grey, so it melts into a selected row).
pub fn ta_header_sep() -> Color32 {
    pick(0x404040, 0xd0d0d4)
}
/// The hairline after the number column.
pub fn ta_header_line() -> Color32 {
    if dark() { Color32::from_white_alpha(31) } else { Color32::from_black_alpha(26) }
}
/// The lanes (and the empty area under the tracks).
pub fn ta_lane() -> Color32 {
    if let Some(c) = crate::tracksview::lane(false) {
        return c;
    }
    pick(0x141414, 0xf4f4f6)
}
/// The selected track's lane.
pub fn ta_lane_selected() -> Color32 {
    if let Some(c) = crate::tracksview::lane(true) {
        return c;
    }
    pick(0x1b1b1b, 0xe6eaf2)
}
/// The line at the bottom of each lane.
pub fn ta_lane_line() -> Color32 {
    if let Some(c) = crate::tracksview::h_line() {
        return c;
    }
    pick(0x202020, 0xdcdce0)
}
/// The bar lines over the track lanes (only where there are tracks).
pub fn ta_bar_line() -> Color32 {
    if let Some(c) = crate::tracksview::v_line() {
        return c;
    }
    if dark() { Color32::from_white_alpha(36) } else { Color32::from_black_alpha(30) }
}
/// The ruler's strips, its cycle band while Cycle is off, its ticks.
pub fn ta_ruler() -> Color32 {
    pick(0x141414, 0xeeeef0)
}
pub fn ta_cycle_off() -> Color32 {
    pick(0x303030, 0xd2d2d6)
}
pub fn ta_ruler_tick() -> Color32 {
    if dark() { Color32::from_white_alpha(64) } else { Color32::from_black_alpha(70) }
}
pub fn ta_ruler_bar() -> Color32 {
    if dark() { Color32::from_white_alpha(95) } else { Color32::from_black_alpha(100) }
}
/// The 0.5 pt highlight under the control bar's black seam (#353535).
pub fn seam_highlight() -> Color32 {
    pick(0x353535, 0xf4f4f6)
}
/// The black seams: under the ruler, between headers and lanes.
pub fn ta_seam() -> Color32 {
    pick(0x000000, 0xb4b4b8)
}

fn to_hsl(c: Color32) -> (f32, f32, f32) {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn {
        return (0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h / 6.0, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> Color32 {
    let f = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        let a = s * l.min(1.0 - l);
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(0.0), f(8.0), f(4.0))
}

/// A region's light tint (Logic: the selected region's name bar and border, its notes and
/// waveform): the colour's hue, much lighter and more saturated (#4DA043 → #CCFDCF).
pub fn region_light(c: Color32) -> Color32 {
    let (h, s, _) = to_hsl(c);
    from_hsl(h, (s * 2.2).min(0.92), 0.9)
}
/// The dark text on a selected region's light name bar (#4DA043 → #2C6521).
pub fn region_dark(c: Color32) -> Color32 {
    let (h, s, _) = to_hsl(c);
    from_hsl(h, (s * 1.25).min(0.6), 0.26)
}
/// A track icon's colour: the track colour, brighter (Logic's icon #63D34F over regions #4DA043).
pub fn icon_color(c: Color32) -> Color32 {
    let (h, s, l) = to_hsl(c);
    from_hsl(h, (s * 1.45).min(0.62), (l * 1.25).min(0.62))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// A control bar capsule's fill (Logic 13: #434343 on the #262626 bar; CONTROL-BAR-ANIMATION.txt).
pub fn capsule_fill() -> Color32 {
    kn_ui::theme::tint(pick(0x434343, 0xf4f4f4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_alternate_from_the_lighter_one() {
        kn_ui::theme::set_default_accent(STUDIO_BLUE);
        kn_ui::theme::set_color_theme("default");
        assert_eq!(list_row(0), Color32::from_rgb(0x19, 0x19, 0x19));
        assert_eq!(list_row(1), Color32::from_rgb(0x14, 0x14, 0x14));
        assert_eq!(list_row(2), list_row(0));
        assert_eq!(list_row(7), list_stripe());
    }

    #[test]
    fn stripes_go_on_under_the_last_row() {
        // rows of 24 from y 100; the view 110..200 shows rows 0 (cut) to 4 (cut)
        let s = stripe_spans(110.0, 200.0, 100.0, 24.0);
        assert_eq!(s.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
        assert_eq!(s[0].1, (110.0, 124.0));
        assert_eq!(s[4].1, (196.0, 200.0));
        // starting under the list's last row (row 3 at y 172): parity follows `first`
        let s = stripe_spans(172.0, 220.0, 172.0, 24.0);
        assert_eq!(s, vec![(0, (172.0, 196.0)), (1, (196.0, 220.0))]);
        assert!(stripe_spans(0.0, 10.0, 0.0, 0.0).is_empty());
        assert!(stripe_spans(50.0, 50.0, 0.0, 24.0).is_empty());
    }
}
