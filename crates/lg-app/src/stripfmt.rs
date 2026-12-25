//! Plug-in formats on track and aux channel strips ("Plug-in formats overview", "Surround
//! effects", "Set the channel strip output format"): the plug-in menu's format submenu for
//! each plug-in (Mono, Stereo, Mono -> Stereo, Dual Mono, Mono / Stereo to the project's
//! surround format, the surround format itself, Multi Mono; Option-click: all of them), the
//! format each insert is saved with (Plugin::format, in the project's settings), the strip's
//! format from each insert on, and the engine side: a strip turns surround after a "to
//! surround" plug-in (or from its surround instrument / input), later plug-ins process every
//! channel (natively or Multi Mono), and the channels reach the surround master; a surround
//! strip routed to a stereo output is folded down automatically.

use eframe::egui;
use lg_core::plugin::Plugin;
use lg_dsp::surround::{Ch, Format};
use lg_fx::plugfmt::{self as pf, Pf, Strip};

use crate::app::App;
use crate::audio::{Out, Units};

pub use crate::surround_ui::FMT_SEP;

pub const COMMANDS: &[&str] = &["Dual Mono", "Multi Mono", "Mono -> Stereo"];

/// The project's surround format (None: not a surround project).
fn project(app: &App) -> Option<Format> {
    crate::surround::active(app).then_some(app.sur.format)
}

/// An ES2 / Sculpture / Sampler surround instance renders into the bed (surround_inst.rs,
/// instfmt.rs).
fn surround_instrument(app: &App, s: usize) -> bool {
    s < crate::mixer::AUX && crate::instfmt::is_surround(app, s)
}

/// The strip's format at its first insert.
pub fn strip_start(app: &App, s: usize) -> Strip {
    use lg_fx::avail::Fmt;
    // (the instrument slot's Mono / Stereo instance decides an instrument strip's format)
    if let Some(st) = (s < crate::mixer::AUX).then(|| crate::instfmt::strip_start(app, s)).flatten() {
        return st;
    }
    match crate::fxformat::fmt(app, s) {
        Fmt::Mono => Strip::Mono,
        Fmt::Surround => project(app).map_or(Strip::Stereo, Strip::Surround),
        _ if surround_instrument(app, s) => project(app).map_or(Strip::Stereo, Strip::Surround),
        _ => Strip::Stereo,
    }
}

/// What decides the formats plug-in `name` is offered in at a point of the strip.
fn ctx(app: &App, s: usize, strip: Strip, name: &str, alt: bool) -> pf::Ctx {
    let project = project(app);
    let native = match strip {
        Strip::Surround(f) => lg_fx::natsur::widest(name, f).is_some(),
        _ => project.is_some_and(|p| lg_fx::natsur::widest(name, p).is_some()),
    };
    pf::Ctx { strip, project, to_surround: crate::mixstate::output_of(app, s) == Out::Surround, instrument: false, native, alt }
}

/// The formats the submenu lists for `name` (first: the default), a native format narrowed to
/// what the plug-in supports (Delay Designer on 7.1.4: 7.1).
pub fn formats(c: &pf::Ctx, name: &str) -> Vec<Pf> {
    let mut v: Vec<Pf> = Vec::new();
    for f in pf::available(c) {
        let f = match f {
            Pf::Surround(x) => match lg_fx::natsur::widest(name, x) {
                Some(w) => Pf::Surround(w),
                None => continue,
            },
            // (a "to surround" version exists only for plug-ins with a native surround one)
            Pf::MonoToSurround | Pf::StereoToSurround if !c.native => continue,
            f => f,
        };
        if !v.contains(&f) {
            v.push(f);
        }
    }
    v
}

/// The format insert `u` runs in on a strip of format `strip`.
pub fn effective(c: &pf::Ctx, u: &Plugin) -> Pf {
    pf::decode(u.format).unwrap_or_else(|| formats(c, &u.name).first().copied().unwrap_or(Pf::Stereo))
}

/// The strip's format at insert slot `k` (after the inserts above it).
pub fn strip_at(app: &App, s: usize, k: usize) -> Strip {
    let mut st = strip_start(app, s);
    for u in crate::mixstate::inserts(app, s).iter().take(k) {
        st = after(app, s, st, u);
    }
    st
}

fn after(app: &App, s: usize, st: Strip, u: &Plugin) -> Strip {
    let c = ctx(app, s, st, &u.name, false);
    let f = effective(&c, u);
    let mut next = pf::strip_after(st, f, c.project);
    // (a plug-in that is mono-to-stereo by nature, such as Stereo Delay)
    if next == Strip::Mono && lg_fx::avail::mono_to_stereo(&u.name) {
        next = Strip::Stereo;
    }
    next
}

