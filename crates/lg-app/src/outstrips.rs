//! Output channel strips and the Master channel strip, as Logic's Mixer has them:
//!
//! - the Stereo Out is the output strip of Output 1-2 (the Output Stereo pair): its insert
//!   slots (the master chain), its own fader, Mute and Bounce;
//! - every other output pair of the audio interface (Output 3-4, 5-6 …) has an output strip of
//!   its own: a fader, a Balance knob, Mute and Solo Safe. How many there are follows the open
//!   device's channel count. The All view shows them all, the other views the ones in use;
//! - the Master strip at the right scales every output (its fader and Dim) and has no insert
//!   slots: effects go on output strips. A solo-safe output strip is not affected by it (a
//!   cue mix that keeps its level while the main mix is dimmed or pulled down).
//!
//! Track and aux strips reach a pair through the Output slot's Output submenu, and a single
//! output through its Mono submenu, which only a mono strip has. An aux fed by sends and routed
//! to Output 3-4 is a headphone mix: it bypasses the Stereo Out and its effects.
//! The output strips' settings and the routes to them are saved in the project's sidecar;
//! changes are Mixer undo steps.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::BTreeMap;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::{App, MixerView};
use crate::audio::Out;
use crate::look;
use crate::mixer::AUX;
use crate::mixstate::{self, Kind, VCA};
use crate::tracks::{db_to_frac, frac_to_db};

/// One output strip's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct OutStrip {
    pub volume_db: f32,
    /// Balance, -1 (left) … 1 (right).
    pub pan: f32,
    pub mute: bool,
    /// Not affected by the Master strip (its fader and Dim).
    pub solo_safe: bool,
}

impl Default for OutStrip {
    fn default() -> Self {
        OutStrip { volume_db: 0.0, pan: 0.0, mute: false, solo_safe: false }
    }
}

impl OutStrip {
    /// Left and right gain: fader, Balance (the far side fades), Mute.
    pub fn gains(&self) -> (f32, f32) {
        if self.mute {
            return (0.0, 0.0);
        }
        let g = crate::app::db_to_gain(self.volume_db);
        let p = self.pan.clamp(-1.0, 1.0);
        (g * (1.0 - p.max(0.0)), g * (1.0 + p.min(0.0)))
    }

    fn to_line(&self) -> String {
        format!("{} {} {} {}", self.volume_db, self.pan, self.mute as u8, self.solo_safe as u8)
    }

    fn from_line(s: &str) -> OutStrip {
        let v: Vec<&str> = s.split_whitespace().collect();
        let f = |k: usize, d: f32| v.get(k).and_then(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite()).unwrap_or(d);
        OutStrip { volume_db: f(0, 0.0).clamp(-90.0, 6.0), pan: f(1, 0.0).clamp(-1.0, 1.0), mute: v.get(2) == Some(&"1"), solo_safe: v.get(3) == Some(&"1") }
    }
}

/// The output strips' settings: the Stereo Out's and the other pairs' (1 = Output 3-4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub stereo: OutStrip,
    pub pairs: BTreeMap<u16, OutStrip>,
}

impl State {
    pub fn pair(&self, p: u16) -> OutStrip {
        self.pairs.get(&p).cloned().unwrap_or_default()
    }
}

/// Strip ids the Mixer gives these strips (beside MASTER, the Stereo Out): the Master strip,
/// and the output strip of pair `p`.
pub const MAIN: usize = usize::MAX - 1;
pub fn pair_id(p: u16) -> usize {
    usize::MAX - 2 - p as usize
}

pub fn label(o: Out) -> Option<String> {
    match o {
        Out::Hw(p) => Some(crate::mixplus::pair_label(p)),
        Out::HwMono(c) => Some(format!("Output {}", c + 1)),
        _ => None,
    }
}

// ---- the engine ------------------------------------------------------------------------------

/// The connection codes of the interface outputs (above every bus, below the surround master).
const HW: usize = usize::MAX - (1 << 20);

