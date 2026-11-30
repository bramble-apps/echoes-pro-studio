//! Sculpture in a surround instance: each voice's two pickups are placed in the bed by their
//! pan positions (pickup spread, key spread, the Pan targets of the LFOs and envelopes) through
//! Surround Range, and spread over the speakers by Surround Diversity. The body EQ runs per
//! speaker, the delay per left/right pair of speakers.

use super::*;
use crate::surround_place::Bed;
use lg_dsp::surround::Format;

#[derive(Default)]
pub(super) struct State {
    pub dirty: bool,
    bed: Option<Bed>,
    bodies: Vec<BodyEq>,
    delays: Vec<(usize, usize, StereoDelay)>,
}

impl SVoice {
    #[allow(clippy::too_many_arguments)]
    fn render_sur(&mut self, bufs: &mut [Vec<f32>], pos: usize, m: usize, sh: &Sh, g: &Glob, bed: &Bed, range: f32, div: f32) {
        self.control(sh, g);
        let n = bed.n;
        let mut ga = vec![0.0f32; n];
        let mut gb = vec![0.0f32; n];
        bed.gains(Bed::angle(self.pans[0], range), div, &mut ga);
        bed.gains(Bed::angle(self.pans[1], range), div, &mut gb);
        // the stereo pan law puts a centred pickup at 0.5 on each side (power 0.5)
        let inv = if sh.invert { -1.0 } else { 1.0 };
        for k in 0..n {
            ga[k] *= std::f32::consts::FRAC_1_SQRT_2;
            gb[k] *= std::f32::consts::FRAC_1_SQRT_2 * inv;
        }
        let ovs = sh.ovs;
        let inv_ovs = 1.0 / ovs as f32;
        let mut peak = 0.0f32;
        let ticks = if self.held { 1 } else { 0 };
        for i in 0..m {
            let ext = if g.ext_pos + i < g.ext_n { g.ext[g.ext_pos + i] } else { 0.0 };
            for o in 0..3 {
                if self.op[o].kind != 0 {
                    self.objs[o].step(&mut self.guide, &self.op[o], ext, ticks);
                } else {
                    self.objs[o].last_kind = 0;
                }
            }
            let (mut a, mut b) = (0.0, 0.0);
            for _ in 0..ovs {
                self.guide.tick();
                a += self.guide.disp(self.pa);
                b += self.guide.disp(self.pb);
            }
            a *= PICK_GAIN * inv_ovs;
            b *= PICK_GAIN * inv_ovs;
            let amp = self.env.next();
            let mut xa = a * amp;
            let mut xb = b * amp;
            if sh.ws_on {
                xa = waveshape(sh.ws_ty, self.ws.0, self.ws.1, xa);
                xb = waveshape(sh.ws_ty, self.ws.0, self.ws.1, xb);
            }
            if sh.f_on {
                xa = self.filter(sh, 0, xa);
                xb = self.filter(sh, 1, xb);
            }
            let mut gain = OUT_GAIN * self.out_gain;
            if self.killing {
                gain *= self.fade.next();
            }
            xa *= gain;
            xb *= gain;
            if sh.limiter == 2 || sh.limiter == 3 {
                let gl = self.poly_lim.gain(xa.abs().max(xb.abs()), 0.5);
                xa *= gl;
                xb *= gl;
            }
            peak = peak.max(xa.abs()).max(xb.abs());
            for k in 0..n {
                bufs[k][pos + i] += xa * ga[k] + xb * gb[k];
            }
        }
        self.level = peak;
        if peak < 1e-6 && !self.held {
            self.silent += m as u32;
        } else {
            self.silent = 0;
        }
        if (self.killing && self.fade.gain <= 0.0) || self.env.idle() || self.silent > (sh.rate * 0.25) as u32 {
            self.on = false;
        }
    }
}

/// A speaker pair's delay times under the surround Groove Pad's front/rear setting `fr`
/// (-1…1): above the centre the rear pairs' times shorten, below it the front pairs'.
fn front_rear(ds: crate::sculpture_fx::DelaySet, fr: f32, rear: bool) -> crate::sculpture_fx::DelaySet {
    let k = if fr > 0.0 && rear {
        1.0 - fr.min(0.95)
    } else if fr < 0.0 && !rear {
        1.0 - (-fr).min(0.95)
    } else {
        1.0
    };
    crate::sculpture_fx::DelaySet { time_l: ds.time_l * k, time_r: ds.time_r * k, ..ds }
}

