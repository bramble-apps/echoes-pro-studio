//! Smart Controls panels, as Logic's: each layout is a themed panel (its material: coloured
//! lacquer, brushed aluminium, amp tolex, wood, powder coat) with framed, titled sections and
//! hardware-like controls (big ridged knobs with tick marks, small and chrome-capped knobs,
//! bat toggles with LEDs, buttons, XY pads with a glowing dot, faders, drawbars), labels in
//! engraved capitals. The hardware is our own renders (scart.rs); the layouts follow Logic's
//! measured panels (the two-section effect panel: ChromaVerb red / Space Designer blue; the
//! silver synthesizer plate with two XY pads) and, for the families without a capture, the
//! nearest of those (see `family`).
//!
//! The engine is pure: `build` turns a layout name and its screen controls into a `Panel` in
//! design points; `draw` scales it into the pane, paints it and runs the controls (drag,
//! Option-click = default, double-click = type a value, Command-click, the wheel, help tags:
//! scknob::interact), returning the moves for smartcontrols.rs to map.

use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::scart;
use crate::smartcontrols::Kind;

// (Keys / Organ / Drums / Orchestral / Guitar: Studio's own looks, unused until the Mac's
// captures of Logic's layouts replace them)
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Audio / master / send effects: one or two framed sections titled with the plug-in.
    Effects,
    /// The silver plate with knobs either side of two XY pads.
    Synth,
    Keys,
    /// Keyboard with drawbars (organ patches).
    Organ,
    Drums,
    Orchestral,
    Guitar,
    Basic,
    Faders,
    /// A Logic 13 layout drawn from its measured description (sclayouts.rs), or the measured
    /// Generic Black panel for the layouts not built yet.
    Logic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Lacquer,
    Aluminium,
    Tolex,
    Wood,
    Matte,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnobArt {
    Big,
    Small,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub material: Material,
    /// The panel's colour at its top and bottom.
    pub top: Color32,
    pub bottom: Color32,
    /// Labels, titles, ticks, frames.
    pub ink: Color32,
    pub knob: KnobArt,
    pub led: &'static str,
    /// A plate centred on a dark surround (else the material fills the pane).
    pub plate: bool,
    /// Wooden end cheeks at the plate's sides (keyboards).
    pub cheeks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Knob,
    /// A bat toggle with its LED above.
    Toggle,
    /// A push button with its LED.
    Button,
    /// An XY pad: this control is X, `y` is Y.
    XyPad { y: usize },
    Fader,
    /// A drawbar: its tab colour (0 brown, 1 white, 2 black).
    Drawbar(u8),
}

/// A control on the panel (design points): its centre and size (knob radius, half the pad's
/// side, half a fader's travel), and its label's centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub control: usize,
    pub widget: Widget,
    pub c: Pos2,
    pub r: f32,
    pub label: Pos2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: String,
    pub frame: Rect,
    pub framed: bool,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub family: Family,
    pub theme: Theme,
    /// The design size (points), scaled to fit the pane.
    pub size: Vec2,
    pub sections: Vec<Section>,
    /// Section titles and labels' size (design points).
    pub title_size: f32,
    pub label_size: f32,
    /// The measured layout (Family::Logic).
    pub desc: Option<&'static crate::sclayouts::Desc>,
}

/// What the engine knows of a screen control: knob or button, its label, the plug-in it maps
/// (the section it belongs in).
#[derive(Clone, Debug)]
pub struct Slot {
    pub kind: Kind,
    pub label: String,
    pub group: Option<String>,
    /// The group is an effect plug-in (its section is titled with it on the lacquer panels).
    pub effect: bool,
}

/// The panel family of a Smart Controls layout.
pub fn family(layout: &str, slots: &[Slot]) -> Family {
    // Only the panels Logic is known to draw (its captures) get their own look: the effect
    // panels and the silver XY-pad plate. Every other layout uses the one neutral panel until
    // the Mac's captures of Logic's layouts arrive (the Keys / Organ / Drums / Orchestral /
    // Guitar looks stay in the engine, unused: they were Studio's guesses).
    let _ = slots;
    if crate::sclayouts::find(layout).is_some() {
        return Family::Logic;
    }
    match crate::smartcontrols::layout_kind(layout) {
        "Audio Effects" | "Master Effects" if layout == "Audio Effects" || layout == "Master Effects" => Family::Effects,
        // (the silver XY-pad plate is Logic's, but which of its layouts draws it isn't known
        // yet: only the engine's own "Synthesizer" kind uses it)
        "Synthesizer" if layout == "Synthesizer" => Family::Synth,
        "Faders" if layout == "Faders" => Family::Faders,
        _ => Family::Logic,
    }
}

fn is_drawbar(label: &str) -> bool {
    let l = label.to_lowercase();
    l.contains("drawbar") || l.ends_with('\'') || l.contains("’")
}

/// The colour of an effect's panel (top, bottom): by its kind, as Logic colours its effect
/// panels (ChromaVerb red and Space Designer blue measured; the others by kind, unverified).
pub fn effect_colors(plugin: &str) -> (Color32, Color32) {
    let n = lg_fx::logic_name(plugin).to_lowercase();
    let c = |a: (u8, u8, u8), b: (u8, u8, u8)| (Color32::from_rgb(a.0, a.1, a.2), Color32::from_rgb(b.0, b.1, b.2));
    if n.contains("space designer") {
        c((58, 101, 143), (34, 58, 86))
    } else if n.contains("chromaverb") {
        c((186, 55, 65), (131, 26, 43))
    } else {
        // (no capture of Logic's panel for this plug-in: the neutral panel)
        NEUTRAL
    }
}

/// The one neutral panel for layouts without a Logic capture: calm graphite.
const NEUTRAL: (Color32, Color32) = (Color32::from_rgb(58, 60, 64), Color32::from_rgb(34, 35, 38));

pub fn theme(f: Family, plugin: Option<&str>) -> Theme {
    let rgb = |r, g, b| Color32::from_rgb(r, g, b);
    let base = Theme { material: Material::Lacquer, top: rgb(70, 92, 128), bottom: rgb(40, 54, 80), ink: rgb(246, 232, 234), knob: KnobArt::Big, led: "amber", plate: false, cheeks: false };
    match f {
        Family::Effects => {
            let (top, bottom) = effect_colors(plugin.unwrap_or(""));
            Theme { top, bottom, ..base }
        }
        Family::Synth => Theme { material: Material::Aluminium, top: rgb(212, 212, 212), bottom: rgb(200, 200, 200), ink: rgb(40, 40, 42), knob: KnobArt::Small, led: "blue", plate: true, ..base },
        // (a Rhodes-style front: black vinyl, chrome trim, cream silk-screen; the user's brief)
        Family::Keys => Theme { material: Material::Tolex, top: rgb(34, 33, 33), bottom: rgb(22, 21, 21), ink: rgb(226, 214, 186), knob: KnobArt::Small, led: "red", plate: false, cheeks: true, ..base },
        Family::Organ => Theme { material: Material::Tolex, top: rgb(40, 30, 26), bottom: rgb(26, 19, 16), ink: rgb(226, 214, 186), knob: KnobArt::Small, led: "red", plate: false, cheeks: true, ..base },
        Family::Drums => Theme { material: Material::Matte, top: rgb(64, 66, 70), bottom: rgb(38, 40, 44), ink: rgb(232, 234, 238), knob: KnobArt::Big, led: "green", ..base },
        Family::Orchestral => Theme { material: Material::Wood, top: rgb(122, 74, 42), bottom: rgb(78, 44, 24), ink: rgb(246, 232, 206), knob: KnobArt::Big, led: "amber", ..base },
        Family::Guitar => Theme { material: Material::Tolex, top: rgb(38, 36, 34), bottom: rgb(22, 21, 20), ink: rgb(226, 214, 186), knob: KnobArt::Small, led: "red", ..base },
        Family::Basic => Theme { material: Material::Matte, top: rgb(58, 60, 64), bottom: rgb(34, 35, 38), ink: rgb(230, 232, 236), ..base },
        Family::Faders => Theme { material: Material::Matte, top: rgb(46, 47, 50), bottom: rgb(28, 29, 31), ink: rgb(222, 224, 228), knob: KnobArt::Small, ..base },
        // (Generic Black, measured: its gold ink; the panel is painted by gb_surface)
        Family::Logic => Theme { material: Material::Matte, top: rgb(30, 30, 30), bottom: rgb(21, 21, 21), ink: GB_INK, knob: KnobArt::Big, ..base },
    }
}

// ---------------------------------------------------------------------------------------------
// layouts

/// The controls of `kind` in order (indices into the slots).
fn of_kind(slots: &[Slot], kind: Kind) -> Vec<usize> {
    slots.iter().enumerate().filter(|(_, s)| s.kind == kind).map(|(i, _)| i).collect()
}

/// One effect section (Logic's measured ChromaVerb panel: a 538 × 341 frame, three columns 179
/// apart, rows 170 apart, knobs r 52 with their labels 77 above, the bottom-left cell a toggle
/// with its LED when the section has a button). `x0`: the frame's left.
fn effect_section(title: String, x0: f32, knobs: &[usize], button: Option<usize>) -> Section {
    let frame = Rect::from_min_size(pos2(x0, 62.0), vec2(538.0, 341.0));
    let cols = [x0 + 91.0, x0 + 269.0, x0 + 448.0];
    let (row_c, row_l) = ([160.0, 329.0], [83.0, 252.0]);
    let mut items = Vec::new();
    let mut k = knobs.iter();
    for (cell, (cx, ry)) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)].into_iter().enumerate() {
        let c = pos2(cols[cx], row_c[ry]);
        if cell == 3
            && let Some(b) = button
        {
            items.push(Item { control: b, widget: Widget::Toggle, c, r: 34.0, label: pos2(c.x, row_l[ry]) });
            continue;
        }
        if let Some(&i) = k.next() {
            items.push(Item { control: i, widget: Widget::Knob, c, r: 52.0, label: pos2(c.x, row_l[ry]) });
        }
    }
    Section { title, frame, framed: true, items }
}

fn effects(slots: &[Slot], fallback: &str) -> (Vec2, Vec<Section>) {
    let knobs = of_kind(slots, Kind::Knob);
    let buttons = of_kind(slots, Kind::Button);
    let mut groups: Vec<String> = Vec::new();
    for s in slots {
        if let Some(g) = &s.group
            && !groups.contains(g)
        {
            groups.push(g.clone());
        }
    }
    let title = |g: Option<&String>| g.map_or(fallback.to_uppercase(), |g| g.to_uppercase());
    let mut lists: [(Vec<usize>, Vec<usize>); 2] = Default::default();
    if groups.len() >= 2 {
        // a section per plug-in; the rest where there's room
        for (n, g) in groups.iter().take(2).enumerate() {
            lists[n].0 = knobs.iter().copied().filter(|i| slots[*i].group.as_ref() == Some(g)).collect();
            lists[n].1 = buttons.iter().copied().filter(|i| slots[*i].group.as_ref() == Some(g)).collect();
        }
        let rest: Vec<usize> = knobs.iter().chain(&buttons).copied().filter(|i| !lists.iter().any(|l| l.0.contains(i) || l.1.contains(i))).collect();
        for i in rest {
            let n = if lists[0].0.len() + lists[0].1.len() <= lists[1].0.len() + lists[1].1.len() { 0 } else { 1 };
            if slots[i].kind == Kind::Knob { lists[n].0.push(i) } else { lists[n].1.push(i) }
        }
    } else {
        let half = if knobs.len() > 6 || buttons.len() > 1 { knobs.len().div_ceil(2) } else { knobs.len() };
        lists[0] = (knobs[..half].to_vec(), buttons.iter().take(1).copied().collect());
        lists[1] = (knobs[half..].to_vec(), buttons.iter().skip(1).copied().collect());
    }
    let two = !lists[1].0.is_empty() || !lists[1].1.is_empty();
    let t0 = title(groups.first());
    let t1 = if groups.len() >= 2 { title(groups.get(1)) } else { t0.clone() };
    let mut out = Vec::new();
    if two {
        out.push(effect_section(t0, 97.0, &lists[0].0, lists[0].1.first().copied()));
        out.push(effect_section(t1, 668.0, &lists[1].0, lists[1].1.first().copied()));
    } else {
        out.push(effect_section(t0, 384.0, &lists[0].0, lists[0].1.first().copied()));
    }
    (vec2(1306.0, 426.0), out)
}