/// The strip's output format after all its inserts (the format shown on the strip).
pub fn strip_out(app: &App, s: usize) -> Strip {
    strip_at(app, s, usize::MAX)
}

/// The insert list the engine runs for strip `s`: plug-in names with the format they run in
/// (`name` FMT_SEP code) wherever it is not the plain mono / stereo version.
pub fn engine_inserts(app: &App, s: usize) -> Vec<(String, Vec<f32>)> {
    let mut st = strip_start(app, s);
    let mut v = Vec::new();
    for u in crate::mixstate::inserts(app, s) {
        let c = ctx(app, s, st, &u.name, false);
        let f = effective(&c, &u);
        let name = match f {
            Pf::Mono | Pf::Stereo | Pf::MonoToStereo if u.format == 0 => crate::substitution::engine_effect(app, &u),
            f => format!("{}{FMT_SEP}{}", crate::substitution::engine_effect(app, &u), pf::encode(f)),
        };
        v.push((name, u.params.clone()));
        st = after(app, s, st, &u);
    }
    v
}

/// A name from the engine list: the plug-in and its format.
pub fn split(name: &str) -> (&str, Option<Pf>) {
    match name.split_once(FMT_SEP) {
        Some((n, code)) => (n, code.parse().ok().and_then(pf::decode)),
        None => (name, None),
    }
}

/// Builds an engine insert from its list name (audio.rs build_inserts).
pub fn build(name: &str, rate: f32) -> Option<Box<dyn lg_dsp::Effect>> {
    let (base, f) = split(name);
    if f.is_none() {
        return crate::units::effect(base, rate);
    }
    let n = base.to_string();
    let u = lg_fx::natsur::unit(base, f, Box::new(move || crate::units::effect(&n, rate)))?;
    Some(match f {
        // (a narrower native format on a wider bus: down- and upmixed around it)
        Some(Pf::Surround(x)) => Box::new(pf::FormatAdapter::new(u, x.channels().to_vec())),
        _ => u,
    })
}

/// The stereo signal spread onto the bed for a "to surround" plug-in: mono to the centre (or
/// the front pair without one), stereo to the front left and right.
fn spread(f: Pf, bed: Format, l: &[f32], r: &[f32]) -> Vec<Vec<f32>> {
    let n = l.len();
    let mut chans = vec![vec![0f32; n]; bed.n()];
    let (li, ri, ci) = (bed.index(Ch::L), bed.index(Ch::R), bed.index(Ch::C));
    match (f, ci) {
        (Pf::MonoToSurround, Some(c)) => {
            for i in 0..n {
                chans[c][i] = 0.5 * (l[i] + r[i]);
            }
        }
        _ => {
            if let (Some(a), Some(b)) = (li, ri) {
                chans[a][..n].copy_from_slice(l);
                chans[b][..n].copy_from_slice(&r[..n]);
            }
        }
    }
    chans
}

/// Runs a strip's inserts (audio.rs run_inserts, with formats): stereo up to a "to surround"
/// plug-in (or from the start when `sur` holds a surround instrument's channels), every channel
/// after it; the channels are left in `sur` (bed order) and their fold in `l` / `r` for the
/// strip's meters, sends and a stereo output. Returns the largest gain reduction.
pub fn run(u: &mut Units, bypass: &[bool], l: &mut [f32], r: &mut [f32], at: lg_dsp::Transport, sur: &mut Option<Vec<Vec<f32>>>, bed: Option<Format>) -> f32 {
    let mut gr = 0f32;
    let mut multi: Option<(Vec<Vec<f32>>, Vec<Ch>)> = match (sur.take(), bed) {
        (Some(c), Some(f)) => Some((c, f.channels().to_vec())),
        _ => None,
    };
    let mut touched = false;
    for (fx, k) in u.inserts.iter_mut().zip(u.insert_index.iter()) {
        if bypass.get(*k).copied().unwrap_or(false) {
            continue;
        }
        fx.set_transport(at);
        let f = u.inserts_for.get(*k).and_then(|n| split(n).1);
        if multi.is_none() {
            if let (Some(x @ (Pf::MonoToSurround | Pf::StereoToSurround)), Some(b)) = (f, bed) {
                multi = Some((spread(x, b, l, r), b.channels().to_vec()));
            }
        }
        match multi.as_mut() {
            Some((chans, layout)) => {
                touched = true;
                if !fx.process_surround(chans, layout) {
                    // (a plain stereo unit on a surround strip: the front pair)
                    let (a, b) = (layout.iter().position(|c| *c == Ch::L), layout.iter().position(|c| *c == Ch::R));
                    if let (Some(a), Some(b)) = (a, b) {
                        let (lo, hi) = chans.split_at_mut(b.max(a));
                        let (x, y) = if a < b { (&mut lo[a], &mut hi[0]) } else { (&mut hi[0], &mut lo[b]) };
                        fx.process(x, y);
                    }
                }
            }
            None => fx.process(l, r),
        }
        gr = gr.max(fx.gain_reduction());
    }
    for x in l.iter_mut().chain(r.iter_mut()) {
        if !x.is_finite() {
            *x = 0.0;
        }
    }
    if let (Some((chans, layout)), Some(b)) = (multi, bed) {
        // back in the bed's channel order (a plug-in may have changed the layout)
        let n = l.len();
        let out: Vec<Vec<f32>> = b.channels().iter().map(|c| layout.iter().position(|x| x == c).and_then(|i| chans.get(i).cloned()).unwrap_or_else(|| vec![0.0; n])).collect();
        if touched {
            l.fill(0.0);
            r.fill(0.0);
            crate::surround_inst::fold(b, &out, l, r);
        }
        *sur = Some(out);
    }
    gr
}

