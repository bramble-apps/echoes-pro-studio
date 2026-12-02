//! Monk's panel: the monk at the left (MonkSynth's animation: a theme's strip of 30 frames,
//! column 0 the idle blink-and-shuffle, columns 1-4 the mouth by vowel while a note sounds),
//! then the vowel pad (X = vowel, oo-oh-ah-eh-ee along MonkSynth's spline; Y = voice
//! character, deep at the bottom) and knobs for Glide, Vibrato and its Rate, Volume, unison
//! Voices / Detune / Spread, the envelope, Breath, Echo and its Time, and Reverb. The bundled
//! monk frames are Bramble's own "Bramble Monk" (drawn by tool/make_monk_strip.py, in
//! MonkSynth's 30-frame layout). The classic Delay Lama art is never shipped: "Load Classic Theme from Delay
//! Lama DLL…" (right-click the monk) extracts it from the user's own copy of the freeware DLL
//! into ~/.config/bramble-studio/monk-themes/classic/ (MonkSynth's dll_extractor, ported).
//! The same panel shows in the plug-in window and in Smart Controls.

use std::path::{Path, PathBuf};

use egui::{pos2, vec2, Align2, Color32, ColorImage, Rect, Sense, Stroke, TextureHandle, TextureOptions};
use lg_synth::monk::p;

use crate::app::App;
use crate::menuscroll::ResponseFit as _;
use crate::synthui::{self, rgb, Pane, Skin};

const SKIN: Skin = Skin::new(0x3a2a20, 0x4a3426, 0xf0a640);
const SIZE: egui::Vec2 = egui::Vec2::new(952.0, 262.0);
/// The knob panel's columns start here (the monk's box is at the left of it).
const X0: f32 = 252.0;

pub fn window(app: &mut App, ctx: &egui::Context, t: usize) {
    sounding_to_ui(app, ctx, t);
    let acts = synthui::window(app, ctx, t, "Monk", SIZE, SKIN, &[], body);
    actions(app, ctx, &acts);
}

/// The same panel in the Smart Controls pane, scaled to fit `area`.
pub fn panel_in(app: &mut App, ui: &egui::Ui, area: Rect, t: usize) {
    sounding_to_ui(app, ui.ctx(), t);
    let acts = synthui::embedded(app, ui, area, t, "Monk", SIZE, SKIN, body);
    actions(app, ui.ctx(), &acts);
}

fn sounding_to_ui(app: &App, ctx: &egui::Context, t: usize) {
    let note = app.engine.lock().ok().and_then(|e| e.units.get(t)?.instrument.as_ref()?.as_any()?.downcast_ref::<lg_synth::monk::Monk>().map(|m| m.sounding())).flatten();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("monk-sounding", t)), note));
    // (the idle animation runs at MonkSynth's 100 ms tick)
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

fn actions(app: &mut App, ctx: &egui::Context, acts: &[String]) {
    for a in acts {
        if a == "monk-load-classic" {
            let Some(dll) = kn_ui::files::FileDialog::new().set_title("Load Classic Theme from Delay Lama DLL").add_filter("Delay Lama", &["dll", "DLL"]).pick_file() else { continue };
            match extract_classic(&dll, &themes_dir()) {
                Ok(n) => {
                    app.tell(format!("Classic theme loaded ({n} pictures)"));
                    set_theme(ctx, "classic");
                }
                Err(e) => app.tell(e),
            }
        }
    }
}

// ---- themes (only their monk frames are used) ----

/// Where the user's themes go (the classic one is extracted there).
pub fn themes_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_default();
    base.join("bramble-studio").join("monk-themes")
}

/// The bundled theme's files, by name.
fn bundled(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "monk-strip.png" => include_bytes!("../data/monk-themes/bramble/monk-strip.png").as_slice(),
        "theme.json" => include_bytes!("../data/monk-themes/bramble/theme.json").as_slice(),
        _ => return None,
    })
}

