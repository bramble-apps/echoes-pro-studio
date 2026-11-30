//! Voice placement in a surround bed, shared by the surround instances of ES2 and Sculpture:
//! a pan position (-1 left … +1 right) becomes an angle through Surround Range (0…360 degrees:
//! at 360 a full sawtooth LFO on Pan circles the sound once round the room), and Surround
//! Diversity spreads it over the speakers (0: only the two nearest, 1: all equally).

use lg_dsp::surround::{self as sr, Format};

/// The speakers of a surround format that take placed sound: no LFE, no height channels.
#[derive(Clone, Debug)]
pub struct Bed {
    pub format: Format,
    /// Number of channels of the format (the buffers an instrument renders into).
    pub n: usize,
    /// (channel index in the format, azimuth in degrees, -180…180, 0 = front, + = right),
    /// sorted by azimuth.
    spk: Vec<(usize, f32)>,
}

impl Bed {
    pub fn new(format: Format) -> Bed {
        let mut spk: Vec<(usize, f32)> = format
            .channels()
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| {
                let (az, el) = sr::position(format, c);
                (c != sr::Ch::Lfe && el == 0.0).then_some((i, az))
            })
            .collect();
        spk.sort_by(|a, b| a.1.total_cmp(&b.1));
        Bed { format, n: format.n(), spk }
    }

    /// Where a pan position goes: `pan` -1…1 over `range` degrees centred on the front.
    pub fn angle(pan: f32, range: f32) -> f32 {
        let a = pan.clamp(-1.0, 1.0) * range.clamp(0.0, 360.0) * 0.5;
        let w = (a + 180.0).rem_euclid(360.0) - 180.0;
        // +180 and -180 are the same place; keep full range symmetrical
        if (a - 180.0).abs() < 1e-3 { 180.0 } else { w }
    }

    /// Per-channel gains (length `n`) for a source at `angle` with `diversity` 0…1; the squares
    /// of the gains sum to 1 (equal power).
    pub fn gains(&self, angle: f32, diversity: f32, out: &mut [f32]) {
        for g in out.iter_mut() {
            *g = 0.0;
        }
        let m = self.spk.len();
        if m == 0 {
            return;
        }
        let d = diversity.clamp(0.0, 1.0);
        let eq = d / m as f32;
        if m == 1 {
            out[self.spk[0].0] = 1.0;
            return;
        }
        let a = (angle + 180.0).rem_euclid(360.0) - 180.0;
        // the speaker at or just before `a` (going round), and the next one
        let mut i = m - 1;
        for (k, s) in self.spk.iter().enumerate() {
            if s.1 <= a {
                i = k;
            }
        }
        let j = (i + 1) % m;
        let (a0, mut a1) = (self.spk[i].1, self.spk[j].1);
        let mut a_rel = a;
        if a_rel < a0 {
            a_rel += 360.0;
        }
        if a1 <= a0 {
            a1 += 360.0;
        }
        let t = ((a_rel - a0) / (a1 - a0)).clamp(0.0, 1.0);
        let (p0, p1) = ((t * std::f32::consts::FRAC_PI_2).cos(), (t * std::f32::consts::FRAC_PI_2).sin());
        for (k, s) in self.spk.iter().enumerate() {
            let pair = if k == i { p0 } else if k == j { p1 } else { 0.0 };
            out[s.0] = ((1.0 - d) * pair * pair + eq).sqrt();
        }
    }

    /// Pairs of mirrored channels (left index, right index) for stereo effects.
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        let ch = self.format.channels();
        let mut v = Vec::new();
        for (i, &c) in ch.iter().enumerate() {
            let m = c.mirror();
            if m != c && sr::position(self.format, c).0 < 0.0 {
                if let Some(j) = ch.iter().position(|&x| x == m) {
                    v.push((i, j));
                }
            }
        }
        v
    }
}

