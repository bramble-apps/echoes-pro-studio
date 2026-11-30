//! Alchemy's Import browser "Max Size" menu for EXS instruments: how many of the instrument's
//! samples are imported (Single Sample, Octaves, Two per octave, One layer, Four layers,
//! Unlimited). Pure selection over an EXS instrument's zones; the file reading is in lg-app.

use crate::sampler::ExsZone;

pub const OPTIONS: &[&str] = &["Single Sample", "Octaves", "Two per octave", "One layer", "Four layers", "Unlimited"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MaxSize {
    Single,
    Octaves,
    TwoPerOctave,
    OneLayer,
    FourLayers,
    #[default]
    Unlimited,
}

impl MaxSize {
    pub const ALL: [MaxSize; 6] = [MaxSize::Single, MaxSize::Octaves, MaxSize::TwoPerOctave, MaxSize::OneLayer, MaxSize::FourLayers, MaxSize::Unlimited];
    pub fn name(self) -> &'static str {
        OPTIONS[self as usize]
    }
}

/// The velocity layers of an instrument, quietest first: zone indexes per distinct velocity
/// range, each layer in key order.
pub fn layers(zones: &[ExsZone]) -> Vec<Vec<usize>> {
    let mut ranges: Vec<(u8, u8)> = zones.iter().map(|z| (z.lovel, z.hivel)).collect();
    ranges.sort();
    ranges.dedup();
    ranges
        .into_iter()
        .map(|r| {
            let mut v: Vec<usize> = (0..zones.len()).filter(|&i| (zones[i].lovel, zones[i].hivel) == r).collect();
            v.sort_by_key(|&i| (zones[i].root, zones[i].lokey));
            v
        })
        .collect()
}

/// The zones one velocity layer keeps for a size: for Octaves / Two per octave the zone whose
/// root is nearest the middle of each octave / half octave.
fn thin(zones: &[ExsZone], layer: &[usize], span: u8) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let mut cell = 0u8;
    while (cell as u32) * (span as u32) < 128 {
        let mid = cell as i32 * span as i32 + span as i32 / 2;
        let best = layer.iter().copied().filter(|&i| zones[i].root as i32 / span as i32 == cell as i32).min_by_key(|&i| (zones[i].root as i32 - mid).abs());
        out.extend(best);
        cell += 1;
    }
    out
}

/// The zones an import keeps, as groups (velocity layers; one group unless the size keeps
/// several layers).
pub fn select(zones: &[ExsZone], max: MaxSize) -> Vec<Vec<usize>> {
    let ls = layers(zones);
    let Some(first) = ls.first() else { return Vec::new() };
    match max {
        MaxSize::Single => {
            let best = first.iter().copied().min_by_key(|&i| (zones[i].root as i32 - 60).abs());
            vec![best.into_iter().collect()]
        }
        MaxSize::Octaves => vec![thin(zones, first, 12)],
        MaxSize::TwoPerOctave => vec![thin(zones, first, 6)],
        MaxSize::OneLayer => vec![first.clone()],
        MaxSize::FourLayers => {
            // up to four layers, spread over the instrument's dynamic range
            let n = ls.len().min(4);
            (0..n).map(|k| ls[k * ls.len() / n].clone()).collect()
        }
        MaxSize::Unlimited => ls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kit() -> Vec<ExsZone> {
        // three velocity layers x roots every 3 semitones from 36 to 84
        let mut v = Vec::new();
        for (lo, hi) in [(0u8, 50u8), (51, 100), (101, 127)] {
            for root in (36..=84u8).step_by(3) {
                v.push(ExsZone { root, lokey: root, hikey: root + 2, lovel: lo, hivel: hi, ..Default::default() });
            }
        }
        v
    }

    fn count(g: &[Vec<usize>]) -> usize {
        g.iter().map(|x| x.len()).sum()
    }

    #[test]
    fn sizes_limit_the_number_of_samples() {
        let z = kit();
        let single = select(&z, MaxSize::Single);
        assert_eq!(count(&single), 1);
        assert_eq!(z[single[0][0]].root, 60);
        let oct = select(&z, MaxSize::Octaves);
        let two = select(&z, MaxSize::TwoPerOctave);
        let one = select(&z, MaxSize::OneLayer);
        let four = select(&z, MaxSize::FourLayers);
        let all = select(&z, MaxSize::Unlimited);
        assert_eq!(oct.len(), 1);
        assert!(count(&oct) <= 5 && count(&oct) > 1, "about one per octave over four octaves");
        assert!(count(&two) > count(&oct) && count(&two) < count(&one));
        assert_eq!(count(&one), 17);
        assert_eq!(four.len(), 3, "only three layers exist");
        assert_eq!(count(&all), z.len());
    }

    #[test]
    fn four_layers_keeps_at_most_four() {
        let mut z = Vec::new();
        for l in 0..8u8 {
            z.push(ExsZone { root: 60, lokey: 0, hikey: 127, lovel: l * 16, hivel: l * 16 + 15, ..Default::default() });
        }
        assert_eq!(select(&z, MaxSize::FourLayers).len(), 4);
        assert_eq!(select(&z, MaxSize::Unlimited).len(), 8);
        assert!(select(&[], MaxSize::Unlimited).is_empty());
    }
}
