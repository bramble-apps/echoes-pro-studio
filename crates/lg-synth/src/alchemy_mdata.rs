//! Playing resynthesised content (additive or spectral data, with an analysed formant shape) —
//! one source's, or several sources' morphed: elemental morphing cross-synthesises the sources'
//! data (the Additive / Spectral knob weights the partial or bin levels and frequencies, the
//! Formant knob the analysed formant shapes, the Envelope knob the timing), only between sources
//! analysed with the same engine. The sources are time-aligned at their warp markers: the
//! morphed timeline's markers are the sources' markers weighted by the Envelope knob, and the
//! stretch between two markers maps onto the same-numbered stretch of every source (so attacks
//! of fast- and slow-attack sources meet according to the morph position).

use std::sync::Arc;

use crate::alchemy_add::AddData;
use crate::alchemy_formant::FormantData;
use crate::alchemy_partials::NP;
use crate::alchemy_spec::{self as sp, SpecData};

#[derive(Clone)]
pub enum Data {
    Add(Arc<AddData>),
    Spec(Arc<SpecData>),
}

impl Data {
    pub fn duration(&self) -> f32 {
        match self {
            Data::Add(d) => d.duration(),
            Data::Spec(d) => d.duration(),
        }
    }
    pub fn root(&self) -> u8 {
        match self {
            Data::Add(d) => d.root,
            Data::Spec(d) => d.root,
        }
    }
    /// The warp markers (five after an analysis), else the start and end.
    pub fn markers(&self) -> Vec<f32> {
        let mut fallback = [0.0; 2];
        self.markers_slice(&mut fallback).to_vec()
    }
    /// Borrowed view of the warp markers without heap allocation, using `fallback` when absent.
    pub fn markers_slice<'a>(&'a self, fallback: &'a mut [f32; 2]) -> &'a [f32] {
        let m = match self {
            Data::Add(d) => &d.markers,
            Data::Spec(d) => &d.markers,
        };
        if m.len() >= 2 && m.windows(2).all(|w| w[1] >= w[0]) {
            m
        } else {
            *fallback = [0.0, self.duration()];
            &fallback[..]
        }
    }
}

/// Maximum number of warp markers handled on the stack in `timeline_buf`.
pub const MAX_MARKERS: usize = 16;

/// One source's share of what plays: its data, formant shape, and weights for the content
/// (Additive or Spectral knob), the formant shape and the timing (Envelope knob).
#[derive(Clone)]
pub struct Part {
    pub data: Data,
    pub form: Option<Arc<FormantData>>,
    pub w: f32,
    pub wf: f32,
    pub we: f32,
    /// The Pitch morph's weight: the share of this source's pitch contour (its melody) in the
    /// morphed sound, apart from its timbre (`w`).
    pub wp: f32,
}

/// Writes the morphed timeline's markers into `out` without heap allocation, returning their count.
pub fn timeline_buf(parts: &[Part], out: &mut [f32; MAX_MARKERS]) -> usize {
    if parts.is_empty() {
        return 0;
    }
    let mut fallbacks = [[0.0f32; 2]; 4];
    let count = parts.len().min(4);
    let mut n = usize::MAX;
    let mut same = true;
    for (i, p) in parts[..count].iter().enumerate() {
        let len = p.data.markers_slice(&mut fallbacks[i]).len();
        if n == usize::MAX {
            n = len;
        } else if len != n {
            same = false;
            n = n.min(len);
        }
    }
    let k = if same && n <= MAX_MARKERS { n } else { 2 };
    let tw: f32 = parts[..count].iter().map(|p| p.we).sum::<f32>().max(1e-6);
    for (idx, slot) in out[..k].iter_mut().enumerate() {
        let mut sum = 0.0f32;
        for (pi, p) in parts[..count].iter().enumerate() {
            let m = p.data.markers_slice(&mut fallbacks[pi]);
            let v = if same && n <= MAX_MARKERS { m[idx] } else if idx == 0 { m[0] } else { m[m.len() - 1] };
            sum += p.we * v;
        }
        *slot = sum / tw;
    }
    k
}