impl Sculpture {
    /// Renders this block into the channels of a surround format (`out`: one buffer per channel
    /// in the format's order) and adds it to them.
    pub fn render_surround(&mut self, format: Format, out: &mut [Vec<f32>]) {
        let n = out.iter().map(|c| c.len()).min().unwrap_or(0);
        if n == 0 {
            return;
        }
        if self.sur.bed.as_ref().map(|b| b.format) != Some(format) {
            let bed = Bed::new(format);
            self.sur.bodies = vec![self.body.clone(); bed.n];
            self.sur.delays = bed.pairs().into_iter().map(|(l, r)| (l, r, StereoDelay::new(self.rate))).collect();
            self.sur.bed = Some(bed);
            self.sur.dirty = true;
        }
        let bed = self.sur.bed.clone().unwrap();
        if self.sur.dirty {
            self.sur.dirty = false;
            let on = self.p(B_ON) >= 0.5;
            let (md, p1, p2, p3, p4) = (self.p(B_MODEL).round() as usize, self.p(B_P1), self.p(B_P2), self.p(B_P3), self.p(B_P4));
            for b in &mut self.sur.bodies {
                b.set(on, md, p1, p2, p3, p4);
            }
            let (lo, hi) = (self.p(D_LOCUT), self.p(D_HICUT));
            for d in &mut self.sur.delays {
                d.2.set_filters(lo, hi);
            }
        }
        let range = self.p(SURR_RANGE);
        let div = self.p(SURR_DIV);
        let (gl, gr) = self.ch.out_gains();
        let vol = lg_dsp::db_to_gain(self.p(LEVEL)) * (gl + gr) * 0.5;
        let lim_mono = self.sh.limiter == 1 || self.sh.limiter == 3;
        let ds = self.delay_set();
        // (the surround Groove Pad: front against rear delay times, as Groove sets left against
        // right; each speaker pair's delay takes its side's times)
        let fr = self.p(D_GROOVE_FR);
        let pair_sets: Vec<crate::sculpture_fx::DelaySet> = self.sur.delays.iter().map(|(l, _, _)| front_rear(ds, fr, lg_dsp::surround::position(format, format.channels()[*l]).0.abs() > 90.0)).collect();
        let mut bufs: Vec<Vec<f32>> = vec![vec![0.0; CTRL]; bed.n];
        let mut pos = 0;
        while pos < n {
            let m = (n - pos).min(CTRL);
            self.block_start(m);
            for b in bufs.iter_mut() {
                b[..m].fill(0.0);
            }
            for v in &mut self.voices {
                if v.on {
                    v.render_sur(&mut bufs, 0, m, &self.sh, &self.glob, &bed, range, div);
                }
            }
            for (k, b) in bufs.iter_mut().enumerate() {
                for x in b[..m].iter_mut() {
                    *x = self.sur.bodies[k].run(0, *x);
                }
            }
            for (k, (l, r, d)) in self.sur.delays.iter_mut().enumerate() {
                // left channels always come before their right mirrors in a bed
                let (lo, hi) = bufs.split_at_mut(*r);
                d.process(&mut lo[*l][..m], &mut hi[0][..m], &pair_sets[k]);
            }
            for i in 0..m {
                let mut gmul = vol;
                if lim_mono {
                    let pk = bufs.iter().fold(0.0f32, |a, b| a.max((b[i] * vol).abs()));
                    gmul *= self.lim.gain(pk, 0.95);
                }
                for (k, b) in bufs.iter().enumerate() {
                    if let Some(o) = out.get_mut(k) {
                        o[pos + i] += b[i] * gmul;
                    }
                }
            }
            self.glob.ext_pos += m;
            pos += m;
        }
        if self.glob.ext_pos >= self.glob.ext_n {
            self.glob.ext_n = 0;
            self.glob.ext_pos = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(c: &[f32]) -> f32 {
        c.iter().map(|x| x * x).sum()
    }

    fn run(s: &mut Sculpture, blocks: usize) -> Vec<f32> {
        let fmt = Format::S51;
        let mut tot = vec![0.0f32; fmt.n()];
        for _ in 0..blocks {
            let mut blk = vec![vec![0.0f32; 1024]; fmt.n()];
            s.render_surround(fmt, &mut blk);
            for (t, b) in tot.iter_mut().zip(&blk) {
                *t += energy(b);
            }
        }
        tot
    }

    #[test]
    fn front_rear_groove_shortens_one_side_of_the_bed() {
        let ds = crate::sculpture_fx::DelaySet { on: true, time_l: 0.4, time_r: 0.4, fb: 0.0, xfeed: 0.0, wet: 0.5, lo: 20.0, hi: 20000.0, inbal: 0.0, width: 1.0 };
        assert_eq!(front_rear(ds, 0.5, true).time_l, 0.2);
        assert_eq!(front_rear(ds, 0.5, false).time_l, 0.4);
        assert_eq!(front_rear(ds, -0.5, false).time_r, 0.2);
        assert_eq!(front_rear(ds, 0.0, true).time_r, 0.4);
    }

    #[test]
    fn sculpture_sound_reaches_the_surround_speakers_not_the_lfe() {
        let mut s = Sculpture::new(44100.0);
        s.params.set(SURR_RANGE, 360.0);
        s.params.set(SURR_DIV, 1.0);
        s.refresh();
        s.note_on(60, 100);
        let t = run(&mut s, 8);
        assert!(t[0] > 1e-6 && t[1] > 1e-6 && t[3] > 1e-6 && t[4] > 1e-6, "{t:?}");
        assert_eq!(t[5], 0.0);
    }

    #[test]
    fn surround_range_zero_keeps_the_sound_in_the_front_centre() {
        let mut s = Sculpture::new(44100.0);
        s.params.set(SURR_RANGE, 0.0);
        s.params.set(SURR_DIV, 0.0);
        s.refresh();
        s.note_on(60, 100);
        let t = run(&mut s, 8);
        assert!(t[1] > 1e-6, "{t:?}");
        assert!(t[3] + t[4] < t[1] * 1e-4, "{t:?}");
    }

    #[test]
    fn pickup_spread_scales_with_surround_range() {
        let mut wide = Sculpture::new(44100.0);
        wide.params.set(SURR_RANGE, 360.0);
        wide.params.set(SURR_DIV, 0.0);
        wide.params.set(SPREAD_PICK, 1.0);
        wide.refresh();
        wide.note_on(60, 100);
        let tw = run(&mut wide, 8);
        let mut narrow = Sculpture::new(44100.0);
        narrow.params.set(SURR_RANGE, 60.0);
        narrow.params.set(SURR_DIV, 0.0);
        narrow.params.set(SPREAD_PICK, 1.0);
        narrow.refresh();
        narrow.note_on(60, 100);
        let tn = run(&mut narrow, 8);
        let rear_w = tw[3] + tw[4];
        let rear_n = tn[3] + tn[4];
        assert!(rear_w > rear_n * 10.0, "{rear_w} vs {rear_n}");
    }

    #[test]
    fn a_sawtooth_lfo_on_pickup_pan_circles_the_voice_round_the_bed() {
        let mut s = Sculpture::new(44100.0);
        s.params.set(SURR_RANGE, 360.0);
        s.params.set(SURR_DIV, 0.0);
        s.params.set(lfo(0, L_ON), 1.0);
        s.params.set(lfo(0, L_WAVE), 2.0);
        s.params.set(lfo(0, L_RATE), 3.0);
        s.params.set(lfo(0, L_PHASE), 1.0);
        s.params.set(lfo_r(0, 0, R_ON), 1.0);
        s.params.set(lfo_r(0, 0, R_TARGET), TARGETS.iter().position(|t| *t == "Pickup Pan A+B").unwrap() as f32);
        s.params.set(lfo_r(0, 0, R_AMT), 1.0);
        s.refresh();
        s.note_on(60, 100);
        let t = run(&mut s, 60);
        for k in [0usize, 1, 2, 3, 4] {
            assert!(t[k] > 1e-6, "speaker {k} never sounded: {t:?}");
        }
    }
}
