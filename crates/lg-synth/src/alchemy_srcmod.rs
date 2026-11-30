//! Copy Source / Paste Source carry a source's modulations too: the rack entries (routings)
//! whose target is one of the source's knobs, moved to the other source's knobs of the same name.

use crate::alchemy_mod::{route, ROUTES, RT_DEPTH, RT_MMAP, RT_ON, RT_SMOOTH, RT_SRC, RT_TARGET};

/// One copied rack entry: the target knob's generic name (without the source letter) and the
/// routing's values.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteCopy {
    pub target: String,
    pub src: f32,
    pub on: f32,
    pub depth: f32,
    pub smooth: f32,
    pub mmap: f32,
}

/// The routings that target one of `mine` (parameter id, generic name).
pub fn copy_routes(get: &dyn Fn(u32) -> f32, mine: &[(u32, String)]) -> Vec<RouteCopy> {
    let mut out = Vec::new();
    for r in 0..ROUTES {
        let t = get(route(r, RT_TARGET)).round() as u32;
        if t == 0 {
            continue;
        }
        if let Some((_, name)) = mine.iter().find(|(id, _)| *id == t) {
            out.push(RouteCopy { target: name.clone(), src: get(route(r, RT_SRC)), on: get(route(r, RT_ON)), depth: get(route(r, RT_DEPTH)), smooth: get(route(r, RT_SMOOTH)), mmap: get(route(r, RT_MMAP)) });
        }
    }
    out
}

/// The parameter writes that give the source `mine` the copied modulations: its own rack entries
/// are removed first, then each copied one takes a free routing for the knob of the same name.
pub fn paste_routes(get: &dyn Fn(u32) -> f32, mine: &[(u32, String)], clip: &[RouteCopy]) -> Vec<(u32, f32)> {
    let mut writes = Vec::new();
    let mut free: Vec<usize> = Vec::new();
    for r in 0..ROUTES {
        let t = get(route(r, RT_TARGET)).round() as u32;
        if t == 0 {
            free.push(r);
        } else if mine.iter().any(|(id, _)| *id == t) {
            writes.push((route(r, RT_TARGET), 0.0));
            writes.push((route(r, RT_ON), 0.0));
            free.push(r);
        }
    }
    free.sort();
    let mut free = free.into_iter();
    for c in clip {
        let Some((id, _)) = mine.iter().find(|(_, n)| *n == c.target) else { continue };
        let Some(r) = free.next() else { break };
        writes.retain(|(p, _)| ![RT_TARGET, RT_SRC, RT_ON, RT_DEPTH, RT_SMOOTH, RT_MMAP].iter().any(|f| *p == route(r, *f)));
        writes.extend([(route(r, RT_TARGET), *id as f32), (route(r, RT_SRC), c.src), (route(r, RT_ON), c.on), (route(r, RT_DEPTH), c.depth), (route(r, RT_SMOOTH), c.smooth), (route(r, RT_MMAP), c.mmap)]);
    }
    writes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn store(w: &[(u32, f32)], m: &mut HashMap<u32, f32>) {
        for (k, v) in w {
            m.insert(*k, *v);
        }
    }

    #[test]
    fn copy_and_paste_carry_the_modulations_to_the_other_source() {
        // source A's Position is knob 100, source B's is knob 101; A's Position has an LFO routed
        let a = vec![(100u32, "Position".to_string()), (102, "Tune".to_string())];
        let b = vec![(101u32, "Position".to_string()), (103, "Tune".to_string())];
        let mut m: HashMap<u32, f32> = HashMap::new();
        store(&[(route(0, RT_TARGET), 100.0), (route(0, RT_SRC), 65.0), (route(0, RT_ON), 1.0), (route(0, RT_DEPTH), 0.7), (route(1, RT_TARGET), 999.0)], &mut m);
        let get = |id: u32| m.get(&id).copied().unwrap_or(0.0);
        let clip = copy_routes(&get, &a);
        assert_eq!(clip.len(), 1, "only the routings on this source's knobs");
        assert_eq!((clip[0].target.as_str(), clip[0].src, clip[0].depth), ("Position", 65.0, 0.7));
        // B already has a modulation of its own on Tune: it is replaced
        store(&[(route(2, RT_TARGET), 103.0), (route(2, RT_ON), 1.0)], &mut m);
        let get = |id: u32| m.get(&id).copied().unwrap_or(0.0);
        let w = paste_routes(&get, &b, &clip);
        store(&w, &mut m);
        let get = |id: u32| m.get(&id).copied().unwrap_or(0.0);
        let on_b = copy_routes(&get, &b);
        assert_eq!(on_b.len(), 1);
        assert_eq!((on_b[0].target.as_str(), on_b[0].src, on_b[0].depth), ("Position", 65.0, 0.7));
        // A keeps its own; the unrelated routing is untouched
        assert_eq!(copy_routes(&get, &a).len(), 1);
        assert_eq!(get(route(1, RT_TARGET)), 999.0);
    }
}
