//! The Smart Controls panels' rendered hardware (our own renders, tool/smartcontrols/render_sc.py:
//! the pedals' ray marcher, seen from above): the big ridged knob (a strip of frames over half a
//! turn, crossfaded), the small knob, bat toggles, LEDs, buttons, fader caps,
//! drawbar tabs, and tileable surface grain for the panel materials. Each at 1x and 2x; the 2x
//! art is used on screens with 1.5 or more pixels per point.

use egui::{Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2};

/// (name, half width, half height in points, frames, 1x, 2x)
type Part = (&'static str, f32, f32, usize, &'static [u8], &'static [u8]);

macro_rules! part {
    ($n:literal, $w:expr, $h:expr, $f:expr) => {
        ($n, $w, $h, $f, include_bytes!(concat!("../assets/smartcontrols/1x/", $n, ".png")), include_bytes!(concat!("../assets/smartcontrols/2x/", $n, ".png")))
    };
}

/// Big knob frames: half a turn (the top repeats every 180°).
pub const BIG_FRAMES: usize = 30;
/// The big knob's radius in its sprite's points (render_sc.py: R = 26 in a 36-point half box).
pub const BIG_R: f32 = 26.0;
/// The small / chrome knob's top radius (R = 19, skirt 20.8, in a 28-point half box).
pub const SMALL_R: f32 = 20.8;

const PARTS: &[Part] = &[
    part!("big", 36.0, 36.0, BIG_FRAMES),
    part!("small", 28.0, 28.0, 1),
    part!("tog_up", 22.0, 26.0, 1),
    part!("tog_down", 22.0, 26.0, 1),
    part!("btn_up", 18.0, 18.0, 1),
    part!("btn_down", 18.0, 18.0, 1),
    part!("fader", 16.0, 22.0, 1),
    part!("xy_pad", 54.0, 54.0, 1),
    part!("xy_puck", 22.0, 22.0, 1),
    part!("tab_brown", 14.0, 16.0, 1),
    part!("tab_white", 14.0, 16.0, 1),
    part!("tab_black", 14.0, 16.0, 1),
    part!("led_amber_on", 12.0, 12.0, 1),
    part!("led_amber_off", 12.0, 12.0, 1),
    part!("led_red_on", 12.0, 12.0, 1),
    part!("led_red_off", 12.0, 12.0, 1),
    part!("led_green_on", 12.0, 12.0, 1),
    part!("led_green_off", 12.0, 12.0, 1),
    part!("led_blue_on", 12.0, 12.0, 1),
    part!("led_blue_off", 12.0, 12.0, 1),
    part!("tex_grain", 128.0, 128.0, 1),
    part!("tex_brushed", 128.0, 128.0, 1),
    part!("tex_tolex", 128.0, 128.0, 1),
    part!("tex_wood", 128.0, 128.0, 1),
    part!("tex_matte", 128.0, 128.0, 1),
];

const TEX: TextureOptions = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
const TILE: TextureOptions = TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };

fn part(name: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| p.0 == name)
}

/// Whether the 2x art is used.
pub fn hi(ctx: &Context) -> bool {
    ctx.pixels_per_point() >= 1.5
}

