//! The control bar (Logic Pro 13, top of ui-tracks-with-pianoroll.png), left to right:
//! - views: Browser, Inspector, Quick Help, Toolbar | Editors, Smart Controls, Mixer
//! - transport: Stop, Play, Record, Capture as Recording, Replace, Cycle
//! - the LCD (bar, beat, tempo, signature, key) with its ⌄ display menu
//! - modes: Low Latency, Tuner, Solo | Count-in, Metronome (purple when on)
//! - the master volume slider
//! - right panes: List Editors, Notes, Loop Browser, Browsers
//! The buttons sit in the suite's capsules (kn_ui::capsule: liquid glass when it's on, the
//! classic strip, or the dark rimmed capsules), as Keydeck's, Letters' and Notes' toolbars.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::{App, Bottom, RightPane};
use crate::glyphs::{br, ph, ph_fill, tb};
use crate::look;

/// Logic's control-bar buttons: 40 pt cells in 36 pt capsules, 2 pt more at the ends
/// (Mac research, CONTROL-BAR-ANIMATION.txt).
const BTN: f32 = 40.0;
const H: f32 = 36.0;
const PAD: f32 = 2.0;
/// The space between capsules.
const GAP: f32 = 7.5;

fn g(v: u8) -> Color32 {
    kn_ui::theme::tint(Color32::from_gray(v))
}
fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
/// A lit button's pill: idle, hovered, pressed (Logic: view toggles light grey, Cycle and Solo
/// gold, Count-in and Metronome purple, Play green).
pub struct Lit([Color32; 3]);
fn lit_grey() -> Lit {
    if kn_ui::theme::is_light() { Lit([look::button_on(), look::button_on(), look::button_on()]) } else { Lit([g(0x7b), g(0x84), g(0x98)]) }
}
fn lit_gold() -> Lit {
    Lit([hex(0x998000), hex(0xa18a14), hex(0xbeae5c)])
}
fn lit_purple() -> Lit {
    Lit([hex(0x722eb5), hex(0x7d3fbb), hex(0x9d6fcc)])
}
fn lit_green() -> Lit {
    Lit([hex(0x1c7a33), hex(0x2a8a40), hex(0x5fae72)])
}
/// The pill behind a lit view button's icon (the icons knock out to it).
pub fn view_on() -> Color32 {
    lit_grey().0[0]
}

/// The last press on a control-bar button: where, when, and when it was let go. The capsule
/// it is in grows 0.5–1 pt at once and a light centred on the button eases in (150 ms); on
/// release it shrinks back in 50 ms and the light fades in 250 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    /// The pressed button's centre (which button, which capsule).
    at: egui::Pos2,
    /// Where the light is centred: the pointer, followed while the button is held.
    glow: egui::Pos2,
    down: f64,
    up: Option<f64>,
}
static PRESS: std::sync::Mutex<Option<Press>> = std::sync::Mutex::new(None);

fn note_press(ctx: &egui::Context, at: egui::Pos2, down: bool, clicked: bool) {
    let now = ctx.input(|i| i.time);
    let pointer = ctx.pointer_latest_pos();
    let mut p = PRESS.lock().unwrap_or_else(|e| e.into_inner());
    *p = press_step(*p, at, down, clicked, now);
    // (held: the light follows the pointer along the capsule)
    if let (Some(x), Some(ptr)) = (p.as_mut(), pointer) {
        if down && x.at == at && x.up.is_none() {
            x.glow = ptr;
        }
    }
}

/// The press record after a frame of one button at `at`: held (`down`), let go, or clicked
/// so fast that the press and the release came in one frame (it still plays through).
fn press_step(p: Option<Press>, at: egui::Pos2, down: bool, clicked: bool, now: f64) -> Option<Press> {
    match (p, down) {
        (Some(x), true) if x.at == at && x.up.is_none() => p,
        (_, true) => Some(Press { at, glow: at, down: now, up: None }),
        (Some(x), false) if x.at == at && x.up.is_none() => Some(Press { up: Some(now), ..x }),
        // (a click whose press was never seen held: down and up now)
        (x, false) if clicked && !x.is_some_and(|x| x.at == at && x.up.is_some_and(|u| now - u < 0.02)) => Some(Press { at, glow: at, down: now, up: Some(now) }),
        _ => p,
    }
}

fn smoothstep(e0: f64, e1: f64, t: f64) -> f64 {
    let x = ((t - e0) / (e1 - e0)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A press's look at `now`, all from elapsed time (smooth at any frame rate), as measured
/// frame by frame in Logic's recordings (PRESS-ANIMATION-MEASURED.md):
/// - `grow`: how far the capsule has grown, 1 = settled (+1 pt each end, +0.5 pt top and
///   bottom, the content scaled with it): it jumps out past that in the first frame (1.5 for
///   ~33 ms), settles by 100 ms; let go, it holds 33 ms and is back by 100 ms.
/// - `light`: the glow's strength, 80 % in the first frame, all of it by 100 ms; let go, it
///   travels on outward as a wave and fades out between 67 and 267 ms.
/// - `front`: let go, how far the wave has travelled from the light's centre (pt), 800 pt/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressLook {
    pub grow: f32,
    pub light: f32,
    pub front: Option<f32>,
}

pub fn press_look(down: f64, up: Option<f64>, now: f64) -> PressLook {
    // (controlbar-v2 recording, 60 Hz lossless: the capsule's edge out 0.56, 1.50, 1.91, 2.22 px
    // at 0, 17, 33, 50 ms: an ease-out over ~55 ms, no overshoot)
    let rise = |t: f64| {
        let x = ((t.max(0.0) + 0.005) / 0.055).min(1.0);
        1.0 - (1.0 - x) * (1.0 - x)
    };
    match up {
        None => {
            let t = now - down;
            PressLook { grow: rise(t) as f32, light: rise(t) as f32, front: None }
        }
        Some(u) => {
            // (a quick click still shows ~150 ms: Play clicked for 70 ms stayed grown until
            // 150 ms after the press, then was back within a frame or two)
            let end = u.max(down + 0.15);
            let held = rise(end.min(now) - down);
            let tr = (now - end).max(0.0);
            // (back in ~20 ms, then 8 % under its size for ~80 ms: −0.17 px at 2x)
            let under = 0.08 * (std::f64::consts::PI * ((tr - 0.012) / 0.09).clamp(0.0, 1.0)).sin();
            PressLook {
                grow: (held * (1.0 - smoothstep(0.0, 0.015, tr)) - under) as f32,
                light: (held * (1.0 - smoothstep(0.0, 0.2, tr))) as f32,
                front: if now > end { Some((800.0 * tr) as f32) } else { None },
            }
        }
    }
}

/// The glow's strength (0..1 of its peak) `d` pt from its centre; `front`: the release wave's
/// radius. Held: brightest at the pointer, falling off as Logic's stills (exp(-(d/34)^1.5):
/// half by ~25 pt, nearly none 75 pt away). Let go: the bright part moves outward as a front,
/// leaving the middle to darken behind it.
pub fn glow_at(d: f32, front: Option<f32>) -> f32 {
    let f = |d: f32| (-(d.max(0.0) / 34.0).powf(1.5)).exp();
    match front {
        None => f(d),
        Some(r) => {
            let behind = if d < r { (-((r - d) / 60.0).powi(2)).exp() } else { 1.0 };
            f(d - r) * behind
        }
    }
}

/// The capsule outline as (centre of its end, outward normal) samples: the right end from the
/// top round to the bottom, then the left end from the bottom round to the top (the straight
/// top and bottom run between the two ends' last and first samples).
fn outline(c: Rect) -> Vec<(egui::Pos2, egui::Vec2)> {
    let r = c.height() / 2.0;
    let (lc, rc) = (pos2(c.min.x + r, c.center().y), pos2(c.max.x - r, c.center().y));
    let n = 24;
    let mut out = Vec::new();
    for k in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / n as f32;
        out.push((rc, vec2(a.cos(), a.sin())));
    }
    for k in 0..=n {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / n as f32;
        out.push((lc, vec2(a.cos(), a.sin())));
    }
    out
}

/// How much of the rim's light a point of the outline gets (its normal `n`): all of it along
/// the top and bottom, fading round the ends to none at their middle (Logic's stills:
/// #737373 at the top, ~#4E4E4E at 40° round the end, the fill and a dark edge at the tip).
pub fn rim_share(n: egui::Vec2) -> f32 {
    n.y.abs().powi(4)
}

/// The fill's shade `d` pt in from the top or bottom edge: #4D4D4D just inside the rim easing
/// to #434343 by ~6 pt (Logic's stills at 2x: 4d 4a 48 47 46 46 45 45 44 44 44 43).
pub fn fill_shade(d: f32) -> f32 {
    67.0 + 10.0 * (-(d - 1.0).max(0.0) / 1.3).exp()
}

