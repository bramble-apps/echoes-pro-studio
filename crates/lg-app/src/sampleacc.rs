//! Settings ▸ Audio ▸ General ▸ Sample Accurate Automation, as Logic's: Off (the automation is
//! read once per audio block, the cheapest), Volume / Volume, Pan / Volume, Pan, Sends (those
//! follow their curves sample by sample within the block: the fader, the pan, the post-fader
//! sends), or Volume, Pan, Sends,
//! Plug-in Parameters (also the strip's effect parameters, read every SUB frames as the effects
//! run in slices of the block; plug-ins hosted from outside that can't take parameter changes
//! mid-block still get them at the slice edges).

use std::sync::atomic::{AtomicU8, Ordering};

pub const COMMANDS: &[&str] = &[];

pub const KEY: &str = "Audio / General / Sample Accurate Automation:";

/// The choices, in Logic's order.
pub const CHOICES: [&str; 5] = ["Off", "Volume", "Volume, Pan", "Volume, Pan, Sends", "Volume, Pan, Sends, Plug-in Parameters"];

/// The effects' slice length (frames) with plug-in parameters sample accurate.
pub const SUB: usize = 32;

/// 0 Off, 1 Volume, 2 + Pan, 3 + Sends, 4 + Plug-in Parameters (Logic's default).
static MODE: AtomicU8 = AtomicU8::new(4);

pub fn parse(s: &str) -> u8 {
    CHOICES.iter().position(|c| *c == s).map_or(4, |i| i as u8)
}

/// Post-fader sends follow the volume ramp (Volume, Pan, Sends and up).
pub fn sends(mode: u8) -> bool {
    mode >= 3
}

/// From Settings (prefs::sync_statics).
pub fn sync(v: &crate::settings::Values) {
    MODE.store(parse(&v.get(KEY)), Ordering::Relaxed);
}

pub fn mode() -> u8 {
    MODE.load(Ordering::Relaxed)
}

/// Constant-power pan law (−1 left … 1 right): the left and right gains.
fn law(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos(), a.sin())
}

/// Within a block starting at `tick` (`tps` ticks per frame): writes each frame's gain relative to
/// the block's first into `gl`/`gr` (reusing their capacity). Returns true when automation moves.
pub fn ramp_into(mode: u8, vol: &[(u32, f32)], pan: &[(u32, f32)], tick: f64, tps: f64, frames: usize, gl: &mut Vec<f32>, gr: &mut Vec<f32>) -> bool {
    if mode == 0 || frames == 0 || (vol.is_empty() && pan.is_empty()) {
        return false;
    }
    let at = |lane: &[(u32, f32)], f: usize| crate::automation::curve_at(lane, tick + f as f64 * tps);
    let v0 = at(vol, 0);
    let p0 = if mode >= 2 { at(pan, 0) } else { None };
    let (l0, r0) = law(p0.unwrap_or(0.0));
    // (the curves read every 8 frames and joined linearly: within a frame or two of exact)
    let step = 8;
    gl.clear();
    gl.resize(frames, 1.0);
    gr.clear();
    gr.resize(frames, 1.0);
    let mut moved = false;
    let value = |f: usize| -> (f32, f32) {
        let v = match (v0, at(vol, f)) {
            (Some(a), Some(b)) if a.abs() > 1e-6 => b / a,
            _ => 1.0,
        };
        let (pl, pr) = match p0 {
            Some(_) => {
                let (l, r) = law(at(pan, f).unwrap_or(0.0).clamp(-1.0, 1.0));
                (if l0 > 1e-4 { l / l0 } else { 1.0 }, if r0 > 1e-4 { r / r0 } else { 1.0 })
            }
            None => (1.0, 1.0),
        };
        (v * pl, v * pr)
    };
    let mut prev = (1.0f32, 1.0f32);
    let mut f0 = 0;
    while f0 < frames {
        let f1 = (f0 + step).min(frames);
        let next = value(f1);
        for f in f0..f1 {
            let t = (f - f0) as f32 / (f1 - f0) as f32;
            gl[f] = prev.0 + (next.0 - prev.0) * t;
            gr[f] = prev.1 + (next.1 - prev.1) * t;
        }
        moved |= (next.0 - 1.0).abs() > 1e-6 || (next.1 - 1.0).abs() > 1e-6;
        prev = next;
        f0 = f1;
    }
    moved
}