fn tex(ctx: &Context, name: &str) -> Option<TextureHandle> {
    let &(n, _, _, _, b1, b2) = part(name)?;
    let two = hi(ctx);
    let id = Id::unique(("sc-art", n, two));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let img = match image::load_from_memory(if two { b2 } else { b1 }) {
        Ok(i) => {
            let i = i.to_rgba8();
            ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
        }
        Err(_) => ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
    };
    let t = ctx.load_texture(format!("sc-{n}-{two}"), img, if n.starts_with("tex_") { TILE } else { TEX });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// Draws sprite `name` centred at `c`; `k` = screen points per sprite point; `frame` of its strip;
/// `tint` multiplies it (white: as rendered; alpha fades it).
pub fn sprite(p: &Painter, name: &str, c: Pos2, k: f32, frame: usize, tint: Color32) {
    let Some(&(_, hw, hh, frames, ..)) = part(name) else { return };
    let Some(t) = tex(p.ctx(), name) else { return };
    let f = frame.min(frames - 1) as f32 / frames as f32;
    let uv = Rect::from_min_max(pos2(f, 0.0), pos2(f + 1.0 / frames as f32, 1.0));
    p.image(t.id(), Rect::from_center_size(c, vec2(2.0 * hw * k, 2.0 * hh * k)), uv, tint);
}

// ---- v2 parts (render_sc.py v2): each knob's turn as 64 frames over its 300° travel, laid out
// eight frames a row (a single strip would pass the GPU's texture size); rendered at 8 px per
// point and filtered to 2 px per point (1x: half that)

/// (name, half width, half height in points, frames, columns, 1x, 2x)
type Grid = (&'static str, f32, f32, usize, usize, &'static [u8], &'static [u8]);

macro_rules! grid {
    ($n:literal, $w:expr, $h:expr, $f:expr, $c:expr) => {
        ($n, $w, $h, $f, $c, include_bytes!(concat!("../assets/smartcontrols/1x/", $n, ".png")), include_bytes!(concat!("../assets/smartcontrols/2x/", $n, ".png")))
    };
}

pub const TURN_FRAMES: usize = 64;

const GRIDS: &[Grid] = &[
    // (each box padded for the part's whole cast shadow: render_sc.py V2_KNOBS)
    grid!("gold2", 42.0, 42.0, TURN_FRAMES, 8),
    grid!("ep2", 50.0, 50.0, TURN_FRAMES, 8),
    grid!("wood2", 40.0, 40.0, TURN_FRAMES, 8),
    grid!("big2", 40.0, 40.0, TURN_FRAMES, 8),
    grid!("mb2", 35.0, 35.0, TURN_FRAMES, 8),
    grid!("ms2", 34.0, 34.0, TURN_FRAMES, 8),
    grid!("b3k2", 32.0, 32.0, TURN_FRAMES, 8),
    grid!("clav2", 38.0, 38.0, TURN_FRAMES, 8),
    grid!("ed2", 34.0, 34.0, TURN_FRAMES, 8),
    grid!("mel2", 36.0, 36.0, TURN_FRAMES, 8),
    grid!("mst2", 37.0, 37.0, TURN_FRAMES, 8),
    grid!("chk2", 42.0, 42.0, TURN_FRAMES, 8),
    grid!("cba2", 40.0, 40.0, TURN_FRAMES, 8),
    grid!("jewel_amber_on", 13.0, 13.0, 1, 1),
    grid!("jewel_amber_off", 13.0, 13.0, 1, 1),
    grid!("tog2_up", 34.0, 36.0, 1, 1),
    grid!("tog2_down", 34.0, 36.0, 1, 1),
];

fn grid_tex(ctx: &Context, name: &str) -> Option<(&'static Grid, TextureHandle)> {
    let g = GRIDS.iter().find(|g| g.0 == name)?;
    let two = hi(ctx);
    let id = Id::unique(("sc-grid", g.0, two));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some((g, t));
    }
    let img = match image::load_from_memory(if two { g.6 } else { g.5 }) {
        Ok(i) => {
            let i = i.to_rgba8();
            ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
        }
        Err(_) => ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
    };
    let t = ctx.load_texture(format!("scg-{}-{two}", g.0), img, TEX);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some((g, t))
}

fn grid_frame(p: &Painter, name: &str, c: Pos2, k: f32, frame: usize, tint: Color32) {
    let Some((&(_, hw, hh, frames, cols, ..), t)) = grid_tex(p.ctx(), name) else { return };
    let rows = frames.div_ceil(cols);
    let f = frame.min(frames - 1);
    let (cx, cy) = ((f % cols) as f32 / cols as f32, (f / cols) as f32 / rows as f32);
    let uv = Rect::from_min_max(pos2(cx, cy), pos2(cx + 1.0 / cols as f32, cy + 1.0 / rows as f32));
    p.image(t.id(), Rect::from_center_size(c, vec2(2.0 * hw * k, 2.0 * hh * k)), uv, tint);
}

/// The frames either side of a knob value (0..1 over the travel) and the blend between them.
pub fn turn_frames(v: f32) -> (usize, usize, f32) {
    let t = v.clamp(0.0, 1.0) * (TURN_FRAMES - 1) as f32;
    let a = t.floor() as usize;
    (a, (a + 1).min(TURN_FRAMES - 1), t.fract())
}

/// Each v2 knob split in two (tool/smartcontrols/split_v2.py): what stays still while it turns (the
/// cast and contact shadow, highlights and sheen from the fixed light, rim shading) and what turns
/// (pointer, skirt marks, turning texture) as rendered in frame 32 (value 32/63). (name, static 1x, 2x, turning 1x, 2x)
type Split = (&'static str, &'static [u8], &'static [u8], &'static [u8], &'static [u8]);

macro_rules! split {
    ($n:literal) => {
        (
            $n,
            include_bytes!(concat!("../assets/smartcontrols/1x/", $n, "_s.png")),
            include_bytes!(concat!("../assets/smartcontrols/2x/", $n, "_s.png")),
            include_bytes!(concat!("../assets/smartcontrols/1x/", $n, "_p.png")),
            include_bytes!(concat!("../assets/smartcontrols/2x/", $n, "_p.png")),
        )
    };
}

const SPLITS: &[Split] = &[
    split!("gold2"), split!("ep2"), split!("wood2"), split!("big2"), split!("mb2"), split!("ms2"), split!("b3k2"),
    split!("clav2"), split!("ed2"), split!("mel2"), split!("mst2"), split!("chk2"), split!("cba2"),
];

/// A knob's turning travel (radians, value 0 to 1), centred on straight up at value 0.5.
pub const TRAVEL: f32 = 300.0 * std::f32::consts::PI / 180.0;

fn split_tex(ctx: &Context, name: &str, turning: bool) -> Option<TextureHandle> {
    let s = SPLITS.iter().find(|s| s.0 == name)?;
    let two = hi(ctx);
    let id = Id::unique(("sc-split", s.0, two, turning));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let bytes = match (turning, two) { (false, false) => s.1, (false, true) => s.2, (true, false) => s.3, (true, true) => s.4 };
    let img = match image::load_from_memory(bytes) {
        Ok(i) => {
            let i = i.to_rgba8();
            ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
        }
        Err(_) => ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
    };
    let t = ctx.load_texture(format!("scs-{}-{two}-{turning}", s.0), img, TEX);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// A v2 knob `name` at value `v`, `k` screen points per sprite point; `tint` multiplies it (grey
/// for an unmapped one). The still layer is drawn as is and the turning layer over it, rotated
/// about the centre, so the shadow and the lighting stay put as in Logic.
pub fn knob(p: &Painter, name: &str, c: Pos2, k: f32, v: f32, tint: Color32) {
    let Some(&(_, hw, hh, ..)) = GRIDS.iter().find(|g| g.0 == name) else { return };
    let (Some(st), Some(tu)) = (split_tex(p.ctx(), name, false), split_tex(p.ctx(), name, true)) else {
        return;
    };
    let r = Rect::from_center_size(c, vec2(2.0 * hw * k, 2.0 * hh * k));
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(st.id(), r, full, tint);
    let mut m = egui::Mesh::with_texture(tu.id());
    m.add_rect_with_uv(r, full, tint);
    m.rotate(egui::emath::Rot2::from_angle(turn_angle(v)), c);
    p.add(m);
}

/// The turning layer's rotation for value `v` (radians, clockwise on screen).
pub fn turn_angle(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) - 32.0 / 63.0) * TRAVEL
}

/// A single-frame v2 part (lamps, switches).
pub fn part2(p: &Painter, name: &str, c: Pos2, k: f32, tint: Color32) {
    grid_frame(p, name, c, k, 0, tint);
}

// ---- v2 panel grain: 3072 × 1024 px at 4 px per point (768 × 256 points: no repeat across a panel),
// signed: white where the surface is lighter, black where darker, the alpha the deviation scaled to
// the material's grey (render_sc.py grain_v2), so it is drawn at full strength

const GRAINS: &[(&str, &[u8])] = &[
    ("brushed", include_bytes!("../assets/smartcontrols/hi/tex2_brushed.png")),
    ("wood", include_bytes!("../assets/smartcontrols/hi/tex2_wood.png")),
    ("lacquer", include_bytes!("../assets/smartcontrols/hi/tex2_lacquer.png")),
];

/// Grain `name` over `r` (screen), mapped from the panel's own points: `origin` is the panel's
/// top-left on screen and `s` its scale (screen points per panel point).
pub fn grain2(p: &Painter, r: Rect, origin: Pos2, s: f32, name: &str) {
    let Some(&(n, bytes)) = GRAINS.iter().find(|g| g.0 == name) else { return };
    let ctx = p.ctx();
    let id = Id::unique(("sc-grain2", n));
    let t = match ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        Some(t) => t,
        None => {
            let img = match image::load_from_memory(bytes) {
                Ok(i) => {
                    let i = i.to_rgba8();
                    ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
                }
                Err(_) => ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
            };
            let t = ctx.load_texture(format!("scg2-{n}"), img, TILE);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    let (tw, th) = (768.0, 256.0);
    let a = (r.min - origin) / s;
    let b = (r.max - origin) / s;
    p.image(t.id(), r, Rect::from_min_max(pos2(a.x / tw, a.y / th), pos2(b.x / tw, b.y / th)), Color32::WHITE);
}

/// The XY pad's face half-size and the puck's lit radius in their sprites' points.
pub const PAD_HALF: f32 = 50.0;
pub const PUCK_R: f32 = 8.0;

/// Where the puck's centre goes on a pad (`face`, screen) for values `x`, `y` (0..1, y up):
/// inset by the puck's radius and the rim so the whole puck stays on the pad.
pub fn puck_at(face: Rect, x: f32, y: f32, puck_r: f32) -> Pos2 {
    let inner = face.shrink(puck_r + face.width() * 0.022);
    pos2(inner.min.x + x.clamp(0.0, 1.0) * inner.width(), inner.max.y - y.clamp(0.0, 1.0) * inner.height())
}

/// The big knob's frame pair and blend for a pointer angle (radians, 0 = up, clockwise): the
/// knob's top repeats every half turn.
pub fn big_frames(angle: f32) -> (usize, usize, f32) {
    // render_sc.py's frame i has its bar across the angle π·i/30 measured from +x (its bar runs
    // along the pointer, so a pointer straight up is frame 0)
    let t = (angle / std::f32::consts::PI).rem_euclid(1.0) * BIG_FRAMES as f32;
    let a = t.floor() as usize % BIG_FRAMES;
    (a, (a + 1) % BIG_FRAMES, t.fract())
}

/// The big knob, radius `r` (screen points), turned to `angle`.
pub fn big_knob(p: &Painter, c: Pos2, r: f32, angle: f32) {
    let k = r / BIG_R;
    let (a, b, t) = big_frames(angle);
    sprite(p, "big", c, k, a, Color32::WHITE);
    if t > 0.02 {
        sprite(p, "big", c, k, b, Color32::from_white_alpha((t * 255.0) as u8));
    }
}

/// A tileable surface grain over `r` (`strength` 0..1), at the art's own pixel scale.
pub fn grain(p: &Painter, r: Rect, name: &str, strength: f32) {
    let Some(&(_, hw, hh, ..)) = part(name) else { return };
    let Some(t) = tex(p.ctx(), name) else { return };
    let (tw, th) = (2.0 * hw, 2.0 * hh);
    let uv = Rect::from_min_max(pos2(r.min.x / tw, r.min.y / th), pos2(r.max.x / tw, r.max.y / th));
    p.image(t.id(), r, uv, Color32::from_white_alpha((strength.clamp(0.0, 1.0) * 255.0) as u8));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_decodes_at_both_scales() {
        for &(n, hw, hh, frames, b1, b2) in PARTS {
            let (i1, i2) = (image::load_from_memory(b1).unwrap(), image::load_from_memory(b2).unwrap());
            assert_eq!(i2.width(), 2 * i1.width(), "{n}");
            // 2 px per point at 2x (tiles: 2 × 128)
            assert!((i2.height() as f32 - 4.0 * hh).abs() <= 2.0, "{n} {}", i2.height());
            assert!((i2.width() as f32 - 4.0 * hw * frames as f32).abs() <= 2.0 * frames as f32, "{n}");
        }
    }

    #[test]
    fn split_knobs_have_both_layers_at_the_grid_size() {
        for &(n, s1, s2, p1, p2) in SPLITS {
            let g = GRIDS.iter().find(|g| g.0 == n).expect(n);
            let fw = |b: &[u8], cols: u32| image::load_from_memory(b).unwrap().width() * cols;
            let (g1, g2) = (image::load_from_memory(g.5).unwrap().width(), image::load_from_memory(g.6).unwrap().width());
            for (b, w) in [(s1, g1), (p1, g1), (s2, g2), (p2, g2)] {
                assert_eq!(fw(b, g.4 as u32), w, "{n}");
            }
            // the turning layer is only part of the knob: the rest is still
            let p = image::load_from_memory(p2).unwrap().to_rgba8();
            let s = image::load_from_memory(s2).unwrap().to_rgba8();
            let opaque = |i: &image::RgbaImage| i.pixels().filter(|q| q[3] > 128).count();
            assert!(opaque(&p) < opaque(&s), "{n}");
        }
        assert_eq!(turn_angle(32.0 / 63.0), 0.0);
        assert!((turn_angle(1.0) - turn_angle(0.0) - TRAVEL).abs() < 1e-6);
    }

    #[test]
    fn v2_parts_decode_and_turn() {
        for &(n, hw, hh, frames, cols, b1, b2) in GRIDS {
            let (i1, i2) = (image::load_from_memory(b1).unwrap(), image::load_from_memory(b2).unwrap());
            assert_eq!(i2.width(), 2 * i1.width(), "{n}");
            let rows = frames.div_ceil(cols);
            assert!((i2.width() as f32 - 4.0 * hw * cols as f32).abs() <= 2.0 * cols as f32, "{n}");
            assert!((i2.height() as f32 - 4.0 * hh * rows as f32).abs() <= 2.0 * rows as f32, "{n}");
            assert!(i2.width() <= 8192 && i2.height() <= 8192, "{n}: within the GPU's texture size");
        }
        // no shadow or glow cut off: every frame's outermost 2 px (at 2x; 1 px at 1x) is clear
        for &(n, _, _, frames, cols, b1, b2) in GRIDS {
            for (bytes, edge) in [(b1, 1u32), (b2, 2u32)] {
                let i = image::load_from_memory(bytes).unwrap().to_rgba8();
                let rows = frames.div_ceil(cols) as u32;
                let (fw, fh) = (i.width() / cols as u32, i.height() / rows);
                for f in 0..frames as u32 {
                    let (x0, y0) = ((f % cols as u32) * fw, (f / cols as u32) * fh);
                    for y in 0..fh {
                        for x in 0..fw {
                            if x < edge || y < edge || x >= fw - edge || y >= fh - edge {
                                assert!(i.get_pixel(x0 + x, y0 + y)[3] <= 2, "{n} frame {f}: alpha at its edge ({x}, {y})");
                            }
                        }
                    }
                }
            }
        }
        for &(n, b) in GRAINS {
            let i = image::load_from_memory(b).unwrap();
            assert_eq!((i.width(), i.height()), (3072, 1024), "{n}");
        }
        assert_eq!(turn_frames(0.0), (0, 1, 0.0));
        assert_eq!(turn_frames(1.0).0, TURN_FRAMES - 1);
        let (a, b, t) = turn_frames(0.5);
        assert!(b == a + 1 && t > 0.0 && t < 1.0);
    }

    #[test]
    fn the_puck_stays_on_its_pad() {
        let face = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 100.0));
        for (x, y) in [(0.0, 0.0), (1.0, 1.0), (1.0, 0.0), (0.5, 0.5), (2.0, -1.0)] {
            let c = puck_at(face, x, y, 7.5);
            assert!(face.shrink(7.5).contains(c), "{x} {y} {c:?}");
        }
        assert!(puck_at(face, 0.5, 0.5, 7.5).distance(face.center()) < 1e-3);
    }

    #[test]
    fn big_knob_frames_turn_with_the_pointer() {
        assert_eq!(big_frames(0.0), (0, 1, 0.0));
        // half a turn later the top looks the same
        let (a, _, t) = big_frames(std::f32::consts::PI);
        assert!(a == 0 && t < 1e-3);
        let (a, b, t) = big_frames(std::f32::consts::PI * 0.5 + 0.01);
        assert!(a == 15 && b == 16 && t > 0.0);
        assert_eq!(big_frames(-std::f32::consts::PI * 0.5).0, 15);
    }
}