/// The format submenu of plug-in `name` in a track or aux strip's plug-in menu: the formats
/// for the strip's format at the slot (Option-click: every format). Returns the pick as the
/// name to insert (`name` FMT_SEP code; plain `name` for the default).
pub fn submenu(ui: &mut egui::Ui, c: &pf::Ctx, name: &str, picked: &mut Option<Option<String>>) {
    let alt = ui.input(|i| i.modifiers.alt);
    let c = pf::Ctx { alt, ..*c };
    let list = formats(&c, name);
    let first = formats(&pf::Ctx { alt: false, ..c }, name).first().copied();
    for f in list {
        if ui.button(pf::name(f, c.project)).clicked() {
            *picked = Some(Some(if Some(f) == first { name.to_string() } else { format!("{name}{FMT_SEP}{}", pf::encode(f)) }));
            ui.close();
        }
    }
}

/// The plug-in menu's context for slot `k` of strip `s` (mixer.rs plugin_menu).
pub fn menu_ctx(app: &App, s: usize, k: usize) -> pf::Ctx {
    ctx(app, s, strip_at(app, s, k), "", false)
}

/// The context for one plug-in (its native surround version decides some formats).
pub fn for_plugin(app_ctx: &pf::Ctx, name: &str) -> pf::Ctx {
    let native = match app_ctx.strip {
        Strip::Surround(f) => lg_fx::natsur::widest(name, f).is_some(),
        _ => app_ctx.project.is_some_and(|p| lg_fx::natsur::widest(name, p).is_some()),
    };
    pf::Ctx { native, ..*app_ctx }
}

/// The short label of a strip format (the format button: "Mono", "Stereo", "5.1").
pub fn label(st: Strip) -> String {
    match st {
        Strip::Mono => "Mono".into(),
        Strip::Stereo => "Stereo".into(),
        Strip::Surround(f) => f.short().into(),
    }
}

// ---- saved with the project ----------------------------------------------------------------------

const KEY: &str = "Plug-in Format / ";

/// The inserts' formats as project settings lines ("Plug-in Format / <strip>" = codes).
pub fn to_values(app: &App) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let strips = (0..n).chain((0..app.auxes.len()).map(|a| crate::mixer::AUX + a));
    for s in strips {
        let list = crate::mixstate::inserts(app, s);
        if list.iter().any(|u| u.format != 0) {
            v.push((format!("{KEY}{s}"), list.iter().map(|u| u.format.to_string()).collect::<Vec<_>>().join(",")));
        }
    }
    v
}

/// Before the project settings are written.
pub fn store(app: &mut App) {
    crate::surwinsets::store(app);
    let vals = to_values(app);
    app.proj.0.retain(|k, _| !k.starts_with(KEY));
    for (k, v) in vals {
        app.proj.0.insert(k, v);
    }
}

