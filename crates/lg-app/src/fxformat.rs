//! The plug-in window's parameters for the channel strip's format (lg_fx::avail): a mono strip's
//! windows leave out stereo-only controls, surround-only controls appear only on surround
//! strips, and mode-dependent parameters (ChromaGlow's per-model Style) follow the mode.

use lg_core::trackmix::InputFormat;
use lg_fx::avail::{self, Fmt};

use crate::app::App;

/// Strip `s`'s format as a plug-in instance sees it.
pub fn fmt(app: &App, s: usize) -> Fmt {
    match crate::tm::strip(app, s).format {
        InputFormat::Mono | InputFormat::Left | InputFormat::Right => Fmt::Mono,
        InputFormat::Stereo => Fmt::Stereo,
        InputFormat::Surround => {
            let f = app.sur.format;
            let ch = f.channels();
            avail::set_surround_shape(f.has_height(), f.has_lfe(), ch.contains(&lg_dsp::surround::Ch::C));
            Fmt::Surround
        }
    }
}

/// The format insert slot `k` of strip `s` sees: a mono strip turns stereo after a mono-to-stereo
/// plug-in (Stereo Delay), so every later slot is stereo.
pub fn fmt_at(app: &App, s: usize, k: usize) -> Fmt {
    let f = fmt(app, s);
    if f == Fmt::Mono && crate::mixstate::inserts(app, s).iter().take(k).any(|u| !u.bypass && avail::mono_to_stereo(&u.name)) {
        return Fmt::Stereo;
    }
    // (a Mono -> Stereo or "to surround" plug-in format above the slot: stripfmt.rs)
    match crate::stripfmt::strip_at(app, s, k) {
        lg_fx::plugfmt::Strip::Stereo if f == Fmt::Mono => return Fmt::Stereo,
        lg_fx::plugfmt::Strip::Surround(x) if f != Fmt::Surround => {
            avail::set_surround_shape(x.has_height(), x.has_lfe(), x.channels().contains(&lg_dsp::surround::Ch::C));
            return Fmt::Surround;
        }
        _ => {}
    }
    f
}

/// The parameters (with their values and texts) the window shows for this format.
pub fn visible(name: &str, f: Fmt, params: &[lg_dsp::Param], values: &[f32], texts: &[Option<String>]) -> (Vec<lg_dsp::Param>, Vec<f32>, Vec<Option<String>>) {
    let mut p = Vec::new();
    let mut v = Vec::new();
    let mut t = Vec::new();
    for (i, q) in params.iter().enumerate() {
        if !avail::shown(name, q, f, params, values) {
            continue;
        }
        let mut q = q.clone();
        q.name = avail::label(name, &q, f);
        p.push(q);
        v.push(values.get(i).copied().unwrap_or(0.0));
        t.push(texts.get(i).cloned().flatten());
    }
    (p, v, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_gain_window() {
        let fx = lg_fx::by_logic_name("Gain", 48000.0).unwrap();
        let params = fx.params().to_vec();
        let values: Vec<f32> = params.iter().map(|p| fx.get(p.id)).collect();
        let (p, v, _) = visible("Gain", Fmt::Mono, &params, &values, &[]);
        assert_eq!(p.len(), v.len());
        assert!(p.iter().any(|q| q.name == "Phase Invert"));
        assert!(!p.iter().any(|q| q.name == "Balance"));
        let (p, _, _) = visible("Gain", Fmt::Stereo, &params, &values, &[]);
        assert!(p.iter().any(|q| q.name == "Balance"));
    }
}