/// A ring along the outline between rows of offsets (pt outward from the edge, inward
/// negative), each row's colour a function of the normal.
fn ring(mesh: &mut egui::Mesh, c: Rect, rows: &[(f32, &dyn Fn(egui::Vec2) -> Color32)]) {
    use egui::epaint::Vertex;
    let r = c.height() / 2.0;
    let pts = outline(c);
    let base = mesh.vertices.len() as u32;
    for (centre, n) in &pts {
        for (o, col) in rows {
            mesh.vertices.push(Vertex { pos: *centre + *n * (r + o), uv: egui::epaint::WHITE_UV, color: col(*n) });
        }
    }
    let (m, k) = (pts.len() as u32, rows.len() as u32);
    for i in 0..m {
        let j = (i + 1) % m;
        for row in 0..k - 1 {
            let (a, b, cc, d) = (base + i * k + row, base + i * k + row + 1, base + j * k + row, base + j * k + row + 1);
            mesh.add_triangle(a, b, cc);
            mesh.add_triangle(b, d, cc);
        }
    }
}

/// One of Logic's capsules, as its stills measure at 2x: #434343, a 0.5 pt #737373 highlight
/// then 0.5 pt #5F5F5F along the top and bottom fading out round the ends, where the edge is
/// a dark #171717 instead; just inside, #4D4D4D easing into the fill over ~6 pt. `light`
/// (a press, 0..1) lifts the rim to #7A7A7A / #656565. `px`: one device pixel in points.
fn logic_capsule(c: Rect, press: Option<(egui::Pos2, f32, Option<f32>)>, px: f32) -> Vec<egui::Shape> {
    let light = press.map_or(0.0, |p| p.1);
    use egui::{epaint::Vertex, Mesh, Shape};
    if kn_ui::theme::is_light() {
        return kn_ui::capsule::dark_rimmed(c, look::capsule_fill());
    }
    let r = c.height() / 2.0;
    let gray = |v: f32| g(v.round().clamp(0.0, 255.0) as u8);
    let mut out = vec![Shape::rect_filled(c, r, gray(67.0))];
    // the shading inside the top and bottom: thin slices of the capsule
    let mut mesh = Mesh::default();
    let band = 7.0f32;
    for (y0, dir) in [(c.min.y, 1.0f32), (c.max.y, -1.0)] {
        let steps = 28;
        let base = mesh.vertices.len() as u32;
        for k in 0..=steps {
            let d = 0.75 + (band - 0.75) * k as f32 / steps as f32;
            let y = y0 + dir * d;
            let dy = (y - c.center().y).abs();
            let hw = c.width() / 2.0 - r + (r * r - dy * dy).max(0.0).sqrt() - 0.75;
            let col = gray(fill_shade(d));
            mesh.vertices.push(Vertex { pos: pos2(c.center().x - hw, y), uv: egui::epaint::WHITE_UV, color: col });
            mesh.vertices.push(Vertex { pos: pos2(c.center().x + hw, y), uv: egui::epaint::WHITE_UV, color: col });
        }
        for k in 0..steps {
            let a = base + 2 * k;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
    }
    out.push(Shape::mesh(mesh));
    // (a press's light, under the rim)
    if let Some((at, l, front)) = press {
        out.push(press_light(c, at, l, front));
    }
    // the rim: dark edge at the ends, the light along the top and bottom
    let mut rim = Mesh::default();
    let edge = |n: egui::Vec2, a: f32| {
        let s = rim_share(n);
        g(0x17).gamma_multiply((1.0 - s) * a)
    };
    let mix = |n: egui::Vec2, lo: f32, hi: f32| {
        let s = rim_share(n);
        let v = lo + (hi - lo) * s;
        gray(v)
    };
    let (outer, inner) = (0x73 as f32 + (0x7a - 0x73) as f32 * light, 0x5f as f32 + (0x65 - 0x5f) as f32 * light);
    ring(
        &mut rim,
        c,
        &[
            (0.5 * px + px, &|n| edge(n, 0.0)),
            (0.5 * px, &|n| edge(n, 1.0)),
            (0.0, &|n| {
                let s = rim_share(n);
                look::mix(g(0x17), gray(outer), s)
            }),
            // (two half-point bands, each its own shade, as the 2x stills: 73 then 5f)
            (-0.5, &|n| mix(n, 67.0, outer)),
            (-0.5, &|n| mix(n, 67.0, inner)),
            (-1.0, &|n| mix(n, 67.0, inner)),
            (-1.0, &|n| mix(n, 67.0, fill_shade(1.0))),
            (-1.25, &|n| mix(n, 67.0, fill_shade(1.25))),
        ],
    );
    out.push(Shape::mesh(rim));
    out
}

/// How much a press grows its capsule on each side (pt), across and down, for `grow` (1 =
/// settled): Logic's recordings at 2x (btn-metronome, btn-mixer, btn-listeditors, solo-phases)
/// settle at 2 px each end and 1 px top and bottom (+1 pt, +0.5 pt) whatever the capsule's
/// width, 3 px / 2 px at the first frames' peak. Never under one device pixel (`px`) while
/// it shows, or a 1× screen would show nothing.
pub fn press_grow(_capsule_w: f32, grow: f32, px: f32) -> egui::Vec2 {
    // (settled: the recording's 2.22 px a side across, 0.63 px down, at 2x; a 1× screen gets at
    // least a pixel, the floor fading in and out with the growth so nothing steps; the release's
    // slight undershoot is negative)
    let floor = if px >= 0.99 { px * grow.clamp(0.0, 1.0) } else { 0.0 };
    if grow < 0.0 {
        return vec2(1.0 * grow, 0.3 * grow);
    }
    vec2((1.0 * grow).max(floor), (0.3 * grow).max(floor))
}

/// The pressed capsule's glow: white over the capsule, up to 16 % (#434343 → #616161) at its
/// centre, shaped by glow_at; a fan of rings from the centre to the outline.
fn press_light(c: Rect, at: egui::Pos2, light: f32, front: Option<f32>) -> egui::Shape {
    use egui::{epaint::Vertex, Mesh, Shape};
    if light <= 0.0 || kn_ui::theme::is_light() {
        return Shape::Noop;
    }
    let r = c.height() / 2.0;
    let at = pos2(at.x.clamp(c.min.x + r * 0.5, c.max.x - r * 0.5), c.center().y);
    let edge: Vec<egui::Pos2> = outline(c).into_iter().map(|(centre, n)| centre + n * (r - 0.75)).collect();
    // (strong in the narrow capsules' stills, #434343 → ~#616161; barely there over the wide
    // transport capsule in the lossless recording, +2–3 levels — the recording is the spec)
    let amp = 0.16 + (0.02 - 0.16) * ((c.width() - 120.0) / 110.0).clamp(0.0, 1.0);
    let col = |p: egui::Pos2| Color32::from_white_alpha((amp * light * glow_at(p.distance(at), front) * 255.0).round() as u8);
    let rings = 14;
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: at, uv: egui::epaint::WHITE_UV, color: col(at) });
    for k in 1..=rings {
        let t = k as f32 / rings as f32;
        for e in &edge {
            let p = at + (*e - at) * t;
            mesh.vertices.push(Vertex { pos: p, uv: egui::epaint::WHITE_UV, color: col(p) });
        }
    }
    let n = edge.len() as u32;
    for j in 0..n {
        mesh.add_triangle(0, 1 + j, 1 + (j + 1) % n);
    }
    for k in 1..rings as u32 {
        let (a0, a1) = (1 + (k - 1) * n, 1 + k * n);
        for j in 0..n {
            let jn = (j + 1) % n;
            mesh.add_triangle(a0 + j, a1 + j, a0 + jn);
            mesh.add_triangle(a0 + jn, a1 + j, a1 + jn);
        }
    }
    Shape::mesh(mesh)
}

/// The layer a capsule's buttons paint into (a sublayer of the bar's), so a press can scale
/// the capsule's pills and icons with it.
fn group_layer(ui: &egui::Ui, n: usize) -> egui::LayerId {
    egui::LayerId::new(ui.layer_id().order, egui::Id::new(("lg-cb-capsule", n)))
}

static GROUP: std::sync::Mutex<Option<egui::LayerId>> = std::sync::Mutex::new(None);

/// The buttons from here on belong to capsule `n` (None: no capsule).
fn begin_group(ui: &egui::Ui, n: Option<usize>) {
    let l = n.map(|n| group_layer(ui, n));
    if let Some(l) = l {
        ui.ctx().set_sublayer(ui.layer_id(), l);
    }
    *GROUP.lock().unwrap_or_else(|e| e.into_inner()) = l;
}

