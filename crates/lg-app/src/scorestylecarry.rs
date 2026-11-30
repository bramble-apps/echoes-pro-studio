//! Copying a region to another project also copies its staff style when that project doesn't
//! have it: the clipboard remembers the style definitions the copied regions' tracks and the
//! regions themselves use (the project's own, not Logic's predefined ones), and Paste adds the
//! missing ones to the project it lands in (the same undo step as the Paste).

use crate::app::App;
use lg_core::staffstyle::StaffStyleDef;
use std::cell::RefCell;

#[derive(Clone, Default)]
struct Carried {
    /// The copied regions in clipboard order: the region's own style name, if it has one.
    region_styles: Vec<Option<String>>,
    defs: Vec<StaffStyleDef>,
}

thread_local! {
    static CARRIED: RefCell<Carried> = RefCell::new(Carried::default());
}

/// After Copy: remembers the styles of the copied regions `sel` (track, region), in order.
pub fn remember(app: &App, sel: &[(usize, usize)]) {
    let mut c = Carried::default();
    if let Some(p) = app.project.as_ref() {
        for &(t, r) in sel {
            let Some(tr) = p.tracks.get(t) else { continue };
            let ts = p.score.track(tr.extra.id);
            let own = tr.regions.get(r).and_then(|rg| ts?.region_styles.get(&rg.start).cloned());
            let names = ts.map(|x| x.style.clone()).filter(|n| !n.is_empty()).into_iter().chain(own.clone());
            for n in names {
                if let Some(d) = p.score.staff_styles.iter().find(|d| d.name == n) {
                    if !c.defs.iter().any(|x| x.name == d.name) {
                        c.defs.push(d.clone());
                    }
                }
            }
            c.region_styles.push(own);
        }
    }
    CARRIED.with(|x| *x.borrow_mut() = c);
}

/// After Paste: adds the remembered styles this project lacks, and the pasted regions' own
/// styles. `pasted`: (track, region) in clipboard order. Returns how many styles were added.
pub fn carry(app: &mut App, pasted: &[(usize, usize)]) -> usize {
    let c = CARRIED.with(|x| x.borrow().clone());
    let Some(p) = app.project.as_mut() else { return 0 };
    let mut added = 0;
    for d in &c.defs {
        if !p.score.staff_styles.iter().any(|x| x.name == d.name) {
            p.score.staff_styles.push(d.clone());
            added += 1;
        }
    }
    if c.region_styles.len() == pasted.len() {
        for (&(t, r), own) in pasted.iter().zip(&c.region_styles) {
            let (Some(name), Some(tr)) = (own, p.tracks.get(t)) else { continue };
            let (id, start) = (tr.extra.id, tr.regions.get(r).map_or(0, |rg| rg.start));
            p.score.track_mut(id).region_styles.insert(start, name.clone());
        }
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_brings_the_missing_staff_style() {
        let mut a = crate::tm::test_app();
        let Some(id) = a.project.as_ref().and_then(|p| p.tracks.first()).map(|t| t.extra.id) else { return };
        if a.project.as_ref().is_some_and(|p| p.tracks[0].regions.is_empty()) {
            return;
        }
        let p = a.project.as_mut().unwrap();
        p.score.staff_styles.push(StaffStyleDef::dual("My Duo"));
        p.score.track_mut(id).style = "My Duo".into();
        remember(&a, &[(0, 0)]);
        // another project: it has no "My Duo"
        a.project.as_mut().unwrap().score.staff_styles.clear();
        assert_eq!(carry(&mut a, &[(0, 0)]), 1);
        assert!(a.project.as_ref().unwrap().score.staff_styles.iter().any(|d| d.name == "My Duo"));
        // already there: not added twice
        assert_eq!(carry(&mut a, &[(0, 0)]), 0);
    }
}
