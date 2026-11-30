//! Which plug-in parameters a window shows for the channel strip's format, as Logic's plug-in
//! windows do: mono instances leave out stereo-only controls (Tape Delay's Stereo Spread, Gain's
//! Balance / Swap Left/Right / Mono and its second Phase Invert button, GoldVerb's and
//! PlatinumVerb's Stereo Base, Space Designer's Input slider, Match EQ's Channel / Hide Others /
//! Channel Link, the QRS's Secondary settings), surround-only controls (the modulation effects'
//! Distribution) appear only in surround instances, and parameters that belong to another mode
//! (ChromaGlow's Style menu of the other models) stay hidden.

use lg_dsp::Param;

/// The channel format a plug-in instance runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    Mono,
    Stereo,
    Surround,
}

/// Plug-ins that take a mono input and give a stereo output: on a mono channel strip every
/// effect slot after one is stereo.
pub fn mono_to_stereo(plugin: &str) -> bool {
    matches!(crate::logic_name(plugin), "Stereo Delay")
}

/// The surround project format's shape, for the plug-ins whose controls depend on it (Space
/// Designer's output sliders): bit 0 height channels, bit 1 LFE, bit 2 centre. Set by the window
/// before it asks `shown` (default 5.1: LFE and centre, no height).
static SURROUND_SHAPE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(6);

pub fn set_surround_shape(height: bool, lfe: bool, centre: bool) {
    SURROUND_SHAPE.store(u8::from(height) | u8::from(lfe) << 1 | u8::from(centre) << 2, std::sync::atomic::Ordering::Relaxed);
}

/// Space Designer: Input only in stereo; Spread and X-Over have no effect in mono and Spread is
/// not shown for a sampled IR in surround; IR Offset is for sampled IRs only; the output sliders
/// follow the surround format (LFE to Rev with an LFE, C with a centre, Bal without height
/// channels, Balance Bottom/Top and Front/Rear with them).
fn space_designer_shown(p: &Param, fmt: Fmt, params: &[Param], values: &[f32]) -> bool {
    use crate::space_convolver::*;
    let sampled = params.iter().position(|q| q.id == IR_MODE).is_some_and(|i| values.get(i).is_some_and(|v| *v >= 0.5));
    let shape = SURROUND_SHAPE.load(std::sync::atomic::Ordering::Relaxed);
    let surround = fmt == Fmt::Surround;
    match p.id {
        INPUT_MODE => fmt == Fmt::Stereo,
        IR_OFFSET => sampled,
        LFE_REV => surround && shape & 2 != 0,
        C_LEVEL => surround && shape & 4 != 0,
        BAL => surround && shape & 1 == 0,
        BAL_BT | BAL_FR => surround && shape & 1 != 0,
        XOVER => fmt != Fmt::Mono,
        _ if p.name.starts_with("Stereo Spread") => fmt != Fmt::Mono && !(surround && sampled),
        _ => true,
    }
}

/// False when the window leaves `p` out for this plug-in in this format (given the current
/// parameter values, for mode-dependent parameters).
pub fn shown(plugin: &str, p: &Param, fmt: Fmt, params: &[Param], values: &[f32]) -> bool {
    let plugin = crate::logic_name(plugin);
    let mono = fmt == Fmt::Mono;
    let n = p.name;
    if n == "Distribution" && fmt != Fmt::Surround {
        return false;
    }
    match plugin {
        "Delay Designer" => {
            use crate::delay_designer::{SEL, T_ANGLE, T_DIV, T_FLIP, T_PAN, T_SPREAD};
            let f = |t: usize| p.id == SEL + t as u32;
            // Pan is for mono (pan) and stereo (balance); a surround instance has the angle and
            // diversity instead (its own automation), and no Flip / Spread
            if fmt == Fmt::Surround { !(f(T_PAN) || f(T_FLIP) || f(T_SPREAD)) } else { !(f(T_ANGLE) || f(T_DIV) || (mono && f(T_PAN))) }
        }
        // Beat selects the percussive algorithm and disables Grain Size
        "Grooveshifter" => !(n == "Grain Size" && by_name(params, values, "Mode") == 0.0),
        // Side Chain Ring Mod has no sine oscillator: its Frequency controls are inactive
        "Ringshifter" => !(by_name(params, values, "Mode") == 3.0 && matches!(n, "Frequency" | "Scaling" | "Osc Env Follow" | "Osc LFO")),
        // Root does not apply to a chromatic or user scale
        "EVOC 20 TrackOscillator" => !(n == "Root" && matches!(by_name(params, values, "Scale") as usize, 0 | crate::evoc::USER_SCALE)),
        "Pitch Correction" => !(n == "Root Note" && matches!(by_name(params, values, "Scale/Chord") as usize, 0 | crate::pitchfx::USER_SCALE)),
        "Tape Delay" => !(mono && n == "Stereo Spread"),
        // not every parameter exists in every circuit type
        "Compressor" => crate::compressor::available(by_name(params, values, "Circuit Type").round().max(0.0) as usize, p.id),
        // (Format: Stereo or Mid/Side, in stereo instances only)
        crate::io_util::NAME => !(mono && n == "Format") && !(p.id == crate::io_util::INPUT && !crate::io_util::input_popup_shown()),
        "Gain" => !(mono && matches!(n, "Phase Invert Right" | "Swap Left/Right" | "Mono" | "Balance")),
        "GoldVerb" | "PlatinumVerb" => !(mono && n == "Stereo Base"),
        "Space Designer" => space_designer_shown(p, fmt, params, values),
        "Match EQ" => !(mono && matches!(p.id, crate::match_eq::CHANNEL | crate::match_eq::HIDE_OTHERS | crate::match_eq::CHANNEL_LINK)) && (p.id != crate::match_eq::LFE_HANDLING || fmt == Fmt::Surround),
        "Quantec Room Simulator" => !(mono && qrs_secondary(p.id, params, values)),
        "ChromaGlow" => {
            // (one Style menu per model: only the chosen model's)
            if (1008..=1012).contains(&p.id) {
                let model = params.iter().position(|q| q.id == 1).map_or(0, |i| values[i].round().max(0.0) as usize);
                p.id == crate::chroma_glow::style_param_id(model)
            } else {
                true
            }
        }
        _ => true,
    }
}

