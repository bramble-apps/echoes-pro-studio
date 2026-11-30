//! Recording a plug-in window's parameter moves as automation (Touch, Latch and Write, as for
//! the faders): while the song plays, a parameter moved in an effect's window writes a point at
//! the playhead on the plug-in's lane of the track whose channel strip holds it. In Touch mode
//! only the moments the parameter is moved are written.

use lg_dsp::Param;

use crate::app::App;
use crate::automation::{self, Key};

/// A parameter value as the lane's 0..127.
pub fn to_lane(p: &Param, v: f32) -> f32 {
    ((v - p.min) / (p.max - p.min).max(1e-9) * 127.0).clamp(0.0, 127.0)
}

/// `set` (parameter id, value) edits made in insert `k` of strip `s`'s window: the last value of
/// each parameter is recorded on its lane while playing.
pub fn record_moves(app: &mut App, s: usize, k: usize, params: &[Param], set: &[(u32, f32)]) {
    // (the last-touched parameter for Learn Assignment, surflearn.rs)
    if let (true, Some((id, _)), Some(slot)) = (s < crate::mixer::AUX, set.last(), crate::mixstate::inserts(app, s).get(k).map(|u| u.slot)) {
        crate::surflearn::touched(app, s, Key::plugin(slot, *id));
    }
    if s >= crate::mixer::AUX || !app.playing() || set.is_empty() {
        return;
    }
    let Some(slot) = crate::mixstate::inserts(app, s).get(k).map(|u| u.slot) else { return };
    let mut last: Vec<(u32, f32)> = Vec::new();
    for (id, v) in set {
        match last.iter_mut().find(|x| x.0 == *id) {
            Some(x) => x.1 = *v,
            None => last.push((*id, *v)),
        }
    }
    for (id, v) in last {
        // (the editor's own helper entries, the hidden stored state, aren't automatable)
        let Some(p) = params.iter().find(|p| p.id == id && !p.hidden) else { continue };
        automation::record_key(app, s, Key::plugin(slot, id), to_lane(p, v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::Unit;

    #[test]
    fn lane_value_spans_the_range() {
        let p = Param::new(1, "Rate", -20.0, 20.0, 0.0, Unit::None);
        assert_eq!(to_lane(&p, -20.0), 0.0);
        assert_eq!(to_lane(&p, 20.0), 127.0);
        assert!((to_lane(&p, 0.0) - 63.5).abs() < 0.01);
    }
}
