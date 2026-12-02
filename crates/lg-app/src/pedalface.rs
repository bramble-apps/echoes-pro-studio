//! The stompbox pedals as real pedals: each of the 35 pedals' baked enclosure (our own art, see
//! tool/pedals/) with its rendered parts (knobs, chicken-head knobs, toggles, rockers, sliders,
//! EQ faders, treadles, LEDs, buttons, footswitches) laid on top and wired to the pedal's
//! parameters. Used by each stompbox's plug-in window, the Pedalboard's Pedal area (Splitter and
//! Mixer get a plain matching panel) and the Pedal Browser's thumbnails.
//!
//! Behaviour as in Logic: knobs turn by dragging up / down (Shift: fine; double-click: default),
//! stepped knobs step through their menu, toggles / rockers / sliders switch, EQ faders and
//! treadles drag, the footswitch turns the pedal on and off and the LED follows. Pointers and
//! frames follow the value; the light stays where it is. Positions are in the pedal's points
//! (`size`), the art is 2x.

use egui::{Color32, ColorImage, Context, Id, Painter, Pos2, Rect, Response, Sense, Stroke, TextureHandle, TextureOptions, Ui, pos2, vec2};
use lg_dsp::{Param, Unit};

pub use crate::pedalspec::SPECS;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Body {
    N,
    W,
    R,
    /// Splitter / Mixer: a plain painted panel.
    U,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum KnobStyle {
    Black,
    Cream,
    Chrome,
    Silver,
    Trim,
    ChickCream,
    ChickBlack,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SwKind {
    Tog,
    TogH,
    Slide,
    Rock,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FootKind {
    Foot,
    Pad,
    Rock,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Led {
    Red,
    Green,
    Amber,
    Blue,
    Yellow,
}
pub struct Knob {
    pub k: &'static str,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub style: KnobStyle,
}
pub struct Fader {
    pub k: &'static str,
    pub x: f32,
    pub y: f32,
}
pub struct Treadle {
    pub k: &'static str,
    pub x: f32,
    pub y: f32,
    pub steel: bool,
    pub text: bool,
}
pub struct LedBar {
    pub k: &'static str,
    pub x: f32,
    pub y: f32,
    pub dy: f32,
    pub n: usize,
    pub c: Led,
}
pub struct Switch {
    pub k: &'static str,
    pub kind: SwKind,
    pub x: f32,
    pub y: f32,
    /// The positions as printed (matched to the parameter's choices by name).
    pub opts: &'static [&'static str],
    /// An Off / On toggle: up is On.
    pub onoff: bool,
}
pub struct Button {
    pub k: &'static str,
    pub x: f32,
    pub y: f32,
}
pub struct Stomp {
    pub k: &'static str,
    pub x: f32,
    pub y: f32,
    pub sc: f32,
    /// Part of a radio group: sets that menu parameter to this switch's name.
    pub radio: Option<&'static str>,
}
pub struct LedSpec {
    pub x: f32,
    pub y: f32,
    pub c: Led,
    /// Lit only while this parameter has this value (and the pedal is on).
    pub when: Option<(&'static str, f32)>,
}
pub struct Foot {
    pub x: f32,
    pub y: f32,
    pub kind: FootKind,
    pub sc: f32,
}
pub struct Spec {
    pub id: &'static str,
    /// Logic's name (what the lg-fx pedal and saved projects use).
    pub logic: &'static str,
    pub body: Body,
    pub knobs: &'static [Knob],
    pub faders: &'static [Fader],
    pub treadle: Option<Treadle>,
    pub ledbar: Option<LedBar>,
    pub switches: &'static [Switch],
    pub buttons: &'static [Button],
    pub stomps: &'static [Stomp],
    pub led: LedSpec,
    pub leds: &'static [LedSpec],
    pub screws: &'static [(f32, f32)],
    pub foot: Foot,
}

const NO_LED: LedSpec = LedSpec { x: 0.0, y: 0.0, c: Led::Red, when: None };
const NO_FOOT: Foot = Foot { x: 0.0, y: 0.0, kind: FootKind::Foot, sc: 1.0 };
pub static SPLITTER: Spec = Spec {
    id: "splitter",
    logic: "Splitter",
    body: Body::U,
    knobs: &[Knob { k: "Frequency", x: 80.0, y: 250.0, r: 24.0, style: KnobStyle::Black }],
    faders: &[],
    treadle: None,
    ledbar: None,
    switches: &[Switch { k: "Split/Freq", kind: SwKind::Tog, x: 80.0, y: 140.0, opts: &["Split", "Freq"], onoff: false }],
    buttons: &[],
    stomps: &[],
    led: NO_LED,
    leds: &[],
    screws: &[],
    foot: NO_FOOT,
};
pub static MIXER: Spec = Spec {
    id: "mixer",
    logic: "Mixer",
    body: Body::U,
    knobs: &[Knob { k: "Mix", x: 80.0, y: 200.0, r: 24.0, style: KnobStyle::Black }, Knob { k: "Pan A", x: 48.0, y: 300.0, r: 15.0, style: KnobStyle::Black }, Knob { k: "Pan B", x: 112.0, y: 300.0, r: 15.0, style: KnobStyle::Black }],
    faders: &[],
    treadle: None,
    ledbar: None,
    switches: &[Switch { k: "A/Mix/B", kind: SwKind::Slide, x: 80.0, y: 112.0, opts: &["A", "Mix", "B"], onoff: false }],
    buttons: &[],
    stomps: &[],
    led: NO_LED,
    leds: &[],
    screws: &[],
    foot: NO_FOOT,
};

/// The face for a pedal by Logic's or Studio's name (Splitter and Mixer included).
pub fn spec(name: &str) -> Option<&'static Spec> {
    let l = lg_fx::logic_name(name);
    match l {
        "Splitter" => Some(&SPLITTER),
        "Mixer" => Some(&MIXER),
        _ => SPECS.iter().find(|s| s.logic == l),
    }
}

/// True for the stompboxes that have a face (not Splitter / Mixer: those live on the board only).
pub fn has(name: &str) -> bool {
    spec(name).is_some_and(|s| s.body != Body::U)
}

/// The pedal's size in points.
pub fn size(b: Body) -> egui::Vec2 {
    match b {
        Body::N => vec2(280.0, 440.0),
        Body::W => vec2(452.0, 372.0),
        Body::R => vec2(420.0, 432.0),
        Body::U => vec2(160.0, 440.0),
    }
}

/// A stompbox's plug-in window at 100 %: the pedal plus the window's header.
pub fn default_size(name: &str) -> Option<egui::Vec2> {
    spec(name).filter(|s| s.body != Body::U).map(|s| { let z = size(s.body); vec2((z.x + 40.0).max(520.0), z.y + 150.0) })
}

// ---------------------------------------------------------------------------------------------
// value <-> pointer

/// Frequencies and times spanning a decade or more turn logarithmically, as on the pedals.
fn log_taper(p: &Param) -> bool {
    matches!(p.unit, Unit::Hz | Unit::Ms) && p.min > 0.0 && p.max / p.min >= 10.0
}

/// A parameter's value as 0..1 of the control's travel (menus: index / (choices - 1)).
pub fn norm(p: &Param, v: f32) -> f32 {
    let n = if !p.choices.is_empty() {
        if p.choices.len() < 2 { 0.0 } else { v.round() / (p.choices.len() - 1) as f32 }
    } else if p.max <= p.min {
        0.0
    } else if log_taper(p) {
        (v.max(p.min) / p.min).ln() / (p.max / p.min).ln()
    } else {
        (v - p.min) / (p.max - p.min)
    };
    n.clamp(0.0, 1.0)
}

/// The value at 0..1 of the control's travel (menus snap to a choice).
pub fn denorm(p: &Param, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    if !p.choices.is_empty() {
        (n * (p.choices.len().max(1) - 1) as f32).round()
    } else if log_taper(p) {
        p.min * (p.max / p.min).powf(n)
    } else {
        p.min + n * (p.max - p.min)
    }
}

/// A knob's pointer angle (radians from straight up, clockwise): -135° .. +135°.
pub fn knob_angle(n: f32) -> f32 {
    std::f32::consts::PI * (-0.75 + 1.5 * n.clamp(0.0, 1.0))
}

/// A treadle's frame (0..4) for a value.
pub fn treadle_frame(n: f32) -> usize {
    (n.clamp(0.0, 1.0) * 4.0).round() as usize
}

/// A switch's printed position for the parameter's value (choices matched by name).
pub fn switch_pos(w: &Switch, p: &Param, v: f32) -> usize {
    if p.choices.is_empty() {
        let on = v >= 0.5 * (p.min + p.max);
        return (on != first_is_on(w, p)) as usize;
    }
    let c = p.choices.get(v.round() as usize).copied().unwrap_or("");
    w.opts.iter().position(|o| o.eq_ignore_ascii_case(c)).unwrap_or((v.round() as usize).min(w.opts.len() - 1))
}

/// An on / off parameter whose own name is printed first (Auto-Funk's "Up": UP / DOWN) is on there.
fn first_is_on(w: &Switch, p: &Param) -> bool {
    w.opts.first().is_some_and(|o| o.eq_ignore_ascii_case(p.name))
}

/// The parameter's value for a printed position.
pub fn switch_value(w: &Switch, p: &Param, pos: usize) -> f32 {
    if p.choices.is_empty() {
        return if (pos > 0) != first_is_on(w, p) { p.max } else { p.min };
    }
    let o = w.opts.get(pos).copied().unwrap_or("");
    p.choices.iter().position(|c| c.eq_ignore_ascii_case(o)).unwrap_or(pos.min(p.choices.len() - 1)) as f32
}

/// Every parameter name a face drives (for the tests and the report).
pub fn controls(s: &Spec) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = s.knobs.iter().map(|k| k.k).chain(s.faders.iter().map(|f| f.k)).chain(s.treadle.iter().map(|t| t.k)).chain(s.ledbar.iter().map(|t| t.k)).chain(s.switches.iter().map(|w| w.k)).chain(s.buttons.iter().map(|b| b.k)).collect();
    for st in s.stomps {
        v.push(st.radio.unwrap_or(st.k));
    }
    v.extend(s.leds.iter().filter_map(|l| l.when.map(|w| w.0)));
    if s.body != Body::U {
        v.push("On");
    }
    v
}

// ---------------------------------------------------------------------------------------------
// art

/// (half width, half height in points, frames) of each part sprite, as render_pedal.py wrote them.
const PARTS: &[(&str, f32, f32, usize, &[u8])] = &[
    ("foot_up", 36.0, 36.0, 1, include_bytes!("../assets/pedals/parts/foot_up.png")),
    ("foot_down", 36.0, 36.0, 1, include_bytes!("../assets/pedals/parts/foot_down.png")),
    ("pad_up", 44.0, 34.0, 1, include_bytes!("../assets/pedals/parts/pad_up.png")),
    ("pad_down", 44.0, 34.0, 1, include_bytes!("../assets/pedals/parts/pad_down.png")),
    ("knob_black", 36.0, 36.0, 1, include_bytes!("../assets/pedals/parts/knob_black.png")),
    ("knob_cream", 36.0, 36.0, 1, include_bytes!("../assets/pedals/parts/knob_cream.png")),
    ("knob_chrome", 36.0, 36.0, 1, include_bytes!("../assets/pedals/parts/knob_chrome.png")),
    ("knob_silver", 36.0, 36.0, 1, include_bytes!("../assets/pedals/parts/knob_silver.png")),
    ("knob_trim", 19.0, 19.0, 1, include_bytes!("../assets/pedals/parts/knob_trim.png")),
    ("chick_cream", 36.0, 36.0, 41, include_bytes!("../assets/pedals/parts/chick_cream.png")),
    ("chick_black", 36.0, 36.0, 41, include_bytes!("../assets/pedals/parts/chick_black.png")),
    ("tog_up", 24.0, 30.0, 1, include_bytes!("../assets/pedals/parts/tog_up.png")),
    ("tog_down", 24.0, 30.0, 1, include_bytes!("../assets/pedals/parts/tog_down.png")),
    ("tog_mid", 24.0, 30.0, 1, include_bytes!("../assets/pedals/parts/tog_mid.png")),
    ("tog_left", 30.0, 28.0, 1, include_bytes!("../assets/pedals/parts/tog_left.png")),
    ("tog_right", 30.0, 28.0, 1, include_bytes!("../assets/pedals/parts/tog_right.png")),
    ("rock_l", 28.0, 19.0, 1, include_bytes!("../assets/pedals/parts/rock_l.png")),
    ("rock_r", 28.0, 19.0, 1, include_bytes!("../assets/pedals/parts/rock_r.png")),
    ("slot2", 33.0, 15.0, 1, include_bytes!("../assets/pedals/parts/slot2.png")),
    ("slot3", 46.0, 15.0, 1, include_bytes!("../assets/pedals/parts/slot3.png")),
    ("thumb", 17.0, 12.0, 1, include_bytes!("../assets/pedals/parts/thumb.png")),
    ("fslot", 9.0, 57.0, 1, include_bytes!("../assets/pedals/parts/fslot.png")),
    ("fcap", 13.0, 17.0, 1, include_bytes!("../assets/pedals/parts/fcap.png")),
    ("btn_up", 18.0, 18.0, 1, include_bytes!("../assets/pedals/parts/btn_up.png")),
    ("btn_down", 18.0, 18.0, 1, include_bytes!("../assets/pedals/parts/btn_down.png")),
    ("screw", 9.0, 9.0, 1, include_bytes!("../assets/pedals/parts/screw.png")),
    ("treadle_k", 60.0, 170.0, 5, include_bytes!("../assets/pedals/parts/treadle_k.png")),
    ("treadle_s", 60.0, 170.0, 5, include_bytes!("../assets/pedals/parts/treadle_s.png")),
    ("led_red_on", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_red_on.png")),
    ("led_red_off", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_red_off.png")),
    ("led_green_on", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_green_on.png")),
    ("led_green_off", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_green_off.png")),
    ("led_amber_on", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_amber_on.png")),
    ("led_amber_off", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_amber_off.png")),
    ("led_blue_on", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_blue_on.png")),
    ("led_blue_off", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_blue_off.png")),
    ("led_yellow_on", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_yellow_on.png")),
    ("led_yellow_off", 14.0, 14.0, 1, include_bytes!("../assets/pedals/parts/led_yellow_off.png")),
];

fn mask_bytes(b: Body) -> (&'static [u8], &'static [u8]) {
    match b {
        Body::W => (include_bytes!("../assets/pedals/mask_w.png"), include_bytes!("../assets/pedals/shadow_w.png")),
        Body::R => (include_bytes!("../assets/pedals/mask_r.png"), include_bytes!("../assets/pedals/shadow_r.png")),
        _ => (include_bytes!("../assets/pedals/mask_n.png"), include_bytes!("../assets/pedals/shadow_n.png")),
    }
}

const TEX: TextureOptions = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };

/// A texture decoded once and kept for the session.
fn tex(ctx: &Context, key: &str, make: impl FnOnce() -> ColorImage) -> TextureHandle {
    let id = Id::new(("pedal-tex", key));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let t = ctx.load_texture(format!("pedal-{key}"), make(), TEX);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

fn decode_rgba(bytes: &[u8]) -> ColorImage {
    match image::load_from_memory(bytes) {
        Ok(i) => {
            let i = i.to_rgba8();
            ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
        }
        Err(_) => ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
    }
}

/// The baked enclosure: the JPEG is premultiplied over black, its alpha is the enclosure's mask.
/// `small`: a third of the size, for the Pedal Browser's thumbnails.
pub fn body_image(s: &Spec, small: bool) -> Option<ColorImage> {
    let jpg = crate::pedalspec::BODY_JPG.iter().find(|b| b.0 == s.id)?.1;
    let rgb = image::load_from_memory_with_format(jpg, image::ImageFormat::Jpeg).ok()?.to_rgb8();
    let mask = image::load_from_memory(mask_bytes(s.body).0).ok()?.to_luma8();
    if mask.dimensions() != rgb.dimensions() {
        return None;
    }
    let mut out = image::RgbaImage::new(rgb.width(), rgb.height());
    for ((o, c), a) in out.pixels_mut().zip(rgb.pixels()).zip(mask.pixels()) {
        let a = a.0[0];
        *o = image::Rgba([c.0[0].min(a), c.0[1].min(a), c.0[2].min(a), a]);
    }
    if small {
        out = image::imageops::resize(&out, out.width() / 3, out.height() / 3, image::imageops::FilterType::Triangle);
    }
    Some(ColorImage::from_rgba_premultiplied([out.width() as usize, out.height() as usize], out.as_raw()))
}

fn shadow_image(b: Body) -> ColorImage {
    match image::load_from_memory(mask_bytes(b).1) {
        Ok(i) => {
            let i = i.to_luma8();
            let px: Vec<u8> = i.pixels().flat_map(|p| [0, 0, 0, p.0[0]]).collect();
            ColorImage::from_rgba_premultiplied([i.width() as usize, i.height() as usize], &px)
        }
        Err(_) => ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
    }
}

fn part(name: &str) -> Option<&'static (&'static str, f32, f32, usize, &'static [u8])> {
    PARTS.iter().find(|p| p.0 == name)
}

/// Draws a part sprite centred at `c` (screen), `k` = points-to-screen times the part's own scale.
fn sprite(p: &Painter, name: &str, c: Pos2, k: f32, frame: usize) {
    let Some(&(n, hw, hh, frames, bytes)) = part(name) else { return };
    let t = tex(p.ctx(), n, || decode_rgba(bytes));
    let f = frame.min(frames - 1) as f32 / frames as f32;
    let uv = Rect::from_min_max(pos2(f, 0.0), pos2(f + 1.0 / frames as f32, 1.0));
    p.image(t.id(), Rect::from_center_size(c, vec2(2.0 * hw * k, 2.0 * hh * k)), uv, Color32::WHITE);
}

/// (sprite, base radius, knob height, pointer colour, width, from, to, frames in a strip)
fn knob_look(s: KnobStyle) -> (&'static str, f32, f32, Color32, f32, f32, f32, bool) {
    let w = Color32::from_rgb(0xf2, 0xf2, 0xf2);
    let k = Color32::from_rgb(0x0c, 0x0c, 0x0c);
    match s {
        KnobStyle::Black => ("knob_black", 25.0, 15.2, w, 2.6, 0.3, 0.78, false),
        KnobStyle::Cream => ("knob_cream", 25.0, 15.2, Color32::from_rgb(0x15, 0x15, 0x15), 3.0, 0.3, 0.7, false),
        KnobStyle::Chrome => ("knob_chrome", 25.0, 15.2, k, 2.8, 0.34, 0.8, false),
        KnobStyle::Silver => ("knob_silver", 25.0, 15.2, k, 2.6, 0.1, 0.56, false),
        KnobStyle::Trim => ("knob_trim", 12.0, 9.0, w, 2.0, 0.2, 0.82, false),
        KnobStyle::ChickCream => ("chick_cream", 19.0, 0.0, w, 0.0, 0.0, 0.0, true),
        KnobStyle::ChickBlack => ("chick_black", 19.0, 0.0, w, 0.0, 0.0, 0.0, true),
    }
}

fn led_name(c: Led) -> &'static str {
    match c {
        Led::Red => "red",
        Led::Green => "green",
        Led::Amber => "amber",
        Led::Blue => "blue",
        Led::Yellow => "yellow",
    }
}

fn led_glow(c: Led) -> Color32 {
    match c {
        Led::Red => Color32::from_rgb(255, 50, 60),
        Led::Green => Color32::from_rgb(60, 230, 90),
        Led::Amber => Color32::from_rgb(255, 160, 40),
        Led::Blue => Color32::from_rgb(80, 140, 255),
        Led::Yellow => Color32::from_rgb(255, 220, 60),
    }
}

fn led(p: &Painter, c: Led, at: Pos2, k: f32, on: bool) {
    if on {
        // the glow: a blurred disc (radius 11, blur 7) as soft rings
        let g = led_glow(c);
        for i in 0..8 {
            let t = i as f32 / 7.0;
            let r = (18.0 - 12.0 * t) * k;
            p.circle_filled(at, r, g.gamma_multiply(0.07 + 0.02 * t));
        }
    }
    sprite(p, &format!("led_{}_{}", led_name(c), if on { "on" } else { "off" }), at, k, 0);
}

// ---------------------------------------------------------------------------------------------
// the face

/// What a face changed, and its whole-pedal response (click / drag on the enclosure itself, for
/// selecting and moving it on the board).
pub struct Out {
    pub set: Vec<(u32, f32)>,
    pub body: Response,
}

fn find<'a>(params: &'a [Param], name: &str) -> Option<(usize, &'a Param)> {
    params.iter().enumerate().find(|(_, p)| p.name.eq_ignore_ascii_case(name))
}

/// Draws a pedal at `origin` (its top-left, screen) at `scale` screen points per pedal point;
/// `params` are the pedal's own (ids as the pedal numbers them), `values` theirs. `interactive`
/// false: just the picture (thumbnails). `small` uses the small enclosure texture.
#[allow(clippy::too_many_arguments)]
pub fn face(ui: &mut Ui, s: &Spec, origin: Pos2, scale: f32, params: &[Param], values: &[f32], salt: impl std::hash::Hash + Copy + std::fmt::Debug, interactive: bool, small: bool) -> Out {
    let sz = size(s.body) * scale;
    let full = Rect::from_min_size(origin, sz);
    let at = |x: f32, y: f32| origin + vec2(x, y) * scale;
    let id = Id::new(("pedal-face", s.id)).with(salt);
    let body = ui.interact(full, id.with("body"), Sense::click_and_drag());
    let mut vals: Vec<f32> = values.to_vec();
    let mut set: Vec<(u32, f32)> = Vec::new();
    let mut put = |vals: &mut Vec<f32>, i: usize, p: &Param, v: f32| {
        let v = v.clamp(p.min.min(p.max), p.max.max(p.min));
        if vals.get(i).copied() != Some(v) {
            if let Some(x) = vals.get_mut(i) {
                *x = v;
            }
            set.push((p.id, v));
        }
    };
    let n_of = |vals: &[f32], name: &str| find(params, name).map(|(i, p)| norm(p, vals.get(i).copied().unwrap_or(p.default)));
    let mut pressed: Option<&str> = None;
    if interactive {
        let shift = ui.input(|i| i.modifiers.shift);
        // the footswitch: on / off
        if s.body != Body::U {
            let f = &s.foot;
            let hit = match f.kind {
                FootKind::Pad => vec2(70.0, 52.0),
                FootKind::Rock => vec2(56.0, 36.0),
                FootKind::Foot => vec2(56.0, 56.0) * f.sc,
            } * scale;
            let r = ui.interact(Rect::from_center_size(at(f.x, f.y), hit), id.with("foot"), Sense::click());
            if r.is_pointer_button_down_on() {
                pressed = Some("_foot");
            }
            if r.clicked()
                && let Some((i, p)) = find(params, "On")
            {
                let on = vals[i] >= 0.5;
                put(&mut vals, i, p, if on { 0.0 } else { 1.0 });
            }
            r.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        for (j, b) in s.stomps.iter().enumerate() {
            let r = ui.interact(Rect::from_center_size(at(b.x, b.y), vec2(56.0, 56.0) * b.sc * scale), id.with(("stomp", j)), Sense::click());
            if r.is_pointer_button_down_on() {
                pressed = Some(b.k);
            }
            if r.clicked() {
                match b.radio {
                    Some(g) => {
                        if let Some((i, p)) = find(params, g) {
                            let c = p.choices.iter().position(|c| c.eq_ignore_ascii_case(b.k)).unwrap_or(0);
                            put(&mut vals, i, p, c as f32);
                        }
                    }
                    None => {
                        if let Some((i, p)) = find(params, b.k) {
                            let v = if vals[i] >= 0.5 { p.min } else { p.max };
                            put(&mut vals, i, p, v);
                        }
                    }
                }
            }
            r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(b.k);
        }
        for (j, b) in s.buttons.iter().enumerate() {
            let r = ui.interact(Rect::from_center_size(at(b.x, b.y), vec2(28.0, 28.0) * scale), id.with(("btn", j)), Sense::click());
            if r.clicked()
                && let Some((i, p)) = find(params, b.k)
            {
                let v = if vals[i] >= 0.5 { p.min } else { p.max };
                put(&mut vals, i, p, v);
            }
            r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(b.k);
        }
        for (j, w) in s.switches.iter().enumerate() {
            let n = w.opts.len();
            let hit = match w.kind {
                SwKind::Slide => vec2(if n == 3 { 84.0 } else { 58.0 }, 24.0),
                SwKind::Rock => vec2(44.0, 28.0),
                _ => vec2(40.0, 40.0),
            } * scale;
            let c = at(w.x, w.y);
            let r = ui.interact(Rect::from_center_size(c, hit), id.with(("sw", j)), Sense::click());
            if r.clicked()
                && let Some((i, p)) = find(params, w.k)
            {
                let cur = switch_pos(w, p, vals[i]);
                let pos = if w.kind == SwKind::Slide {
                    let step = if n == 3 { 26.5 } else { 27.0 };
                    let x = r.interact_pointer_pos().map_or(0.0, |q| (q.x - c.x) / scale);
                    ((x / step + (n as f32 - 1.0) / 2.0).round().max(0.0) as usize).min(n - 1)
                } else {
                    (cur + 1) % n
                };
                put(&mut vals, i, p, switch_value(w, p, pos));
            }
            r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(w.k);
        }
        // drags: treadle, faders, knobs (vertical; Shift fine)
        let drag = |r: &Response, key: Id, n_now: f32, span: f32| -> Option<f32> {
            if r.drag_started() {
                r.ctx.data_mut(|d| d.insert_temp(key, (n_now, 0.0f32)));
            }
            if r.dragged() {
                let (n0, acc) = r.ctx.data(|d| d.get_temp::<(f32, f32)>(key)).unwrap_or((n_now, 0.0));
                let acc = acc - r.drag_delta().y / if shift { span * 4.0 } else { span };
                r.ctx.data_mut(|d| d.insert_temp(key, (n0, acc)));
                return Some((n0 + acc).clamp(0.0, 1.0));
            }
            None
        };
        if let Some(t) = &s.treadle {
            let r = ui.interact(Rect::from_center_size(at(t.x, t.y - 4.0), vec2(100.0, 304.0) * scale), id.with("treadle"), Sense::click_and_drag());
            if let Some((i, p)) = find(params, t.k) {
                if let Some(n) = drag(&r, id.with("treadle-d"), norm(p, vals[i]), 200.0) {
                    put(&mut vals, i, p, denorm(p, n));
                }
                {
                    let pts = crate::finescroll::points(ui, &r);
                    if pts != 0.0 {
                        let n = (norm(p, vals[i]) + pts / crate::finescroll::FULL_RANGE_POINTS).clamp(0.0, 1.0);
                        put(&mut vals, i, p, denorm(p, n));
                    }
                }
                if r.double_clicked() {
                    put(&mut vals, i, p, p.default);
                }
            }
            r.on_hover_cursor(egui::CursorIcon::ResizeVertical);
        }
        for (j, f) in s.faders.iter().enumerate() {
            let c = at(f.x, f.y);
            let r = ui.interact(Rect::from_center_size(c, vec2(18.0, 112.0) * scale), id.with(("fader", j)), Sense::click_and_drag());
            if let Some((i, p)) = find(params, f.k) {
                if r.double_clicked() {
                    put(&mut vals, i, p, p.default);
                } else if (r.is_pointer_button_down_on() || r.dragged())
                    && let Some(q) = r.interact_pointer_pos()
                {
                    put(&mut vals, i, p, denorm(p, 0.5 - (q.y - c.y) / (88.0 * scale)));
                }
                {
                    let pts = crate::finescroll::points(ui, &r);
                    if pts != 0.0 {
                        let n = (norm(p, vals[i]) + pts / crate::finescroll::FULL_RANGE_POINTS).clamp(0.0, 1.0);
                        put(&mut vals, i, p, denorm(p, n));
                    }
                }
            }
            r.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text(f.k);
        }
        for (j, k) in s.knobs.iter().enumerate() {
            let rad = (k.r + 4.0).max(12.0) * scale;
            let r = ui.interact(Rect::from_center_size(at(k.x, k.y), vec2(2.0 * rad, 2.0 * rad)), id.with(("knob", j)), Sense::click_and_drag());
            if let Some((i, p)) = find(params, k.k) {
                if let Some(n) = drag(&r, id.with(("knob-d", j)), norm(p, vals[i]), 170.0) {
                    put(&mut vals, i, p, denorm(p, n));
                }
                {
                    let pts = crate::finescroll::points(ui, &r);
                    if pts != 0.0 {
                        let n = (norm(p, vals[i]) + pts / crate::finescroll::FULL_RANGE_POINTS).clamp(0.0, 1.0);
                        put(&mut vals, i, p, denorm(p, n));
                    }
                }
                if r.double_clicked() {
                    put(&mut vals, i, p, p.default);
                }
                let txt = format!("{}: {}", p.name, crate::pluginwin::fmt(p, vals[i]));
                r.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text(txt);
            }
        }
    }

    // ---- paint
    let p = ui.painter_at(full.expand(24.0 * scale));
    let ctx = ui.ctx().clone();
    let on = find(params, "On").is_none_or(|(i, _)| vals[i] >= 0.5);
    if s.body == Body::U {
        paint_panel(&p, s, full, scale);
    } else {
        let sh = tex(&ctx, &format!("shadow-{:?}", s.body), || shadow_image(s.body));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(sh.id(), full, uv, Color32::WHITE);
        let key = format!("body-{}{}", s.id, if small { "-s" } else { "" });
        let b = tex(&ctx, &key, || body_image(s, small).unwrap_or_else(|| ColorImage::new([1, 1], vec![Color32::DARK_GRAY])));
        p.image(b.id(), full, uv, Color32::WHITE);
    }
    for f in s.faders {
        let n = n_of(&vals, f.k).unwrap_or(0.5);
        sprite(&p, "fslot", at(f.x, f.y), scale, 0);
        sprite(&p, "fcap", at(f.x, f.y + 44.0 * (1.0 - 2.0 * n)), scale, 0);
    }
    if let Some(t) = &s.treadle {
        let n = n_of(&vals, t.k).unwrap_or(0.5);
        sprite(&p, if t.steel { "treadle_s" } else { "treadle_k" }, at(t.x, t.y), scale, treadle_frame(n));
        if t.text
            && let Some(png) = crate::pedalspec::TEXT_PNG.iter().find(|x| x.0 == s.id)
        {
            let tt = tex(&ctx, &format!("text-{}", s.id), || decode_rgba(png.1));
            p.image(tt.id(), full, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
    }
    if let Some(q) = &s.ledbar {
        let n = n_of(&vals, q.k).unwrap_or(0.0);
        let lit = if on { (n * q.n as f32).round() as usize } else { 0 };
        for i in 0..q.n {
            led(&p, q.c, at(q.x, q.y + (q.n - 1 - i) as f32 * q.dy), 0.62 * scale, i < lit);
        }
    }
    for w in s.switches {
        let pos = find(params, w.k).map_or(0, |(i, pp)| switch_pos(w, pp, vals[i]));
        let c = at(w.x, w.y);
        let n = w.opts.len();
        match w.kind {
            SwKind::Slide => {
                sprite(&p, if n == 3 { "slot3" } else { "slot2" }, c, scale, 0);
                let step = if n == 3 { 26.5 } else { 27.0 };
                sprite(&p, "thumb", at(w.x + (pos as f32 - (n as f32 - 1.0) / 2.0) * step, w.y - 1.0), scale, 0);
            }
            SwKind::Rock => sprite(&p, if pos > 0 { "rock_r" } else { "rock_l" }, c, scale, 0),
            SwKind::TogH => sprite(&p, if pos > 0 { "tog_right" } else { "tog_left" }, c, scale, 0),
            SwKind::Tog => {
                let name = if n == 3 {
                    ["tog_up", "tog_mid", "tog_down"][pos.min(2)]
                } else if (w.onoff && pos == 1) || (!w.onoff && pos == 0) {
                    "tog_up"
                } else {
                    "tog_down"
                };
                sprite(&p, name, c, scale, 0);
            }
        }
    }
    if s.body != Body::U {
        led(&p, s.led.c, at(s.led.x, s.led.y), scale, on);
    }
    for l in s.leds {
        let lit = on && l.when.is_none_or(|(k, v)| find(params, k).is_some_and(|(i, _)| (vals[i] - v).abs() < 0.5));
        led(&p, l.c, at(l.x, l.y), scale, lit);
    }
    for &(x, y) in s.screws {
        sprite(&p, "screw", at(x, y), scale, 0);
    }
    for b in s.buttons {
        let down = find(params, b.k).is_some_and(|(i, _)| vals[i] >= 0.5);
        sprite(&p, if down { "btn_down" } else { "btn_up" }, at(b.x, b.y), scale, 0);
    }
    for b in s.stomps {
        sprite(&p, if pressed == Some(b.k) { "foot_down" } else { "foot_up" }, at(b.x, b.y), b.sc * scale, 0);
    }
    if s.body != Body::U {
        let f = &s.foot;
        let c = at(f.x, f.y);
        match f.kind {
            FootKind::Rock => sprite(&p, if on { "rock_r" } else { "rock_l" }, c, f.sc * scale, 0),
            FootKind::Pad => sprite(&p, if pressed == Some("_foot") { "pad_down" } else { "pad_up" }, c, scale, 0),
            FootKind::Foot => sprite(&p, if pressed == Some("_foot") { "foot_down" } else { "foot_up" }, c, f.sc * scale, 0),
        }
    }
    for k in s.knobs {
        let n = n_of(&vals, k.k).unwrap_or(0.5);
        let (im, base, z, line, lw, a, b, strip) = knob_look(k.style);
        let sc = k.r / base;
        let c = at(k.x, k.y);
        if strip {
            sprite(&p, im, c, sc * scale, (n * 40.0).round() as usize);
            continue;
        }
        sprite(&p, im, c, sc * scale, 0);
        // the pointer printed on the knob's top face (a little up the screen from its foot)
        let ang = knob_angle(n);
        let (ux, uy) = (ang.sin(), -ang.cos());
        let top = pos2(c.x, c.y + -0.22 * z * sc * scale);
        let rr = k.r * scale;
        let (p0, p1) = (top + vec2(ux, uy) * rr * a, top + vec2(ux, uy) * rr * b);
        let w = lw * sc * scale;
        p.line_segment([p0, p1], Stroke::new(w, line));
        if matches!(k.style, KnobStyle::Black | KnobStyle::Chrome | KnobStyle::Silver | KnobStyle::Trim) {
            p.circle_filled(p0, w / 2.0, line);
            p.circle_filled(p1, w / 2.0, line);
        }
    }
    Out { set, body }
}

/// Splitter / Mixer: a dark brushed panel with its name and the labels of its controls.
fn paint_panel(p: &Painter, s: &Spec, r: Rect, scale: f32) {
    let rad = 14.0 * scale;
    p.rect_filled(r.translate(vec2(0.0, 6.0 * scale)), rad, Color32::from_black_alpha(90));
    p.rect_filled(r, rad, Color32::from_rgb(0x2a, 0x2c, 0x31));
    p.rect_filled(Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + 60.0 * scale)), egui::CornerRadius { nw: rad as u8, ne: rad as u8, sw: 0, se: 0 }, Color32::from_rgb(0x33, 0x36, 0x3c));
    p.rect_stroke(r, rad, Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4d, 0x55)), egui::StrokeKind::Inside);
    let ink = Color32::from_rgb(0xe6, 0xe6, 0xe8);
    let at = |x: f32, y: f32| r.min + vec2(x, y) * scale;
    p.text(at(80.0, 34.0), egui::Align2::CENTER_CENTER, s.logic.to_uppercase(), crate::look::bold(14.0 * scale), ink);
    for k in s.knobs {
        p.text(at(k.x, k.y + k.r + 14.0), egui::Align2::CENTER_CENTER, k.k.to_uppercase(), crate::look::semibold(10.0 * scale), ink);
    }
    for w in s.switches {
        let f = crate::look::semibold(10.0 * scale);
        match w.kind {
            SwKind::Slide => {
                let n = w.opts.len() as f32;
                let step = if w.opts.len() == 3 { 26.5 } else { 27.0 };
                for (i, o) in w.opts.iter().enumerate() {
                    p.text(at(w.x + (i as f32 - (n - 1.0) / 2.0) * step, w.y + 22.0), egui::Align2::CENTER_CENTER, o.to_uppercase(), f.clone(), ink);
                }
            }
            _ => {
                p.text(at(w.x, w.y - 36.0), egui::Align2::CENTER_CENTER, w.opts[0].to_uppercase(), f.clone(), ink);
                p.text(at(w.x, w.y + 34.0), egui::Align2::CENTER_CENTER, w.opts.get(1).copied().unwrap_or("").to_uppercase(), f, ink);
            }
        }
    }
}

/// A stompbox's plug-in window: the pedal, centred and scaled to the window.
pub fn window_view(ui: &mut Ui, name: &str, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    let Some(s) = spec(name) else { return };
    let sz = size(s.body);
    let avail_w = ui.available_width();
    let avail_h = (ui.clip_rect().max.y - ui.cursor().min.y - 8.0).max(120.0);
    let scale = (avail_w / sz.x).min(avail_h / sz.y).clamp(0.3, 3.0);
    let (row, _) = ui.allocate_exact_size(vec2(avail_w, sz.y * scale + 8.0), Sense::hover());
    let origin = pos2((row.center().x - sz.x * scale / 2.0).round(), row.min.y + 4.0);
    set.extend(face(ui, s, origin, scale, params, values, ("pw", name), true, false).set);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pedal_params(logic: &str) -> Vec<Param> {
        lg_fx::pedalboard::make_pedal(logic, 48000.0).expect(logic).params().to_vec()
    }

    #[test]
    fn every_face_maps_only_to_existing_parameters() {
        assert_eq!(SPECS.len(), 35);
        let mut unused = Vec::new();
        let mut missing = Vec::new();
        for s in SPECS {
            let ps = pedal_params(s.logic);
            let used = controls(s);
            let gaps: Vec<String> = used.iter().filter(|c| !ps.iter().any(|p| p.name.eq_ignore_ascii_case(c))).map(|c| format!("{}: no parameter {c}", s.logic)).collect();
            if !gaps.is_empty() {
                missing.extend(gaps);
                continue;
            }
            for p in &ps {
                if !used.iter().any(|c| p.name.eq_ignore_ascii_case(c)) && !p.hidden {
                    unused.push(format!("{}: {}", s.logic, p.name));
                }
            }
            // switches' printed positions all name a choice (or are an on / off switch)
            for w in s.switches {
                let p = ps.iter().find(|p| p.name.eq_ignore_ascii_case(w.k)).unwrap();
                for (i, _) in w.opts.iter().enumerate() {
                    assert_eq!(switch_pos(w, p, switch_value(w, p, i)), i, "{} {}", s.logic, w.k);
                }
            }
            assert!(spec(lg_fx::shown(s.logic)).is_some_and(|x| x.id == s.id));
            assert!(crate::pedalspec::BODY_JPG.iter().any(|b| b.0 == s.id));
        }
        assert!(missing.is_empty(), "{missing:?}");
        // the DSP's parameters no control shows (listed in the report)
        assert!(unused.is_empty(), "{unused:?}");
    }

    #[test]
    fn value_pointer_maths() {
        let pct = Param::new(1, "Drive", 0.0, 100.0, 50.0, Unit::Percent);
        assert_eq!(norm(&pct, 25.0), 0.25);
        assert_eq!(denorm(&pct, 0.25), 25.0);
        assert!((knob_angle(0.0) + 0.75 * std::f32::consts::PI).abs() < 1e-6);
        assert!((knob_angle(1.0) - 0.75 * std::f32::consts::PI).abs() < 1e-6);
        assert!(knob_angle(0.5).abs() < 1e-6);
        let hz = Param::new(2, "Cutoff", 200.0, 3000.0, 450.0, Unit::Hz);
        for v in [200.0, 450.0, 1000.0, 3000.0] {
            assert!((denorm(&hz, norm(&hz, v)) - v).abs() < 0.01 * v, "{v}");
        }
        assert!((norm(&hz, 774.6) - 0.5).abs() < 0.01); // log: the middle is the geometric mean
        let menu = Param::menu(3, "Mode", &["Retro Wah", "Modern Wah", "Opto Wah 1", "Opto Wah 2", "Volume"], 1.0);
        assert_eq!(norm(&menu, 1.0), 0.25);
        assert_eq!(denorm(&menu, 0.3), 1.0);
        assert_eq!(denorm(&menu, 1.0), 4.0);
        assert_eq!((treadle_frame(0.0), treadle_frame(0.5), treadle_frame(1.0)), (0, 2, 4));
        // Blue Echo's slider is printed HI / LO / OFF; its menu is Off / Hi / Lo
        let s = spec("Moody Echo").unwrap();
        let w = &s.switches[0];
        let p = Param::menu(5, "Tone Cut", &["Off", "Hi", "Lo"], 1.0);
        assert_eq!(switch_pos(w, &p, 0.0), 2);
        assert_eq!(switch_value(w, &p, 0), 1.0);
        let fat = Param::new(4, "Fat", 0.0, 1.0, 1.0, Unit::OnOff);
        let w = &spec("Vintage Drive").unwrap().switches[0];
        assert_eq!((switch_pos(w, &fat, 1.0), switch_value(w, &fat, 0)), (1, 0.0));
    }

    #[test]
    fn utility_panels_drive_the_boards_parameters() {
        let mut b = lg_fx::pedalboard::Board::new(48000.0);
        use lg_dsp::Plugin;
        let ch = lg_fx::pedalboard::pedal_choices();
        b.set(lg_fx::pedalboard::BASE + 2 * lg_fx::pedalboard::STRIDE, ch.iter().position(|c| *c == "Blue Echo").unwrap() as f32);
        for (slot, n) in [(0u32, "Splitter"), (1, "Mixer")] {
            let base = lg_fx::pedalboard::BASE + lg_fx::pedalboard::STRIDE * slot;
            b.set(base, ch.iter().position(|c| *c == n).unwrap() as f32);
            let local: Vec<String> = b.params().iter().filter(|p| p.id >= base + 2 && p.id < base + lg_fx::pedalboard::STRIDE && p.id != base + lg_fx::pedalboard::ROUTER_MODE).map(|p| p.name.rsplit("— ").next().unwrap().to_string()).collect();
            for c in controls(spec(n).unwrap()) {
                assert!(local.iter().any(|l| l == c), "{n}: {c} not in {local:?}");
            }
        }
    }

    #[test]
    fn studio_names_round_trip_and_logic_names_still_load() {
        // every pedal has a Studio name (SHOWN also renames other plug-ins)
        assert_eq!(lg_fx::SHOWN.iter().filter(|(l, _)| SPECS.iter().any(|s| s.logic == *l)).count(), SPECS.len());
        for s in SPECS {
            let shown = lg_fx::shown(s.logic);
            assert_ne!(shown, s.logic, "{} has a Studio name", s.logic);
            assert_eq!(lg_fx::logic_name(shown), s.logic);
            // a project (or setting) naming the pedal by Logic's name loads it and keeps that name
            assert_eq!(crate::mixstate::new_plugin(s.logic).name, s.logic);
            assert_eq!(crate::mixstate::new_plugin(shown).name, s.logic);
            assert!(lg_fx::by_logic_name(s.logic, 48000.0).is_some(), "{}", s.logic);
            assert!(crate::fxviews::has_editor(s.logic));
        }
        // no Studio name takes over another plug-in's name
        let mut seen = std::collections::HashSet::new();
        for (l, st) in lg_fx::SHOWN {
            assert!(seen.insert(*st), "{st} twice");
            assert!(lg_fx::SHOWN.iter().all(|(l2, _)| l2 != st), "{st} is also a Logic name ({l})");
        }
    }

    #[test]
    fn baked_art_decodes_at_2x() {
        for s in [spec("Vintage Drive").unwrap(), spec("Spin Box").unwrap(), spec("Happy Face Fuzz").unwrap()] {
            let im = body_image(s, false).expect(s.id);
            let sz = size(s.body);
            assert_eq!(im.size, [sz.x as usize * 2, sz.y as usize * 2]);
            // the corners are outside the enclosure (transparent), the middle is paint
            assert_eq!(im.pixels[0].a(), 0);
            assert_eq!(im.pixels[im.size[0] * im.size[1] / 2 + im.size[0] / 2].a(), 255);
        }
        for (n, _, _, frames, bytes) in PARTS {
            let i = image::load_from_memory(bytes).expect(n);
            assert_eq!(i.width() % *frames as u32, 0, "{n}");
        }
    }
}

#[cfg(test)]
mod board_tests {
    #[test]
    fn a_board_pedal_starts_on() {
        use lg_dsp::Plugin;
        use lg_fx::pedalboard::*;
        let mut b = Board::new(48000.0);
        b.set(BASE, pedal_choices().iter().position(|c| *c == "Classic Wah").unwrap() as f32);
        let on = b.params().iter().find(|p| p.id == BASE + 2).map(|p| (p.name, b.get(p.id)));
        assert_eq!(on, Some(("Slot 1 — Vintage Wah — On", 1.0)));
    }
}