/// A string field of a theme.json ("name", "author" …).
pub fn json_field(json: &str, key: &str) -> Option<String> {
    let k = json.find(&format!("\"{key}\""))?;
    let rest = &json[k + key.len() + 2..];
    let rest = &rest[rest.find(':')? + 1..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')? + a;
    Some(rest[a..b].to_string())
}

/// A theme's name from its theme.json.
pub fn theme_name(json: &str) -> Option<String> {
    json_field(json, "name")
}

#[derive(Clone)]
struct Theme {
    key: String,
    credit: String,
    strip: Option<TextureHandle>,
}

fn read(key: &str, name: &str) -> Option<Vec<u8>> {
    if key == "bramble" {
        return bundled(name).map(|b| b.to_vec());
    }
    std::fs::read(themes_dir().join(key).join(name)).ok()
}

fn chosen(ctx: &egui::Context) -> String {
    let c: Option<String> = ctx.data(|d| d.get_temp(egui::Id::unique("monk-theme")));
    // (MonkSynth: the classic theme once it's been extracted)
    c.unwrap_or_else(|| if themes_dir().join("classic").join("monk-strip.png").exists() { "classic".into() } else { "bramble".into() })
}

fn set_theme(ctx: &egui::Context, key: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique("monk-theme"), key.to_string());
        d.remove::<Theme>(egui::Id::unique("monk-theme-tex"));
    });
}

