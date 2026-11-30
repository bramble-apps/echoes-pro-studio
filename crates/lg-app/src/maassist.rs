//! Adding Mastering Assistant (from the Stereo Output's button, the Mixer's plug-in menu or the
//! Mixer command) analyzes the mix right away and stores the result in the plug-in's internal
//! parameters (the Auto EQ bands, the loudness and the width), as its Analyze button would.

use crate::app::App;

pub fn is_mastering(name: &str) -> bool {
    lg_fx::logic_name(name) == lg_fx::logic_name("Mastering Assistant")
}

/// The saved float block (index = parameter id) with the analysis stored in it; parameters the
/// block doesn't hold yet take their defaults.
pub fn analyzed_floats(base: &[f32], set: &[(u32, f32)]) -> Vec<f32> {
    let mut f = base.to_vec();
    if let Some(m) = lg_fx::by_logic_name("Mastering Assistant", 48000.0) {
        let had = f.len();
        let n = m.params().iter().map(|p| p.id as usize + 1).max().unwrap_or(0).max(had);
        f.resize(n, 0.0);
        for p in m.params() {
            if p.id as usize >= had {
                f[p.id as usize] = m.get(p.id);
            }
        }
    }
    for (id, v) in set {
        let i = *id as usize;
        if f.len() <= i {
            f.resize(i + 1, 0.0);
        }
        f[i] = *v;
    }
    f
}

/// Renders the mix (the cycle if set, else the whole project) and analyzes it: the parameters
/// to set. None when the project is empty.
pub fn analyze_mix(app: &mut App) -> Option<Vec<(u32, f32)>> {
    let (tracks, sf) = app.engine.lock().ok().map(|e| (e.tracks.clone(), e.soundfont.clone()))?;
    let p = app.project.as_ref()?;
    let (tempo, map) = (p.tempo, p.tempo_map.clone());
    let end = p.tracks.iter().flat_map(|t| t.regions.iter().map(|r| r.start + r.length)).max().unwrap_or(0);
    let (from, to) = if app.cycle_on() { app.cycle } else { (0, end) };
    if to <= from {
        app.tell("Nothing to analyze: the project is empty");
        return None;
    }
    let x = crate::audio::bounce(tracks, tempo, map, sf.as_deref(), from, to);
    let l: Vec<f32> = x.iter().step_by(2).copied().collect();
    let r: Vec<f32> = x.iter().skip(1).step_by(2).copied().collect();
    let res = lg_fx::mastering::analyze(&l, &r, crate::audio::rate() as f32);
    app.tell(format!("Mastering Assistant analyzed {:.1} s: {:.1} LUFS-I", l.len() as f32 / crate::audio::rate() as f32, res.lufs));
    Some(lg_fx::mastering::MasteringAssistant::analysis_floats(&res))
}

/// A plug-in was just inserted in slot `k` of strip `s`: a Mastering Assistant analyzes the mix.
pub fn on_insert(app: &mut App, s: usize, k: usize) {
    let Some(u) = crate::mixstate::inserts(app, s).get(k).cloned() else { return };
    if !is_mastering(&u.name) {
        return;
    }
    let Some(set) = analyze_mix(app) else { return };
    let f = analyzed_floats(&u.params, &set);
    crate::mixstate::edit_inserts(app, s, |v| {
        if let Some(x) = v.get_mut(k) {
            x.params = f;
        }
    });
    app.load_engine();
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_fx::mastering::*;

    #[test]
    fn analysis_lands_in_the_internal_parameters() {
        assert!(is_mastering("Mastering Assistant"));
        let res = analyze(&vec![0.1; 4800], &vec![0.1; 4800], 48000.0);
        let set = MasteringAssistant::analysis_floats(&res);
        let f = analyzed_floats(&[], &set);
        assert_eq!(f[ANALYZED as usize], 1.0);
        assert_eq!(f[ANALYZED_LUFS as usize], res.lufs);
        assert_eq!(f[AUTO_BANDS as usize], res.bands[0]);
        // a block that already holds settings keeps them
        let mut base = vec![0.0; ANALYZED as usize + 1];
        base[CHARACTER as usize] = 2.0;
        assert_eq!(analyzed_floats(&base, &set)[CHARACTER as usize], 2.0);
    }
}