/// The painter for a control-bar button's pill and icon: its capsule's layer.
pub(crate) fn painter(ui: &egui::Ui) -> egui::Painter {
    match *GROUP.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(l) => ui.painter().clone().with_layer_id(l),
        None => ui.painter().clone(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LcdMode {
    /// Bar, beat, tempo, signature and key (Logic's default "Beats & Project").
    BeatsProject,
    /// Hours:minutes:seconds and bar.beat.division.tick.
    BeatsTime,
    /// The musical position alone (lcdcustom.rs).
    Beats,
    Time,
    /// Columns ticked in Customize Control Bar and Display (lcdcustom.rs).
    Custom,
}

/// The ⌄ menu's modes, in Logic's order.
pub const LCD_MODES: [(LcdMode, &str); 5] = [(LcdMode::BeatsProject, "Beats & Project"), (LcdMode::BeatsTime, "Beats & Time"), (LcdMode::Beats, "Beats"), (LcdMode::Time, "Time"), (LcdMode::Custom, "Custom")];

/// A button in a capsule (Logic's grey pill when on).
fn button(ui: &mut egui::Ui, r: Rect, id: &str, on: bool, enabled: bool, tip: &str, draw: impl FnOnce(&egui::Painter, Rect, Color32)) -> egui::Response {
    button_lit(ui, r, id, on, enabled, tip, lit_grey(), draw)
}

/// Logic's 32 × 28 pt pill behind a button's icon: #525252 on hover (at once, no fade),
/// #878787 pressed, the lit colours when on.
fn pill(ui: &egui::Ui, resp: &egui::Response, r: Rect, on: bool, enabled: bool, lit: &Lit) -> bool {
    // (the left button only: a Control- or right-click opens a menu, it doesn't press)
    let held = enabled && resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    // (held but dragged off the button: the capsule stays grown and its light follows the
    // pointer, the button's own pressed pill goes until the pointer comes back)
    let on_it = ui.ctx().pointer_latest_pos().is_some_and(|p| r.contains(p));
    let down = held && on_it;
    note_press(ui.ctx(), r.center(), held, resp.clicked());
    let fill = if on {
        Some(lit.0[if down { 2 } else if resp.hovered() { 1 } else { 0 }])
    } else if down {
        // (pressed from off: the lossless recording reads hover +14, pressed +36 over the fill)
        Some(g(0x67))
    } else if resp.hovered() && enabled {
        Some(if kn_ui::theme::is_light() { look::button_on().gamma_multiply(0.55) } else { g(0x52) })
    } else {
        None
    };
    if let Some(f) = fill {
        painter(ui).rect_filled(Rect::from_center_size(r.center(), vec2(32.0, 28.0)), 14.0, f);
    }
    down
}

/// A Modes and Functions button drawn by its own file (Sync, Varispeed, Pre-Fader Metering):
/// Logic's grey 32 × 28 pill when on, the hover / press pill and the capsule's press; returns
/// the icon's colour.
pub(crate) fn mode_pill(ui: &egui::Ui, resp: &egui::Response, r: Rect, on: bool) -> Color32 {
    pill(ui, resp, r, on, true, &lit_grey());
    if on { Color32::WHITE } else { look::text() }
}

/// What was chosen in a control-bar menu: 1 Customize Control Bar and Display…, 2 Apply
/// Defaults, 3 Save As Defaults (done at the end of the frame).
static CUSTOMIZE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// A menu item with Logic's check column: every item's text starts after it, ticked ones show ✓.
fn tick_item(ui: &mut egui::Ui, label: &str, ticked: bool) -> bool {
    let resp = ui.add(egui::Button::new(format!("\u{2003}{label}")));
    if ticked {
        let x = resp.rect.min.x + ui.spacing().button_padding.x;
        ui.painter().text(pos2(x, resp.rect.center().y), Align2::LEFT_CENTER, "✓", egui::TextStyle::Button.resolve(ui.style()), ui.visuals().text_color());
    }
    resp.clicked()
}

/// The three items every control-bar menu ends with (Logic's: on the bar, the LCD and the
/// buttons).
fn customize_items(ui: &mut egui::Ui) {
    for (k, label) in [(1u8, "Customize Control Bar and Display…"), (2, "Apply Defaults"), (3, "Save As Defaults")] {
        if tick_item(ui, label, false) {
            CUSTOMIZE.store(k, std::sync::atomic::Ordering::Relaxed);
            ui.close();
        }
    }
}

/// An LCD field's response with the control bar's Control-click menu (Logic's LCD menu).
pub(crate) fn lcd_menu(r: egui::Response) -> egui::Response {
    r.context_menu_fit(customize_menu);
    r
}

/// The control bar's own Control-click menu (empty space, the LCD, buttons without options).
fn customize_menu(ui: &mut egui::Ui) {
    customize_items(ui);
}

/// The Play button's Control-click menu: Play Button Options, then the customize items.
fn play_menu(app: &mut App, ui: &mut egui::Ui) {
    for (label, cmd) in [("Play From Marquee Selection", "Play from Marquee Selection"), ("Play From Cycle", "Play from Cycle Start"), ("Play From Selected Region", "Play From Selected Region"), ("Play From Last Locate Position", "Play From Last Locate Position")] {
        if tick_item(ui, label, crate::nav::checked(app, cmd).unwrap_or(false)) {
            app.command(ui.ctx(), cmd);
            ui.close();
        }
    }
    ui.separator();
    customize_items(ui);
}

/// The buttons with a Control-click menu of their own (Stop's options, Record's, Cycle's,
/// Autopunch's, Flashback Capture's); the others show the bar's menu.
pub fn own_menu(id: &str) -> bool {
    matches!(id, "stop" | "record" | "cycle" | "autopunch" | "capture" | "play")
}

fn button_lit(ui: &mut egui::Ui, r: Rect, id: &str, on: bool, enabled: bool, tip: &str, lit: Lit, draw: impl FnOnce(&egui::Painter, Rect, Color32)) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("cb", id)), if enabled { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
    pill(ui, &resp, r, on, enabled, &lit);
    if !own_menu(id) {
        resp.context_menu_fit(customize_menu);
    }
    let col = if !enabled { g(0x8e) } else if on { Color32::WHITE } else { look::text() };
    draw(&painter(ui), r, col);
    resp
}

/// Lays out a run of buttons in one capsule from `x`; returns their rects and the capsule.
fn run(x: f32, cy: f32, widths: &[f32]) -> (Vec<Rect>, Rect) {
    let mut bx = x + PAD;
    let mut out = Vec::new();
    for w in widths {
        out.push(Rect::from_min_size(pos2(bx, cy - H / 2.0 + 2.0), vec2(*w, H - 4.0)));
        bx += w;
    }
    (out, Rect::from_min_max(pos2(x, cy - H / 2.0), pos2(bx + PAD, cy + H / 2.0)))
}

pub fn show(app: &mut App, ui: &mut egui::Ui, bar: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, look::bar_bg());
    // the capsules go under the buttons: reserve their place now, fill it at the end
    let caps_idx = p.add(egui::Shape::Noop);
    // (Control-click on the bar itself or a button without a menu of its own: the menu with
    // Customize Control Bar and Display…; the buttons, made later, are on top of it)
    let bg = ui.interact(bar, ui.scope_id().with("cb-bg"), Sense::click());
    bg.context_menu_fit(customize_menu);
    match CUSTOMIZE.swap(0, std::sync::atomic::Ordering::Relaxed) {
        1 => app.bars.customize_bar = true,
        2 => crate::toolbar::apply_defaults(app),
        3 => {
            let ctx = ui.ctx().clone();
            crate::toolbar::command(app, &ctx, "Save As Control Bar and Display Defaults");
        }
        _ => {}
    }
    let mut caps: Vec<Rect> = Vec::new();
    let cy = bar.center().y;
    let narrow = bar.width() < 1180.0;
    let mut x = bar.min.x + 10.0;

    // ---- views
    // (a button unticked in Customize Control Bar leaves; its group closes up, an empty
    // group goes, and what follows moves left, as Logic's)
    let mut left_end = bar.min.x;
    let vis = app.cb_show.visible(0..4);
    if !vis.is_empty() {
        let (b, c) = run(x, cy, &vec![BTN; vis.len()]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        for (r, k) in b.into_iter().zip(vis) {
            match k {
                0 => {
                    if button(ui, r, "browser", app.show_browser, true, "Browser (B)", |p, r, c| crate::cbicons::browser(p, r, c, if app.show_browser { view_on() } else { look::capsule_fill() })).clicked() {
                        app.show_browser = !app.show_browser;
                    }
                }
                1 => {
                    if button(ui, r, "inspector", app.show_inspector, true, "Inspector (I)", |p, r, c| crate::cbicons::inspector(p, r, c, if app.show_inspector { view_on() } else { look::capsule_fill() })).clicked() {
                        app.show_inspector = !app.show_inspector;
                    }
                }
                2 => {
                    if button(ui, r, "quick-help", app.quick_help, true, "Quick Help (Shift+/)", |p, r, c| icon(p, r, if app.quick_help { ph_fill::QUESTION } else { ph::QUESTION }, c)).clicked() {
                        app.quick_help = !app.quick_help;
                    }
                }
                _ => {
                    if button(ui, r, "toolbar", app.show_toolbar, true, "Toolbar (Ctrl+Alt+T)", |p, r, c| icon(p, r, if app.show_toolbar { ph_fill::TRAY_ARROW_DOWN } else { ph::TRAY_ARROW_DOWN }, c)).clicked() {
                        app.show_toolbar = !app.show_toolbar;
                    }
                }
            }
        }
        x = c.max.x + GAP;
        left_end = c.max.x;
    }
    let vis = app.cb_show.visible(4..7);
    if !vis.is_empty() {
        let (b, c) = run(x, cy, &vec![BTN; vis.len()]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        for (r, k) in b.into_iter().zip(vis) {
            let (id, tip, want) = match k {
                4 => ("editors", "Editors (E)", Bottom::PianoRoll),
                5 => ("smart", "Smart Controls (B)", Bottom::SmartControls),
                _ => ("mixer", "Mixer (X)", Bottom::Mixer),
            };
            let on = app.bottom == want;
            if button(ui, r, id, on, true, tip, |p, r, c| match k {
                4 => crate::cbicons::pencil(p, r, c),
                5 => crate::cbicons::smart_controls(p, r, c),
                _ => icon(p, r, ph::FADERS, c),
            })
            .clicked()
            {
                app.bottom = if on { Bottom::None } else { want };
            }
        }
        left_end = c.max.x;
    }

    // ---- the LCD, centred; the transport before it
    let lcd_w = crate::lcdcustom::width(app);
    // (Logic's default transport: Go to Beginning / Stop, Play, Record, Cycle; Capture as
    // Recording, Replace and Autopunch only once ticked in Customize Control Bar)
    let extras = [app.cb_show.capture, app.cb_show.replace, app.cb_show.autopunch];
    let optional = if narrow { Vec::new() } else { crate::transportx::shown(app) };
    let core = app.cb_show.visible(10..14).len();
    let tw = if narrow { core } else { core + extras.iter().filter(|&&on| on).count() + optional.len() };
    let widths = vec![BTN; tw];
    let total_t = if tw == 0 { -12.0 } else { widths.iter().sum::<f32>() + 2.0 * PAD };
    // (as Logic: the LCD in the middle of the window, the transport to its left; pushed right
    // only when the window is too narrow for the buttons before it)
    let center = bar.center().x.max(left_end + 12.0 + total_t + 12.0 + lcd_w / 2.0);
    let lcd = Rect::from_center_size(pos2(center, cy), vec2(lcd_w, 48.0));
    let (b, c) = run(lcd.min.x - total_t - 12.0, cy, &widths);
    if tw > 0 {
        begin_group(ui, Some(caps.len()));
        caps.push(c);
    }
    let playing = app.playing();
    let hid = app.cb_show;
    let mut slot = 0;
    if !hid.hides(10) {
        // (stopped, Logic's Stop button shows Go to Beginning: a bar and a triangle)
        let stop = button(ui, b[slot], "stop", false, true, if playing { "Stop (Space)" } else { "Go to Beginning (Return)" }, |p, r, c| {
            // (playing: the square; stopped, a click goes to the start, and the button says so)
            icon(p, r, if playing { ph_fill::STOP } else { ph_fill::SKIP_BACK }, c);
        });
        if stop.clicked() {
            app.stop();
        }
        stop.context_menu_fit(|ui| crate::stopbutton::context_menu(app, ui));
        slot += 1;
    }
    if !hid.hides(11) {
        let play_b = button_lit(ui, b[slot], "play", playing, true, "Play (Space)", lit_green(), |p, r, c| {
            icon(p, r, ph_fill::PLAY, c);
        });
        // (Control-click: Play Button Options and the customize items, as Logic's)
        play_b.context_menu_fit(|ui| play_menu(app, ui));
        if play_b.clicked() {
            app.play_stop();
        }
        slot += 1;
    }
    if !hid.hides(12) {
        let rec_b = button(ui, b[slot], "record", app.recording(), true, "Record (R)", |p, r, _| {
            icon(p, r, ph_fill::CIRCLE, look::record_red());
        });
        // (Control-click or click-hold: the Record button's menu)
        let rec_held = crate::flashback::record_button_menu(app, &rec_b);
        if rec_b.clicked() && !rec_held {
            app.key_command(ui.ctx(), "Record");
        }
        slot += 1;
    }
    let mut cyc_i = slot;
    if !narrow {
        if app.cb_show.capture {
            // (dimmed until there is something to capture)
            let can = crate::flashback::available(app);
            let fb = button(ui, b[slot], "capture", false, can, "Flashback Capture (Shift+R)", |p, r, c| {
                crate::cbicons::capture(p, r, if can { look::record_red() } else { c });
            });
            if fb.clicked() {
                app.key_command(ui.ctx(), "Flashback Capture");
            }
            crate::flashback::button_menu(app, &fb);
        }
        slot += usize::from(app.cb_show.capture);
        if app.cb_show.replace && button(ui, b[slot], "replace", app.replace_mode, true, "Replace", |p, r, c| {
            icon(p, r, tb::REPLACE, if app.replace_mode { look::record_red() } else { c });
        })
        .clicked()
        {
            app.replace_mode = !app.replace_mode;
        }
        slot += usize::from(app.cb_show.replace);
        // Autopunch (its locators: the red strip in the ruler)
        let ap = app.autopunch;
        if app.cb_show.autopunch && crate::arrange6::with_menu(button(ui, b[slot], "autopunch", ap, true, "Autopunch (Ctrl+Alt+P)", |p, r, c| {
            icon(p, r, tb::BRACKETS_CONTAIN, if ap { look::record_red() } else { c });
        }))
        .clicked()
        {
            app.autopunch = !app.autopunch;
        }
        slot += usize::from(app.cb_show.autopunch);
        // the optional transport buttons (transportx.rs)
        for (name, glyph, cmd) in &optional {
            let resp = button(ui, b[slot], name, false, true, name, |p, r, c| icon(p, r, glyph, c));
            let resp = resp.interact(Sense::click_and_drag());
            crate::transportx::button(app, ui.ctx(), name, cmd, &resp);
            slot += 1;
        }
        cyc_i = slot;
    }
    if !hid.hides(13) {
        let cycle_on = app.cycle_on();
        let cyc_b = button_lit(ui, b[cyc_i], "cycle", cycle_on, true, "Cycle (C)", lit_gold(), |p, r, c| icon(p, r, ph::REPEAT, c));
        if cyc_b.clicked() {
            app.toggle_cycle();
        }
        crate::nav::cycle_button_menu(app, &cyc_b);
    }

    // ---- the LCD
    begin_group(ui, None);
    lcd_show(app, ui, &p, lcd);


    // ---- modes: Low Latency, Tuner, Solo | Count-in, Metronome
    x = lcd.max.x + 12.0;
    let panes_vis: Vec<usize> = [Some(7), Some(8), None, Some(9)].into_iter().enumerate().filter(|(_, b)| b.is_none_or(|b| !app.cb_show.hides(b))).map(|(i, _)| i).collect();
    let right_w = panes_vis.len() as f32 * BTN + 2.0 * PAD;
    let tuner_solo = app.cb_show.visible(14..16);
    let click_btns = app.cb_show.visible(16..18);
    // the Sync button (Customize Control Bar ▸ Modes and Functions ▸ Sync)
    if app.hub.sync.show_button {
        let (b, c) = run(x, cy, &[BTN]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        crate::syncmidi::sync_button(app, ui, b[0]);
        x = c.max.x + GAP;
    }
    // Software Monitoring (Customize Control Bar ▸ Modes and Functions; settings8.rs)
    if crate::settings8::sw_monitor_shown() {
        let (b, c) = run(x, cy, &[BTN]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        let on = crate::settings8::software_monitoring(app);
        if button(ui, b[0], "sw-monitor", on, true, "Software Monitoring", |p, r, c| icon(p, r, crate::glyphs::ph::HEADPHONES, c)).clicked() {
            crate::settings8::toggle_software_monitoring(app);
        }
        x = c.max.x + GAP;
    }
    // Varispeed (Customize Control Bar ▸ Modes and Functions; varispeed.rs)
    if crate::varispeed::shown(ui.ctx()) {
        begin_group(ui, Some(caps.len()));
        let c = crate::varispeed::control_bar(app, ui, x, cy, H);
        caps.push(c);
        x = c.max.x + GAP;
    }
    // Pre-Fader Metering (Customize Control Bar ▸ Modes and Functions; cbextra.rs)
    let extra = crate::cbextra::show(ui.ctx());
    if extra.pre_fader {
        let (b, c) = run(x, cy, &[BTN]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        crate::cbextra::pre_fader_button(app, ui, b[0]);
        x = c.max.x + GAP;
    }
    // (as the bar narrows, the master volume leaves first, then Low Latency / Tuner / Solo,
    // then Count-in / Metronome; barfit.rs)
    let room = bar.max.x - 10.0 - right_w - x;
    let fits = crate::barfit::fit(
        &[crate::barfit::Slot { w: (tuner_solo.len() as f32 + f32::from(extra.low_latency)) * BTN + 2.0 * PAD + 8.0, drop: 2 }, crate::barfit::Slot { w: click_btns.len() as f32 * BTN + 2.0 * PAD + 12.0, drop: 1 }, crate::barfit::Slot { w: 74.0, drop: 3 }],
        room,
        0.0,
    );
    if fits[0] && tuner_solo.len() + usize::from(extra.low_latency) > 0 {
        let off = usize::from(extra.low_latency);
        let (b, c) = run(x, cy, &vec![BTN; tuner_solo.len() + off]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        // (Low Latency Monitoring Mode: hidden unless ticked in Customize Control Bar)
        if extra.low_latency && button(ui, b[0], "low-latency", app.low_latency, true, "Low Latency Mode", |p, r, c| crate::cbicons::low_latency(p, r, c)).clicked() {
            app.low_latency = !app.low_latency;
        }
        let b = &b[off..];
        let mut b = b.iter().copied();
        if !app.cb_show.hides(14) && button(ui, b.next().unwrap(), "tuner", app.show_tuner, true, "Tuner", |p, r, c| icon(p, r, br::TUNING_FORK, c)).clicked() {
            app.show_tuner = !app.show_tuner;
        }
        if !app.cb_show.hides(15) && button_lit(ui, b.next().unwrap(), "solo", app.solo_mode, true, "Solo (Ctrl+S)", lit_gold(), |p, r, c| {
            icon(p, r, tb::SQUARE_ROUNDED_LETTER_S, c);
        })
        .clicked()
        {
            // Option-click: Set Solo Lock Mode (regsolo.rs)
            let alt = ui.input(|i| i.modifiers.alt);
            crate::regsolo::button(app, alt);
        }
        x = c.max.x + GAP;
    }
    if fits[1] && !click_btns.is_empty() {
        let (b, c) = run(x, cy, &vec![BTN; click_btns.len()]);
        begin_group(ui, Some(caps.len()));
        caps.push(c);
        // (Logic draws these two lit purple, #722EB5; off, their icons are purple)
        let purple = hex(0x722eb5);
        let icon_purple = hex(0xa66be0);
        for (bi, (i, (id, tip))) in [("count-in", "Count-in"), ("metronome", "Metronome (K)")].into_iter().enumerate().filter(|(i, _)| !hid.hides(16 + i)).enumerate() {
            let on = if i == 0 { app.count_in } else { app.engine.lock().map(|e| e.metronome).unwrap_or(false) };
            let resp = ui.interact(b[bi], ui.scope_id().with(("cb", id)), Sense::click()).on_hover_text(tip);
            if i == 0 {
                resp.context_menu_fit(customize_menu);
            }
            // (clicking only while recording: grey with a purple symbol)
            let rec_only = i == 1 && crate::metroset::recording_only(app, on);
            if rec_only {
                pill(ui, &resp, b[bi], true, true, &lit_grey());
            } else {
                pill(ui, &resp, b[bi], on, true, &lit_purple());
            }
            let col = if rec_only { purple } else if on { Color32::WHITE } else { icon_purple };
            if i == 1 {
                crate::metroset::menu(app, &resp);
            }
            if i == 0 {
                count_in_mark(&painter(ui), b[bi].center(), col);
            } else {
                // playing with the click on: the arm swings, one swing per beat (cbicons.rs);
                // repainting only while it does
                let swing = on && app.playing();
                let angle = if swing {
                    ui.ctx().request_repaint();
                    let den = app.project.as_ref().map_or(4, |pr| pr.signature.1 as u32);
                    crate::cbicons::metronome_angle(crate::cbicons::beats_at(app.position(), den))
                } else {
                    0.0
                };
                crate::cbicons::metronome(&painter(ui), b[bi], 19.0, col, angle);
            }
            if resp.clicked() {
                if i == 0 {
                    app.count_in = !app.count_in;
                } else {
                    app.key_command(ui.ctx(), "Toggle Metronome Click");
                }
            }
        }
        x = c.max.x + 12.0;
    }

    // ---- the master volume (Logic's black bar), then the right panes
    let rg_x = bar.max.x - 10.0 - right_w;
    let vol = Rect::from_min_max(pos2(x, cy - 10.0), pos2(rg_x - 14.0, cy + 10.0));
    // (Customize Control Bar ▸ Modes and Functions: Master Volume, Output Meter or neither)
    if fits[2] && vol.width() > 60.0 {
        match crate::ctrlmeter::showing(ui.ctx()) {
            Some(0) => master_volume(app, ui, vol),
            Some(_) => crate::ctrlmeter::draw(app, ui, vol),
            None => {}
        }
    }
    let (b, c) = run(rg_x, cy, &vec![BTN; panes_vis.len()]);
    begin_group(ui, Some(caps.len()));
    caps.push(c);
    let mut b = b.into_iter();
    let panes = [(RightPane::Lists, "List Editors (D)"), (RightPane::Notes, "Notes (Ctrl+Alt+P)"), (RightPane::Loops, "Loop Browser (O)"), (RightPane::Files, "Browsers (F)")];
    for (i, (pane, tip)) in panes.into_iter().enumerate() {
        if !panes_vis.contains(&i) {
            continue;
        }
        let on = app.right_pane == Some(pane);
        if button(ui, b.next().unwrap(), tip, on, true, tip, |p, r, c| match pane {
            RightPane::Lists => icon(p, r, ph::LIST_BULLETS, c),
            RightPane::Notes => icon(p, r, ph::ARTICLE, c),
            RightPane::Loops => icon(p, r, ph::ARROW_CLOCKWISE, c),
            RightPane::Files => crate::cbicons::files(p, r, c),
        })
        .clicked()
        {
            app.right_pane = if on { None } else { Some(pane) };
        }
    }
    // (a press's growth and light, while they last)
    let now = ui.ctx().input(|i| i.time);
    begin_group(ui, None);
    // (checks: LG_PRESS="ms since the press[,ms since the release]" freezes a press there,
    // at the pointer, for frame-by-frame snapshots)
    if let (Some(v), Some(at)) = (std::env::var("LG_PRESS").ok().filter(|_| app.automated), ui.ctx().pointer_latest_pos()) {
        let t: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if let Some(d) = t.first() {
            *PRESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Press { at, glow: at, down: now - d / 1000.0, up: t.get(1).map(|u| now - u / 1000.0) });
        }
    }
    let press = (*PRESS.lock().unwrap_or_else(|e| e.into_inner())).map(|x| (x, press_look(x.down, x.up, now)));
    let press = press.filter(|p| p.1.light > 0.002 || p.1.grow.abs() > 1e-4);
    if press.is_some() {
        ui.ctx().request_repaint();
    }
    // (the pressed capsule grows about its centre, its pills and icons scaled with it)
    let px = 1.0 / ui.ctx().pixels_per_point();
    let hit = press.and_then(|(x, _)| caps.iter().position(|c| c.contains(x.at)));
    for i in 0..caps.len() {
        let mut t = egui::emath::TSTransform::IDENTITY;
        if let (true, Some((_, look))) = (hit == Some(i), press) {
            let c = caps[i];
            let g = press_grow(c.width(), look.grow, px);
            let s = (c.width() + 2.0 * g.x) / c.width();
            t = egui::emath::TSTransform::new(c.center().to_vec2() * (1.0 - s), s);
            caps[i] = c.expand2(g);
        }
        ui.ctx().set_transform_layer(group_layer(ui, i), t);
    }
    // (dark: Logic's capsule as measured, whatever the suite's capsule look — its Liquid Glass
    // rim is far brighter than Logic's; light and custom themes keep the suite's)
    let shapes: Vec<egui::Shape> = if kn_ui::theme::is_light() || kn_ui::capsule::custom() {
        kn_ui::capsule::shapes(ui.ctx(), &caps, &|c| logic_capsule(c, None, px))
    } else {
        caps.iter().enumerate().flat_map(|(i, c)| logic_capsule(*c, press.filter(|_| hit == Some(i)).map(|(x, l)| (x.glow, l.light, l.front)), px)).collect()
    };
    p.set(caps_idx, egui::Shape::Vec(shapes));
}

/// The LCD: Beats & Project (bar, beat, tempo, signature/key), or with time, as the ⌄ menu picks.
fn lcd_show(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, lcd: Rect) {
    p.rect_filled(lcd, 14.0, look::lcd_bg());
    p.rect_stroke(lcd, 14.0, Stroke::new(1.0, g(0x0b)), egui::StrokeKind::Inside);
    let menu_r = Rect::from_min_max(pos2(lcd.max.x - 16.0, lcd.min.y), lcd.max);
    // (the ⌄ strip lightens to #171717 under the pointer)
    if ui.rect_contains_pointer(menu_r) {
        p.rect_filled(menu_r, egui::CornerRadius { nw: 0, sw: 0, ne: 14, se: 14 }, g(0x17));
    }
    let lcd = Rect::from_min_max(lcd.min, pos2(menu_r.min.x, lcd.max.y));
    let pos = app.position();
    let bar_t = app.bar_ticks() as f64;
    let beat_t = lg_core::events::PPQ as f64 * 4.0 / app.project.as_ref().map_or(4.0, |pr| pr.signature.1 as f64);
    let bar_n = (pos / bar_t).floor() as i64 + 1;
    let beat_n = (pos.rem_euclid(bar_t) / beat_t).floor() as i64 + 1;
    let big = look::regular(30.0);
    match app.lcd_mode {
        LcdMode::BeatsProject => {
            let col_w = lcd.width() / 4.0;
            let cell = |i: f32| Rect::from_min_size(pos2(lcd.min.x + i * col_w, lcd.min.y), vec2(col_w, lcd.height()));
            // bar: dimmed leading zeros, as Logic's "001"
            let bar_text = format!("{bar_n}");
            let lead = "0".repeat(3usize.saturating_sub(bar_text.len()));
            let c0 = cell(0.0);
            lcd_hover(ui, p, Rect::from_center_size(pos2(c0.center().x, c0.min.y + 22.0), vec2(57.0, 28.0)));
            // (Logic's leading zeros: #222426, almost the body)
            let g_lead = p.layout_no_wrap(lead, big.clone(), hex(0x222426));
            let g_bar = p.layout_no_wrap(bar_text, big.clone(), look::lcd_text());
            let total = g_lead.size().x + g_bar.size().x;
            let x0 = c0.center().x - total / 2.0;
            let lead_w = g_lead.size().x;
            p.galley(pos2(x0, c0.min.y + 4.0), g_lead, Color32::WHITE);
            p.galley(pos2(x0 + lead_w, c0.min.y + 4.0), g_bar, Color32::WHITE);
            p.text(pos2(c0.center().x, c0.max.y - 8.0), Align2::CENTER_CENTER, "BAR", look::semibold(9.0), look::lcd_dim());
            let c1 = cell(1.0);
            p.text(pos2(c1.center().x, c1.min.y + 22.0), Align2::CENTER_CENTER, format!("{beat_n}"), big, look::lcd_text());
            p.text(pos2(c1.center().x, c1.max.y - 8.0), Align2::CENTER_CENTER, "BEAT", look::semibold(9.0), look::lcd_dim());
            // dragging the bar or beat number up or down moves the playhead (transportx.rs)
            crate::transportx::position_drag(app, ui, c0, bar_t, "lcd-bar-drag");
            crate::transportx::position_drag(app, ui, c1, beat_t, "lcd-beat-drag");
            // (Logic 13 measured, LCD-HOVER.txt / lcd-2-hover-beat.png: the beat number gets NO hover
            // highlight, only the tooltip "Playhead Position (Bars)")
            let _ = ui.interact(Rect::from_center_size(pos2(c1.center().x, c1.min.y + 22.0), vec2(30.0, 28.0)), ui.id().with("lcd-beat-tip"), Sense::hover()).on_hover_text("Playhead Position (Bars)");
            tempo_cell(app, ui, p, cell(2.0));
            sig_key_cell(app, ui, p, cell(3.0));
            // the thin dividers: position | tempo | signature and key | ⌄ (#1C2025)
            for x in [cell(2.0).min.x, cell(3.0).min.x, cell(3.0).max.x] {
                p.vline(x, lcd.min.y + 8.5..=lcd.max.y - 8.5, Stroke::new(1.0, hex(0x1c2025)));
            }
        }
        LcdMode::Beats => crate::lcdcustom::beats(app, p, lcd),
        LcdMode::Custom => crate::lcdcustom::custom(app, ui, p, lcd),
        LcdMode::BeatsTime | LcdMode::Time => {
            let secs = app.seconds_at(pos);
            let h = (secs / 3600.0).floor();
            let m = ((secs % 3600.0) / 60.0).floor();
            let s = secs % 60.0;
            let _ = (h, m, s);
            // (Settings ▸ View ▸ Display Time As, the project's frame rate and SMPTE start)
            let time = crate::prefs::time_text(&app.logic_settings, &app.proj, secs);
            let div_t = beat_t / 4.0;
            let div = (pos.rem_euclid(beat_t) / div_t).floor() as i64 + 1;
            let tick = pos.rem_euclid(div_t).floor() as i64 + 1;
            let half = Rect::from_min_size(lcd.min, vec2(lcd.width() * 0.62, lcd.height()));
            let beats = crate::prefs::beats_text(&app.logic_settings, bar_n as i64, beat_n as i64, div, tick);
            let (top, bottom) = if app.lcd_mode == LcdMode::Time { (time, beats) } else { (beats, time) };
            p.text(pos2(half.center().x, half.min.y + 17.0), Align2::CENTER_CENTER, top, look::regular(19.0), look::lcd_text());
            p.text(pos2(half.center().x, half.min.y + 37.0), Align2::CENTER_CENTER, bottom, look::regular(13.0), look::lcd_dim());
            let rest = Rect::from_min_max(pos2(half.max.x, lcd.min.y), lcd.max);
            let w = rest.width() / 2.0;
            tempo_cell(app, ui, p, Rect::from_min_size(rest.min, vec2(w, rest.height())));
            sig_key_cell(app, ui, p, Rect::from_min_size(rest.min + vec2(w, 0.0), vec2(w, rest.height())));
        }
    }
    // ⌄: the display menu
    let resp = ui.interact(menu_r, ui.scope_id().with("lcd-menu"), Sense::click());
    let m = menu_r.center();
    let col = if resp.hovered() { look::lcd_text() } else { look::lcd_dim() };
    crate::glyphs::paint(p, Rect::from_center_size(m, vec2(14.0, 14.0)), ph::CARET_DOWN, 13.0, col);
    egui::Popup::menu(&resp).show_fit(|ui| {
        ui.set_min_width(220.0);
        for (mode, label) in LCD_MODES {
            if ui.add(egui::Button::selectable(app.lcd_mode == mode, label)).clicked() {
                app.lcd_mode = mode;
                ui.close();
            }
        }
        ui.separator();
        crate::transportx::lcd_menu(app, ui);
        if ui.button("Customize Control Bar and Display…").clicked() {
            app.bars.customize_bar = true;
            ui.close();
        }
    });
}

/// Logic's LCD hover: a #242C3E rounded rect behind the field under the pointer, at once
/// (LCD-HOVER.txt); none while another window is in front.
fn lcd_hover(ui: &egui::Ui, p: &egui::Painter, r: Rect) {
    if ui.rect_contains_pointer(r) && ui.ctx().input(|i| i.viewport().focused.unwrap_or(true)) {
        p.rect_filled(r, 3.0, if kn_ui::theme::is_light() { look::mix(look::lcd_bg(), Color32::WHITE, 0.12) } else { hex(0x242c3e) });
    }
}

/// The tempo: drag up or down to change it (Shift: in hundredths), double-click to type it.
fn tempo_cell(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, c2: Rect) {
    let tempo = app.tempo();
    // (Settings ▸ View ▸ Display Tempo As: transportx.rs)
    let tempo_text = crate::transportx::tempo_text(&app.logic_settings, crate::projsettings::smpte(&app.proj).1, tempo);
    let tr = Rect::from_center_size(pos2(c2.center().x, c2.min.y + 15.0), vec2(c2.width() - 8.0, 22.0));
    if let Some(text) = app.tempo_edit.as_mut() {
        let te = ui.put(tr, egui::TextEdit::singleline(text).align(egui::Align2::CENTER_CENTER).font(look::regular(15.0)));
        crate::widgets::focus_once(ui, &te);
        if te.lost_focus() {
            // Return or a click elsewhere sets it; Escape leaves the tempo as it was
            let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if let (false, Ok(v)) = (cancel, text.trim().parse::<f64>()) {
                app.checkpoint("Change Tempo");
                // (four decimal places, as Logic's)
                app.set_tempo(((v * 10_000.0).round() / 10_000.0).clamp(5.0, 990.0));
            }
            app.tempo_edit = None;
        }
    } else {
        lcd_hover(ui, p, Rect::from_center_size(tr.center(), vec2(41.0, 14.0)));
        // (Adapt: red while a moved region's left edge is over another region, tempomode.rs)
        let tcol = if crate::tempomode::lcd_red(app) { Color32::from_rgb(0xe8, 0x3b, 0x3b) } else { look::lcd_text() };
        p.text(tr.center(), Align2::CENTER_CENTER, tempo_text, look::regular(17.0), tcol);
        let resp = lcd_menu(ui.interact(tr, ui.scope_id().with("lcd-tempo"), Sense::click_and_drag())).on_hover_text("Tempo: drag up or down, double-click to type");
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if resp.drag_started() {
            app.checkpoint("Change Tempo");
        }
        if resp.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let d = -resp.drag_delta().y as f64 * if fine { 0.01 } else { 0.25 };
            let t = app.project.as_ref().map_or(120.0, |pr| pr.tempo);
            app.set_tempo(if fine { t + d } else { (t + d).round() });
        }
        if resp.double_clicked() {
            app.tempo_edit = Some(crate::transportx::bpm_text(tempo));
        }
    }
    lcd_hover(ui, p, Rect::from_center_size(pos2(c2.center().x, c2.min.y + 30.0), vec2(57.0, 16.0)));
    crate::tempomode::lcd_label(app, ui, &p, pos2(c2.center().x, c2.min.y + 30.0));
    p.text(pos2(c2.center().x, c2.max.y - 8.0), Align2::CENTER_CENTER, "TEMPO", look::semibold(9.0), look::lcd_dim());
}

/// Signature over key; click either for its menu (Logic's pop-ups).
/// The denominators a typed (Custom) signature can have.
pub const SIG_DENOMINATORS: [u8; 6] = [1, 2, 4, 8, 16, 32];

/// A typed signature, when it is one Logic takes.
pub fn custom_signature(n: u8, d: u8) -> Option<(u8, u8)> {
    ((1..=99).contains(&n) && SIG_DENOMINATORS.contains(&d)).then_some((n, d))
}

fn sig_key_cell(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, c3: Rect) {
    // (with several signatures: the ones at the playhead)
    let (sig, key) = crate::sigchange::lcd_values(app);
    let sr = Rect::from_center_size(pos2(c3.center().x, c3.min.y + 15.0), vec2(c3.width() - 6.0, 18.0));
    let kr = Rect::from_center_size(pos2(c3.center().x, c3.min.y + 35.0), vec2(c3.width() - 6.0, 18.0));
    lcd_hover(ui, p, Rect::from_center_size(sr.center(), vec2(57.0, 16.0)));
    lcd_hover(ui, p, Rect::from_center_size(kr.center(), vec2(32.0, 15.0)));
    p.text(sr.center(), Align2::CENTER_CENTER, format!("{}/{}", sig.0, sig.1), look::regular(17.0), look::lcd_text());
    p.text(kr.center(), Align2::CENTER_CENTER, short_key(&key), look::regular(15.0), look::lcd_text());
    let s = lcd_menu(ui.interact(sr, ui.scope_id().with("lcd-sig"), Sense::click())).on_hover_text("Time signature");
    egui::Popup::menu(&s).show_fit(|ui| {
        for (n, d) in [(2u8, 4u8), (3, 4), (4, 4), (5, 4), (6, 8), (7, 8), (9, 8), (12, 8), (2, 2)] {
            if ui.add(egui::Button::selectable(sig == (n, d), format!("{n}/{d}"))).clicked() {
                app.checkpoint("Change Signature");
                crate::sigchange::lcd_set_signature(app, (n, d));
                app.after_edit();
                ui.close();
            }
        }
        // Custom: any signature, typed (numerator 1–99 over 1–32)
        ui.separator();
        ui.menu_button_fit("Custom", |ui| {
            let cid = egui::Id::new("lcd-sig-custom");
            let (mut n, mut d): (u8, u8) = ui.data(|x| x.get_temp(cid)).unwrap_or(sig);
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut n).range(1..=99));
                ui.label("/");
                egui::ComboBox::from_id_salt("lcd-sig-den").selected_text(d.to_string()).width(44.0).show_ui(ui, |ui| {
                    for v in SIG_DENOMINATORS {
                        ui.selectable_value(&mut d, v, v.to_string());
                    }
                });
            });
            ui.data_mut(|x| x.insert_temp(cid, (n, d)));
            if ui.button("OK").clicked() {
                if let Some(sig) = custom_signature(n, d) {
                    app.checkpoint("Change Signature");
                    crate::sigchange::lcd_set_signature(app, sig);
                    app.after_edit();
                }
                ui.data_mut(|x| x.remove::<(u8, u8)>(cid));
                ui.close();
            }
        });
    });
    let k = lcd_menu(ui.interact(kr, ui.scope_id().with("lcd-key"), Sense::click())).on_hover_text("Key");
    egui::Popup::menu(&k).show_fit(|ui| {
        ui.set_min_width(140.0);
        for minor in [false, true] {
            ui.menu_button_fit(if minor { "Minor" } else { "Major" }, |ui| {
                for root in ["C", "C♯", "D♭", "D", "E♭", "E", "F", "F♯", "G♭", "G", "A♭", "A", "B♭", "B"] {
                    let name = format!("{root} {}", if minor { "minor" } else { "major" });
                    if ui.add(egui::Button::selectable(key == name, &name)).clicked() {
                        app.checkpoint("Change Key");
                        crate::sigchange::lcd_set_key(app, &name);
                        app.after_edit();
                        ui.close();
                    }
                }
            });
        }
    });
}