/// Logic's silver synthesizer plate (measured, 545 × 152): three columns of small knobs, two XY
/// pads (91 square), the rest at the right.
fn synth(slots: &[Slot]) -> (Vec2, Vec<Section>) {
    let knobs = of_kind(slots, Kind::Knob);
    let mut items = Vec::new();
    let (row_c, row_l) = ([49.0, 112.0], [24.0, 86.0]);
    let mut k = knobs.iter().copied();
    for (cx, ry) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)] {
        if let Some(i) = k.next() {
            let c = pos2([29.0, 77.0, 126.0][cx], row_c[ry]);
            items.push(Item { control: i, widget: Widget::Knob, c, r: 16.0, label: pos2(c.x, row_l[ry]) });
        }
    }
    for x0 in [164.0, 263.0] {
        if let Some(xi) = k.next() {
            let y = k.next().unwrap_or(xi);
            let c = pos2(x0 + 45.5, 78.5);
            items.push(Item { control: xi, widget: Widget::XyPad { y }, c, r: 45.5, label: pos2(c.x, 130.0) });
        }
    }
    let rest: Vec<usize> = k.collect();
    let cols: &[f32] = if rest.len() <= 2 { &[408.0] } else { &[384.0, 433.0] };
    for (n, i) in rest.into_iter().take(2 * cols.len()).enumerate() {
        let c = pos2(cols[n / 2], row_c[n % 2]);
        items.push(Item { control: i, widget: Widget::Knob, c, r: 16.0, label: pos2(c.x, row_l[n % 2]) });
    }
    let frame = Rect::from_min_size(Pos2::ZERO, vec2(460.0, 152.0));
    (vec2(460.0, 152.0), vec![Section { title: String::new(), frame, framed: false, items }])
}

/// A framed grid section: `cols` × `rows` cells in `frame`, knobs of radius `r` (the label above
/// each), buttons / toggles in the cells after the knobs, or in their own column at the right.
fn grid(title: &str, frame: Rect, cols: usize, rows: usize, controls: &[(usize, Widget)], r: f32) -> Section {
    let (cw, ch) = (frame.width() / cols as f32, frame.height() / rows as f32);
    let items = controls.iter().take(cols * rows).enumerate().map(|(n, &(i, w))| {
        let cell = Rect::from_min_size(frame.min + vec2((n % cols) as f32 * cw, (n / cols) as f32 * ch), vec2(cw, ch));
        let c = pos2(cell.center().x, cell.min.y + 0.58 * ch);
        match w {
            Widget::Toggle | Widget::Button => {
                // (the switch, its LED above, the label above that)
                let rr = (r * 0.66).min(ch * 0.17);
                let c = pos2(cell.center().x, cell.min.y + 0.66 * ch);
                Item { control: i, widget: w, c, r: rr, label: pos2(c.x, c.y - rr * 2.75) }
            }
            _ => Item { control: i, widget: w, c, r, label: pos2(c.x, c.y - r * 1.48) },
        }
    }).collect();
    Section { title: title.to_uppercase(), frame, framed: true, items }
}

/// The panel for a layout and its screen controls.
pub fn build(layout: &str, slots: &[Slot]) -> Panel {
    let f = family(layout, slots);
    let first_group = slots.iter().find_map(|s| s.group.clone());
    let theme = theme(f, first_group.as_deref());
    let knobs: Vec<(usize, Widget)> = of_kind(slots, Kind::Knob).into_iter().map(|i| (i, Widget::Knob)).collect();
    let toggles: Vec<(usize, Widget)> = of_kind(slots, Kind::Button).into_iter().map(|i| (i, Widget::Toggle)).collect();
    let title = first_group.clone().unwrap_or_else(|| layout.to_string());
    let mut desc = None;
    let (size, sections, ts, ls) = match f {
        Family::Logic => {
            // the measured layout: a section per frame, control n in slot n (in the frame that
            // holds it); controls past the layout's slots aren't shown
            let d = crate::sclayouts::for_layout(layout, slots.len());
            desc = Some(d);
            // (a layout without frames: one unframed section holds its controls)
            let fr_list: Vec<[f32; 4]> = if d.frames.is_empty() { vec![[0.0, 0.0, crate::sclayouts::SIZE.0, crate::sclayouts::SIZE.1]] } else { d.frames.to_vec() };
            let mut v: Vec<Section> = fr_list.iter().map(|fr| Section { title: String::new(), frame: Rect::from_min_max(pos2(fr[0], fr[1]), pos2(fr[2], fr[3])), framed: !d.frames.is_empty(), items: Vec::new() }).collect();
            for (ci, (sl, slot)) in d.slots.iter().zip(slots).enumerate() {
                let widget = if slot.kind == Kind::Button { Widget::Toggle } else { Widget::Knob };
                let r0 = match d.look {
                    crate::sclayouts::Look::ElectricPiano => EP_SKIRT_R,
                    crate::sclayouts::Look::GenericWood => GW_R,
                    crate::sclayouts::Look::GenericBlack => GB_CAP_R,
                    crate::sclayouts::Look::Red | crate::sclayouts::Look::Blue => LQ_R,
                    crate::sclayouts::Look::ModernBlack => MB_R,
                    crate::sclayouts::Look::ModernSynth | crate::sclayouts::Look::ModernBlackSmall => MS_R,
                    crate::sclayouts::Look::VintageB3 => B3_R,
                    crate::sclayouts::Look::VintageClav => CLAV_R,
                    crate::sclayouts::Look::AcousticDrums => GB_CAP_R,
                    crate::sclayouts::Look::ElectronicDrums => ED_R,
                    crate::sclayouts::Look::VintageDark => MEL_R,
                    crate::sclayouts::Look::ModernSynthTab => MST_R,
                    crate::sclayouts::Look::Skin(_) => crate::sclayouts::skin(d.look).map_or(GB_CAP_R, |k| skin_knob_r(k.knob)),
                };
                let it = Item { control: ci, widget, c: pos2(sl.x, sl.y), r: r0 * sl.k, label: pos2(sl.x, sl.label_y) };
                let n = fr_list.iter().position(|fr| sl.x > fr[0] && sl.x < fr[2] && sl.y > fr[1] && sl.y < fr[3]).unwrap_or(0);
                if let Some(sec) = v.get_mut(n) {
                    sec.items.push(it);
                }
            }
            let lacquer = matches!(d.look, crate::sclayouts::Look::Red | crate::sclayouts::Look::Blue);
            if lacquer {
                // each section titled with the effect plug-in its first control maps
                for sec in v.iter_mut() {
                    if let Some(sl) = sec.items.first().and_then(|it| slots.get(it.control))
                        && sl.effect
                    {
                        sec.title = sl.group.clone().unwrap_or_default().to_uppercase();
                    }
                }
            }
            // Modern Black: the plug-in's name once, centred above the panel (a section without
            // a frame holds it: drawn at its top)
            if matches!(d.look, crate::sclayouts::Look::ModernBlack | crate::sclayouts::Look::ModernBlackSmall)
                && !d.frames.is_empty()
                && let Some(g) = slots.iter().find_map(|sl| sl.group.clone())
            {
                v.push(Section { title: g.to_uppercase(), frame: Rect::from_min_max(pos2(0.0, 35.75), pos2(crate::sclayouts::SIZE.0, 35.75)), framed: false, items: Vec::new() });
            }
            let ls = match d.look {
                crate::sclayouts::Look::ElectricPiano => EP_LABEL,
                crate::sclayouts::Look::VintageB3 => B3_LABEL,
                crate::sclayouts::Look::VintageClav => CLAV_LABEL,
                crate::sclayouts::Look::AcousticDrums | crate::sclayouts::Look::ElectronicDrums | crate::sclayouts::Look::ModernSynthTab => SANS_LABEL,
                crate::sclayouts::Look::VintageDark => MEL_LABEL,
                crate::sclayouts::Look::ModernBlack | crate::sclayouts::Look::ModernSynth | crate::sclayouts::Look::ModernBlackSmall => MD_LABEL,
                _ if lacquer => LQ_LABEL,
                crate::sclayouts::Look::Skin(_) => crate::sclayouts::skin(d.look).map_or(GB_LABEL, |k| skin_label_size(k.face)),
                _ => GB_LABEL,
            };
            (vec2(crate::sclayouts::SIZE.0, crate::sclayouts::SIZE.1), v, LQ_TITLE, ls)
        }
        Family::Effects => {
            // (Logic's: the titles ~26 and the labels ~16 at the panel's 1306-wide design, regular weight)
            let (s, v) = effects(slots, layout);
            (s, v, 26.0, 16.0)
        }
        Family::Synth => {
            let (s, v) = synth(slots);
            (s, v, 9.0, 7.5)
        }
        Family::Organ => {
            let bars: Vec<(usize, Widget)> = knobs.iter().filter(|k| is_drawbar(&slots[k.0].label)).enumerate().map(|(n, k)| (k.0, Widget::Drawbar(drawbar_color(n)))).collect();
            let rest: Vec<(usize, Widget)> = knobs.iter().filter(|k| !is_drawbar(&slots[k.0].label)).copied().chain(toggles.iter().copied()).collect();
            let size = vec2(1100.0, 330.0);
            let bar_w = 52.0 * bars.len().max(1) as f32;
            let mut db = Section { title: "DRAWBARS".into(), frame: Rect::from_min_size(pos2(70.0, 50.0), vec2(bar_w + 40.0, 250.0)), framed: true, items: Vec::new() };
            for (n, (i, w)) in bars.iter().enumerate() {
                let c = pos2(90.0 + 26.0 + 52.0 * n as f32, 160.0);
                db.items.push(Item { control: *i, widget: *w, c, r: 90.0, label: pos2(c.x, 290.0) });
            }
            let x1 = db.frame.max.x + 30.0;
            let ctl = grid(&title, Rect::from_min_max(pos2(x1, 50.0), pos2(size.x - 70.0, 300.0)), rest.len().div_ceil(2).clamp(1, 4), 2, &rest, 40.0);
            (size, vec![db, ctl], 22.0, 15.0)
        }
        Family::Faders => {
            let n = knobs.len().max(1);
            let size = vec2(60.0 * n as f32 + 80.0, 330.0);
            let items = knobs.iter().enumerate().map(|(k, &(i, _))| {
                let c = pos2(70.0 + 60.0 * k as f32, 160.0);
                Item { control: i, widget: Widget::Fader, c, r: 95.0, label: pos2(c.x, 292.0) }
            }).collect();
            (size, vec![Section { title: String::new(), frame: Rect::from_min_size(pos2(30.0, 30.0), size - vec2(60.0, 60.0)), framed: true, items }], 22.0, 13.0)
        }
        _ => {
            // knob rows in one framed section, the switches in a narrow section at the left
            let (cols, rows) = match (f, knobs.len()) {
                (Family::Basic, n) if n <= 8 => (n.max(1), 1),
                (_, n) => (n.div_ceil(2).max(1), if n > 1 { 2 } else { 1 }),
            };
            let size = vec2(1306.0, 426.0);
            let sw = match toggles.len() { 0 => 0.0, 1 | 2 => 200.0, _ => 300.0 };
            let mut v = Vec::new();
            if !toggles.is_empty() {
                let fr = Rect::from_min_size(pos2(70.0, 62.0), vec2(sw - 30.0, 341.0));
                let cols = if toggles.len() > 2 { 2 } else { 1 };
                v.push(grid("", fr, cols, toggles.len().div_ceil(cols).clamp(1, 3), &toggles, 52.0));
            }
            let fr = Rect::from_min_max(pos2(70.0 + sw, 62.0), pos2(size.x - 70.0, 403.0));
            let r = (fr.width() / cols as f32 * 0.30).min(341.0 / rows as f32 * 0.30).min(52.0);
            v.push(grid(&title, fr, cols, rows, &knobs, r));
            (size, v, 30.0, 19.0)
        }
    };
    let theme = match desc.map(|d| d.look) {
        Some(crate::sclayouts::Look::Red) => Theme { material: Material::Lacquer, top: LQ_RED[0], bottom: LQ_RED[2], ink: Color32::from_rgb(242, 230, 232), knob: KnobArt::Big, led: "amber", plate: false, cheeks: false },
        Some(crate::sclayouts::Look::Blue) => Theme { material: Material::Lacquer, top: LQ_BLUE[0], bottom: LQ_BLUE[2], ink: Color32::from_rgb(228, 234, 242), knob: KnobArt::Big, led: "amber", plate: false, cheeks: false },
        _ => theme,
    };
    Panel { family: f, theme, size, sections, title_size: ts, label_size: ls, desc }
}

// ---- Generic Black (measured from Logic 13's "Generic Black 8" capture, points at the default
// pane height): the gold-capped knob (cap r 20.5, its sprite rendered by render_sc.py), 11 gold
// ticks over ±150° from r 32 to 37, a white dot r 1.9 on the skirt at r 28.2, gold frame lines
// 1 pt with 4 pt corners, script labels (Pinyon Script) 14.5 pt