/// Within a block starting at `tick` (`tps` ticks per frame): each frame's gain relative to the
/// block's first, for the volume and pan curves (left, right). None when nothing moves or the
/// mode is Off.
#[cfg(test)]
pub fn ramp(mode: u8, vol: &[(u32, f32)], pan: &[(u32, f32)], tick: f64, tps: f64, frames: usize) -> Option<(Vec<f32>, Vec<f32>)> {
    let mut gl = Vec::new();
    let mut gr = Vec::new();
    ramp_into(mode, vol, pan, tick, tps, frames, &mut gl, &mut gr).then_some((gl, gr))
}

/// Slice stride for plug-in parameter automation: `SUB` when slicing is active, else `frames`.
#[inline]
pub fn slice_step(mode: u8, has_param_lanes: bool, frames: usize) -> usize {
    if mode < 4 || !has_param_lanes { frames.max(1) } else { SUB }
}

/// The slices the strip's effects run in: the whole block, or SUB-frame slices with plug-in
/// parameters sample accurate and parameter automation on the strip.
#[cfg(test)]
pub fn slices(mode: u8, has_param_lanes: bool, frames: usize) -> Vec<(usize, usize)> {
    if mode < 4 || !has_param_lanes {
        return vec![(0, frames)];
    }
    (0..frames).step_by(SUB).map(|a| (a, (a + SUB).min(frames))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_and_default() {
        assert_eq!(parse("Off"), 0);
        assert_eq!(parse("Volume"), 1);
        assert_eq!(parse("Volume, Pan, Sends"), 3);
        assert_eq!(parse("Volume, Pan, Sends, Plug-in Parameters"), 4);
        assert_eq!(parse(""), 4);
        assert!(!sends(2) && sends(3));
    }

    #[test]
    fn volume_follows_its_curve_within_the_block() {
        // a fade from 1 to 0 over 960 ticks; 1 tick per frame
        let vol = [(0u32, 1.0f32), (960, 0.0)];
        assert!(ramp(0, &vol, &[], 0.0, 1.0, 512).is_none(), "Off: one value per block");
        let (l, r) = ramp(1, &vol, &[], 0.0, 1.0, 512).unwrap();
        assert!((l[0] - 1.0).abs() < 1e-6);
        assert!((l[256] - (1.0 - 256.0 / 960.0)).abs() < 1e-3);
        assert!((r[480] - 0.5).abs() < 1e-3);
        assert!(l.windows(2).all(|w| w[1] <= w[0]));
        // (flat: nothing to do)
        assert!(ramp(1, &[(0, 0.7)], &[], 0.0, 1.0, 512).is_none());
    }

    #[test]
    fn pan_moves_between_the_sides() {
        let pan = [(0u32, 0.0f32), (512, 1.0)];
        assert!(ramp(1, &[], &pan, 0.0, 1.0, 512).is_none(), "Volume only: the pan per block");
        let (l, r) = ramp(2, &[], &pan, 0.0, 1.0, 512).unwrap();
        assert!(l[500] < 0.2 && r[500] > 1.3);
    }

    #[test]
    fn effects_run_in_slices_only_with_plug_in_parameters() {
        assert_eq!(slices(3, true, 512), vec![(0, 512)]);
        assert_eq!(slices(4, false, 512), vec![(0, 512)]);
        let s = slices(4, true, 100);
        assert_eq!(s, vec![(0, 32), (32, 64), (64, 96), (96, 100)]);
    }
}