/// The hook for the engine: when `ins` is an ES2, a Sculpture or a Sampler, renders this block into one
/// buffer per channel of `format` (instead of `ins.render`) and returns them; None for every
/// other instrument (render those as stereo and pan them as usual).
pub fn render_surround(ins: &mut dyn lg_dsp::Instrument, format: Format, frames: usize) -> Option<Vec<Vec<f32>>> {
    let any = ins.as_any_mut()?;
    let mut out = vec![vec![0.0f32; frames]; format.n()];
    if let Some(e) = any.downcast_mut::<crate::es2::Es2>() {
        e.render_surround(format, &mut out);
    } else if let Some(s) = any.downcast_mut::<crate::sculpture::Sculpture>() {
        s.render_surround(format, &mut out);
    } else if let Some(s) = any.downcast_mut::<crate::sampler::Sampler>() {
        s.render_surround(format, &mut out);
    } else {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(g: &[f32]) -> f32 {
        g.iter().map(|x| x * x).sum()
    }

    #[test]
    fn range_scales_the_angle_and_360_wraps_round() {
        assert!((Bed::angle(1.0, 90.0) - 45.0).abs() < 1e-3);
        assert!((Bed::angle(-1.0, 90.0) + 45.0).abs() < 1e-3);
        assert!((Bed::angle(0.5, 360.0) - 90.0).abs() < 1e-3);
        assert!((Bed::angle(1.0, 360.0) - 180.0).abs() < 1e-3);
        assert!((Bed::angle(-0.5, 360.0) + 90.0).abs() < 1e-3);
        assert_eq!(Bed::angle(0.7, 0.0), 0.0);
    }

    #[test]
    fn diversity_zero_uses_two_speakers_one_uses_all_equally() {
        let bed = Bed::new(Format::S51);
        let mut g = vec![0.0; bed.n];
        bed.gains(20.0, 0.0, &mut g);
        assert!((power(&g) - 1.0).abs() < 1e-4);
        assert_eq!(g.iter().filter(|x| **x > 1e-4).count(), 2, "{g:?}");
        assert_eq!(g[5], 0.0, "LFE stays silent");
        bed.gains(20.0, 1.0, &mut g);
        let nz: Vec<f32> = g.iter().copied().filter(|x| *x > 0.0).collect();
        assert_eq!(nz.len(), 5);
        assert!(nz.iter().all(|x| (x - nz[0]).abs() < 1e-5));
        assert!((power(&g) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_source_on_a_speaker_feeds_only_that_speaker() {
        let bed = Bed::new(Format::S51);
        let mut g = vec![0.0; bed.n];
        bed.gains(0.0, 0.0, &mut g);
        assert!((g[1] - 1.0).abs() < 1e-4, "{g:?}");
        bed.gains(110.0, 0.0, &mut g);
        assert!((g[4] - 1.0).abs() < 1e-4, "{g:?}");
    }

    #[test]
    fn going_round_passes_every_speaker() {
        let bed = Bed::new(Format::S71);
        let mut g = vec![0.0; bed.n];
        let mut best = vec![0.0f32; bed.n];
        for k in 0..=72 {
            let pan = -1.0 + 2.0 * k as f32 / 72.0;
            bed.gains(Bed::angle(pan, 360.0), 0.0, &mut g);
            for (b, x) in best.iter_mut().zip(&g) {
                *b = b.max(*x);
            }
        }
        for (i, b) in best.iter().enumerate() {
            if i != 7 {
                assert!(*b > 0.95, "speaker {i} {b}");
            }
        }
    }

    #[test]
    fn the_engine_hook_renders_es2_and_sculpture_and_leaves_other_instruments() {
        use lg_dsp::Instrument;
        let mut e = crate::es2::Es2::new(44100.0);
        e.note_on(60, 100);
        let ch = render_surround(&mut e, Format::S51, 512).unwrap();
        assert_eq!(ch.len(), 6);
        assert!(ch.iter().flatten().any(|x| *x != 0.0));
        let mut s = crate::sculpture::Sculpture::new(44100.0);
        assert!(render_surround(&mut s, Format::S71, 256).is_some_and(|c| c.len() == 8));
    }

    #[test]
    fn mirrored_pairs_exist_for_a_bed() {
        assert_eq!(Bed::new(Format::S51).pairs(), vec![(0, 2), (3, 4)]);
    }
}