const GB_CAP_R: f32 = 20.5;
const GB_LABEL: f32 = 14.5;
const GB_INK: Color32 = Color32::from_rgb(222, 194, 120);
const GB_TICK: Color32 = Color32::from_rgb(150, 133, 80);
const GB_FRAME: Color32 = Color32::from_rgb(146, 131, 81);
/// The pane around the panel (#141414, measured).
pub const SURROUND: Color32 = Color32::from_rgb(20, 20, 20);

/// The gloss-black panel: its measured vertical shading (grey levels by height, points) and the
/// lighter sheen above a curve rising from the left (the reflection, +4.5 grey levels).
fn gb_surface(p: &Painter, r: Rect, s: f32) {
    const STOPS: [(f32, u8); 11] = [(0.0, 26), (16.0, 26), (48.0, 25), (64.0, 23), (96.0, 19), (128.0, 15), (152.0, 13), (168.0, 13), (192.0, 16), (216.0, 19), (236.0, 21)];
    let mut mesh = egui::Mesh::default();
    for (k, (y, g)) in STOPS.iter().enumerate() {
        let yy = r.min.y + y * s;
        let c = Color32::from_gray(*g);
        mesh.colored_vertex(pos2(r.min.x, yy), c);
        mesh.colored_vertex(pos2(r.max.x, yy), c);
        if k > 0 {
            let b = (2 * k) as u32;
            mesh.add_triangle(b - 2, b - 1, b + 1);
            mesh.add_triangle(b - 2, b + 1, b);
        }
    }
    p.add(mesh);
    // the sheen's edge (measured: x, y in points)
    const CURVE: [(f32, f32); 12] = [(0.0, 165.0), (30.0, 152.0), (70.0, 136.0), (110.0, 120.0), (140.0, 112.0), (190.0, 96.0), (250.0, 80.0), (310.0, 64.0), (390.0, 48.0), (490.0, 32.0), (640.0, 16.0), (730.0, 9.0)];
    let sheen = Color32::from_white_alpha(5);
    let mut mesh = egui::Mesh::default();
    for (k, (x, y)) in CURVE.iter().enumerate() {
        mesh.colored_vertex(pos2(r.min.x + x * s, r.min.y), sheen);
        mesh.colored_vertex(pos2(r.min.x + x * s, r.min.y + y * s), sheen);
        if k > 0 {
            let b = (2 * k) as u32;
            mesh.add_triangle(b - 2, b - 1, b + 1);
            mesh.add_triangle(b - 2, b + 1, b);
        }
    }
    p.add(mesh);
}

fn gb_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>) {
    let k = r / GB_CAP_R;
    for n in 0..11 {
        let d = dir(knob_angle(n as f32 / 10.0));
        p.line_segment([c + d * 32.0 * k, c + d * 37.0 * k], Stroke::new(k.max(0.8), GB_TICK));
    }
    // (rendered: render_sc.py gold2, the dot on its skirt turning with it; cap r 20.6 = 20.5 drawn)
    scart::knob(p, "gold2", c, k * GB_CAP_R / 20.6, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(110) });
}

/// A panel label in one of the lettering faces (`fam`, falling back to the interface font),
/// smaller down to three quarters to fit `max_w`, centred on `x` with its baseline at `base`,
/// emboldened by a thin outline in its own colour (`bold` points: Logic's faces are heavier).
fn faced_label(p: &Painter, x: f32, base: f32, text: &str, fam: &str, size: f32, tracking: f32, bold: f32, ink: Color32, max_w: f32) {
    let fam = FontFamily::Name(fam.into());
    let fam = if p.ctx().fonts(|f| f.families().contains(&fam)) { fam } else { FontFamily::Proportional };
    let lay = |z: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.append(text, 0.0, egui::TextFormat { font_id: FontId::new(z, fam.clone()), color: ink, extra_letter_spacing: tracking * z / size, ..Default::default() });
        p.layout_job(job)
    };
    let mut z = size;
    let mut g = lay(z);
    while g.size().x > max_w && z > size * 0.75 {
        z -= size * 0.05;
        g = lay(z);
    }
    // (the first glyph's y is the baseline in the galley)
    let bl = g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(g.size().y * 0.75);
    let w = g.size().x - tracking * z / size;
    let tl = pos2(x - w / 2.0, base - bl);
    if bold > 0.0 {
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)] {
            p.galley(tl + vec2(dx, dy) * bold, g.clone(), ink);
        }
    }
    p.galley(tl, g, ink);
}

/// A Generic Black / Wood label: Pinyon Script (the closest free face to Logic's swash script),
/// 14.5 pt, emboldened 0.4 pt; `at` is the measured cap centre (cap height 9.75: baseline 4.9 below).
fn gb_label(p: &Painter, at: Pos2, text: &str, size: f32, ink: Color32, max_w: f32) {
    let k = size / GB_LABEL;
    // (Generic Black's gold script is lighter than Generic Wood's black one: measured stroke weights)
    let bold = if ink.r() < 90 { 0.35 } else { 0.15 };
    faced_label(p, at.x, at.y + 4.9 * k, text, "sc-script", size, 0.0, bold * k, ink, max_w);
}

// ---- Electric Piano (measured from "Electric Piano 8"): ribs every 9.25 pt (a lit edge, a flat,
// a groove, a flat), darker towards the bottom; plates with a 2.5 pt #323232 rim (7 pt corners)
// round brushed silver #cfcfcf; knobs: the sprite (skirt r 34.5), 21 ticks every 15° from r 37
// to 42, a dark pointer wedge on the skirt; labels black capitals 7.6 pt, cap height 5.5, wide

const EP_SKIRT_R: f32 = 34.5;
const EP_LABEL: f32 = 7.35;

fn ep_surface(p: &Painter, r: Rect, s: f32) {
    // one rib period (pt, grey): measured down the panel's left margin
    const RIB: [(f32, f32, u8); 6] = [(0.0, 0.5, 214), (0.5, 1.0, 194), (1.0, 4.5, 180), (4.5, 5.25, 154), (5.25, 8.75, 175), (8.75, 9.25, 203)];
    let mut y0 = 0.0;
    while y0 < 236.0 {
        let dim = 1.0 - 0.15 * (y0 / 236.0);
        for (a, b, g) in RIB {
            let (ya, yb) = (y0 + a, (y0 + b).min(236.0));
            if ya >= 236.0 {
                break;
            }
            let c = Color32::from_gray((g as f32 * dim) as u8);
            p.rect_filled(Rect::from_min_max(pos2(r.min.x, r.min.y + ya * s), pos2(r.max.x, r.min.y + yb * s)), 0.0, c);
        }
        y0 += 9.25;
    }
    // the ribs' fine brushing (sampled: sd 2.1 grey, streaks ~3 pt along)
    scart::grain2(p, r, r.min, s, "brushed");
}

fn ep_plate(p: &Painter, fr: Rect, origin: Pos2, s: f32) {
    p.rect_filled(fr, 7.0 * s, Color32::from_gray(50));
    let inner = fr.shrink(2.5 * s);
    let mut m = egui::Mesh::default();
    let (top, bot) = (Color32::from_gray(209), Color32::from_gray(200));
    m.colored_vertex(inner.left_top(), top);
    m.colored_vertex(inner.right_top(), top);
    m.colored_vertex(inner.right_bottom(), bot);
    m.colored_vertex(inner.left_bottom(), bot);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.rect_filled(inner, 4.5 * s, top);
    p.add(m);
    scart::grain2(p, inner, origin, s, "brushed");
}

fn ep_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>) {
    let k = r / EP_SKIRT_R;
    for n in 0..21 {
        let d = dir(knob_angle(n as f32 / 20.0));
        p.line_segment([c + d * 37.0 * k, c + d * 42.0 * k], Stroke::new((0.9 * k).max(0.7), Color32::from_gray(95)));
    }
    // (rendered: render_sc.py ep2, its pointer wedge turning with it)
    scart::knob(p, "ep2", c, k, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(150) });
}

/// An Electric Piano label: Michroma capitals (the closest free face to Logic's extended bold),
/// 7.35 pt, tracked 0.15, emboldened 0.45 pt; `at` is the cap centre (cap height 5.5).
fn ep_label(p: &Painter, at: Pos2, text: &str, size: f32, ink: Color32, max_w: f32) {
    let k = size / EP_LABEL;
    faced_label(p, at.x, at.y + 2.75 * k, &text.to_uppercase(), "sc-wide", size, 0.15 * k, 0.45 * k, ink, max_w);
}

// ---- Vintage B3 Organ (measured from its capture, points): wooden rails along the top (to y 10,
// a dark lip to 13) and the bottom (from 200.5, a lit edge), wider at the ends with rounded inner
// corners (to y 21 at x < 35 / > 695), the cabinet black (20), a raised plate (its face 29 at the top
// to 18 at the bottom, a lit top edge 45, a dark foot and shadow to 199), black bakelite knobs r 23
// (render_sc.py b3k2) with 11 grey ticks, labels gold Marcellus SC capitals (cap height 6, ink
// (128, 108, 64))

const B3_R: f32 = 23.0;
const B3_LABEL: f32 = 8.6;
const B3_INK: Color32 = Color32::from_rgb(128, 108, 64);

fn b3_surface(p: &Painter, r: Rect, s: f32) {
    p.rect_filled(r, 0.0, Color32::from_gray(20));
    let wood = |q: Rect, top: Color32, bot: Color32| {
        gradient(p, q, top, bot);
        scart::grain2(p, q, r.min, s, "wood");
    };
    let y = |v: f32| r.min.y + v * s;
    let x = |v: f32| r.min.x + v * s;
    // the cabinet's shade under the top rail (10 -> 13)
    gradient(p, Rect::from_min_max(pos2(r.min.x, y(9.5)), pos2(r.max.x, y(13.0))), Color32::from_rgb(70, 40, 22), Color32::from_gray(18));
    wood(Rect::from_min_max(r.min, pos2(r.max.x, y(10.0))), Color32::from_rgb(126, 64, 34), Color32::from_rgb(118, 59, 31));
    // the rail's ends come down to 21 with a rounded inner corner (r 10)
    for (x0, x1, cx) in [(0.0, 35.0, 35.0), (695.0, 730.0, 695.0)] {
        let q = Rect::from_min_max(pos2(x(x0), y(9.0)), pos2(x(x1), y(21.5)));
        wood(q, Color32::from_rgb(120, 60, 32), Color32::from_rgb(112, 56, 30));
        // (the fillet: wood in the corner square, the cabinet's black disc cut out of it)
        let (sx0, sx1, ccx) = if cx < 365.0 { (cx, cx + 10.0, cx + 10.0) } else { (cx - 10.0, cx, cx - 10.0) };
        wood(Rect::from_min_max(pos2(x(sx0), y(9.0)), pos2(x(sx1), y(21.5))), Color32::from_rgb(120, 60, 32), Color32::from_rgb(112, 56, 30));
        p.circle_filled(pos2(x(ccx), y(21.5)), 10.0 * s, Color32::from_gray(19));
    }
    let bot = Rect::from_min_max(pos2(r.min.x, y(200.5)), r.max);
    wood(bot, Color32::from_rgb(134, 74, 39), Color32::from_rgb(124, 63, 33));
    p.line_segment([pos2(r.min.x, y(201.0)), pos2(r.max.x, y(201.0))], Stroke::new(1.0 * s, Color32::from_rgb(160, 112, 78)));
    p.line_segment([pos2(r.min.x, y(200.5)), pos2(r.max.x, y(200.5))], Stroke::new(0.5 * s, Color32::from_rgb(70, 52, 40)));
}

fn b3_plate(p: &Painter, fr: Rect, s: f32) {
    // the shadow under it (192 -> 199) and its dark foot, then the face
    gradient(p, Rect::from_min_max(pos2(fr.min.x, fr.max.y), pos2(fr.max.x, fr.max.y + 7.0 * s)), Color32::from_gray(8), Color32::from_gray(19));
    p.rect_filled(fr.expand(0.5 * s), 1.5 * s, Color32::from_gray(10));
    gradient(p, fr.shrink(1.0 * s), Color32::from_gray(30), Color32::from_gray(18));
    p.line_segment([pos2(fr.min.x + 1.0 * s, fr.min.y + 0.75 * s), pos2(fr.max.x - 1.0 * s, fr.min.y + 0.75 * s)], Stroke::new(1.0 * s, Color32::from_gray(45)));
    p.line_segment([pos2(fr.min.x + 0.75 * s, fr.min.y + 1.0 * s), pos2(fr.min.x + 0.75 * s, fr.max.y - 1.0 * s)], Stroke::new(0.75 * s, Color32::from_gray(26)));
}