/// The morphed timeline's markers: each marker the sources' same-numbered markers weighted by
/// the Envelope knob (sources with other marker counts: their start and end only).
pub fn timeline(parts: &[Part]) -> Vec<f32> {
    if parts.len() <= 4 {
        let mut buf = [0.0f32; MAX_MARKERS];
        let mut fb = [0.0f32; 2];
        if parts.iter().all(|p| p.data.markers_slice(&mut fb).len() <= MAX_MARKERS) {
            let k = timeline_buf(parts, &mut buf);
            return buf[..k].to_vec();
        }
    }
    let ms: Vec<Vec<f32>> = parts.iter().map(|p| p.data.markers()).collect();
    let n = ms.iter().map(|m| m.len()).min().unwrap_or(2);
    let same = ms.iter().all(|m| m.len() == n);
    let tw: f32 = parts.iter().map(|p| p.we).sum::<f32>().max(1e-6);
    let pick = |m: &Vec<f32>, i: usize| if same { m[i] } else if i == 0 { m[0] } else { m[m.len() - 1] };
    let k = if same { n } else { 2 };
    (0..k).map(|i| parts.iter().zip(&ms).map(|(p, m)| p.we * pick(m, i)).sum::<f32>() / tw).collect()
}

/// A time on the morphed timeline as the same place in a source: between the same-numbered
/// markers, in proportion.
pub fn source_time(t: f32, mm: &[f32], ms: &[f32]) -> f32 {
    if mm.len() < 2 || ms.len() < 2 {
        return t;
    }
    let ms2 = [ms[0], ms[ms.len() - 1]];
    let mm2 = [mm[0], mm[mm.len() - 1]];
    let (mm_use, ms_use): (&[f32], &[f32]) = if ms.len() == mm.len() { (mm, ms) } else { (&mm2, &ms2) };
    let i = mm_use.windows(2).position(|w| t < w[1]).unwrap_or(mm_use.len() - 2);
    let span = mm_use[i + 1] - mm_use[i];
    let f = if span > 1e-6 { (t - mm_use[i]) / span } else { 0.0 };
    ms_use[i] + f.max(0.0) * (ms_use[i + 1] - ms_use[i])
}

/// The content at morphed time `t`: partial (or bin) levels, frequency ratios to the played
/// note's fundamental, and pans, each source's weighted by `w`. Returns whether spectral data
/// played (its bins are frequencies, not harmonics).
pub fn fill(parts: &[Part], mm: &[f32], t: f32, ba: &mut [f32; NP], bq: &mut [f32; NP], dpan: &mut [f32; NP]) -> bool {
    let tw: f32 = parts.iter().map(|p| p.w).sum::<f32>().max(1e-6);
    // the melody follows the Pitch morph's weights (the timbre's, when Pitch is not morphed apart)
    let twp: f32 = parts.iter().map(|p| p.wp).sum::<f32>();
    let mut spec = false;
    let (mut a, mut q, mut pn) = ([0.0f32; NP], [0.0f32; NP], [0.0f32; NP]);
    for p in parts.iter().filter(|p| p.w > 0.0 || p.wp > 0.0) {
        let w = p.w / tw;
        let wq = if twp > 1e-6 { p.wp / twp } else { w };
        let mut pm_fb = [0.0f32; 2];
        let pm = p.data.markers_slice(&mut pm_fb);
        let ts = source_time(t, mm, pm);
        // past its end marker a source is silent
        if pm.len() >= 2 && ts > pm[pm.len() - 1] + 1e-4 {
            continue;
        }
        match &p.data {
            Data::Add(d) => {
                d.at(ts, &mut a, &mut q, &mut pn);
                for k in 0..NP {
                    ba[k] += w * a[k];
                    // a partial missing in a source keeps the others' tuning
                    bq[k] += wq * if q[k] > 0.0 { q[k] } else { (k + 1) as f32 };
                    dpan[k] += w * pn[k];
                }
            }
            Data::Spec(d) => {
                spec = true;
                let (mut fl, mut fr) = ([0.0f32; sp::BINS], [0.0f32; sp::BINS]);
                d.frame(ts, &mut fl, &mut fr);
                let rh = lg_dsp::midi_hz(d.root as f32);
                for b in 1..sp::BINS.min(NP) {
                    let x = (fl[b] + fr[b]) * 0.5;
                    ba[b] += w * x * 0.3;
                    bq[b] += wq * sp::bin_hz(b) / rh;
                    dpan[b] += w * if x > 1e-9 { ((fr[b] - fl[b]) / (fl[b] + fr[b])).clamp(-1.0, 1.0) } else { 0.0 };
                }
            }
        }
    }
    spec
}

/// `refine_spec`'s per-voice memory: each part's last analysed column (data address, column)
/// and its frequencies and tonality, so a column is worked out once, not every block.
#[derive(Clone)]
pub struct PvCache {
    key: [(usize, usize); 4],
    freq: [[f32; sp::BINS]; 4],
    tonal: [[bool; sp::BINS]; 4],
}