/// The master volume slider (Logic's dark bar with a round knob; double-click: 0 dB).
/// The control bar's level groove (Master Volume and Output Meter): Logic's #0D0D0D rounded
/// bar, 19 pt high, radius 4.5 (window-2x at 2x: 284 × 38 px, the corners ~9 px), with the
/// Stereo Out's level drawn inside it: green, yellow from −14 dB, amber from −6, red from −1,
/// the held peak as a 2 pt tick (the Mixer's ballistics and Peak Hold Time).
pub(crate) fn level_groove(app: &App, ui: &egui::Ui, r: Rect) -> Rect {
    let p = ui.painter();
    let groove = Rect::from_center_size(r.center(), vec2(r.width(), 19.0));
    p.rect_filled(groove, 4.5, g(0x0d));
    let mut raw = app.engine.lock().map(|e| e.master_meter).unwrap_or(0.0).max(0.0);
    // (checks: LG_METER="level[,peak]" as linear gains, no audio device needed)
    if let Some(v) = std::env::var("LG_METER").ok().filter(|_| app.automated) {
        let x: Vec<f32> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if let Some(pk) = x.get(1) {
            let _ = crate::meterball::shown(&app.logic_settings, METER_ID, *pk);
        }
        raw = x.first().copied().unwrap_or(0.0);
    }
    let level = crate::meterball::shown(&app.logic_settings, METER_ID, raw);
    let inner = groove.shrink2(vec2(5.0, 6.5));
    let x_of = |lv: f32| inner.min.x + inner.width() * meter_frac(lv);
    let col = |db: f32| if db > -1.0 { look::record_red() } else if db > -6.0 { Color32::from_rgb(0xf0, 0x9a, 0x2c) } else if db > -14.0 { Color32::from_rgb(0xe8, 0xd0, 0x3c) } else { Color32::from_rgb(0x4c, 0xd9, 0x64) };
    let to = x_of(level);
    if to > inner.min.x + 0.25 {
        // the bar in colour bands up to the level
        let mut x = inner.min.x;
        for (until, db) in [(-14.0f32, -20.0f32), (-6.0, -10.0), (-1.0, -3.0), (6.0, 0.0)] {
            let end = x_of(10f32.powf(until / 20.0)).min(to);
            if end > x {
                p.rect_filled(Rect::from_min_max(pos2(x, inner.min.y), pos2(end, inner.max.y)), 1.5, col(db));
                x = end;
            }
        }
    }
    let held = crate::meterball::held(METER_ID);
    if held > level * 1.05 && held > 1e-4 {
        let hx = x_of(held);
        p.rect_filled(Rect::from_min_max(pos2(hx - 1.0, inner.min.y), pos2(hx + 1.0, inner.max.y)), 0.5, col(20.0 * held.log10()));
    }
    if raw > 1e-5 || level > 1e-5 {
        ui.ctx().request_repaint();
    }
    inner
}