fn b3_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>) {
    let k = r / B3_R;
    for n in 0..11 {
        let d = dir(knob_angle(n as f32 / 10.0));
        p.line_segment([c + d * 25.5 * k, c + d * 29.0 * k], Stroke::new((0.9 * k).max(0.7), Color32::from_gray(78)));
    }
    // (rendered: render_sc.py b3k2, its pointer turning with it)
    scart::knob(p, "b3k2", c, k, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(140) });
}

/// A Vintage B3 label: Marcellus SC capitals (the closest bundled face to Logic's engraved
/// Optima-like capitals), 8.6 pt; `at` is the cap centre (cap height 6).
/// A label wider than its slot even at 85 % goes on two lines (split at the space nearest the
/// middle), the pair centred on the same cap centre.
fn b3_label(p: &Painter, at: Pos2, text: &str, size: f32, ink: Color32, max_w: f32) {
    let k = size / B3_LABEL;
    let up = text.to_uppercase();
    let w = p.layout_no_wrap(up.clone(), FontId::new(size * 0.85, FontFamily::Name("sc-caps".into())), ink).size().x + up.chars().count() as f32 * 0.17 * k;
    match b3_split(&up) {
        Some((a, b)) if w > max_w => {
            faced_label(p, at.x, at.y - 3.5 * k, a, "sc-caps", size * 0.9, 0.18 * k, 0.15 * k, ink, max_w);
            faced_label(p, at.x, at.y + 5.5 * k, b, "sc-caps", size * 0.9, 0.18 * k, 0.15 * k, ink, max_w);
        }
        _ => faced_label(p, at.x, at.y + 3.0 * k, &up, "sc-caps", size, 0.2 * k, 0.15 * k, ink, max_w),
    }
}

/// The two lines of a long B3 label: split at the space nearest the middle.
fn b3_split(t: &str) -> Option<(&str, &str)> {
    let mid = t.len() / 2;
    let i = t.match_indices(' ').map(|(i, _)| i).min_by_key(|i| i.abs_diff(mid))?;
    Some((&t[..i], &t[i + 1..]))
}

/// B3 switches sit this far below their knob slot's centre (guessed: no capture shows one).
const B3_TOG_DY: f32 = 12.0;

// ---- Generic Wood (measured from "Generic Wood 8"): wood (150, 92, 66) lighter in the middle
// (155, 96, 69) than at the sides (136, 80, 57), a little darker downwards, horizontal grain;
// charcoal knobs r 25.5 (49, 47, 47) with their own grain and a lighter pointer streak, a dark
// rim and a soft shadow; 11 dark ticks r 32.5-38.5; black script labels

const GW_R: f32 = 25.5;

fn gw_surface(p: &Painter, r: Rect, s: f32) {
    const COLS: [(f32, [u8; 3]); 6] = [(0.0, [136, 80, 57]), (80.0, [145, 87, 62]), (200.0, [154, 95, 68]), (450.0, [154, 95, 68]), (620.0, [146, 88, 63]), (730.0, [134, 79, 57])];
    let mut mesh = egui::Mesh::default();
    for (k, (x, c)) in COLS.iter().enumerate() {
        let (top, bot) = (Color32::from_rgb(c[0], c[1], c[2]), Color32::from_rgb((c[0] as f32 * 0.965) as u8, (c[1] as f32 * 0.94) as u8, (c[2] as f32 * 0.94) as u8));
        mesh.colored_vertex(pos2(r.min.x + x * s, r.min.y), top);
        mesh.colored_vertex(pos2(r.min.x + x * s, r.max.y), bot);
        if k > 0 {
            let b = (2 * k) as u32;
            mesh.add_triangle(b - 2, b - 1, b + 1);
            mesh.add_triangle(b - 2, b + 1, b);
        }
    }
    p.add(mesh);
    scart::grain2(p, r, r.min, s, "wood");
}

fn gw_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>) {
    let k = r / GW_R;
    for n in 0..11 {
        let d = dir(knob_angle(n as f32 / 10.0));
        p.line_segment([c + d * 32.5 * k, c + d * 38.5 * k], Stroke::new(k.max(0.8), Color32::from_rgb(52, 30, 20)));
    }
    // (rendered: render_sc.py wood2, turned lacquered wood with its grain and pointer inlay)
    scart::knob(p, "wood2", c, k, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(140) });
}

// ---- Red / blue lacquer (measured from "Aux Channel" / "General Audio 8"): three-stop vertical
// colour, white 1 pt frames (≈60 % white) with 4 pt corners, the big black knob r 28.75 with its
// ticks, labels 10 pt monospaced capitals, titles 14.5 pt centred 14.75 above the frame

const LQ_R: f32 = 28.75;
const LQ_LABEL: f32 = 10.0;
const LQ_TITLE: f32 = 14.5;
const LQ_RED: [Color32; 3] = [Color32::from_rgb(173, 65, 69), Color32::from_rgb(144, 49, 56), Color32::from_rgb(121, 36, 46)];
const LQ_BLUE: [Color32; 3] = [Color32::from_rgb(75, 109, 149), Color32::from_rgb(52, 78, 109), Color32::from_rgb(38, 58, 83)];

fn lq_surface(p: &Painter, r: Rect, s: f32, c: [Color32; 3]) {
    let mid = r.center().y;
    gradient(p, Rect::from_min_max(r.min, pos2(r.max.x, mid)), c[0], c[1]);
    gradient(p, Rect::from_min_max(pos2(r.min.x, mid), r.max), c[1], c[2]);
    scart::grain2(p, r, r.min, s, "lacquer");
}

// ---- Modern Black / Modern Synth (measured from the Automatic captures of Steinway Grand Piano
// and Animated Sparks / Echo Chords): flat dark grey shading, grey sans capitals (Sfera, our SF
// Pro match) 9.7 pt, Modern Black's title 12.5 pt 12.25 above its frames, frames 1 pt grey

const MB_R: f32 = 20.0;
const MS_R: f32 = 13.5;
const MD_LABEL: f32 = 9.7;

// ---- the 2026-11-25 looks (measured from mac-sc/layouts: Vintage Clav, Acoustic Drums, Electronic
// Drums 10 / 12, Vintage Synth 6, Mellotron, Modern Synth 2 Tab); knobs rendered by render_sc.py
// (clav2, ed2, mel2, mst2; Acoustic Drums uses Generic Black's gold2, which its capture shows)

const CLAV_R: f32 = 28.8;
const CLAV_LABEL: f32 = 9.0;
const ED_R: f32 = 25.6;
const MEL_R: f32 = 26.4;
const MEL_LABEL: f32 = 7.5;
const MST_R: f32 = 25.0;
const SANS_LABEL: f32 = 8.0;

fn v5_surface(p: &Painter, r: Rect, s: f32, l: crate::sclayouts::Look) {
    use crate::sclayouts::Look as Lk;
    let y = |v: f32| r.min.y + v * s;
    let x = |v: f32| r.min.x + v * s;
    let band = |y0: f32, y1: f32, a: Color32, b: Color32| gradient(p, Rect::from_min_max(pos2(r.min.x, y(y0)), pos2(r.max.x, y(y1))), a, b);
    match l {
        Lk::VintageClav => {
            // (sampled: (202, 146, 96) at the top, (195, 134, 90) mid, (171, 100, 65) at the foot)
            band(0.0, 118.0, Color32::from_rgb(204, 148, 98), Color32::from_rgb(195, 134, 90));
            band(118.0, 236.0, Color32::from_rgb(195, 134, 90), Color32::from_rgb(171, 100, 65));
            scart::grain2(p, r, r.min, s, "wood");
        }
        Lk::AcousticDrums => {
            // (sampled: (138, 83, 55) top, (108, 61, 39) mid, (58, 33, 21) at the foot)
            band(0.0, 118.0, Color32::from_rgb(138, 83, 55), Color32::from_rgb(110, 64, 42));
            band(118.0, 236.0, Color32::from_rgb(110, 64, 42), Color32::from_rgb(58, 33, 21));
            scart::grain2(p, r, r.min, s, "wood");
        }
        Lk::ElectronicDrums => {
            band(0.0, 118.0, Color32::from_rgb(214, 210, 206), Color32::from_rgb(186, 183, 180));
            band(118.0, 236.0, Color32::from_rgb(186, 183, 180), Color32::from_rgb(143, 140, 136));
        }
        Lk::VintageDark => {
            p.rect_filled(r, 0.0, Color32::from_rgb(47, 46, 47));
            scart::grain2(p, r, r.min, s, "lacquer");
            // the thin wooden rails (0..10.2 and 228..236)
            for (y0, y1) in [(0.0, 10.2), (228.0, 236.0)] {
                let q = Rect::from_min_max(pos2(r.min.x, y(y0)), pos2(r.max.x, y(y1)));
                gradient(p, q, Color32::from_rgb(104, 67, 47), Color32::from_rgb(84, 52, 38));
                scart::grain2(p, q, r.min, s, "wood");
            }
            p.line_segment([pos2(r.min.x, y(10.2)), pos2(r.max.x, y(10.2))], Stroke::new(0.75 * s, Color32::from_gray(20)));
            p.line_segment([pos2(r.min.x, y(228.0)), pos2(r.max.x, y(228.0))], Stroke::new(0.75 * s, Color32::from_gray(20)));
        }
        Lk::ModernSynthTab => {
            band(0.0, 30.0, Color32::from_gray(183), Color32::from_gray(197));
            band(30.0, 236.0, Color32::from_gray(197), Color32::from_gray(202));
            // the Transform Pad (30..577 × 30..224, 4 × 2 cells) and its title (cap centre 18)
            let pad = Rect::from_min_max(pos2(x(30.0), y(30.0)), pos2(x(577.0), y(224.0)));
            p.rect_filled(pad, 5.0 * s, Color32::from_gray(152));
            p.rect_stroke(pad, 5.0 * s, Stroke::new(0.75 * s, Color32::from_gray(132)), egui::StrokeKind::Inside);
            for k in 1..4 {
                let gx = x(30.0 + 547.0 * k as f32 / 4.0);
                p.line_segment([pos2(gx, pad.min.y), pos2(gx, pad.max.y)], Stroke::new(0.75 * s, Color32::from_gray(115)));
            }
            p.line_segment([pos2(pad.min.x, y(127.0)), pos2(pad.max.x, y(127.0))], Stroke::new(0.75 * s, Color32::from_gray(115)));
            faced_label(p, x(303.5), y(21.0), "TRANSFORM PAD", "", SANS_LABEL * s, 0.0, 0.3 * s, Color32::BLACK, f32::INFINITY);
        }
        _ => {}
    }
}

fn v5_frame(p: &Painter, fr: Rect, s: f32, l: crate::sclayouts::Look) {
    use crate::sclayouts::Look as Lk;
    match l {
        Lk::AcousticDrums => {
            p.rect_stroke(fr, 8.0 * s, Stroke::new(2.0 * s, Color32::from_rgb(8, 4, 2)), egui::StrokeKind::Middle);
        }
        Lk::ElectronicDrums => {
            // dark rules down both sides (the outer ones from the bar's top, inner ones below it) and a
            // blue-grey title bar between them (13 .. 29.5)
            let rule = Stroke::new(0.9 * s, Color32::from_gray(96));
            p.line_segment([pos2(fr.min.x, fr.min.y), pos2(fr.min.x, fr.max.y)], rule);
            p.line_segment([pos2(fr.max.x, fr.min.y), pos2(fr.max.x, fr.max.y)], rule);
            let bar = Rect::from_min_max(pos2(fr.min.x + 1.5 * s, fr.min.y), pos2(fr.max.x - 1.5 * s, fr.min.y + 16.5 * s));
            p.rect_filled(bar, 0.0, Color32::from_rgb(77, 90, 111));
        }
        Lk::VintageDark => {
            p.rect_stroke(fr, 0.0, Stroke::new(0.75 * s, Color32::from_gray(150)), egui::StrokeKind::Middle);
        }
        _ => {}
    }
}