/// An output's connection code: the first device channel, and whether it is a single output.
pub fn dest_code(o: Out) -> Option<usize> {
    match o {
        Out::Hw(p) => Some(HW + ((p as usize * 2) << 1)),
        Out::HwMono(c) => Some(HW + ((c as usize) << 1 | 1)),
        _ => None,
    }
}

pub fn is_hw(d: usize) -> bool {
    (HW..usize::MAX).contains(&d)
}

#[derive(Clone, Debug)]
pub struct EngineOuts {
    /// The Stereo Out's gains (fader, Balance, Mute).
    pub stereo: (f32, f32),
    /// Pair → gains and solo-safe.
    pub pairs: BTreeMap<u16, ((f32, f32), bool)>,
    /// This block so far, by device channel.
    bufs: BTreeMap<usize, Vec<f32>>,
    /// The finished block for the device, by channel (the output stream takes it).
    pub block: Vec<(usize, Vec<f32>)>,
    /// Recycled channel buffers for `block` so `finish` avoids per-block allocations.
    pool: Vec<Vec<f32>>,
    /// Peak levels per pair, decaying.
    pub meters: BTreeMap<u16, f32>,
}

impl Default for EngineOuts {
    fn default() -> Self {
        EngineOuts { stereo: (1.0, 1.0), pairs: BTreeMap::new(), bufs: BTreeMap::new(), block: Vec::new(), pool: Vec::new(), meters: BTreeMap::new() }
    }
}

impl EngineOuts {
    /// A strip's output into an interface output: a pair gets left and right, a single output
    /// the strip's mono sum (Output 1 / 2 are the Stereo Out's sides).
    pub fn add(&mut self, code: usize, l: &[f32], r: &[f32], out: &mut [f32], frames: usize) {
        let c = code - HW;
        let (ch, mono) = (c >> 1, c & 1 == 1);
        if mono {
            let k = std::f32::consts::FRAC_1_SQRT_2;
            if ch < 2 {
                for f in 0..frames {
                    out[2 * f + ch] += (l[f] + r[f]) * k;
                }
                return;
            }
            let b = self.bufs.entry(ch).or_insert_with(|| vec![0.0; frames]);
            b.resize(frames, 0.0);
            for f in 0..frames {
                b[f] += (l[f] + r[f]) * k;
            }
            return;
        }
        for (k, src) in [(ch, l), (ch + 1, r)] {
            let b = self.bufs.entry(k).or_insert_with(|| vec![0.0; frames]);
            b.resize(frames, 0.0);
            for f in 0..frames {
                b[f] += src[f];
            }
        }
    }

    /// The Stereo Out's fader on the main mix (interleaved stereo).
    pub fn stereo(&self, out: &mut [f32]) {
        let (gl, gr) = self.stereo;
        if gl == 1.0 && gr == 1.0 {
            return;
        }
        for f in out.chunks_exact_mut(2) {
            f[0] *= gl;
            f[1] *= gr;
        }
    }

    /// The other pairs through their strips and the Master (`master`: its gain with Dim),
    /// clipped as the device does; the block for the stream.
    pub fn finish(&mut self, master: f32, frames: usize) {
        let fall = 0.985f32.powf(frames as f32 / 64.0);
        for m in self.meters.values_mut() {
            *m *= fall;
        }
        for (_, mut v) in self.block.drain(..) {
            v.clear();
            self.pool.push(v);
        }
        for (&ch, b) in &mut self.bufs {
            if b.is_empty() {
                continue;
            }
            let pair = (ch / 2) as u16;
            let ((gl, gr), safe) = self.pairs.get(&pair).copied().unwrap_or(((1.0, 1.0), false));
            let g = if ch % 2 == 0 { gl } else { gr } * if safe { 1.0 } else { master };
            let mut peak = 0f32;
            let mut dst = self.pool.pop().unwrap_or_default();
            dst.clear();
            dst.reserve(b.len());
            for &x in b.iter() {
                let y = x * g;
                let y = if y.is_finite() { y.clamp(-1.0, 1.0) } else { 0.0 };
                dst.push(y);
                peak = peak.max(y.abs());
            }
            b.clear();
            let m = self.meters.entry(pair).or_insert(0.0);
            *m = m.max(peak);
            self.block.push((ch, dst));
        }
    }
}