/// The control bar meter's strip id for the Mixer's ballistics (meterball.rs).
const METER_ID: usize = usize::MAX - 2000;

/// Where a linear level sits along the control bar's meter: −60 dB at the left, +6 dB at the
/// right (the Mixer's scale).
pub fn meter_frac(level: f32) -> f32 {
    let db = 20.0 * level.max(1e-6).log10();
    ((db + 60.0) / 66.0).clamp(0.0, 1.0)
}

/// Master Volume: the level groove with the volume's knob over it. Drag or click to set it,
/// double-click or Option-click for 0 dB; it is the Master strip's level (the Mixer's).
fn master_volume(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let inner = level_groove(app, ui, r);
    let gain = app.engine.lock().map(|e| e.master).unwrap_or(1.0);
    let db = lg_dsp::gain_to_db(gain).clamp(-60.0, 6.0);
    let frac = crate::tracks::db_to_frac(db);
    let kx = inner.min.x + inner.width() * frac;
    let track = Rect::from_center_size(r.center(), vec2(r.width(), 19.0));
    let resp = ui.interact(track, ui.scope_id().with("master-vol"), Sense::click_and_drag()).on_hover_text(format!("Master Volume: {db:.1} dB"));
    let p = ui.painter();
    // (the knob: a 14 pt light disc with a soft shadow, over the meter)
    p.circle_filled(pos2(kx, track.center().y + 0.5), 7.5, Color32::from_black_alpha(90));
    p.circle_filled(pos2(kx, track.center().y), 7.0, Color32::from_gray(if resp.hovered() || resp.dragged() { 0xe0 } else { 0xc4 }));
    let set = |app: &mut App, db: f32| {
        if let Ok(mut e) = app.engine.lock() {
            e.master = lg_dsp::db_to_gain(db);
        }
    };
    let alt = ui.input(|i| i.modifiers.alt);
    if resp.double_clicked() || (resp.clicked() && alt) {
        set(app, 0.0);
        app.help_tag = Some(vec![("Master Volume".into(), "0.0 dB".into())]);
    } else if let (true, Some(pp)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let f = ((pp.x - inner.min.x) / inner.width()).clamp(0.0, 1.0);
        set(app, crate::tracks::frac_to_db(f));
        app.help_tag = Some(vec![("Master Volume".into(), format!("{:.1} dB", crate::tracks::frac_to_db(f)))]);
    }
}