fn v5_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>, l: crate::sclayouts::Look) {
    use crate::sclayouts::Look as Lk;
    let tint = if v.is_some() { Color32::WHITE } else { Color32::from_gray(140) };
    let val = v.unwrap_or(0.5);
    match l {
        Lk::VintageClav => {
            let k = r / CLAV_R;
            for n in 0..11 {
                let d = dir(knob_angle(n as f32 / 10.0));
                p.line_segment([c + d * 31.0 * k, c + d * 35.0 * k], Stroke::new(0.9 * k, Color32::from_rgb(40, 24, 14)));
            }
            scart::knob(p, "clav2", c, k, val, tint);
        }
        Lk::AcousticDrums => {
            let k = r / GB_CAP_R;
            // (the capture's ticks: small dark dots at r 37)
            for n in 0..11 {
                p.circle_filled(c + dir(knob_angle(n as f32 / 10.0)) * 37.0 * k, 1.1 * k, Color32::from_rgb(25, 12, 6));
            }
            scart::knob(p, "gold2", c, k * GB_CAP_R / 20.6, val, tint);
        }
        Lk::ElectronicDrums => {
            let k = r / ED_R;
            for n in 0..11 {
                let d = dir(knob_angle(n as f32 / 10.0));
                let end = n == 0 || n == 10;
                p.line_segment([c + d * 28.0 * k, c + d * if end { 34.0 } else { 37.0 } * k], Stroke::new(if end { 2.2 } else { 0.8 } * k, Color32::from_gray(58)));
            }
            scart::knob(p, "ed2", c, k, val, tint);
        }
        Lk::VintageDark => {
            let k = r / MEL_R;
            for n in 0..31 {
                let d = dir(knob_angle(n as f32 / 30.0));
                let big = n % 5 == 0;
                p.line_segment([c + d * 30.5 * k, c + d * if big { 34.0 } else { 32.5 } * k], Stroke::new(0.8 * k, Color32::from_gray(if big { 190 } else { 140 })));
            }
            scart::knob(p, "mel2", c, k, val, tint);
        }
        _ => scart::knob(p, "mst2", c, r / MST_R, val, tint),
    }
}

fn v5_label(p: &Painter, at: Pos2, text: &str, size: f32, l: crate::sclayouts::Look, mapped: bool, max_w: f32) {
    use crate::sclayouts::Look as Lk;
    let up = text.to_uppercase();
    let (ink, bold) = match l {
        Lk::VintageClav => (Color32::from_gray(12), 0.0),
        Lk::VintageDark => (Color32::from_gray(200), 0.0),
        _ => (Color32::BLACK, 0.3 * size / SANS_LABEL),
    };
    let ink = if mapped { ink } else { ink.gamma_multiply(0.5) };
    faced_label(p, at.x, at.y + size * 0.36, &up, "", size, 0.0, bold, ink, max_w);
}

// ---- v6 skins (crate::scskins, measured from the empty-panel captures): the surface by height, side
// shading, grain, frames, printed decorations; knobs and lettering the nearest measured family's

fn skin_knob_r(k: crate::sclayouts::SkinKnob) -> f32 {
    use crate::sclayouts::SkinKnob as K;
    match k {
        K::Gold => GB_CAP_R,
        K::Wood => GW_R,
        K::Ep => EP_SKIRT_R,
        K::Ms => MS_R,
        K::Mel => MEL_R,
        K::Chk => CHK_R,
        K::Cba => CBA_R,
    }
}

fn skin_label_size(f: crate::sclayouts::SkinFace) -> f32 {
    use crate::sclayouts::SkinFace as F;
    match f {
        F::Script => GB_LABEL,
        F::Sans => AMP_LABEL,
        F::Wide => EP_LABEL,
        F::Md => MD_LABEL,
    }
}

/// British Combo's chicken-head knob: body r 22 (measured), numbers 0-10 printed round it at r 31.5.
const CHK_R: f32 = 22.0;
/// Classic Bass Amp's knob: the chrome cap r 19.4 (blue points to r 33).
const CBA_R: f32 = 19.4;
/// The amps' bold sans capitals: cap height 6.5 (rows 52.5-59).
const AMP_LABEL: f32 = 9.0;

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn skin_surface(p: &Painter, r: Rect, s: f32, k: &crate::sclayouts::Skin) {
    if k.knob == crate::sclayouts::SkinKnob::Gold && k.grain.is_empty() {
        // (the gloss-black instrument panels: Generic Black's measured shading and sheen curve, their
        // sampled stops within 2 grey levels of it)
        gb_surface(p, r, s);
        skin_deco(&p.with_clip_rect(r.intersect(p.clip_rect())), r, s, k);
        skin_titles(p, r, s, k);
        return;
    }
    let mut mesh = egui::Mesh::default();
    for (n, (y, c)) in k.stops.iter().enumerate() {
        let yy = r.min.y + y * s;
        mesh.colored_vertex(pos2(r.min.x, yy), rgb(*c));
        mesh.colored_vertex(pos2(r.max.x, yy), rgb(*c));
        if n > 0 {
            let b = (2 * n) as u32;
            mesh.add_triangle(b - 2, b - 1, b + 1);
            mesh.add_triangle(b - 2, b + 1, b);
        }
    }
    p.add(mesh);
    if !k.grain.is_empty() {
        scart::grain2(p, r, r.min, s, k.grain);
    }
    if k.sides > 0.005 {
        // (darker towards both ends: the measured edge / middle ratio)
        let a = (k.sides * 255.0).clamp(0.0, 255.0) as u8;
        let mut m = egui::Mesh::default();
        for (n, (x, al)) in [(0.0, a), (0.5, 0), (1.0, a)].iter().enumerate() {
            let xx = r.min.x + r.width() * x;
            m.colored_vertex(pos2(xx, r.min.y), Color32::from_black_alpha(*al));
            m.colored_vertex(pos2(xx, r.max.y), Color32::from_black_alpha(*al));
            if n > 0 {
                let b = (2 * n) as u32;
                m.add_triangle(b - 2, b - 1, b + 1);
                m.add_triangle(b - 2, b + 1, b);
            }
        }
        p.add(m);
    }
    skin_deco(&p.with_clip_rect(r.intersect(p.clip_rect())), r, s, k);
    skin_titles(p, r, s, k);
}

/// Pop's section titles ("Sound" / "Effects"): the script at 15 pt, its x-height centred on the
/// measured y (gb_label centres caps: 8 pt higher).
fn skin_titles(p: &Painter, r: Rect, s: f32, k: &crate::sclayouts::Skin) {
    for (x, y, t) in k.titles {
        gb_label(p, pos2(r.min.x + x * s, r.min.y + (y - 8.0) * s), t, 15.0 * s, rgb(if k.ink == [0, 0, 0] { [40, 22, 12] } else { k.ink }), f32::INFINITY);
    }
}

/// The printed decorations, measured from the captures (points).
fn skin_deco(p: &Painter, r: Rect, s: f32, k: &crate::sclayouts::Skin) {
    use crate::sclayouts::SkinDeco as D;
    let at = |x: f32, y: f32| pos2(r.min.x + x * s, r.min.y + y * s);
    match k.deco {
        D::None => {}
        D::FHole => {
            // (Acoustic Bass: x 45-352, y 136-226: round ends r 16 (left, 62/192) and r 20 (right, 330/157),
            // the stroke between them a dipping S, widest (9) in the middle, a notch at x 205)
            let ink = Color32::from_rgb(12, 6, 4);
            let n = 80;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let b = |a: f32, b_: f32, c: f32, d: f32| (1.0 - t).powi(3) * a + 3.0 * (1.0 - t).powi(2) * t * b_ + 3.0 * (1.0 - t) * t * t * c + t.powi(3) * d;
                let x = b(66.0, 160.0, 250.0, 326.0);
                let y = b(186.0, 196.0, 226.0, 168.0);
                let w = 6.0 + 9.0 * (std::f32::consts::PI * t).sin();
                p.circle_filled(at(x, y), w * s, ink);
            }
            p.circle_filled(at(62.0, 192.0), 16.0 * s, ink);
            p.circle_filled(at(330.0, 157.0), 20.0 * s, ink);
            p.rect_filled(Rect::from_center_size(at(205.0, 217.0), vec2(5.0 * s, 26.0 * s)), 1.0 * s, ink);
        }
        D::Rosette => {
            // (Acoustic Guitar: the hole centred at (365, 319) below the panel, black to r 130, the
            // rosette ring r 132-165 of dark tiles on cream between dark lines)
            let c = at(365.0, 319.0);
            p.circle_filled(c, 166.0 * s, Color32::from_rgb(60, 36, 18));
            p.circle_filled(c, 160.0 * s, Color32::from_rgb(232, 212, 170));
            let n = 120;
            for i in 0..n {
                let a = std::f32::consts::PI * (1.0 + i as f32 / n as f32);
                let d = vec2(a.cos(), a.sin());
                if i % 2 == 0 {
                    p.line_segment([c + d * 141.0 * s, c + d * 156.0 * s], Stroke::new(3.2 * s, Color32::from_rgb(24, 14, 8)));
                }
            }
            p.circle_stroke(c, 139.0 * s, Stroke::new(2.0 * s, Color32::from_rgb(40, 24, 12)));
            p.circle_filled(c, 133.0 * s, Color32::from_rgb(196, 160, 104));
            p.circle_filled(c, 130.0 * s, Color32::from_rgb(6, 4, 3));
        }
        D::Pickguard => {
            // (Electric Bass: the pearl guard right of a curve from (450, 236) to (722, 0), edged black)
            let mut pts = Vec::new();
            for i in 0..=40 {
                let t = i as f32 / 40.0;
                let b = |a: f32, b_: f32, c: f32, d: f32| (1.0 - t).powi(3) * a + 3.0 * (1.0 - t).powi(2) * t * b_ + 3.0 * (1.0 - t) * t * t * c + t.powi(3) * d;
                pts.push(at(b(450.0, 560.0, 640.0, 722.0), b(236.0, 200.0, 100.0, 0.0)));
            }
            // (a convex fill per strip between the curve and the right edge)
            for w in pts.windows(2) {
                p.add(egui::Shape::convex_polygon(vec![w[0], w[1], pos2(r.max.x, w[1].y), pos2(r.max.x, w[0].y)], Color32::from_rgb(214, 215, 196), Stroke::NONE));
            }
            scart::grain2(&p.with_clip_rect(Rect::from_min_max(at(450.0, 0.0), r.max)), Rect::from_min_max(at(450.0, 0.0), r.max), r.min, s, "lacquer");
            p.add(egui::Shape::line(pts, Stroke::new(1.6 * s, Color32::from_rgb(20, 18, 14))));
        }
        D::Staff => {
            // (Choir: staves with lines every 7.25 from y 37.5 / 106.5 / 175.2, x 23-708)
            let ink = Stroke::new(1.0 * s, Color32::from_rgb(178, 176, 165));
            for y0 in [37.5, 106.5, 175.2] {
                for l in 0..5 {
                    let y = y0 + 7.25 * l as f32;
                    p.line_segment([at(23.0, y), at(708.0, y)], ink);
                }
                p.line_segment([at(23.0, y0), at(23.0, y0 + 29.0)], ink);
                p.line_segment([at(708.0, y0), at(708.0, y0 + 29.0)], ink);
            }
        }
        D::Keys => {
            // (Pop Keyswitch: three upright keyboards (white keys x0-x0+40, black ones from the left to
            // x0+28), y 24-224, six white keys each, named small)
            let ivory = if k.ink == [0, 0, 0] { Color32::from_rgb(236, 226, 214) } else { Color32::from_rgb(222, 220, 216) };
            let names: [[&str; 6]; 3] = [["F", "E", "D", "C", "", ""], ["B", "A", "G", "F#", "", ""], ["F1", "E1", "D1", "C1", "", ""]];
            let blacks: [[&str; 2]; 3] = [["D#", "C#"], ["A#", "G#"], ["D#1", "C#1"]];
            for (n, &x0) in [150.0f32, 345.0, 548.0].iter().enumerate() {
                let kh = 200.0 / 6.5;
                for w in 0..6 {
                    let y = 24.0 + kh * w as f32;
                    let kr = Rect::from_min_max(at(x0 + 4.0, y), at(x0 + 40.0, y + kh - 1.0));
                    p.rect_filled(kr, 1.5 * s, ivory);
                    let nm = names[n].get(w).copied().unwrap_or("");
                    if !nm.is_empty() {
                        faced_label(p, kr.min.x + 24.0 * s, kr.center().y + 3.0 * s, nm, "", 8.0 * s, 0.0, 0.0, Color32::from_gray(70), f32::INFINITY);
                    }
                }
                for (b, nm) in blacks[n].iter().enumerate() {
                    let y = 24.0 + kh * (1.65 + 2.0 * b as f32);
                    let kr = Rect::from_min_max(at(x0, y), at(x0 + 28.0, y + kh * 0.7));
                    p.rect_filled(kr, 1.0 * s, Color32::from_gray(14));
                    faced_label(p, kr.min.x + 20.0 * s, kr.center().y + 3.0 * s, nm, "", 7.5 * s, 0.0, 0.0, Color32::from_gray(150), f32::INFINITY);
                }
            }
        }
    }
}

