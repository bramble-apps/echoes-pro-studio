//! The Perform envelope knobs (Attack, Decay, Sustain, Release) are linked by default to AHDSR
//! 1's Attack, Decay, Sustain and Release: moving one moves the other. Once a Perform knob is
//! assigned in the modulation section (a routing from it), it only adjusts its assigned
//! parameters and leaves AHDSR 1 alone. A child module of alchemy.rs.

use super::*;
use crate::alchemy_mod as am;

/// Stage times of the knobs' 0–1 range: (lowest, highest) seconds; Sustain is linear.
const RANGES: [(f32, f32); 4] = [(0.001, 8.0), (0.02, 12.0), (0.0, 1.0), (0.01, 10.0)];

/// The AHDSR 1 parameter for stage s (0 Attack, 1 Decay, 2 Sustain, 3 Release).
pub fn stage_param(s: usize) -> u32 {
    am::ahd(0, [am::AH_A, am::AH_D, am::AH_S, am::AH_R][s])
}

/// AHDSR 1's value for stage s of the Perform knob value x.
pub fn knob_to_stage(s: usize, x: f32) -> f32 {
    let (lo, hi) = RANGES[s];
    let x = x.clamp(0.0, 1.0);
    if s == 2 { x } else { lo * (hi / lo).powf(x) }
}

/// The Perform knob value for AHDSR 1's stage s.
pub fn stage_to_knob(s: usize, v: f32) -> f32 {
    let (lo, hi) = RANGES[s];
    if s == 2 { v.clamp(0.0, 1.0) } else { ((v.max(lo) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0) }
}

impl Alchemy {
    /// Perform knob k (0–3) has no routing from it: it is linked to AHDSR 1.
    pub fn env_linked(&self, k: usize) -> bool {
        !self.mods.routes[..self.mods.nroutes].iter().any(|r| r.kind == am::K_PERF && r.idx == 12 + k)
    }

    /// A parameter was set: carry it over the link (either way).
    pub(super) fn link_env(&mut self, id: u32, v: f32) {
        // the link matters when AHDSR 1 is the level envelope (routed to Master Vol)
        if self.linking || self.amp_from != Some(0) {
            return;
        }
        let (k, to, nv) = if (13..=16).contains(&id) {
            let k = id as usize - 13;
            (k, stage_param(k), knob_to_stage(k, v))
        } else if let Some(k) = (0..4).find(|&s| stage_param(s) == id) {
            (k, 13 + k as u32, stage_to_knob(k, v))
        } else {
            return;
        };
        if !self.env_linked(k) {
            return;
        }
        self.linking = true;
        self.set(to, nv);
        self.linking = false;
    }
}