impl Default for PvCache {
    fn default() -> Self {
        PvCache { key: [(0, usize::MAX); 4], freq: [[0.0; sp::BINS]; 4], tonal: [[true; sp::BINS]; 4] }
    }
}

/// Spectral data played by inverse FFT: each analysed bin at its own measured frequency (the
/// phase advance between columns) rather than the bin's centre, and the bins whose phase is
/// incoherent marked noisy (played with random phases). Bins without analysed phases keep their
/// centres (`fill`'s ratios).
pub fn refine_spec(parts: &[Part], mm: &[f32], t: f32, bq: &mut [f32; NP], noisy: &mut [bool; NP], cache: &mut PvCache) {
    let tw: f32 = parts.iter().map(|p| p.w).sum::<f32>().max(1e-6);
    let twp: f32 = parts.iter().map(|p| p.wp).sum::<f32>();
    let heavy = parts.iter().enumerate().max_by(|a, b| a.1.w.total_cmp(&b.1.w)).map(|x| x.0);
    let (mut q, mut any) = ([0.0f32; NP], false);
    for (i, p) in parts.iter().enumerate().take(4).filter(|(_, p)| p.w > 0.0 || p.wp > 0.0) {
        let Data::Spec(d) = &p.data else { continue };
        let mut pm_fb = [0.0f32; 2];
        let pm = p.data.markers_slice(&mut pm_fb);
        let ts = source_time(t, mm, pm);
        if pm.len() >= 2 && ts > pm[pm.len() - 1] + 1e-4 {
            continue;
        }
        let Some(c) = d.pv_column(ts) else { continue };
        let key = (Arc::as_ptr(d) as usize, c);
        if cache.key[i] != key {
            d.pv(c, &mut cache.freq[i], &mut cache.tonal[i]);
            cache.key[i] = key;
        }
        let wq = if twp > 1e-6 { p.wp / twp } else { p.w / tw };
        let rh = lg_dsp::midi_hz(d.root as f32);
        for b in 1..sp::BINS.min(NP) {
            q[b] += wq * cache.freq[i][b].max(1.0) / rh;
            if Some(i) == heavy {
                noisy[b] = !cache.tonal[i][b];
            }
        }
        any = true;
    }
    if any {
        bq[1..sp::BINS.min(NP)].copy_from_slice(&q[1..sp::BINS.min(NP)]);
    }
}

/// Writes each part's own time for morphed time `t` into `out` without allocation.
pub fn times_buf(parts: &[Part], mm: &[f32], t: f32, out: &mut [f32; 4]) -> usize {
    let mut fb = [0.0f32; 2];
    let n = parts.len().min(4);
    for (dst, p) in out[..n].iter_mut().zip(&parts[..n]) {
        *dst = source_time(t, mm, p.data.markers_slice(&mut fb));
    }
    n
}

/// Each part's own time for morphed time `t`.
pub fn times(parts: &[Part], mm: &[f32], t: f32) -> Vec<f32> {
    let mut fb = [0.0f32; 2];
    parts.iter().map(|p| source_time(t, mm, p.data.markers_slice(&mut fb))).collect()
}