fn skin_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>, kn: crate::sclayouts::SkinKnob, ink: [u8; 3]) {
    use crate::sclayouts::SkinKnob as K;
    let tint = if v.is_some() { Color32::WHITE } else { Color32::from_gray(140) };
    let val = v.unwrap_or(0.5);
    match kn {
        K::Gold => gb_knob(p, c, r, v),
        K::Wood => gw_knob(p, c, r, v),
        K::Ep => ep_knob(p, c, r, v),
        K::Ms => ms_knob(p, c, r, v),
        K::Mel => v5_knob(p, c, r, v, crate::sclayouts::Look::VintageDark),
        K::Chk => {
            let k = r / CHK_R;
            // (the printed scale: 0-10 at r 31.5, measured digits 53.5-125 round the knob at 89.5)
            for n in 0..11 {
                let d = dir(knob_angle(n as f32 / 10.0));
                let q = c + d * 33.0 * k;
                faced_label(p, q.x, q.y + 3.3 * k, &n.to_string(), "", 9.5 * k, 0.0, 0.2 * k, rgb(ink), f32::INFINITY);
            }
            scart::knob(p, "chk2", c, k, val, tint);
        }
        K::Cba => scart::knob(p, "cba2", c, r / CBA_R, val, tint),
    }
}

fn skin_label(p: &Painter, at: Pos2, text: &str, size: f32, k: &crate::sclayouts::Skin, mapped: bool, max_w: f32) {
    use crate::sclayouts::SkinFace as F;
    let ink = rgb(k.ink);
    let ink = if mapped { ink } else { ink.gamma_multiply(0.5) };
    match k.face {
        F::Script => gb_label(p, at, text, size, ink, max_w),
        F::Wide => ep_label(p, at, text, size, ink, max_w),
        F::Md => faced_label(p, at.x, at.y + 3.5 * size / MD_LABEL, &text.to_uppercase(), "", size, 0.0, 0.0, ink, max_w),
        F::Sans => faced_label(p, at.x, at.y + 3.25 * size / AMP_LABEL, &text.to_uppercase(), "", size, 0.0, 0.35 * size / AMP_LABEL, ink, max_w),
    }
}

fn md_surface(p: &Painter, r: Rect, top: u8, mid: u8, bottom: u8) {
    gradient(p, Rect::from_min_max(r.min, pos2(r.max.x, r.center().y)), Color32::from_gray(top), Color32::from_gray(mid));
    gradient(p, Rect::from_min_max(pos2(r.min.x, r.center().y), r.max), Color32::from_gray(mid), Color32::from_gray(bottom));
}

/// Modern Black's knob: a matte grey disc r 20 (60) with a soft dark edge, a dark gap to r 24.5,
/// a grey ring r 24.5-28 over the travel, a white pointer line.
fn mb_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>) {
    // (rendered: render_sc.py mb2)
    scart::knob(p, "mb2", c, r / MB_R, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(150) });
}

/// Modern Synth's knob: a light grey dome r 13.5 (126 → 111 at its edge), a black ring to r 20 in
/// a grey surround to r 25, a darker pointer bar, grey dots at the travel's ends.
fn ms_knob(p: &Painter, c: Pos2, r: f32, v: Option<f32>) {
    // (rendered: render_sc.py ms2: dome r 13.6)
    scart::knob(p, "ms2", c, r / 13.6, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(150) });
}

/// The lacquer panels' knob: its printed ticks (11, white, r 1.19-1.34 of the knob, as the
/// ChromaVerb panel) and the rendered ridged knob (render_sc.py big2, r 26 in the sprite, with its
/// pointer line, darker as Logic's: sampled median grey 32).
fn lq_knob(p: &Painter, t: &Theme, c: Pos2, r: f32, v: Option<f32>) {
    let tick = t.ink.gamma_multiply(0.85);
    for n in 0..11 {
        let d = dir(knob_angle(n as f32 / 10.0));
        p.line_segment([c + d * r * 1.19, c + d * r * 1.34], Stroke::new((r * 0.045).max(1.0), tick));
    }
    scart::knob(p, "big2", c, r / 26.0, v.unwrap_or(0.5), if v.is_some() { Color32::WHITE } else { Color32::from_gray(120) });
}

/// The lacquer panels' switch, as measured on Logic's ChromaVerb panel: a toggle in its hex nut
/// (34 pt across: the rendered tog2 at 1.09) with its jewel lamp (r 6.8: jewel at 0.92, calibrated) 33.85 pt
/// above, lit when on.
fn lq_toggle(p: &Painter, c: Pos2, s: f32, on: bool, mapped: bool) {
    scart::part2(p, if on { "jewel_amber_on" } else { "jewel_amber_off" }, c - vec2(0.0, 33.85 * s), 0.92 * s, Color32::WHITE);
    scart::part2(p, if on { "tog2_up" } else { "tog2_down" }, c, 1.09 * s, if mapped { Color32::WHITE } else { Color32::from_gray(140) });
}

/// Logic's B3 drawbar colours: brown, brown, white, white, black, white, black, black, white.
fn drawbar_color(n: usize) -> u8 {
    [0, 0, 1, 1, 2, 1, 2, 2, 1][n % 9]
}

// ---------------------------------------------------------------------------------------------
// drawing

/// Design points to the screen: the scale and the panel's top-left.
pub fn fit(size: Vec2, area: Rect) -> (f32, Pos2) {
    let s = (area.width() / size.x).min(area.height() / size.y).min(1.25);
    let min = area.center() - size * s / 2.0;
    (s, min)
}

/// What the pane tells the panel of each control.
pub struct Values<'a> {
    pub value: &'a dyn Fn(usize) -> Option<f32>,
    pub default: &'a dyn Fn(usize) -> f32,
    pub label: &'a dyn Fn(usize) -> String,
    pub shown: &'a dyn Fn(usize, f32) -> String,
    pub parse: &'a dyn Fn(usize, &str) -> Option<f32>,
    /// The control selected in the inspector (outlined) and one being learnt (lit red).
    pub selected: Option<usize>,
    pub learning: Option<usize>,
    /// Draw unmapped controls (dimmed, to map them): Logic shows only mapped ones until the
    /// inspector is open.
    pub show_unmapped: bool,
}

#[derive(Default, Debug)]
pub struct Out {
    pub moves: Vec<(usize, f32)>,
    /// A control clicked (selects it).
    pub clicked: Option<usize>,
    /// A control right-clicked: its shortcut menu.
    pub context: Option<(usize, Pos2)>,
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn gradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
}

fn surface(p: &Painter, r: Rect, t: &Theme) {
    gradient(p, r, t.top, t.bottom);
    let (tex, s) = match t.material {
        Material::Lacquer => ("tex_grain", 0.08),
        Material::Aluminium => ("tex_brushed", 0.07),
        Material::Tolex => ("tex_tolex", 0.06),
        Material::Wood => ("tex_wood", 0.18),
        Material::Matte => ("tex_matte", 0.035),
    };
    scart::grain(p, r, tex, s);
    // the light from above: a soft sheen over the upper half
    gradient(p, Rect::from_min_max(r.min, pos2(r.max.x, r.center().y)), Color32::from_white_alpha(14), Color32::TRANSPARENT);
}

/// Text in the panel's engraved style: the ink with a faint dark edge under it.
fn engraved(p: &Painter, at: Pos2, text: &str, font: FontId, ink: Color32) {
    let dark = ink.r() as u32 + ink.g() as u32 + ink.b() as u32 > 380;
    let (shade, off) = if dark { (Color32::from_black_alpha(70), 1.0) } else { (Color32::from_white_alpha(90), 1.0) };
    p.text(at + vec2(0.0, off), Align2::CENTER_CENTER, text, font.clone(), shade);
    p.text(at, Align2::CENTER_CENTER, text, font, ink);
}

/// A label in the engraved style, fitted into `max_w`: smaller type down to three quarters,
/// then cut with an ellipsis.
fn fit_text(p: &Painter, at: Pos2, text: &str, size: f32, ink: Color32, max_w: f32) {
    let w = |t: &str, z: f32| p.layout_no_wrap(t.to_string(), mono(z), ink).size().x;
    let mut z = size;
    while z > size * 0.75 && w(text, z) > max_w {
        z -= size * 0.05;
    }
    let mut t = text.to_string();
    if w(&t, z) > max_w {
        let mut ch: Vec<char> = text.chars().collect();
        while ch.len() > 1 {
            ch.pop();
            t = format!("{}…", ch.iter().collect::<String>().trim_end());
            if w(&t, z) <= max_w {
                break;
            }
        }
    }
    engraved(p, at, &t, mono(z), ink);
}

/// The knob's pointer angle (radians from up, clockwise): ±150° as Logic's panel knobs.
pub fn knob_angle(v: f32) -> f32 {
    (-150.0 + 300.0 * v.clamp(0.0, 1.0)).to_radians()
}

fn dir(a: f32) -> Vec2 {
    vec2(a.sin(), -a.cos())
}

fn paint_knob(p: &Painter, t: &Theme, c: Pos2, r: f32, v: Option<f32>) {
    // the tick marks: 11 over the travel
    let tick = t.ink.gamma_multiply(0.85);
    for n in 0..11 {
        let d = dir(knob_angle(n as f32 / 10.0));
        p.line_segment([c + d * r * 1.19, c + d * r * 1.34], Stroke::new((r * 0.045).max(1.0), tick));
    }
    let a = knob_angle(v.unwrap_or(0.5));
    match t.knob {
        KnobArt::Big => {
            scart::big_knob(p, c, r, a);
        }
        KnobArt::Small => scart::sprite(p, "small", c, r / scart::SMALL_R, 0, Color32::WHITE),
    }
    if let Some(_) = v {
        let d = dir(a);
        let (from, to) = match t.knob {
            KnobArt::Big => (0.26, 0.97),
            KnobArt::Small => (0.30, 0.86),
        };
        p.line_segment([c + d * r * from, c + d * r * to], Stroke::new((r * 0.05).max(1.2), Color32::from_rgb(232, 232, 232)));
    } else {
        // unmapped: dimmed
        p.circle_filled(c, r * 1.02, Color32::from_black_alpha(90));
    }
}

fn paint_toggle(p: &Painter, t: &Theme, c: Pos2, r: f32, on: bool, mapped: bool) {
    let k = r / 15.6 * 1.15;
    scart::sprite(p, &format!("led_{}_{}", t.led, if on { "on" } else { "off" }), c - vec2(0.0, r * 1.75), r / 30.0 * 1.75, 0, Color32::WHITE);
    scart::sprite(p, if on { "tog_up" } else { "tog_down" }, c, k, 0, if mapped { Color32::WHITE } else { Color32::from_gray(140) });
}

fn paint_button(p: &Painter, t: &Theme, c: Pos2, r: f32, on: bool) {
    scart::sprite(p, if on { "btn_down" } else { "btn_up" }, c, r / 12.4, 0, Color32::WHITE);
    scart::sprite(p, &format!("led_{}_{}", t.led, if on { "on" } else { "off" }), c - vec2(0.0, r * 1.55), r / 30.0 * 1.1, 0, Color32::WHITE);
}

/// The XY pad (our rendered recessed pad, stretched square) and its glowing puck (a baked smooth
/// gradient sprite with its bloom; its centre kept so the whole puck stays on the pad).
fn paint_pad(p: &Painter, r: Rect, x: f32, y: f32) {
    let k = r.width() / 2.0 / scart::PAD_HALF;
    scart::sprite(p, "xy_pad", r.center(), k, 0, Color32::WHITE);
    let puck_r = r.width() * 0.075;
    let c = scart::puck_at(r, x, y, puck_r);
    scart::sprite(p, "xy_puck", c, puck_r / scart::PUCK_R, 0, Color32::WHITE);
}

fn paint_fader(p: &Painter, t: &Theme, c: Pos2, half: f32, v: Option<f32>, s: f32) {
    let slot = Rect::from_center_size(c, vec2(5.0 * s, 2.0 * half));
    p.rect_filled(slot, 2.5 * s, Color32::from_black_alpha(160));
    for n in 0..=10 {
        let y = slot.max.y - slot.height() * n as f32 / 10.0;
        let w = if n % 5 == 0 { 12.0 } else { 7.0 } * s;
        p.line_segment([pos2(c.x - 6.0 * s - w, y), pos2(c.x - 6.0 * s, y)], Stroke::new(1.0, t.ink.gamma_multiply(0.6)));
    }
    let y = slot.max.y - slot.height() * v.unwrap_or(0.0);
    scart::sprite(p, "fader", pos2(c.x, y), s * 1.25, 0, if v.is_some() { Color32::WHITE } else { Color32::from_gray(120) });
}