pub(crate) fn short_key(k: &str) -> String {
    // "C major" -> "Cmaj", "G minor" -> "Gmin"
    let mut it = k.split_whitespace();
    let root = it.next().unwrap_or("C");
    let q = it.next().unwrap_or("major");
    format!("{root}{}", if q.starts_with("min") { "min" } else { "maj" })
}

/// A control-bar icon (Bramble Icons), centred in its button.
fn icon(p: &egui::Painter, r: Rect, icon: &str, c: Color32) {
    crate::glyphs::paint(p, r, icon, 19.0, c);
}

/// The transport's optional buttons (Customize Control Bar and Display…). Logic 12's default
/// control bar has Flashback Capture, next to Free Tempo Recording (transportx.rs).
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub capture: bool,
    pub replace: bool,
    pub autopunch: bool,
    /// The standard buttons unticked in Customize Control Bar (bit = HIDEABLE's index).
    pub hidden: u32,
}

impl Default for Shown {
    fn default() -> Self {
        Shown { capture: true, replace: false, autopunch: false, hidden: 0 }
    }
}

/// The standard buttons Customize Control Bar can hide, by bit: Views, Transport, Modes.
pub const HIDEABLE: [&str; 18] = [
    "Browser", "Inspector", "Quick Help", "Toolbar", "Editors", "Smart Controls", "Mixer", "List Editors", "Note Pad", "Project Files",
    "Stop", "Play", "Record", "Cycle", "Tuner", "Solo", "Count In", "Metronome Click",
];

