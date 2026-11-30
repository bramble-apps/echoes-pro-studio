//! ES2 in a surround instance: the voices are placed in the bed by their Pan (router Pan
//! target, unison spread) through Surround Range, and spread over the speakers by Surround
//! Diversity (the extended parameter plus the router's Diversity target).

use super::*;
use crate::surround_place::Bed;
use lg_dsp::surround::Format;

#[derive(Default)]
pub(super) struct State {
    pub on: bool,
    bed: Option<Bed>,
    /// One buffer per channel of the format, `frames` long.
    pub out: Vec<Vec<f32>>,
    dist: Vec<dsp::OnePole>,
    mono: Vec<f32>,
    scratch: Vec<f32>,
}

impl Es2 {
    /// Renders this block into the channels of a surround format (`out`: one buffer per channel
    /// in the format's order, all the same length) and adds it to them.
    pub fn render_surround(&mut self, format: Format, out: &mut [Vec<f32>]) {
        let n = out.iter().map(|c| c.len()).min().unwrap_or(0);
        if n == 0 {
            return;
        }
        let bed = Bed::new(format);
        if self.sur.bed.as_ref().map(|b| b.format) != Some(format) {
            self.sur.dist = vec![dsp::OnePole::default(); bed.n];
            self.sur.bed = Some(bed.clone());
        }
        self.sur.out = vec![vec![0.0; n]; bed.n];
        self.sur.mono = vec![0.0; CHUNK];
        self.sur.scratch = vec![0.0; CHUNK];
        self.sur.on = true;
        let mut l = vec![0.0f32; n];
        let mut r = vec![0.0f32; n];
        self.render(&mut l, &mut r);
        self.sur.on = false;
        self.sh.sur = false;
        for (o, s) in out.iter_mut().zip(self.sur.out.iter()) {
            for (a, b) in o.iter_mut().zip(s) {
                *a += *b;
            }
        }
    }