/// The (morphed) analysed formant gain at `hz` for a partial; `ts`: each part's time (`times`);
/// `lookup` maps a frequency onto a source's shape (Shift / KTrack / Size against its root).
pub fn formant_gain(parts: &[Part], ts: &[f32], lookup: &dyn Fn(f32, u8) -> f32, hz: f32) -> Option<f32> {
    let (mut g, mut tw) = (0.0, 0.0);
    for (p, &ts) in parts.iter().zip(ts) {
        if p.wf <= 0.0 {
            continue;
        }
        if let Some(f) = &p.form {
            g += p.wf * f.gain(ts, lookup(hz, p.data.root()));
            tw += p.wf;
        }
    }
    (tw > 0.0).then(|| g / tw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alchemy_add::Pt;

    fn src(amp: f32, att: f32, end: f32) -> Data {
        let env = vec![Pt { t: 0.0, amp: 0.0, tune: 0.0, pan: 0.0 }, Pt { t: att, amp, tune: 0.0, pan: 0.0 }, Pt { t: end, amp, tune: 0.0, pan: 0.0 }];
        Data::Add(Arc::new(AddData { partials: vec![env.clone(), env], phase: vec![0.0; 2], f0: 130.0, root: 48, markers: vec![0.0, att, att + 0.1, end - 0.1, end] }))
    }

    #[test]
    fn markers_align_and_envelope_morphs_timing() {
        let fast = src(1.0, 0.01, 1.0);
        let slow = src(0.5, 0.5, 2.0);
        let parts = |we: f32| vec![Part { data: fast.clone(), form: None, w: 0.5, wf: 0.0, we: 1.0 - we, wp: 0.5 }, Part { data: slow.clone(), form: None, w: 0.5, wf: 0.0, we, wp: 0.5 }];
        // Envelope at A: A's timing; at B: B's; halfway: the markers halfway
        let mm = timeline(&parts(0.0));
        assert!((mm[1] - 0.01).abs() < 1e-6);
        let mm = timeline(&parts(1.0));
        assert!((mm[1] - 0.5).abs() < 1e-6);
        let mm = timeline(&parts(0.5));
        assert!((mm[1] - 0.255).abs() < 1e-5 && (mm[4] - 1.5).abs() < 1e-5);
        // same-numbered markers meet: the morphed attack end is each source's attack end
        assert!((source_time(mm[1], &mm, &fast.markers()) - 0.01).abs() < 1e-5);
        assert!((source_time(mm[1], &mm, &slow.markers()) - 0.5).abs() < 1e-5);
        // the content halfway between the two levels at the attack end
        let (mut a, mut q, mut p) = ([0.0; NP], [0.0; NP], [0.0; NP]);
        fill(&parts(0.5), &mm, mm[1], &mut a, &mut q, &mut p);
        assert!((a[0] - 0.75).abs() < 1e-3, "{}", a[0]);
        assert!((q[1] - 2.0).abs() < 0.02, "{}", q[1]);
    }

    #[test]
    fn alchemy_param_ids_unique() {
        let mut ids: Vec<u32> = crate::alchemy::all_params().iter().map(|p| p.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate Alchemy parameter ids");
    }

    #[test]
    fn additive_weight_moves_partials() {
        let a1 = src(1.0, 0.01, 1.0);
        let b1 = src(0.2, 0.01, 1.0);
        let mm = timeline(&[Part { data: a1.clone(), form: None, w: 1.0, wf: 0.0, we: 1.0, wp: 1.0 }]);
        let run = |w: f32| {
            let parts = vec![Part { data: a1.clone(), form: None, w: 1.0 - w, wf: 0.0, we: 0.5, wp: 1.0 - w }, Part { data: b1.clone(), form: None, w, wf: 0.0, we: 0.5, wp: w }];
            let (mut a, mut q, mut p) = ([0.0; NP], [0.0; NP], [0.0; NP]);
            fill(&parts, &mm, 0.5, &mut a, &mut q, &mut p);
            a[0]
        };
        assert!(run(0.0) > run(0.5) && run(0.5) > run(1.0));
        assert!((run(1.0) - 0.2).abs() < 1e-3);
    }

    /// A steady two-partial source whose pitch sits `tune` semitones off its root.
    fn tuned(amp: f32, tune: f32) -> Data {
        let env = vec![Pt { t: 0.0, amp, tune, pan: 0.0 }, Pt { t: 1.0, amp, tune, pan: 0.0 }];
        Data::Add(Arc::new(AddData { partials: vec![env.clone(), env], phase: vec![0.0; 2], f0: lg_dsp::midi_hz(48.0), root: 48, markers: vec![0.0, 1.0] }))
    }

    #[test]
    fn pitch_morph_moves_the_melody_apart_from_the_timbre() {
        let a = tuned(1.0, 0.0);
        let b = tuned(0.2, 12.0);
        let mm = vec![0.0, 1.0];
        let run = |wp_b: f32| {
            // timbre fully A; the melody weighted between A and B by the Pitch morph
            let parts = vec![Part { data: a.clone(), form: None, w: 1.0, wf: 0.0, we: 1.0, wp: 1.0 - wp_b }, Part { data: b.clone(), form: None, w: 0.0, wf: 0.0, we: 0.0, wp: wp_b }];
            let (mut am, mut q, mut p) = ([0.0; NP], [0.0; NP], [0.0; NP]);
            fill(&parts, &mm, 0.5, &mut am, &mut q, &mut p);
            (am[0], q[0])
        };
        let (amp0, q0) = run(0.0);
        let (amp1, q1) = run(1.0);
        assert!((amp0 - 1.0).abs() < 1e-3 && (amp1 - 1.0).abs() < 1e-3, "the timbre stays A's");
        assert!((q0 - 1.0).abs() < 1e-3);
        assert!((q1 - 2.0).abs() < 1e-3, "A follows B's pitch, an octave up: {q1}");
    }
}
