//! The Mixer's Edit ▸ Undo / Redo selected Channel Strips: undoes (redoes) the last change to
//! the selected strips only, leaving the other strips as they are.

use crate::app::App;
use crate::mixer::AUX;
use crate::mixstate::{self, Snap, VCA};

pub const COMMANDS: &[&str] = &["Undo selected Channel Strips", "Redo selected Channel Strips"];

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Undo selected Channel Strips" => {
            undo_selected(app);
            true
        }
        "Redo selected Channel Strips" => {
            redo_selected(app);
            true
        }
        _ => false,
    }
}

/// The selected strips' state in a snapshot (tracks: volume, pan, mute, solo, plug-ins; auxes:
/// the strip, its sends and EQ), for comparing two snapshots.
fn part(s: &Snap, sel: &[usize]) -> Vec<String> {
    sel.iter()
        .map(|&k| {
            if k < AUX {
                format!("{:?}", s.tracks.get(k))
            } else if k < VCA {
                format!("{:?}{:?}{:?}", s.auxes.get(k - AUX), s.sends.get(&k), s.eqs.get(&k).map(|e| format!("{e:?}")))
            } else {
                String::new()
            }
        })
        .collect()
}

/// `to`'s selected strips copied into `into`.
fn apply(into: &mut Snap, from: &Snap, sel: &[usize]) {
    for &k in sel {
        if k < AUX {
            if let (Some(d), Some(s)) = (into.tracks.get_mut(k), from.tracks.get(k)) {
                *d = s.clone();
            }
        } else if k < VCA {
            if let (Some(d), Some(s)) = (into.auxes.get_mut(k - AUX), from.auxes.get(k - AUX)) {
                *d = s.clone();
            }
            match from.sends.get(&k) {
                Some(v) => into.sends.insert(k, v.clone()),
                None => into.sends.remove(&k),
            };
            match from.eqs.get(&k) {
                Some(v) => into.eqs.insert(k, v.clone()),
                None => into.eqs.remove(&k),
            };
        }
    }
}

/// The latest Mixer Undo step in which the selected strips were different from now.
pub fn undo_target(undo: &[(String, Snap)], cur: &Snap, sel: &[usize]) -> Option<usize> {
    let now = part(cur, sel);
    undo.iter().rposition(|(_, s)| part(s, sel) != now)
}

pub fn undo_selected(app: &mut App) -> bool {
    let sel: Vec<usize> = app.mix.selected.iter().copied().collect();
    let cur = mixstate::snapshot(app);
    let Some(k) = undo_target(&app.mix.undo, &cur, &sel) else {
        app.tell("Nothing to undo for the selected channel strips");
        return false;
    };
    let old = app.mix.undo[k].1.clone();
    let mut next = cur.clone();
    apply(&mut next, &old, &sel);
    app.mix.undo.push(("Undo selected Channel Strips".into(), cur.clone()));
    app.mix.sel_redo.push((sel, cur));
    mixstate::restore_snap(app, next);
    app.tell("Mixer Undo selected Channel Strips");
    true
}

pub fn redo_selected(app: &mut App) -> bool {
    let Some((sel, back)) = app.mix.sel_redo.pop() else { return false };
    let cur = mixstate::snapshot(app);
    let mut next = cur.clone();
    apply(&mut next, &back, &sel);
    app.mix.undo.push(("Redo selected Channel Strips".into(), cur));
    mixstate::restore_snap(app, next);
    app.tell("Mixer Redo selected Channel Strips");
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(vols: &[f32]) -> Snap {
        Snap {
            tracks: vols.iter().map(|v| (*v, 0.0, false, false, Vec::new())).collect(),
            auxes: Vec::new(),
            sends: Default::default(),
            groups: Vec::new(),
            group_of: Default::default(),
            vcas: Vec::new(),
            vca_of: Default::default(),
            outputs: Default::default(),
            inputs: Default::default(),
            master: Vec::new(),
            eqs: Default::default(),
            surround: Default::default(),
            multi: Default::default(),
            outs: Default::default(),
        }
    }

    #[test]
    fn only_the_selected_strips_go_back() {
        // (track 0 changed in step 1, track 1 in step 2)
        let undo = vec![("a".to_string(), snap(&[0.0, 0.0])), ("b".to_string(), snap(&[-6.0, 0.0]))];
        let cur = snap(&[-6.0, -3.0]);
        // (undoing track 0 alone goes back to the step before its change)
        let k = undo_target(&undo, &cur, &[0]).unwrap();
        assert_eq!(k, 0);
        let mut next = cur.clone();
        apply(&mut next, &undo[k].1, &[0]);
        assert_eq!(next.tracks[0].0, 0.0);
        assert_eq!(next.tracks[1].0, -3.0);
        assert_eq!(undo_target(&undo, &cur, &[1]), Some(1));
    }
}
