//! The instrument slot's format submenu ("Surround effects", "Set the channel strip output
//! format", "Use multi-output instruments"): each instrument offers Stereo (the default), Mono,
//! the project's surround format for the instruments that have a surround version (ES2,
//! Sculpture, Sampler) and Multi Output where the instrument has one. The instrument channel
//! strip adopts the channel format of the inserted instrument: a mono instance makes a mono
//! strip (its output summed), a surround instance a surround strip routed to the surround
//! output, its voices placed in the bed (lg-synth surround_place). The choice is saved with
//! the project ("Instrument Format / <track>").

use eframe::egui;
use lg_dsp::surround::Format;
use lg_fx::plugfmt::{self as pf, Pf, Strip};

use crate::app::App;
use crate::audio::Out;

const KEY: &str = "Instrument Format / ";

/// The engine's codes per track: what the instrument renders as.
pub const AUTO: u8 = 0;
pub const MONO: u8 = 1;
pub const STEREO: u8 = 2;
pub const SURROUND: u8 = 3;

/// The instruments with a surround version.
pub fn has_surround(name: &str) -> bool {
    name.contains("ES2") || name.contains("Sculpture") || name == "Sampler"
}

/// The formats the slot's submenu lists for instrument `name` (first: the default), the
/// surround one only in a surround project.
pub fn formats(name: &str, project: Option<Format>) -> Vec<Pf> {
    let c = pf::Ctx { strip: Strip::Stereo, project: project.filter(|_| has_surround(name)), to_surround: false, instrument: true, native: true, alt: false };
    pf::available(&c)
}

fn code(f: Pf) -> u8 {
    match f {
        Pf::Mono => MONO,
        Pf::Surround(_) => SURROUND,
        _ => STEREO,
    }
}

/// The track's chosen format (AUTO: none chosen; an older project).
pub fn chosen(app: &App, t: usize) -> u8 {
    app.proj.0.get(&format!("{KEY}{t}")).and_then(|v| v.parse().ok()).unwrap_or(AUTO)
}

/// The submenu items of instrument `name`: one button per format. Returns the pick.
pub fn items(ui: &mut egui::Ui, name: &str, project: Option<Format>) -> Option<Pf> {
    let mut pick = None;
    for f in formats(name, project) {
        if ui.button(pf::name(f, project)).clicked() {
            pick = Some(f);
            ui.close();
        }
    }
    pick
}

/// The slot menu put instrument `name` on track `t` in format `f`: saved, and a surround
/// instance routes the strip to the surround output (a mono or stereo one leaves a surround
/// output to the strip's surround panner).
pub fn picked(app: &mut App, t: usize, f: Pf) {
    app.proj.0.insert(format!("{KEY}{t}"), code(f).to_string());
    if matches!(f, Pf::Surround(_)) && crate::surround::active(app) {
        app.mix.outputs.insert(t, Out::Surround);
    }
    app.dirty = true;
}

/// The slot was emptied: the format goes with the instrument.
pub fn cleared(app: &mut App, t: usize) {
    app.proj.0.remove(&format!("{KEY}{t}"));
}

/// The strip's format at its first insert for track `t`, when its instrument decides it.
pub fn strip_start(app: &App, t: usize) -> Option<Strip> {
    match chosen(app, t) {
        MONO => Some(Strip::Mono),
        STEREO => Some(Strip::Stereo),
        _ => None,
    }
}

/// Whether track `t`'s instrument renders in surround: a surround instance (or, in a project
/// without the choice saved, a surround-capable instrument on the surround output).
pub fn is_surround(app: &App, t: usize) -> bool {
    let name = app.instrument_for(t).unwrap_or_default();
    has_surround(&name)
        && crate::surround::active(app)
        && crate::mixstate::output_of(app, t) == Out::Surround
        && matches!(chosen(app, t), AUTO | SURROUND)
}

/// The engine's per-track codes.
pub fn to_engine(app: &App, e: &mut crate::audio::Engine) {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    e.inst_fmt = (0..n).map(|t| chosen(app, t)).collect();
}

/// A mono instance's output: both sides carry the sum (at -6 dB each, so a centred sound keeps
/// its level).
pub fn fold_mono(l: &mut [f32], r: &mut [f32]) {
    for (a, b) in l.iter_mut().zip(r.iter_mut()) {
        let m = 0.5 * (*a + *b);
        *a = m;
        *b = m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_first_then_mono_and_the_project_surround_format_for_surround_instruments() {
        assert_eq!(formats("ES2", Some(Format::S51)), vec![Pf::Stereo, Pf::Mono, Pf::Surround(Format::S51)]);
        assert_eq!(formats("Sampler", Some(Format::S71)), vec![Pf::Stereo, Pf::Mono, Pf::Surround(Format::S71)]);
        assert_eq!(formats("Sculpture", None), vec![Pf::Stereo, Pf::Mono]);
        // (no surround version: mono and stereo only)
        assert_eq!(formats("Retro Synth", Some(Format::S51)), vec![Pf::Stereo, Pf::Mono]);
        assert_eq!(pf::name(Pf::Surround(Format::S51), Some(Format::S51)), "5.1");
    }

    #[test]
    fn mono_fold_sums_both_sides() {
        let (mut l, mut r) = (vec![1.0, 0.0], vec![0.0, 1.0]);
        fold_mono(&mut l, &mut r);
        assert_eq!((l, r), (vec![0.5, 0.5], vec![0.5, 0.5]));
    }

    #[test]
    fn the_choice_is_saved_and_shapes_the_strip() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        app.set_project(crate::demo::song(), true);
        picked(&mut app, 0, Pf::Mono);
        assert_eq!(chosen(&app, 0), MONO);
        assert_eq!(strip_start(&app, 0), Some(Strip::Mono));
        picked(&mut app, 0, Pf::Stereo);
        assert_eq!(strip_start(&app, 0), Some(Strip::Stereo));
        cleared(&mut app, 0);
        assert_eq!(chosen(&app, 0), AUTO);
        assert_eq!(strip_start(&app, 0), None);
    }
}