fn paint_drawbar(p: &Painter, c: Pos2, travel: f32, v: Option<f32>, color: u8, s: f32) {
    // the shaft comes out of the slot at the top by the drawbar's value (0 = in, 8 = out)
    let top = c.y - travel;
    let out = v.unwrap_or(0.0) * 2.0 * travel * 0.82;
    let tab_y = top + 18.0 * s + out;
    p.rect_filled(Rect::from_center_size(pos2(c.x, top), vec2(26.0 * s, 8.0 * s)), 3.0 * s, Color32::from_black_alpha(200));
    let shaft = Rect::from_min_max(pos2(c.x - 7.0 * s, top), pos2(c.x + 7.0 * s, tab_y));
    gradient(p, shaft, Color32::from_rgb(232, 226, 210), Color32::from_rgb(214, 206, 188));
    let step = 2.0 * travel * 0.82 / 8.0;
    for n in 1..=8 {
        let y = tab_y - 16.0 * s - (n as f32 - 0.5) * step;
        if y > top + 2.0 {
            p.text(pos2(c.x, y), Align2::CENTER_CENTER, n.to_string(), mono(9.0 * s.max(0.6)), Color32::from_rgb(60, 50, 40));
        }
    }
    scart::sprite(p, ["tab_brown", "tab_white", "tab_black"][color.min(2) as usize], pos2(c.x, tab_y), s * 1.2, 0, Color32::WHITE);
}