impl Shown {
    pub fn hides(&self, bit: usize) -> bool {
        self.hidden & (1 << bit) != 0
    }
    pub fn set_hidden(&mut self, bit: usize, hide: bool) {
        if hide {
            self.hidden |= 1 << bit;
        } else {
            self.hidden &= !(1 << bit);
        }
    }
    /// Those of `bits` shown, in order.
    pub fn visible(&self, bits: std::ops::Range<usize>) -> Vec<usize> {
        bits.filter(|&b| !self.hides(b)).collect()
    }
}

/// Count-in's mark as Logic's: "1234" with each digit larger than the one before, on one
/// baseline, in the regular weight.
fn count_in_mark(p: &egui::Painter, c: egui::Pos2, col: Color32) {
    let sizes = [6.5f32, 8.5, 10.5, 12.5];
    let galleys: Vec<_> = ["1", "2", "3", "4"].iter().zip(sizes).map(|(d, s)| p.layout_no_wrap(d.to_string(), look::regular(s), col)).collect();
    let width: f32 = galleys.iter().map(|g| g.size().x).sum::<f32>() - 0.3 * 3.0;
    // the baseline: the largest digit's cap height centred on the button
    let base = c.y + 12.5 * 0.36;
    let mut x = c.x - width / 2.0;
    for (g, s) in galleys.into_iter().zip(sizes) {
        // (a digit's top sits about 0.95 of its size above the baseline in the UI font)
        let w = g.size().x;
        p.galley(egui::pos2(x, base - s * 0.95), g, col);
        x += w - 0.3;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_buttons_leave_the_bar_and_it_closes_up() {
        let mut s = Shown::default();
        assert_eq!(s.visible(0..4), vec![0, 1, 2, 3]);
        s.set_hidden(1, true);
        s.set_hidden(3, true);
        assert_eq!(s.visible(0..4), vec![0, 2]);
        s.set_hidden(1, false);
        assert_eq!(s.visible(0..4), vec![0, 1, 2]);
        // the bar lays out with any set hidden, all of them included
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        for hidden in [0, 0b1010_0000_0110, (1 << 18) - 1, 0b11 << 14 | 0b1111 << 10] {
            app.cb_show.hidden = hidden;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0))), ..Default::default() };
            std::mem::forget(ctx.run_ui(input, |ui| show(&mut app, ui, Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 52.0)))));
        }
    }

    #[test]
    fn custom_signatures() {
        assert_eq!(custom_signature(7, 8), Some((7, 8)));
        assert_eq!(custom_signature(15, 16), Some((15, 16)));
        assert_eq!(custom_signature(0, 4), None);
        assert_eq!(custom_signature(5, 3), None);
    }

    #[test]
    fn a_press_eases_out_in_55_ms_and_a_click_shows_150_ms() {
        let l = |up: Option<f64>, now: f64| press_look(1.0, up, now);
        // the recording's edge: 25 %, 67 %, 85 %, 99 % at 0, 17, 33, 50 ms (±10 %)
        for (t, want) in [(0.0, 0.25), (0.017, 0.67), (0.033, 0.85), (0.05, 0.99)] {
            let g = l(None, 1.0 + t).grow;
            assert!((g - want).abs() < 0.1, "{t} {g}");
        }
        // smooth at 120 Hz: no step over 0.25 after the first frame
        let mut prev = l(None, 1.0083).grow;
        for k in 2..20 {
            let g = l(None, 1.0 + k as f64 * 0.0083).grow;
            assert!((g - prev).abs() < 0.25 && g >= prev);
            prev = g;
        }
        // a 70 ms click: still grown at 140 ms, back by 180 ms; the light fades over 200 ms after
        assert!(l(Some(1.07), 1.149).grow > 0.99);
        let g = l(Some(1.07), 1.215).grow;
        assert!(g < 0.0 && g > -0.09, "{g}");
        assert!(l(Some(1.07), 1.3).grow.abs() < 1e-6);
        assert!(l(Some(1.07), 1.265).light > 0.3 && l(Some(1.07), 1.37).light == 0.0);
        assert!((l(Some(1.07), 1.2).front.unwrap() - 40.0).abs() < 0.01);
    }

    #[test]
    fn the_master_meter_runs_from_minus_60_to_plus_6_db() {
        assert_eq!(meter_frac(0.0), 0.0);
        assert!((meter_frac(1.0) - 60.0 / 66.0).abs() < 1e-5);
        assert_eq!(meter_frac(4.0), 1.0);
        assert!((meter_frac(0.1) - 40.0 / 66.0).abs() < 1e-5);
    }

    #[test]
    fn the_glow_falls_off_from_its_centre_and_the_wave_moves_out() {
        assert_eq!(glow_at(0.0, None), 1.0);
        let half = glow_at(25.0, None);
        assert!(half > 0.4 && half < 0.6, "{half}");
        assert!(glow_at(75.0, None) < 0.05);
        // the front 40 pt out: brighter there than at the centre
        assert!(glow_at(40.0, Some(40.0)) > glow_at(0.0, Some(40.0)) * 1.3);
        assert_eq!(glow_at(40.0, Some(40.0)), 1.0);
    }

    #[test]
    fn a_click_seen_only_at_release_still_plays_and_grow_is_per_capsule() {
        let at = pos2(10.0, 10.0);
        // press and release in one frame: a press that starts and ends now
        let p = press_step(None, at, false, true, 2.0).unwrap();
        assert_eq!((p.down, p.up), (2.0, Some(2.0)));
        // held over frames: the start kept, then let go
        let h = press_step(None, at, true, false, 1.0);
        assert_eq!(press_step(h, at, true, false, 1.1), h);
        let u = press_step(h, at, false, true, 1.2).unwrap();
        assert_eq!((u.down, u.up), (1.0, Some(1.2)));
        // the same click's frame again does not restart it; another button's idle frame leaves it
        assert_eq!(press_step(Some(u), at, false, true, 1.21), Some(u));
        assert_eq!(press_step(Some(u), pos2(50.0, 10.0), false, false, 1.21), Some(u));
        // settled at 2x: 2 px across, 1 px down; the peak 3 px / 1.5 px; at 1x at least a pixel
        assert_eq!(press_grow(80.0, 1.0, 0.5), vec2(1.0, 0.3));
        assert_eq!(press_grow(244.0, 1.0, 1.0), vec2(1.0, 1.0));
        assert_eq!(press_grow(80.0, 0.0, 0.5), vec2(0.0, 0.0));
    }

    #[test]
    fn the_rim_is_lit_along_top_and_bottom_only_and_the_fill_eases_in() {
        // straight top / bottom: all of it; the tip of an end: none; 40° round: about a fifth
        assert_eq!(rim_share(vec2(0.0, -1.0)), 1.0);
        assert_eq!(rim_share(vec2(1.0, 0.0)), 0.0);
        let s = rim_share(vec2(40f32.to_radians().cos(), 40f32.to_radians().sin()));
        assert!(s > 0.1 && s < 0.25, "{s}");
        // #4D just inside the rim, #48 at 2 pt, #43 by 6 pt (Logic's stills at 2x)
        assert_eq!(fill_shade(1.0).round(), 77.0);
        assert!((fill_shade(2.0) - 72.0).abs() < 1.5);
        assert!(fill_shade(6.0) < 68.0);
    }
}