/// A parameter's value by name (0 when missing).
fn by_name(params: &[Param], values: &[f32], name: &str) -> f32 {
    params.iter().position(|q| q.name == name).map_or(0.0, |i| values[i].round())
}

/// The QRS model's Secondary-page parameters (the YardStick keeps its own pages).
fn qrs_secondary(id: u32, params: &[Param], values: &[f32]) -> bool {
    use crate::verbs::qrs::*;
    let yard = params.iter().position(|q| q.id == MODEL).is_some_and(|i| values[i] >= 0.5);
    !yard && [ADDA, DRIVE, DRY_SRC, REFL_SRC, REFL_PHASE, CORR, SUBSONIC].contains(&id)
}

/// The label a shown parameter carries in this format: mono Gain has a single Phase Invert
/// button.
pub fn label(plugin: &str, p: &Param, fmt: Fmt) -> &'static str {
    if fmt == Fmt::Mono && crate::logic_name(plugin) == "Gain" && p.name == "Phase Invert Left" {
        return "Phase Invert";
    }
    p.name
}

/// Edits the window makes in this format that also set other parameters: mono Gain's single
/// Phase Invert button turns both channels' inversion on or off.
pub fn linked_edits(plugin: &str, fmt: Fmt, set: &[(u32, f32)]) -> Vec<(u32, f32)> {
    let mut out = set.to_vec();
    if fmt == Fmt::Mono && crate::logic_name(plugin) == "Gain" {
        for &(id, v) in set {
            if id == 1 && !set.iter().any(|(i, _)| *i == 2) {
                out.push((2, v));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(plugin: &str, fmt: Fmt) -> Vec<&'static str> {
        let fx = crate::by_logic_name(plugin, 48000.0).unwrap();
        let params = fx.params().to_vec();
        let values: Vec<f32> = params.iter().map(|p| fx.get(p.id)).collect();
        params.iter().filter(|p| !p.hidden && shown(plugin, p, fmt, &params, &values)).map(|p| label(plugin, p, fmt)).collect()
    }

    #[test]
    fn mono_instances_leave_out_stereo_controls() {
        assert!(!names("Tape Delay", Fmt::Mono).contains(&"Stereo Spread"));
        assert!(names("Tape Delay", Fmt::Stereo).contains(&"Stereo Spread"));
        let g = names("Gain", Fmt::Mono);
        assert!(g.contains(&"Phase Invert") && !g.contains(&"Phase Invert Right"));
        assert!(!g.contains(&"Balance") && !g.contains(&"Swap Left/Right") && !g.contains(&"Mono"));
        assert!(names("Gain", Fmt::Stereo).contains(&"Balance"));
        assert_eq!(linked_edits("Gain", Fmt::Mono, &[(1, 1.0)]), vec![(1, 1.0), (2, 1.0)]);
        assert_eq!(linked_edits("Gain", Fmt::Stereo, &[(1, 1.0)]), vec![(1, 1.0)]);
    }

    #[test]
    fn chromaglow_shows_only_the_models_style() {
        let fx = crate::by_logic_name("ChromaGlow", 48000.0).unwrap();
        let params = fx.params().to_vec();
        let mut values: Vec<f32> = params.iter().map(|p| fx.get(p.id)).collect();
        let vis = |values: &[f32]| params.iter().filter(|p| (1008..=1012).contains(&p.id) && shown("ChromaGlow", p, Fmt::Stereo, &params, values)).map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(vis(&values), vec![1008]);
        let m = params.iter().position(|p| p.id == 1).unwrap();
        values[m] = 3.0;
        assert_eq!(vis(&values), vec![1011]);
    }

    #[test]
    fn space_designer_input_only_in_stereo() {
        let p = Param::new(crate::space_convolver::INPUT_MODE, "Input", 0.0, 2.0, 0.0, lg_dsp::Unit::None);
        assert!(shown("Space Designer", &p, Fmt::Stereo, &[], &[]));
        assert!(!shown("Space Designer", &p, Fmt::Mono, &[], &[]));
        assert!(!shown("Space Designer", &p, Fmt::Surround, &[], &[]));
    }

    #[test]
    fn mode_dependent_parameters_follow_the_mode() {
        let shown_names = |plugin: &str, set: &[(&str, f32)]| {
            let fx = crate::by_logic_name(plugin, 48000.0).unwrap();
            let params = fx.params().to_vec();
            let values: Vec<f32> = params.iter().map(|p| set.iter().find(|s| s.0 == p.name).map_or(fx.get(p.id), |s| s.1)).collect();
            params.iter().filter(|p| shown(plugin, p, Fmt::Stereo, &params, &values)).map(|p| p.name).collect::<Vec<_>>()
        };
        assert!(!shown_names("Grooveshifter", &[("Mode", 0.0)]).contains(&"Grain Size"));
        assert!(shown_names("Grooveshifter", &[("Mode", 1.0)]).contains(&"Grain Size"));
        assert!(!shown_names("Ringshifter", &[("Mode", 3.0)]).contains(&"Frequency"));
        assert!(shown_names("Ringshifter", &[("Mode", 2.0)]).contains(&"Frequency"));
        let t = "EVOC 20 TrackOscillator";
        assert!(!shown_names(t, &[("Scale", 0.0)]).contains(&"Root"));
        assert!(!shown_names(t, &[("Scale", crate::evoc::USER_SCALE as f32)]).contains(&"Root"));
        assert!(shown_names(t, &[("Scale", 1.0)]).contains(&"Root"));
    }

    #[test]
    fn distribution_only_in_surround() {
        let p = Param::menu(900, "Distribution", &["circular"], 0.0);
        assert!(!shown("Phaser", &p, Fmt::Stereo, &[], &[]));
        assert!(shown("Phaser", &p, Fmt::Surround, &[], &[]));
    }

    #[test]
    fn space_designer_output_rules() {
        use crate::space_convolver::*;
        let fx = crate::by_logic_name("Space Designer", 48000.0).unwrap();
        let params = fx.params().to_vec();
        let mut values: Vec<f32> = params.iter().map(|p| fx.get(p.id)).collect();
        let has = |f: Fmt, v: &[f32], n: &str| params.iter().any(|p| p.name == n && shown("Space Designer", p, f, &params, v));
        set_surround_shape(false, true, true);
        assert!(has(Fmt::Surround, &values, "LFE to Rev") && has(Fmt::Surround, &values, "C") && has(Fmt::Surround, &values, "Bal"));
        assert!(!has(Fmt::Surround, &values, "Balance Bottom/Top") && !has(Fmt::Stereo, &values, "Bal") && !has(Fmt::Stereo, &values, "C"));
        set_surround_shape(true, true, true);
        assert!(has(Fmt::Surround, &values, "Balance Bottom/Top") && has(Fmt::Surround, &values, "Balance Front/Rear") && !has(Fmt::Surround, &values, "Bal"));
        set_surround_shape(false, true, true);
        assert!(!has(Fmt::Mono, &values, "Stereo Spread Low") && !has(Fmt::Mono, &values, "X-Over") && has(Fmt::Stereo, &values, "X-Over"));
        assert!(!has(Fmt::Stereo, &values, "IR Offset"));
        let i = params.iter().position(|p| p.id == IR_MODE).unwrap();
        values[i] = 1.0;
        assert!(has(Fmt::Stereo, &values, "IR Offset") && has(Fmt::Stereo, &values, "Stereo Spread Low"));
        assert!(!has(Fmt::Surround, &values, "Stereo Spread Low"));
    }
}