/// A project opened: the inserts get their saved formats back.
pub fn after_open(app: &mut App) {
    let saved: Vec<(usize, Vec<u32>)> = app.proj.0.iter().filter_map(|(k, v)| Some((k.strip_prefix(KEY)?.parse().ok()?, v.split(',').map(|x| x.parse().unwrap_or(0)).collect()))).collect();
    for (s, codes) in saved {
        let dirty = app.dirty;
        crate::mixstate::edit_inserts(app, s, |list| {
            for (u, c) in list.iter_mut().zip(&codes) {
                u.format = *c;
            }
        });
        app.dirty = dirty;
    }
    crate::surwinsets::after_open(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(f: Format) -> Strip {
        Strip::Surround(f)
    }

    #[test]
    fn stereo_strip_formats() {
        let c = pf::Ctx { strip: Strip::Stereo, project: None, to_surround: false, instrument: false, native: false, alt: false };
        assert_eq!(formats(&c, "Compressor"), vec![Pf::Stereo, Pf::DualMono]);
        let c = pf::Ctx { strip: Strip::Mono, ..c };
        assert_eq!(formats(&c, "Compressor"), vec![Pf::Mono, Pf::MonoToStereo]);
    }

    #[test]
    fn surround_routed_strip_offers_to_surround_for_native_plugins_only() {
        let c = pf::Ctx { strip: Strip::Stereo, project: Some(Format::S51), to_surround: true, instrument: false, native: true, alt: false };
        let v = formats(&c, "Space Designer");
        assert!(v.contains(&Pf::StereoToSurround));
        assert_eq!(pf::name(Pf::StereoToSurround, c.project), "Stereo to 5.1");
        let c2 = pf::Ctx { native: false, ..c };
        assert!(!formats(&c2, "Compressor").contains(&Pf::StereoToSurround));
    }

    #[test]
    fn surround_strip_native_or_multi_mono_and_narrowed() {
        let c = pf::Ctx { strip: st(Format::S714), project: Some(Format::S714), to_surround: true, instrument: false, native: true, alt: false };
        assert_eq!(formats(&c, "Delay Designer"), vec![Pf::Surround(Format::S71), Pf::MultiMono]);
        assert_eq!(formats(&c, "Chorus")[0], Pf::Surround(Format::S714));
        let c = pf::Ctx { native: false, ..c };
        assert_eq!(formats(&c, "Compressor"), vec![Pf::MultiMono]);
    }

    #[test]
    fn split_and_build() {
        let n = format!("Gain{FMT_SEP}{}", pf::encode(Pf::DualMono));
        assert_eq!(split(&n), ("Gain", Some(Pf::DualMono)));
        assert_eq!(split("Gain"), ("Gain", None));
        let u = build(&n, 48000.0).unwrap();
        assert!(u.params().iter().any(|p| p.id == lg_fx::surround::MM_PANE));
        assert!(build("Gain", 48000.0).is_some());
    }

    #[test]
    fn engine_turns_surround_after_a_to_surround_plugin() {
        let mut u = Units::default();
        let name = format!("Chorus{FMT_SEP}{}", pf::encode(Pf::StereoToSurround));
        u.inserts = vec![build(&name, 48000.0).unwrap(), build(&format!("Gain{FMT_SEP}{}", pf::encode(Pf::MultiMono)), 48000.0).unwrap()];
        u.insert_index = vec![0, 1];
        u.inserts_for = vec![name, format!("Gain{FMT_SEP}1")];
        let mut l: Vec<f32> = (0..256).map(|i| (i as f32 * 0.05).sin()).collect();
        let mut r = l.clone();
        let mut sur = None;
        run(&mut u, &[], &mut l, &mut r, lg_dsp::Transport::default(), &mut sur, Some(Format::S51));
        let ch = sur.expect("surround channels");
        assert_eq!(ch.len(), 6);
        assert!(ch[Format::S51.index(Ch::L).unwrap()].iter().any(|x| *x != 0.0));
        assert!(l.iter().any(|x| *x != 0.0));
        // without a surround bed the strip stays stereo
        let mut sur = None;
        run(&mut u, &[], &mut l, &mut r, lg_dsp::Transport::default(), &mut sur, None);
        assert!(sur.is_none());
    }

    #[test]
    fn stereo_formats_keep_plain_engine_names() {
        assert_eq!(split("Compressor").1, None);
        let c = pf::Ctx { strip: Strip::Stereo, project: None, to_surround: false, instrument: false, native: false, alt: false };
        let u = crate::mixstate::new_plugin("Compressor");
        assert_eq!(effective(&c, &u), Pf::Stereo);
        let u = crate::mixstate::new_plugin(&format!("Compressor{FMT_SEP}{}", pf::encode(Pf::DualMono)));
        assert_eq!(u.format, pf::encode(Pf::DualMono));
        assert_eq!(effective(&c, &u), Pf::DualMono);
    }
}