fn theme(ctx: &egui::Context) -> Theme {
    let key = chosen(ctx);
    let id = egui::Id::unique("monk-theme-tex");
    if let Some(t) = ctx.data(|d| d.get_temp::<Theme>(id)).filter(|t| t.key == key) {
        return t;
    }
    let json = read(&key, "theme.json").map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let name = theme_name(&json).unwrap_or_else(|| key.clone());
    let credit = match json_field(&json, "author") {
        Some(a) => format!("{name} by {a}"),
        None => name,
    };
    let strip = read(&key, "monk-strip.png").or_else(|| bundled("monk-strip.png").map(|b| b.to_vec())).and_then(|bytes| {
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        Some(ctx.load_texture(format!("monk-{key}-strip"), ci, TextureOptions::LINEAR))
    });
    let t = Theme { key, credit, strip };
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The installed themes (key, name): the bundled one, then the user's folders.
fn installed() -> Vec<(String, String)> {
    let mut out = vec![("bramble".to_string(), "Bramble Monk".to_string())];
    if let Ok(rd) = std::fs::read_dir(themes_dir()) {
        let mut v: Vec<(String, String)> = rd
            .flatten()
            .filter_map(|e| {
                let key = e.file_name().to_string_lossy().into_owned();
                let json = std::fs::read_to_string(e.path().join("theme.json")).ok()?;
                Some((key.clone(), theme_name(&json).unwrap_or(key)))
            })
            .filter(|x| x.0 != "bramble")
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        out.extend(v);
    }
    out
}

// ---- the monk's frames (MonkSynth's monk_view) ----

const COLUMN_W: f32 = 314.0;
const FRAME: f32 = 311.0;
const ROWS: usize = 6;
const FRAMES: usize = 30;
const HOLD_TICKS: u64 = 48;
const SHUFFLE: [usize; 24] = [5, 3, 4, 3, 2, 1, 0, 1, 5, 3, 4, 3, 5, 1, 0, 1, 2, 3, 4, 3, 5, 1, 0, 1];

/// The frame shown: while a note sounds the vowel's (6..29), else the idle loop at `tick`
/// (100 ms ticks since the last note ended): hold with two blinks, then the shuffle.
pub fn frame(vowel: f32, sounding: bool, tick: u64) -> usize {
    if sounding {
        return 6 + (vowel.clamp(0.0, 1.0) * 23.0 + 0.5) as usize;
    }
    if tick < HOLD_TICKS {
        return if (14..17).contains(&tick) || (31..34).contains(&tick) { 2 } else { 5 };
    }
    SHUFFLE[((tick - HOLD_TICKS) / 2) as usize % SHUFFLE.len()]
}

fn frame_uv(k: usize, size: egui::Vec2) -> Rect {
    let k = k.min(FRAMES - 1);
    let (col, row) = ((k / ROWS) as f32, (k % ROWS) as f32);
    let (x, y) = (col * COLUMN_W, row * FRAME);
    Rect::from_min_max(pos2(x / size.x, y / size.y), pos2((x + FRAME) / size.x, (y + FRAME) / size.y))
}

fn share(pn: &Pane, id: u32) -> f32 {
    pn.params.iter().find(|q| q.id == id).map_or(0.0, |q| ((pn.get(id) - q.min) / (q.max - q.min).max(1e-6)).clamp(0.0, 1.0))
}

/// The monk's box: the animated frame, the theme's credit, the theme menu on right-click.
fn monk(pn: &mut Pane) {
    let ctx = pn.ui.ctx().clone();
    let th = theme(&ctx);
    pn.group(10.0, 10.0, 232.0, 242.0, "MONK");
    let box_r = pn.rect(10.0, 10.0, 232.0, 242.0);
    let r = pn.rect(26.0, 28.0, 200.0, 200.0);
    let pt = pn.painter();
    pt.rect_filled(r, 6.0, rgb(0x241912));
    let sounding: Option<u8> = ctx.data(|d| d.get_temp(egui::Id::unique(("monk-sounding", pn.t)))).flatten();
    let now = ctx.input(|i| i.time);
    let since_id = egui::Id::unique(("monk-idle-since", pn.t));
    let since: f64 = ctx.data(|d| d.get_temp(since_id)).unwrap_or(now);
    if sounding.is_some() || ctx.data(|d| d.get_temp::<f64>(since_id)).is_none() {
        ctx.data_mut(|d| d.insert_temp(since_id, now));
    }
    let tick = ((now - since).max(0.0) * 10.0) as u64;
    let k = frame(share(pn, p::VOWEL), sounding.is_some(), tick);
    match &th.strip {
        Some(t) => {
            pt.with_clip_rect(r).image(t.id(), r, frame_uv(k, t.size_vec2()), Color32::WHITE);
        }
        None => {
            pt.text(r.center(), Align2::CENTER_CENTER, "Monk", crate::look::regular(20.0), pn.skin.dim);
        }
    }
    let mut credit = th.credit.clone();
    while credit.chars().count() > 34 {
        credit.pop();
    }
    pn.text(126.0, 241.0, Align2::CENTER_CENTER, &credit, 9.5, pn.skin.dim);
    let resp = pn.ui.interact(box_r, pn.id("monk-anim", 0), Sense::click()).on_hover_text(format!("Theme: {} (right-click for themes)", th.credit));
    let mut pick: Option<String> = None;
    let mut load = false;
    let cur = th.key.clone();
    resp.context_menu_fit(|ui| {
        for (key, name) in installed() {
            if ui.radio(cur == key, name).clicked() {
                pick = Some(key);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Load Classic Theme from Delay Lama DLL…").clicked() {
            load = true;
            ui.close();
        }
    });
    if let Some(k) = pick {
        set_theme(&ctx, &k);
    }
    if load {
        pn.actions.push("monk-load-classic".into());
    }
}

fn body(pn: &mut Pane) {
    monk(pn);
    let x0 = X0;
    pn.group(x0 + 10.0, 10.0, 242.0, 242.0, "VOWEL");
    let r = pn.rect(x0 + 22.0, 30.0, 218.0, 210.0);
    let resp = pn.ui.interact(r, pn.id("pad", 0), Sense::click_and_drag());
    if let Some(m) = resp.interact_pointer_pos() {
        let x = ((m.x - r.min.x) / r.width()).clamp(0.0, 1.0);
        let y = 1.0 - ((m.y - r.min.y) / r.height()).clamp(0.0, 1.0);
        pn.put(p::VOWEL, x);
        pn.put(p::VOICE, y);
    }
    let (x, y) = (pn.get(p::VOWEL), pn.get(p::VOICE));
    let pt = pn.painter();
    pt.rect_filled(r, 6.0, rgb(0x241912));
    for k in 1..4 {
        let gx = r.min.x + r.width() * k as f32 / 4.0;
        let gy = r.min.y + r.height() * k as f32 / 4.0;
        pt.line_segment([pos2(gx, r.min.y), pos2(gx, r.max.y)], Stroke::new(1.0, rgb(0x3a2a20)));
        pt.line_segment([pos2(r.min.x, gy), pos2(r.max.x, gy)], Stroke::new(1.0, rgb(0x3a2a20)));
    }
    for (k, v) in ["oo", "oh", "ah", "eh", "ee"].iter().enumerate() {
        pt.text(pos2(r.min.x + 10.0 + (r.width() - 20.0) * k as f32 / 4.0, r.max.y - 10.0), Align2::CENTER_CENTER, v, crate::look::regular(10.0), pn.skin.dim);
    }
    pt.text(r.min + vec2(6.0, 8.0), Align2::LEFT_CENTER, "high", crate::look::regular(9.5), pn.skin.dim);
    pt.text(pos2(r.min.x + 6.0, r.max.y - 24.0), Align2::LEFT_CENTER, "deep", crate::look::regular(9.5), pn.skin.dim);
    let c = pos2(r.min.x + x * r.width(), r.max.y - y * r.height());
    pt.circle_filled(c, 11.0, pn.skin.accent.gamma_multiply(0.35));
    pt.circle_filled(c, 6.0, pn.skin.accent);
    pt.circle_stroke(c, 6.0, Stroke::new(1.0, Color32::WHITE));

    pn.group(x0 + 262.0, 10.0, 210.0, 116.0, "VOICE");
    for (k, (id, l)) in [(p::GLIDE, "Glide"), (p::VIBRATO, "Vibrato"), (p::VIB_RATE, "Rate"), (p::VOLUME, "Volume")].into_iter().enumerate() {
        pn.knob(x0 + 289.0 + k as f32 * 51.0, 36.0, 36.0, id, l);
    }
    pn.group(x0 + 262.0, 136.0, 210.0, 116.0, "CHOIR");
    pn.knob(x0 + 297.0, 158.0, 44.0, p::VOICES, "Voices");
    pn.knob(x0 + 367.0, 158.0, 44.0, p::DETUNE, "Detune");
    pn.knob(x0 + 437.0, 158.0, 44.0, p::SPREAD, "Spread");

    pn.group(x0 + 482.0, 10.0, 208.0, 116.0, "ENVELOPE");
    for (k, (id, l)) in [(p::ATTACK, "Attack"), (p::DECAY, "Decay"), (p::SUSTAIN, "Sustain"), (p::RELEASE, "Release")].into_iter().enumerate() {
        pn.knob(x0 + 509.0 + k as f32 * 51.0, 36.0, 36.0, id, l);
    }
    pn.group(x0 + 482.0, 136.0, 208.0, 116.0, "SPACE");
    for (k, (id, l)) in [(p::BREATH, "Breath"), (p::ECHO_MIX, "Echo"), (p::ECHO_RATE, "Time"), (p::REVERB, "Reverb")].into_iter().enumerate() {
        pn.knob(x0 + 509.0 + k as f32 * 51.0, 162.0, 36.0, id, l);
    }
}

// ---- the classic theme's import (MonkSynth's dll_extractor, MIT) ----

const DLL_SIZE: usize = 3_719_168;
const DLL_CRC: u32 = 0x9B0E_96C2;

#[derive(Clone, Copy)]
enum Key {
    Opaque,
    White,
    TopLeft,
}

/// The bitmaps at their places in the one known Delay Lama DLL: offset, file, size, depth, keying.
const RESOURCES: [(usize, &str, u32, u32, u32, Key); 8] = [
    (0x00E1B0, "background.png", 360, 510, 8, Key::Opaque),
    (0x03B310, "monk-strip.png", 1570, 1866, 8, Key::Opaque),
    (0x3079A8, "fader-right-sm.png", 10, 10, 24, Key::White),
    (0x307B18, "fader-down-sm.png", 10, 10, 24, Key::White),
    (0x307C88, "fader-down-large.png", 20, 17, 24, Key::White),
    (0x3080B0, "knob-left.png", 50, 3000, 8, Key::TopLeft),
    (0x32E640, "knob-right.png", 50, 3000, 8, Key::TopLeft),
    (0x354BD0, "info.png", 253, 275, 24, Key::Opaque),
];

pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, e) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 != 0 { 0xEDB8_8320 } else { 0 };
        }
        *e = c;
    }
    !data.iter().fold(!0u32, |c, &b| table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8))
}