    /// The voices of one chunk into the surround buffers (called from `render` in place of the
    /// stereo voice mix).
    pub(super) fn render_voices_surround(&mut self, m: usize, pos: usize, level: f32) {
        let Some(bed) = self.sur.bed.clone() else { return };
        let range = self.sh.g(194);
        let div_base = self.sh.g(195);
        let legacy = self.sh.g(196) >= 0.5;
        let dist = self.sh.g(117);
        let hard = self.sh.g(116) >= 0.5;
        let mut g = vec![0.0f32; bed.n];
        let mut mono = std::mem::take(&mut self.sur.mono);
        let mut scratch = std::mem::take(&mut self.sur.scratch);
        for v in &mut self.poly.voices {
            if !v.active() {
                continue;
            }
            mono[..m].fill(0.0);
            scratch[..m].fill(0.0);
            v.render(&mut mono[..m], &mut scratch[..m], &self.sh, &self.ch.ctl);
            bed.gains(Bed::angle(v.pan_now, range), (div_base + v.div_now).clamp(0.0, 1.0), &mut g);
            if legacy {
                let s: f32 = g.iter().sum();
                if s > 0.0 {
                    for x in g.iter_mut() {
                        *x /= s;
                    }
                }
            }
            for (k, out) in self.sur.out.iter_mut().enumerate() {
                let gk = g[k] * level;
                if gk != 0.0 {
                    for i in 0..m {
                        out[pos + i] += mono[i] * gk;
                    }
                }
            }
        }
        if dist > 0.0 {
            let gd = 1.0 + dist * dist * 40.0;
            let make = 1.0 / gd.sqrt();
            for (k, out) in self.sur.out.iter_mut().enumerate() {
                for i in 0..m {
                    let a = out[pos + i] * gd;
                    let a = if hard { a.clamp(-1.0, 1.0) } else { dsp::fast_tanh(a) };
                    out[pos + i] = self.sur.dist[k].lp(a) * make;
                }
            }
        }
        self.sur.mono = mono;
        self.sur.scratch = scratch;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(c: &[f32]) -> f32 {
        c.iter().map(|x| x * x).sum()
    }

    fn play(range: f32, div: f32) -> Vec<Vec<f32>> {
        let mut s = Es2::new(44100.0);
        s.params.set(194, range);
        s.params.set(195, div);
        s.update();
        s.note_on(60, 100);
        let fmt = Format::S51;
        let mut out = vec![vec![0.0f32; 4096]; fmt.n()];
        for _ in 0..4 {
            let mut blk: Vec<Vec<f32>> = out.iter().map(|c| vec![0.0; c.len()]).collect();
            s.render_surround(fmt, &mut blk);
            for (o, b) in out.iter_mut().zip(blk) {
                for (a, x) in o.iter_mut().zip(b) {
                    *a += x * x;
                }
            }
        }
        out
    }

    #[test]
    fn centred_voice_in_a_surround_instance_sits_in_the_front_and_lfe_is_silent() {
        let out = play(360.0, 0.0);
        assert!(energy(&out[1]) > 1e-3, "centre speaker has the voice");
        assert_eq!(energy(&out[5]), 0.0, "LFE");
        assert!(energy(&out[3]) < 1e-6 && energy(&out[4]) < 1e-6, "no rear sound");
    }

    #[test]
    fn diversity_one_feeds_every_speaker() {
        let out = play(360.0, 1.0);
        for k in 0..5 {
            assert!(energy(&out[k]) > 1e-4, "speaker {k}");
        }
    }

    #[test]
    fn a_router_pan_target_moves_the_voice_round_the_bed() {
        let mut s = Es2::new(44100.0);
        s.params.set(194, 360.0);
        s.params.set(195, 0.0);
        let src = MM_SOURCES.iter().position(|x| *x == "ModWhl").unwrap() as f32;
        let tgt = MM_TARGETS.iter().position(|x| *x == "Pan").unwrap() as f32;
        s.params.set(41, tgt);
        s.params.set(42, src);
        s.params.set(43, 0.0);
        s.params.set(44, 1.0);
        s.update();
        s.note_on(60, 100);
        let fmt = Format::S51;
        let mut tot = vec![0.0f32; fmt.n()];
        s.controller(1, 127);
        for _ in 0..6 {
            let mut blk = vec![vec![0.0f32; 2048]; fmt.n()];
            s.render_surround(fmt, &mut blk);
            for (t, b) in tot.iter_mut().zip(&blk) {
                *t += energy(b);
            }
        }
        assert!(tot[3] > 1e-4 && tot[4] > 1e-4, "full Pan at Range 360 is behind the listener: {tot:?}");
        assert!(tot[1] < tot[3] * 0.01, "{tot:?}");
    }

    #[test]
    fn a_sawtooth_lfo_on_the_pan_target_at_range_360_circles_the_voice() {
        let mut s = Es2::new(44100.0);
        s.params.set(194, 360.0);
        s.params.set(195, 0.0);
        s.params.set(91, LFO_WAVES.iter().position(|w| *w == "Sawtooth").unwrap() as f32);
        s.params.set(92, 0.6);
        s.params.set(41, MM_TARGETS.iter().position(|x| *x == "Pan").unwrap() as f32);
        s.params.set(42, MM_SOURCES.iter().position(|x| *x == "LFO1").unwrap() as f32);
        s.params.set(43, 0.0);
        s.params.set(44, 1.0);
        s.update();
        s.note_on(60, 100);
        let fmt = Format::S51;
        let mut tot = vec![0.0f32; fmt.n()];
        for _ in 0..160 {
            let mut blk = vec![vec![0.0f32; 1024]; fmt.n()];
            s.render_surround(fmt, &mut blk);
            for (t, b) in tot.iter_mut().zip(&blk) {
                *t += energy(b);
            }
        }
        for k in 0..5 {
            assert!(tot[k] > 1e-4, "speaker {k} was never reached: {tot:?}");
        }
    }
}