/// Device channel `ch`'s sample at `frame` of this block's other outputs.
pub fn sample(block: &[(usize, Vec<f32>)], ch: u16, frame: usize) -> f32 {
    block.iter().find(|b| b.0 == ch as usize).and_then(|b| b.1.get(frame)).copied().unwrap_or(0.0)
}

pub fn to_engine(app: &App, e: &mut crate::audio::Engine) {
    let s = &app.mix.x.outs;
    e.ext.outs.stereo = s.stereo.gains();
    e.ext.outs.pairs = s.pairs.iter().map(|(p, o)| (*p, (o.gains(), o.solo_safe))).collect();
}

fn sync(app: &App) {
    if let Ok(mut e) = app.engine.lock() {
        to_engine(app, &mut e);
    }
}

// ---- the Mixer -------------------------------------------------------------------------------

/// The interface's pairs beside 1-2 (as many as the open device has).
pub fn device_pairs() -> Vec<u16> {
    crate::mixplus::output_pairs().into_iter().filter(|p| *p > 0).collect()
}

/// The pairs a strip plays into (a single output counts for its pair).
fn used_pairs(app: &App) -> Vec<u16> {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let mut v: Vec<u16> = (0..n).chain((0..app.auxes.len()).map(|a| AUX + a)).filter_map(|s| match mixstate::output_of(app, s) {
        Out::Hw(p) => Some(p),
        Out::HwMono(c) if c >= 2 => Some(c / 2),
        _ => None,
    }).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The output strips the Mixer shows beside the Stereo Out: all the interface's in the All
/// view, the ones in use in the others.
pub fn shown_pairs(app: &App) -> Vec<u16> {
    if app.mix.hidden.contains(&Kind::MasterVca) {
        return Vec::new();
    }
    let used = used_pairs(app);
    let mut v: Vec<u16> = if app.mixer_view == MixerView::All { device_pairs() } else { device_pairs().into_iter().filter(|p| used.contains(p)).collect() };
    // (routed to a pair the device lacks now: still shown, so the route can be changed)
    v.extend(used.into_iter().filter(|p| !crate::mixplus::output_pairs().contains(p)));
    v.sort_unstable();
    v.dedup();
    v
}

/// How many strips stand at the Mixer's right: the Stereo Out, the other output strips, the
/// Master.
pub fn tail_count(app: &App) -> usize {
    if app.mix.hidden.contains(&Kind::MasterVca) {
        return 1;
    }
    2 + shown_pairs(app).len() + surround_stereo_shown(app) as usize
}

/// In a surround or Spatial Audio project the Stereo Out output strip is hidden; while strips
/// still output to it, it stays (beside the surround master) with no Effect slots: its inserts
/// stop processing in surround and come back when no strip is surround (audio.rs).
pub fn surround_stereo_shown(app: &App) -> bool {
    crate::surround::active(app) && stereo_users(app) > 0
}

/// How many track and aux strips output to the Stereo Out.
pub fn stereo_users(app: &App) -> usize {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    (0..n).chain((0..app.auxes.len()).map(|a| AUX + a)).filter(|s| mixstate::output_of(app, *s) == Out::Stereo).count()
}

/// Strip id of the Stereo Out drawn beside the surround master.
pub const SURROUND_STEREO: usize = usize::MAX - 1000;

fn surround_stereo_strip(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let meter = app.engine.lock().map(|e| e.master_meter).unwrap_or(0.0);
    let before = app.mix.x.outs.stereo.clone();
    let mut o = before.clone();
    let mut mute = o.mute;
    simple_strip(app, ui, r, SURROUND_STEREO, "Stereo Out", &mut o.volume_db, Some(&mut o.pan), meter, |_, ui, p, mr, _| {
        let m = ui.interact(mr, ui.scope_id().with("sur-stereo-m"), Sense::click()).on_hover_text("Mute");
        p.rect_filled(mr, 4.0, if mute { Color32::from_rgb(0x3a, 0x8c, 0xd8) } else { look::group_bg() });
        p.text(mr.center(), Align2::CENTER_CENTER, "M", look::bold(10.0), if mute { Color32::WHITE } else { look::text() });
        if m.clicked() {
            mute = !mute;
        }
    });
    o.mute = mute;
    if o != before {
        let dragging = app.mix.undo.last().is_some_and(|(w, _)| w == "Output Volume") && before.volume_db != o.volume_db;
        if !dragging {
            mixstate::checkpoint(app, if before.volume_db != o.volume_db { "Output Volume" } else { "Output Strip" });
        }
        app.mix.x.outs.stereo = o;
        app.dirty = true;
        sync(app);
    }
}

/// The Output submenu's interface pairs and, on a mono strip, its Mono submenu.
pub fn output_items(app: &App, ui: &mut egui::Ui, strip: usize, o: Out, pick: &mut Option<Out>) {
    for p in device_pairs() {
        if ui.add(egui::Button::selectable(o == Out::Hw(p), crate::mixplus::pair_label(p))).clicked() {
            *pick = Some(Out::Hw(p));
        }
    }
    if mono_strip(app, strip) {
        ui.menu_button_fit("Mono", |ui| {
            for c in 0..crate::mixplus::device_channels() {
                if ui.add(egui::Button::selectable(o == Out::HwMono(c), format!("Output {}", c + 1))).clicked() {
                    *pick = Some(Out::HwMono(c));
                }
            }
        });
    }
}

/// The strip is in mono mode (its Channel Mode / input format).
pub fn mono_strip(app: &App, strip: usize) -> bool {
    strip < VCA && crate::fxformat::fmt(app, strip) == lg_fx::avail::Fmt::Mono
}

/// Draws the strips right of the Stereo Out: the other output strips, then the Master. `r`:
/// the first one's rect; each next one `step` further right.
pub fn draw_tail(app: &mut App, ui: &mut egui::Ui, mut r: Rect, step: f32) {
    if app.mix.hidden.contains(&Kind::MasterVca) {
        return;
    }
    if surround_stereo_shown(app) {
        surround_stereo_strip(app, ui, r);
        r = r.translate(vec2(step, 0.0));
    }
    for p in shown_pairs(app) {
        let meter = app.engine.lock().map(|e| e.ext.outs.meters.get(&p).copied().unwrap_or(0.0)).unwrap_or(0.0);
        let before = app.mix.x.outs.pair(p);
        let mut o = before.clone();
        let name = crate::mixplus::pair_label(p);
        let missing = !crate::mixplus::output_pairs().contains(&p);
        let (mut mute, mut safe) = (o.mute, o.solo_safe);
        simple_strip(app, ui, r, pair_id(p), &name, &mut o.volume_db, Some(&mut o.pan), meter, |_, ui, p, mr, sr| {
            let id = ui.scope_id().with(("outbtn", name.as_str()));
            let m = ui.interact(mr, id.with("m"), Sense::click()).on_hover_text("Mute");
            p.rect_filled(mr, 4.0, if mute { Color32::from_rgb(0x3a, 0x8c, 0xd8) } else { look::group_bg() });
            p.text(mr.center(), Align2::CENTER_CENTER, "M", look::bold(10.0), if mute { Color32::WHITE } else { look::text() });
            if m.clicked() {
                mute = !mute;
            }
            let s = ui.interact(sr, id.with("s"), Sense::click()).on_hover_text("Solo Safe: not affected by the Master strip (its fader and Dim)");
            p.rect_filled(sr, 4.0, if safe { Color32::from_rgb(0xd8, 0x3a, 0x3a) } else { look::group_bg() });
            p.text(sr.center(), Align2::CENTER_CENTER, "Safe", look::bold(8.5), if safe { Color32::WHITE } else { look::text() });
            if s.clicked() {
                safe = !safe;
            }
        });
        (o.mute, o.solo_safe) = (mute, safe);
        if missing {
            ui.painter().text(pos2(r.center().x, r.min.y + 36.0), Align2::CENTER_CENTER, "not on this device", look::regular(9.0), look::text_dim());
        }
        if o != before {
            set_pair(app, p, o);
        }
        r = r.translate(vec2(step, 0.0));
    }
    // the Master strip: every output's level, Dim, no insert slots
    let meter = app.engine.lock().map(|e| e.master_meter).unwrap_or(0.0);
    let mut db = 20.0 * app.engine.lock().map(|e| e.master).unwrap_or(1.0).max(1e-5).log10();
    let before = db;
    let mut dim = app.tm.mx.dim;
    simple_strip(app, ui, r, MAIN, "Master", &mut db, None, meter, |_, ui, p, mr, _| {
        let resp = ui.interact(mr.union(mr.translate(vec2(34.0, 0.0))), ui.scope_id().with("master-dim"), Sense::click()).on_hover_text("Dim: the outputs lowered by the Dim Level (Settings ▸ Audio ▸ General)");
        let br = mr.union(mr.translate(vec2(34.0, 0.0)));
        p.rect_filled(br, 4.0, if dim { Color32::from_rgb(0xe8, 0x9a, 0x2c) } else { look::group_bg() });
        p.text(br.center(), Align2::CENTER_CENTER, "Dim", look::bold(9.5), if dim { Color32::BLACK } else { look::text() });
        if resp.clicked() {
            dim = !dim;
        }
    });
    if db != before {
        if let Ok(mut e) = app.engine.lock() {
            e.master = crate::app::db_to_gain(db);
        }
    }
    if dim != app.tm.mx.dim {
        app.tm.mx.dim = dim;
        crate::mixengine::sync(app);
    }
}

/// A pair's settings changed (a Mixer undo step per change; a fader drag is one step).
pub fn set_pair(app: &mut App, p: u16, o: OutStrip) {
    let dragging = app.mix.undo.last().is_some_and(|(w, _)| w == "Output Volume") && app.mix.x.outs.pair(p).volume_db != o.volume_db;
    if !dragging {
        mixstate::checkpoint(app, if app.mix.x.outs.pair(p).volume_db != o.volume_db { "Output Volume" } else { "Output Strip" });
    }
    set_pair_quiet(app, p, o);
}

fn set_pair_quiet(app: &mut App, p: u16, o: OutStrip) {
    if o == OutStrip::default() {
        app.mix.x.outs.pairs.remove(&p);
    } else {
        app.mix.x.outs.pairs.insert(p, o);
    }
    app.dirty = true;
    sync(app);
}

/// The Stereo Out's fader (the Mixer's Stereo Out strip).
pub fn stereo_db(app: &App) -> f32 {
    app.mix.x.outs.stereo.volume_db
}

pub fn set_stereo_db(app: &mut App, db: f32) {
    app.mix.x.outs.stereo.volume_db = db.clamp(-90.0, 6.0);
    app.dirty = true;
    sync(app);
}

/// The Stereo Out's Mute (in the Mute place of its strip).
pub fn toggle_stereo_mute(app: &mut App) {
    mixstate::checkpoint(app, "Mute");
    app.mix.x.outs.stereo.mute = !app.mix.x.outs.stereo.mute;
    app.dirty = true;
    sync(app);
}

/// A plain strip: fader with meter, an optional Balance knob, two buttons, the name.
#[allow(clippy::too_many_arguments)]
fn simple_strip(app: &mut App, ui: &mut egui::Ui, r: Rect, sid: usize, name: &str, vol: &mut f32, pan: Option<&mut f32>, meter: f32, buttons: impl FnOnce(&mut App, &mut egui::Ui, &egui::Painter, Rect, Rect)) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 6.0, look::header_bg());
    let id = ui.scope_id().with(("outstrip", sid));
    // (the fader where the other strips have theirs: the same distance above the bottom)
    let top = (r.max.y - 172.0).max(r.min.y + 80.0);
    if let Some(pan) = pan {
        let c = pos2(r.center().x, top - 56.0);
        p.circle_filled(c, 13.0, look::group_bg());
        let a = std::f32::consts::PI * (0.75 + 0.75 * (*pan + 1.0));
        p.line_segment([c, c + vec2(a.cos(), a.sin()) * 11.0], Stroke::new(2.0, look::text()));
        let k = ui.interact(Rect::from_center_size(c, vec2(28.0, 28.0)), id.with("bal"), Sense::click_and_drag()).on_hover_text(format!("Balance: {:.0} (double-click: centre)", *pan * 64.0));
        if k.dragged() {
            *pan = (*pan - k.drag_delta().y / 80.0).clamp(-1.0, 1.0);
        }
        if k.double_clicked() {
            *pan = 0.0;
        }
    }
    let y = top;
    let bottom_room = 64.0;
    let fh = (r.max.y - bottom_room - y - 10.0).max(40.0);
    let track = Rect::from_min_size(pos2(r.center().x - 14.0, y), vec2(6.0, fh));
    p.rect_filled(track, 3.0, look::lcd_bg());
    let meter_r = Rect::from_min_size(pos2(r.center().x + 8.0, y), vec2(8.0, fh));
    p.rect_filled(meter_r, 2.0, look::lcd_bg());
    // the value box above the fader and the scale beside the meter, as the other strips have
    let vb = Rect::from_min_size(pos2(r.center().x - 36.0, y - 30.0), vec2(40.0, 17.0));
    p.rect_filled(vb, 3.0, look::lcd_bg());
    p.text(vb.center(), Align2::CENTER_CENTER, format!("{:.1}", *vol), look::regular(11.0), look::text());
    if r.width() >= 80.0 {
        for db in [0.0f32, 6.0, 12.0, 18.0, 24.0, 30.0, 40.0, 50.0, 60.0] {
            let yy = track.max.y - db_to_frac(-db) * fh;
            p.hline(meter_r.max.x + 2.0..=meter_r.max.x + 5.0, yy, Stroke::new(1.0, look::text_dim()));
            p.text(pos2(meter_r.max.x + 7.0, yy), Align2::LEFT_CENTER, format!("{db:.0}"), look::regular(8.0), look::text_dim());
        }
    }
    let lv = meter.clamp(0.0, 1.0).sqrt();
    if lv > 0.01 {
        let h = (db_to_frac(20.0 * meter.max(1e-5).log10()) * fh).clamp(0.0, fh);
        let c = if meter >= 1.0 { Color32::from_rgb(0xe0, 0x30, 0x30) } else { Color32::from_rgb(0x4c, 0xc0, 0x4c) };
        p.rect_filled(Rect::from_min_max(pos2(meter_r.min.x + 1.0, meter_r.max.y - h), pos2(meter_r.max.x - 1.0, meter_r.max.y)), 1.0, c);
    }
    let fy = track.max.y - db_to_frac(*vol) * fh;
    let cap = Rect::from_center_size(pos2(track.center().x, fy), vec2(26.0, 14.0));
    p.rect_filled(cap, 3.0, Color32::from_gray(0xc8));
    p.hline(cap.x_range(), cap.center().y, Stroke::new(1.0, Color32::from_gray(0x40)));
    let fresp = ui.interact(Rect::from_min_max(pos2(track.min.x - 12.0, y - 8.0), pos2(track.max.x + 12.0, y + fh + 8.0)), id.with("fader"), Sense::click_and_drag()).on_hover_text(format!("{name}: {:.1} dB (double-click: 0 dB)", *vol));
    if fresp.dragged() {
        let f = ((track.max.y - fresp.interact_pointer_pos().map_or(fy, |pp| pp.y)) / fh).clamp(0.0, 1.0);
        *vol = frac_to_db(f).min(6.0);
    }
    if fresp.double_clicked() {
        *vol = 0.0;
    }
    let by = r.max.y - bottom_room + 8.0;
    let mr = Rect::from_min_size(pos2(r.center().x - 30.0, by), vec2(26.0, 20.0));
    let sr = Rect::from_min_size(pos2(r.center().x + 4.0, by), vec2(26.0, 20.0));
    buttons(app, ui, &p, mr, sr);
    let nr = Rect::from_min_size(pos2(r.min.x + 4.0, r.max.y - 26.0), vec2(r.width() - 8.0, 20.0));
    p.rect_filled(nr, 4.0, look::group_bg());
    p.text(nr.center(), Align2::CENTER_CENTER, name, look::regular(11.0), look::text());
}