/// Paints the panel in `area` and runs its controls.
pub fn draw(ui: &mut egui::Ui, area: Rect, panel: &Panel, vals: &Values, id: egui::Id) -> Out {
    let mut out = Out::default();
    let p = ui.painter_at(area);
    let t = &panel.theme;
    let cw = (area.height() * 0.09).clamp(12.0, 28.0);
    let (s, min) = fit(panel.size, if t.cheeks { area.shrink2(vec2(cw + 6.0, 0.0)) } else { area });
    let at = |q: Pos2| min + q.to_vec2() * s;
    // the material: a plate on a dark surround, or the whole pane (with wooden end cheeks at
    // both sides and chrome trim for the keyboards)
    let ep = panel.desc.is_some_and(|d| d.look == crate::sclayouts::Look::ElectricPiano);
    let wood = panel.desc.is_some_and(|d| d.look == crate::sclayouts::Look::GenericWood);
    let b3 = panel.desc.is_some_and(|d| d.look == crate::sclayouts::Look::VintageB3);
    // (the 2026-11-25 looks: drawn by v5_* below)
    let v5 = panel.desc.map(|d| d.look).filter(|l| matches!(l, crate::sclayouts::Look::VintageClav | crate::sclayouts::Look::AcousticDrums | crate::sclayouts::Look::ElectronicDrums | crate::sclayouts::Look::VintageDark | crate::sclayouts::Look::ModernSynthTab));
    // (Some(big knobs), and the Modern Black panel)
    let modern = panel.desc.and_then(|d| match d.look {
        crate::sclayouts::Look::ModernBlack => Some(true),
        crate::sclayouts::Look::ModernSynth | crate::sclayouts::Look::ModernBlackSmall => Some(false),
        _ => None,
    });
    let skin = panel.desc.and_then(|d| crate::sclayouts::skin(d.look));
    let mb_panel = panel.desc.is_some_and(|d| matches!(d.look, crate::sclayouts::Look::ModernBlack | crate::sclayouts::Look::ModernBlackSmall));
    let lacquer = panel.desc.and_then(|d| match d.look {
        crate::sclayouts::Look::Red => Some(LQ_RED),
        crate::sclayouts::Look::Blue => Some(LQ_BLUE),
        _ => None,
    });
    if panel.desc.is_some() {
        p.rect_filled(area, 0.0, SURROUND);
        let pr = Rect::from_min_size(min, panel.size * s);
        if let Some(k) = skin {
            skin_surface(&p, pr, s, k)
        } else if let Some(l) = v5 {
            v5_surface(&p, pr, s, l)
        } else if ep {
            ep_surface(&p, pr, s)
        } else if b3 {
            b3_surface(&p, pr, s)
        } else if wood {
            gw_surface(&p, pr, s)
        } else if let Some(c) = lacquer {
            lq_surface(&p, pr, s, c)
        } else if modern.is_some() {
            if mb_panel { md_surface(&p, pr, 19, 22, 26) } else { md_surface(&p, pr, 26, 23, 19) }
        } else {
            gb_surface(&p, pr, s)
        }
    } else if t.plate {
        p.rect_filled(area, 0.0, Color32::from_rgb(44, 44, 44));
        let plate = Rect::from_min_size(min, panel.size * s);
        p.rect_filled(plate.translate(vec2(0.0, 2.0)), 4.0, Color32::from_black_alpha(90));
        surface(&p, plate, t);
        p.rect_stroke(plate, 3.0, Stroke::new(1.0, Color32::from_black_alpha(120)), egui::StrokeKind::Inside);
    } else if t.cheeks {
        let face = area.shrink2(vec2(cw, 0.0));
        surface(&p, face, t);
        // chrome trim along the top and bottom of the face
        for (y0, y1) in [(face.min.y, face.min.y + 3.0), (face.max.y - 3.0, face.max.y)] {
            gradient(&p, Rect::from_min_max(pos2(face.min.x, y0), pos2(face.max.x, y1)), Color32::from_rgb(214, 216, 220), Color32::from_rgb(120, 122, 128));
        }
        let wood = Theme { material: Material::Wood, top: Color32::from_rgb(112, 64, 34), bottom: Color32::from_rgb(78, 42, 20), ..*t };
        for side in [Rect::from_min_max(area.min, pos2(face.min.x, area.max.y)), Rect::from_min_max(pos2(face.max.x, area.min.y), area.max)] {
            surface(&p, side, &wood);
            p.rect_stroke(side, 0.0, Stroke::new(1.0, Color32::from_black_alpha(110)), egui::StrokeKind::Inside);
        }
    } else {
        surface(&p, area, t);
    }
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let secondary = ui.input(|i| i.pointer.secondary_clicked());
    for sec in &panel.sections {
        let fr = Rect::from_min_max(at(sec.frame.min), at(sec.frame.max));
        if let Some(k) = skin {
            if sec.framed
                && let Some((c, w, rad)) = k.frame
            {
                p.rect_stroke(fr, rad * s, Stroke::new((w * s).max(0.75), Color32::from_rgb(c[0], c[1], c[2])), egui::StrokeKind::Middle);
            }
        } else if let Some(l) = v5 {
            if sec.framed {
                v5_frame(&p, fr, s, l);
            }
        } else if ep {
            ep_plate(&p, fr, min, s);
        } else if b3 {
            b3_plate(&p, fr, s);
        } else if lacquer.is_some() {
            p.rect_stroke(fr, 4.0 * s, Stroke::new(s.max(0.75), Color32::from_white_alpha(150)), egui::StrokeKind::Middle);
        } else if modern.is_some() {
            if sec.framed {
                p.rect_stroke(fr, 0.0, Stroke::new(s.max(0.75), Color32::from_gray(62)), egui::StrokeKind::Middle);
            }
        } else if panel.desc.is_some() && sec.framed {
            p.rect_stroke(fr, 4.0 * s, Stroke::new(s.max(0.75), GB_FRAME), egui::StrokeKind::Middle);
        } else if sec.framed {
            p.rect_stroke(fr, 9.0 * s, Stroke::new((2.2 * s).max(1.0), t.ink.gamma_multiply(0.62)), egui::StrokeKind::Middle);
        }
        if !sec.title.is_empty() && modern.is_some() {
            faced_label(&p, fr.center().x, fr.min.y - 7.75 * s, &sec.title, "", 12.5 * s, 0.0, 0.0, Color32::from_gray(158), f32::INFINITY);
        } else if !sec.title.is_empty() {
            let above = if panel.desc.is_some() { 14.75 } else { 27.0 };
            engraved(&p, pos2(fr.center().x, fr.min.y - above * s), &sec.title, mono(panel.title_size * s), t.ink.gamma_multiply(0.92));
        }
        for it in &sec.items {
            let c = at(it.c);
            let r = it.r * s;
            let ci = it.control;
            let v = (vals.value)(ci);
            let logic = panel.desc.is_some();
            if logic && v.is_none() && !vals.show_unmapped {
                continue;
            }
            let label = if logic && lacquer.is_none() { (vals.label)(ci) } else { (vals.label)(ci).to_uppercase() };
            // (Generic Black's script labels; the others in the engraved capitals)
            let fit_text = |p: &Painter, at: Pos2, text: &str, size: f32, ink: Color32, max_w: f32| {
                if let Some(k) = skin {
                    skin_label(p, at, text, size, k, ink == t.ink, max_w)
                } else if let Some(l) = v5 {
                    v5_label(p, at, text, size, l, ink == t.ink, max_w)
                } else if ep {
                    ep_label(p, at, text, size, if ink == t.ink { Color32::BLACK } else { Color32::from_gray(90) }, max_w)
                } else if b3 {
                    b3_label(p, at, text, size, if ink == t.ink { B3_INK } else { B3_INK.gamma_multiply(0.5) }, max_w)
                } else if lacquer.is_some() {
                    fit_text(p, at, text, size, ink, max_w)
                } else if modern.is_some() {
                    faced_label(p, at.x, at.y + 3.5 * size / MD_LABEL, &text.to_uppercase(), "", size, 0.0, 0.0, if ink == t.ink { Color32::from_gray(160) } else { Color32::from_gray(95) }, max_w)
                } else if wood {
                    gb_label(p, at, text, size, if ink == t.ink { Color32::BLACK } else { Color32::from_rgb(70, 45, 32) }, max_w)
                } else if logic {
                    gb_label(p, at, text, size, if ink == t.ink { GB_INK } else { ink }, max_w)
                } else {
                    fit_text(p, at, text, size, ink, max_w)
                }
            };
            let lab_at = at(it.label);
            let hit = match it.widget {
                Widget::Knob => Rect::from_center_size(c, Vec2::splat(r * 2.3)),
                Widget::Toggle | Widget::Button => Rect::from_center_size(c - vec2(0.0, r * 0.8), vec2(r * 2.4, r * 3.6)),
                Widget::XyPad { .. } => Rect::from_center_size(c, Vec2::splat(r * 2.0)),
                Widget::Fader => Rect::from_center_size(c, vec2(30.0 * s, r * 2.0 + 30.0 * s)),
                Widget::Drawbar(_) => Rect::from_min_max(pos2(c.x - 18.0 * s, c.y - r), pos2(c.x + 18.0 * s, c.y + r)),
            };
            if vals.learning == Some(ci) {
                p.rect_filled(hit.expand(4.0 * s), 8.0 * s, Color32::from_rgba_unmultiplied(230, 60, 50, 70));
            }
            if vals.selected == Some(ci) {
                p.rect_stroke(hit.expand(4.0 * s), 8.0 * s, Stroke::new(1.5, crate::look::accent()), egui::StrokeKind::Outside);
            }
            if pointer.is_some_and(|q| hit.contains(q)) && secondary {
                out.context = Some((ci, pointer.unwrap_or_default()));
            }
            let wid = id.with(("ctl", ci));
            let max_w = match it.widget {
                Widget::Knob if ep => it.r * 3.3 * s,
                Widget::Knob if lacquer.is_some() => it.r * 3.0 * s,
                Widget::Knob if modern == Some(true) => 115.0 * s,
                Widget::Knob if modern == Some(false) => 84.0 * s,
                // (B3: the 72 pt slot pitch less a 6 pt gap, so neighbours never touch)
                Widget::Knob if b3 => 66.0 * s,
                Widget::Knob if v5.is_some() => 84.0 * s,
                Widget::Knob if skin.is_some() => (it.r * 4.6).min(110.0) * s,
                Widget::Knob if logic => it.r * 5.6 * s,
                Widget::Knob => it.r * 3.1 * s,
                Widget::Toggle | Widget::Button => it.r * 4.0 * s,
                Widget::XyPad { .. } => it.r * 2.0 * s,
                Widget::Fader | Widget::Drawbar(_) => 56.0 * s,
            };
            match it.widget {
                Widget::Toggle | Widget::Button => {
                    let on = v.is_some_and(|x| x >= 0.5);
                    if b3 && it.widget == Widget::Toggle {
                        // (no B3 capture shows a switch: placed 12 pt down the knob slot so its lamp
                        // clears the label above it; guessed, listed for the Mac)
                        lq_toggle(&p, c + vec2(0.0, B3_TOG_DY * s), s, on, v.is_some())
                    } else if (lacquer.is_some() || skin.is_some()) && it.widget == Widget::Toggle {
                        lq_toggle(&p, c, s, on, v.is_some())
                    } else if it.widget == Widget::Toggle {
                        paint_toggle(&p, t, c, r, on, v.is_some())
                    } else {
                        paint_button(&p, t, c, r, on)
                    }
                    // (Logic's effect panels leave their toggles unlabelled: the help tag names them)
                    if panel.family != Family::Effects && lacquer.is_none() {
                        fit_text(&p, lab_at, if label.is_empty() { "—" } else { &label }, panel.label_size * s, t.ink, max_w);
                    }
                    let resp = ui.interact(hit, wid, Sense::click()).on_hover_text(crate::helptags::param_tag(&(vals.label)(ci), &(vals.shown)(ci, v.unwrap_or(0.0)), &(vals.shown)(ci, (vals.default)(ci))));
                    if resp.clicked() {
                        out.clicked = Some(ci);
                        if v.is_some() {
                            out.moves.push((ci, if ui.input(|i| i.modifiers.alt) { (vals.default)(ci) } else if on { 0.0 } else { 1.0 }));
                        }
                    }
                }
                Widget::XyPad { y } => {
                    let pr = Rect::from_center_size(c, Vec2::splat(r * 2.0));
                    let (vx, vy) = (v.unwrap_or(0.5), (vals.value)(y).unwrap_or(0.5));
                    paint_pad(&p, pr, vx, vy);
                    let ink = t.ink;
                    fit_text(&p, pos2(c.x, pr.max.y + 9.0 * s), &label, panel.label_size * s, ink, max_w);
                    let ylab = (vals.label)(y).to_uppercase();
                    let g = p.layout_no_wrap(ylab, mono(panel.label_size * s), ink);
                    let tl = pos2(pr.min.x - 6.0 * s - g.size().y, c.y + g.size().x / 2.0);
                    p.add(egui::epaint::TextShape::new(tl, g, ink).with_angle(-std::f32::consts::FRAC_PI_2));
                    let resp = ui.interact(pr, wid, Sense::click_and_drag()).on_hover_text(format!("{}: {}\n{}: {}", (vals.label)(ci), (vals.shown)(ci, vx), (vals.label)(y), (vals.shown)(y, vy)));
                    if (resp.dragged() || resp.clicked())
                        && let Some(q) = resp.interact_pointer_pos()
                    {
                        out.clicked.get_or_insert(ci);
                        if ui.input(|i| i.modifiers.alt) && resp.clicked() {
                            out.moves.push((ci, (vals.default)(ci)));
                            out.moves.push((y, (vals.default)(y)));
                        } else {
                            // (the puck's travel: the pad inset by its radius)
                            let inner = pr.shrink(pr.width() * (0.075 + 0.022));
                            out.moves.push((ci, ((q.x - inner.min.x) / inner.width()).clamp(0.0, 1.0)));
                            if y != ci {
                                out.moves.push((y, ((inner.max.y - q.y) / inner.height()).clamp(0.0, 1.0)));
                            }
                        }
                    }
                }
                _ => {
                    match it.widget {
                        Widget::Knob if skin.is_some() => skin_knob(&p, c, r, v, skin.map_or(crate::sclayouts::SkinKnob::Gold, |k| k.knob), skin.map_or([0, 0, 0], |k| k.ink)),
                        Widget::Knob if v5.is_some() => v5_knob(&p, c, r, v, v5.unwrap_or(crate::sclayouts::Look::VintageClav)),
                        Widget::Knob if ep => ep_knob(&p, c, r, v),
                        Widget::Knob if b3 => b3_knob(&p, c, r, v),
                        Widget::Knob if wood => gw_knob(&p, c, r, v),
                        Widget::Knob if lacquer.is_some() => lq_knob(&p, t, c, r, v),
                        Widget::Knob if modern == Some(true) => mb_knob(&p, c, r, v),
                        Widget::Knob if modern == Some(false) => ms_knob(&p, c, r, v),
                        Widget::Knob if logic => gb_knob(&p, c, r, v),
                        Widget::Knob => paint_knob(&p, t, c, r, v),
                        Widget::Fader => paint_fader(&p, t, c, r, v, s),
                        Widget::Drawbar(col) => paint_drawbar(&p, c, r, v, col, s),
                        _ => {}
                    }
                    let lab_r = Rect::from_center_size(lab_at, vec2(hit.width().max(90.0 * s), (panel.label_size * s * 1.6).max(16.0)));
                    let Some(mut x) = v else {
                        fit_text(&p, lab_at, if label.is_empty() { "—" } else { &label }, panel.label_size * s, t.ink.gamma_multiply(0.5), max_w);
                        if ui.interact(hit, wid, Sense::click()).clicked() {
                            out.clicked = Some(ci);
                        }
                        continue;
                    };
                    let shown = |q: f32| (vals.shown)(ci, q);
                    let parse = |q: &str| (vals.parse)(ci, q);
                    let (changed, resp, typing) = crate::scknob::interact(ui, hit, c, wid, &mut x, (vals.default)(ci), &(vals.label)(ci), &shown, &parse, lab_r, mono(panel.label_size * s));
                    // (a drawbar or fader drags the other way round from its look: pulled down = more)
                    if changed {
                        out.moves.push((ci, x));
                        out.clicked = Some(ci);
                    } else if resp.clicked() {
                        out.clicked = Some(ci);
                    }
                    if !typing {
                        let text = if resp.dragged() { shown(x) } else { label.clone() };
                        fit_text(&p, lab_at, if text.is_empty() { "—" } else { &text }, panel.label_size * s, t.ink, max_w);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn b3_split_middle() {
        assert_eq!(super::b3_split("CHORUS INTENSITY"), Some(("CHORUS", "INTENSITY")));
        assert_eq!(super::b3_split("A B C D"), Some(("A B", "C D")));
        assert_eq!(super::b3_split("DECAY"), None);
    }

    use super::*;

    fn slots(knobs: usize, buttons: usize, group: &dyn Fn(usize) -> Option<&'static str>) -> Vec<Slot> {
        (0..knobs + buttons).map(|i| Slot { kind: if i < knobs { Kind::Knob } else { Kind::Button }, label: format!("C{i}"), group: group(i).map(String::from), effect: group(i).is_some() }).collect()
    }

    fn placed(p: &Panel) -> Vec<usize> {
        let mut v: Vec<usize> = p.sections.iter().flat_map(|s| s.items.iter().flat_map(|i| match i.widget {
            Widget::XyPad { y } => vec![i.control, y],
            _ => vec![i.control],
        })).collect();
        v.sort();
        v
    }

    #[test]
    fn one_effect_fills_two_sections_with_its_name() {
        // ChromaVerb on an aux: 10 knobs, 2 switches -> two framed "CHROMAVERB" sections of
        // five knobs and a toggle (Logic's panel)
        let s = slots(10, 2, &|_| Some("ChromaVerb"));
        let p = build("Audio Effects", &s);
        assert_eq!(p.family, Family::Effects);
        assert_eq!(p.sections.len(), 2);
        assert!(p.sections.iter().all(|x| x.title == "CHROMAVERB" && x.framed && x.items.len() == 6));
        assert_eq!(p.sections[0].items[3].widget, Widget::Toggle);
        assert_eq!(p.sections[0].items[3].control, 10);
        assert_eq!(placed(&p), (0..12).collect::<Vec<_>>());
        // red, as measured
        assert_eq!(p.theme.top, Color32::from_rgb(186, 55, 65));
        // the measured geometry: frames 97…635 and 668…1206, knobs 179 apart
        assert_eq!((p.sections[0].frame.min.x, p.sections[1].frame.max.x), (97.0, 1206.0));
        assert_eq!(p.sections[0].items[1].c.x - p.sections[0].items[0].c.x, 178.0);
    }

    #[test]
    fn aux_channel_default_is_logics_chromaverb_panel() {
        let p = build("Aux Channel Default", &slots(10, 2, &|_| Some("ChromaVerb")));
        assert_eq!((p.family, p.size), (Family::Logic, vec2(730.0, 236.0)));
        assert!(p.sections.iter().all(|x| x.title == "CHROMAVERB" && x.items.len() == 6));
        // the switches sit bottom left in each section
        let sw: Vec<&Item> = p.sections.iter().flat_map(|x| x.items.iter()).filter(|i| i.widget == Widget::Toggle).collect();
        assert_eq!(sw.iter().map(|i| (i.control, i.c.x)).collect::<Vec<_>>(), vec![(10, 104.7), (11, 424.7)]);
        assert_eq!(p.theme.top, LQ_RED[0]);
        // instrument parameters: no titles
        let p = build("General Audio 8", &slots(8, 0, &|_| None));
        assert!(p.sections.iter().all(|x| x.title.is_empty()));
        assert_eq!(p.theme.top, LQ_BLUE[0]);
    }

    #[test]
    fn two_effects_get_a_section_each() {
        let s = slots(8, 0, &|i| Some(if i < 3 { "Space Designer" } else { "Channel EQ" }));
        let p = build("Audio Effects", &s);
        assert_eq!(p.sections[0].title, "SPACE DESIGNER");
        assert_eq!(p.sections[1].title, "CHANNEL EQ");
        assert_eq!(p.sections[0].items.iter().map(|i| i.control).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(p.theme.top, effect_colors("Space Designer").0);
        assert_eq!(placed(&p), (0..8).collect::<Vec<_>>());
        // a small set: one section in the middle
        let p = build("Master Effects", &slots(3, 0, &|_| Some("Compressor")));
        assert_eq!(p.sections.len(), 1);
        assert!((p.sections[0].frame.center().x - p.size.x / 2.0).abs() < 1.0);
    }

    #[test]
    fn synth_plate_pairs_the_xy_pads() {
        let p = build("Synthesizer", &slots(12, 0, &|_| None));
        assert_eq!(p.family, Family::Synth);
        assert!(p.theme.plate && p.theme.material == Material::Aluminium);
        let pads: Vec<&Item> = p.sections[0].items.iter().filter(|i| matches!(i.widget, Widget::XyPad { .. })).collect();
        assert_eq!(pads.len(), 2);
        assert_eq!(pads[0].widget, Widget::XyPad { y: 7 });
        assert_eq!(pads[0].control, 6);
        assert_eq!(placed(&p), (0..12).collect::<Vec<_>>());
    }

    #[test]
    fn every_family_places_each_control_once_inside_the_panel() {
        for (layout, k, b) in [("Keyboard", 8, 4), ("Drums", 8, 2), ("Orchestral", 8, 2), ("Guitar & Bass", 4, 2), ("Basic", 8, 0), ("Faders", 16, 0), ("Synthesizer", 12, 0), ("Audio Effects", 10, 2)] {
            let p = build(layout, &slots(k, b, &|_| None));
            assert_eq!(placed(&p), (0..k + b).collect::<Vec<_>>(), "{layout}");
            let bounds = Rect::from_min_size(Pos2::ZERO, p.size);
            for s in &p.sections {
                for i in &s.items {
                    assert!(bounds.contains(i.c) && bounds.contains(i.label), "{layout} {:?}", i);
                    assert!(i.r > 0.0);
                }
            }
        }
        // (the v6 layouts: their own description; controls past its slots aren't shown)
        for l in ["Vintage Synth 8", "Acoustic Piano", "Strings", "British Combo", "Pop Brass Main", "Soundscape 12"] {
            let p = build(l, &slots(8, 2, &|_| None));
            assert_eq!(p.family, Family::Logic, "{l}");
            let d = p.desc.expect("desc");
            assert_eq!(d.name, l);
            assert_eq!(placed(&p), (0..d.slots.len().min(10)).collect::<Vec<_>>(), "{l}");
        }
        assert_eq!(build("British Combo", &slots(6, 0, &|_| None)).desc.map(|d| d.look), Some(crate::sclayouts::Look::Skin(0)));
        let p = build("Generic Black 8", &slots(8, 0, &|_| None));
        assert_eq!((p.size, p.sections.len()), (vec2(730.0, 236.0), 2));
        assert_eq!(p.sections[0].items.iter().map(|i| i.control).collect::<Vec<_>>(), vec![0, 1, 4, 5]);
        assert_eq!(p.sections[0].items[0].c, pos2(155.75, 77.5));
        assert_eq!(effect_colors("Stereo Delay"), NEUTRAL);
        assert_eq!(effect_colors("ChromaVerb").0, Color32::from_rgb(186, 55, 65));
    }

    #[test]
    fn fitting_and_knob_travel() {
        let (s, min) = fit(vec2(1306.0, 426.0), Rect::from_min_size(pos2(0.0, 0.0), vec2(1306.0 / 2.0, 300.0)));
        assert!((s - 0.5).abs() < 1e-4 && min.x.abs() < 1e-3 && (min.y - (300.0 - 213.0) / 2.0).abs() < 1e-3);
        assert!((knob_angle(0.5)).abs() < 1e-6);
        assert!((knob_angle(0.0).to_degrees() + 150.0).abs() < 1e-3 && (knob_angle(1.0).to_degrees() - 150.0).abs() < 1e-3);
    }
}