fn rd32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// A bottom-up (or top-down) DIB at the start of `dib` as RGBA; every offset checked.
pub fn dib_to_rgba(dib: &[u8], w: u32, h: u32, bpp: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || dib.len() < 40 || rd32(dib, 0) != 40 {
        return None;
    }
    let pal_n = if bpp <= 8 {
        let used = rd32(dib, 32);
        let max = 1u32 << bpp;
        if used > max {
            return None;
        }
        if used != 0 { used } else { max }
    } else {
        0
    } as usize;
    let pal = 40;
    let px = pal + pal_n * 4;
    let row = (w as usize * bpp as usize).div_ceil(32) * 4;
    if px + row * h as usize > dib.len() {
        return None;
    }
    let bottom_up = (rd32(dib, 8) as i32) > 0;
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        let src = if bottom_up { h as usize - 1 - y } else { y };
        let r0 = px + src * row;
        for x in 0..w as usize {
            let (r, g, b) = match bpp {
                24 => (dib[r0 + x * 3 + 2], dib[r0 + x * 3 + 1], dib[r0 + x * 3]),
                8 => {
                    let i = dib[r0 + x] as usize;
                    if i < pal_n { (dib[pal + i * 4 + 2], dib[pal + i * 4 + 1], dib[pal + i * 4]) } else { (0, 0, 0) }
                }
                _ => (128, 128, 128),
            };
            let d = (y * w as usize + x) * 4;
            out[d..d + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Some(out)
}

fn key_out(rgba: &mut [u8], k: Key) {
    let key = match k {
        Key::Opaque => return,
        Key::White => [255, 255, 255],
        Key::TopLeft => [rgba[0], rgba[1], rgba[2]],
    };
    for p in rgba.chunks_exact_mut(4) {
        if p[..3] == key {
            p.copy_from_slice(&[0, 0, 0, 0]);
        }
    }
}

/// Extracts the classic theme from the user's Delay Lama DLL into `<dir>/classic/`; the number
/// of pictures written, or what went wrong.
pub fn extract_classic(dll: &Path, dir: &Path) -> Result<usize, String> {
    let data = std::fs::read(dll).map_err(|e| format!("Couldn't open the DLL ({e})"))?;
    if data.len() != DLL_SIZE {
        return Err("That isn't the Delay Lama DLL (its size doesn't match)".into());
    }
    if crc32(&data) != DLL_CRC {
        return Err("That isn't the Delay Lama DLL (its checksum doesn't match)".into());
    }
    let out = dir.join("classic");
    std::fs::create_dir_all(&out).map_err(|e| format!("Couldn't make the theme folder ({e})"))?;
    let mut n = 0;
    for (off, file, w, h, bpp, key) in RESOURCES {
        let Some(mut rgba) = data.get(off..).and_then(|d| dib_to_rgba(d, w, h, bpp)) else { continue };
        key_out(&mut rgba, key);
        if image::RgbaImage::from_raw(w, h, rgba).is_some_and(|img| img.save(out.join(file)).is_ok()) {
            n += 1;
        }
    }
    if n == 0 {
        let _ = std::fs::remove_dir_all(&out);
        return Err("Couldn't extract the pictures from the DLL".into());
    }
    let json = "{\n  \"name\": \"Classic Delay Lama\",\n  \"author\": \"AudioNerdz\",\n  \"version\": \"1.0\",\n  \"description\": \"Artwork extracted from the original Delay Lama VST plugin (2002).\",\n  \"url\": \"http://www.audionerdz.nl/\"\n}\n";
    let _ = std::fs::write(out.join("theme.json"), json);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_follow_monksynth() {
        // a note: the vowel picks across columns 1-4
        assert_eq!(frame(0.0, true, 0), 6);
        assert_eq!(frame(1.0, true, 0), 29);
        // idle: hold (frame 5), blinks at 1.4 s and 3.1 s, then the shuffle
        assert_eq!(frame(0.5, false, 0), 5);
        assert_eq!(frame(0.5, false, 15), 2);
        assert_eq!(frame(0.5, false, 48), 5);
        assert_eq!(frame(0.5, false, 50), 3);
        let uv = frame_uv(7, vec2(1570.0, 1866.0));
        assert!((uv.min.x - 314.0 / 1570.0).abs() < 1e-6 && (uv.min.y - 311.0 / 1866.0).abs() < 1e-6);
    }

    #[test]
    fn bundled_theme() {
        assert!(bundled("monk-strip.png").is_some_and(|b| image::load_from_memory(b).is_ok()));
        let json = String::from_utf8_lossy(bundled("theme.json").unwrap()).into_owned();
        assert_eq!(theme_name(&json).as_deref(), Some("Bramble Monk"));
        assert_eq!(json_field(&json, "author").as_deref(), Some("Bramble Apps"));
        // the monk's box ends before the knob panel's first column
        assert!(10.0 + 232.0 <= X0 + 10.0 && X0 + 690.0 <= SIZE.x);
    }

    #[test]
    fn dib_import() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // a 2 x 2, 24-bit bottom-up DIB: blue, white / red, green (top row last in the file)
        let mut d = vec![0u8; 40];
        d[0] = 40;
        d[8] = 2;
        d.extend([0, 0, 255, 0, 255, 0, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0]);
        let mut px = dib_to_rgba(&d, 2, 2, 24).unwrap();
        assert_eq!(&px[0..4], &[0, 0, 255, 255]);
        assert_eq!(&px[4..8], &[255, 255, 255, 255]);
        assert_eq!(&px[8..12], &[255, 0, 0, 255]);
        key_out(&mut px, Key::White);
        assert_eq!(&px[4..8], &[0, 0, 0, 0]);
        // short data or a wrong size: refused
        assert!(dib_to_rgba(&d[..50], 2, 2, 24).is_none());
        let tmp = std::env::temp_dir().join("lg-monk-not-a-dll");
        let _ = std::fs::write(&tmp, b"nope");
        assert!(extract_classic(&tmp, &tmp.with_extension("out")).is_err());
        let _ = std::fs::remove_file(&tmp);
    }
}