// ---- saving ----------------------------------------------------------------------------------

/// Sidecar lines: `outstrip\t<pair (0 = Stereo Out)>\t<settings>` and `outroute\t<strip>\t<code>`.
pub fn sidecar_lines(app: &App) -> String {
    let s = &app.mix.x.outs;
    let mut out = String::new();
    if s.stereo != OutStrip::default() {
        out += &format!("outstrip\t0\t{}\n", s.stereo.to_line());
    }
    for (p, o) in &s.pairs {
        out += &format!("outstrip\t{p}\t{}\n", o.to_line());
    }
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    for strip in (0..n).chain((0..app.auxes.len()).map(|a| AUX + a)) {
        match mixstate::output_of(app, strip) {
            Out::Hw(p) => out += &format!("outroute\t{strip}\tpair {p}\n"),
            Out::HwMono(c) => out += &format!("outroute\t{strip}\tmono {c}\n"),
            _ => {}
        }
    }
    out
}

/// One sidecar line back (true when it was one of these).
pub fn apply_sidecar_line(app: &mut App, kind: &str, a: &str, b: &str) -> bool {
    match kind {
        "outstrip" => {
            let Ok(p) = a.parse::<u16>() else { return true };
            let o = OutStrip::from_line(b);
            if p == 0 {
                app.mix.x.outs.stereo = o;
            } else if o != OutStrip::default() {
                app.mix.x.outs.pairs.insert(p, o);
            }
            true
        }
        "outroute" => {
            let Ok(strip) = a.parse::<usize>() else { return true };
            let (k, n) = b.split_once(' ').unwrap_or((b, ""));
            let Ok(n) = n.trim().parse::<u16>() else { return true };
            let o = if k == "mono" { Out::HwMono(n) } else { Out::Hw(n) };
            if strip >= AUX {
                if let Some(x) = app.auxes.get_mut(strip - AUX) {
                    x.output = o;
                }
            } else {
                app.mix.outputs.insert(strip, o);
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surround_hides_the_stereo_out_unless_strips_still_use_it() {
        let mut app = crate::tm::test_app();
        let n = app.project.as_ref().unwrap().tracks.len();
        assert!(!surround_stereo_shown(&app), "a stereo project: the Stereo Out is the master strip");
        for t in 0..n {
            app.mix.outputs.insert(t, Out::Surround);
        }
        app.auxes.iter_mut().for_each(|a| a.output = Out::Surround);
        assert!(crate::surround::active(&app));
        assert!(!surround_stereo_shown(&app), "nothing on the Stereo Out: hidden");
        let base = tail_count(&app);
        app.mix.outputs.insert(0, Out::Stereo);
        assert!(surround_stereo_shown(&app), "a track still on it: shown");
        assert_eq!(tail_count(&app), base + 1);
    }

    #[test]
    fn codes_and_routing() {
        assert!(is_hw(dest_code(Out::Hw(1)).unwrap()));
        assert!(is_hw(dest_code(Out::HwMono(4)).unwrap()));
        assert_eq!(dest_code(Out::Stereo), None);
        assert!(!is_hw(usize::MAX) && !is_hw(5));
        let mut e = EngineOuts::default();
        assert_eq!(e.stereo, (1.0, 1.0));
        let mut out = vec![0f32; 8];
        // a pair: Output 3-4 = device channels 2 and 3
        e.add(dest_code(Out::Hw(1)).unwrap(), &[0.5; 4], &[0.25; 4], &mut out, 4);
        // a single output on Output 1: the main mix's left side
        e.add(dest_code(Out::HwMono(0)).unwrap(), &[0.5; 4], &[0.5; 4], &mut out, 4);
        assert!((out[0] - 0.7071).abs() < 1e-3 && out[1] == 0.0);
        e.finish(0.5, 4);
        assert_eq!(sample(&e.block, 2, 0), 0.25);
        assert_eq!(sample(&e.block, 3, 3), 0.125);
        assert_eq!(sample(&e.block, 5, 0), 0.0);
        // the next block starts empty
        e.finish(1.0, 4);
        assert!(e.block.is_empty());
    }

    #[test]
    fn solo_safe_ignores_master() {
        let mut e = EngineOuts::default();
        let o = OutStrip { solo_safe: true, ..Default::default() };
        e.pairs.insert(1, (o.gains(), o.solo_safe));
        let mut out = vec![0f32; 4];
        e.add(dest_code(Out::Hw(1)).unwrap(), &[0.5; 2], &[0.5; 2], &mut out, 2);
        e.finish(0.1, 2);
        assert_eq!(sample(&e.block, 2, 0), 0.5);
        // not safe: the Master pulls it down
        let o = OutStrip { volume_db: 0.0, ..Default::default() };
        e.pairs.insert(1, (o.gains(), o.solo_safe));
        e.add(dest_code(Out::Hw(1)).unwrap(), &[0.5; 2], &[0.5; 2], &mut out, 2);
        e.finish(0.1, 2);
        assert!((sample(&e.block, 2, 0) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn strip_gains_and_lines() {
        let o = OutStrip { volume_db: -6.0, pan: 1.0, mute: false, solo_safe: true };
        let (l, r) = o.gains();
        assert_eq!(l, 0.0);
        assert!((r - 0.501).abs() < 1e-2);
        assert_eq!(OutStrip::from_line(&o.to_line()), o);
        assert_eq!(OutStrip { mute: true, ..Default::default() }.gains(), (0.0, 0.0));
        let mut e = EngineOuts { stereo: (0.5, 1.0), ..Default::default() };
        let mut out = vec![1.0f32; 4];
        e.stereo(&mut out);
        assert_eq!(out, vec![0.5, 1.0, 0.5, 1.0]);
        e.finish(1.0, 2);
    }

    #[test]
    fn sidecar_round_trip() {
        let mut app = crate::tm::test_app();
        app.mix.x.outs.stereo.mute = true;
        app.mix.x.outs.pairs.insert(1, OutStrip { volume_db: -3.0, pan: 0.5, mute: false, solo_safe: true });
        app.auxes.push(crate::app::AuxStrip { name: "Aux 1".into(), bus: 0, volume_db: 0.0, pan: 0.0, mute: false, solo: false, inserts: Vec::new(), output: Out::Hw(1) });
        let text = sidecar_lines(&app);
        let mut b = crate::tm::test_app();
        b.auxes.push(crate::app::AuxStrip { name: "Aux 1".into(), bus: 0, volume_db: 0.0, pan: 0.0, mute: false, solo: false, inserts: Vec::new(), output: Out::Stereo });
        for l in text.lines() {
            let mut f = l.splitn(3, '\t');
            assert!(apply_sidecar_line(&mut b, f.next().unwrap(), f.next().unwrap(), f.next().unwrap_or("")));
        }
        assert_eq!(b.mix.x.outs, app.mix.x.outs);
        assert_eq!(b.auxes[0].output, Out::Hw(1));
    }

    #[test]
    fn pair_undo() {
        let mut app = crate::tm::test_app();
        set_pair(&mut app, 1, OutStrip { volume_db: -10.0, ..Default::default() });
        set_pair(&mut app, 1, OutStrip { volume_db: -12.0, ..Default::default() });
        assert_eq!(app.mix.x.outs.pair(1).volume_db, -12.0);
        // one drag, one step
        assert!(mixstate::undo(&mut app));
        assert_eq!(app.mix.x.outs.pair(1), OutStrip::default());
    }
}
