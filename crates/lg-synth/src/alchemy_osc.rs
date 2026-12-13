//! Alchemist's partial renderers (ideas from the FAS audio server's oscillator bank, our own code):
//!
//! - `magic_bank`: the additive partials as recursive "magic circle" (coupled-form) sine
//!   oscillators, eight partials side by side so the compiler runs them as vector lanes. Each block
//!   every oscillator is seeded from the partial's phase (cycles) and its exact step, so pitch
//!   bends, glides and vibrato change the step without a jump, the state never drifts (it is
//!   re-seeded from the phase every block) and Alchemy's start-phase options keep working. Levels
//!   ramp from the previous block's to this block's across the block (no zipper steps).
//! - `SpecIfft`: the spectral element played by inverse FFT and overlap-add. Each frame every
//!   partial (bin) is written into the spectrum as the exact transform of a Blackman-Harris-windowed
//!   sine at its own frequency (Rodet & Depalle's FFT⁻¹ synthesis), so any frequency plays in tune
//!   and smoothly; the phase of tonal bins runs on from frame to frame (phase-vocoder style), noisy
//!   bins (Noise mode, or analysed bins whose frequency wanders) get a fresh random phase each
//!   frame. Analysed bins play at the frequency their phases measure (`alchemy_mdata::refine_spec`,
//!   `SpecData::true_hz`) rather than at the bin's centre. Hop a quarter window (the Blackman-
//!   Harris windows then add up to a constant). No look-ahead: a frame starts at the moment it is
//!   made, so changes are spread over the window (N/2 = 256 samples at 48 kHz, 5.3 ms) rather than
//!   delayed; the first frames of a note are pre-rolled so it starts at full level like the
//!   oscillators.
//!
//! `set_dsp_paths` picks the renderers for the calling thread (A/B checks only; not a setting).

use std::cell::Cell;
use std::sync::OnceLock;

use crate::alchemy_partials::NP;
use crate::dsp::{self, CHUNK, Rng};

/// Which renderers Alchemist uses (per thread; the audio thread keeps the defaults).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DspPaths {
    /// Additive sine partials: magic-circle oscillators (else the sine-table loop).
    pub magic_circle: bool,
    /// Spectral element: inverse-FFT overlap-add (else partials + filtered noise).
    pub spectral_ifft: bool,
}

impl DspPaths {
    pub const DEFAULT: DspPaths = DspPaths { magic_circle: true, spectral_ifft: true };
    pub const OLD: DspPaths = DspPaths { magic_circle: false, spectral_ifft: false };
}

thread_local! {
    static PATHS: Cell<DspPaths> = const { Cell::new(DspPaths::DEFAULT) };
}

/// A/B checks: the renderers Alchemist uses on this thread from now on.
#[doc(hidden)]
pub fn set_dsp_paths(p: DspPaths) {
    PATHS.with(|c| c.set(p));
}

pub fn dsp_paths() -> DspPaths {
    PATHS.with(|c| c.get())
}

/// Lanes: partials run eight at a time.
const W: usize = 8;

/// One sine partial for `magic_bank`: its index (phase slot), step (cycles per sample, below
/// 0.5) and its left / right levels at the start and end of the block.
#[derive(Clone, Copy, Debug, Default)]
pub struct MPart {
    pub k: usize,
    pub inc: f32,
    pub l0: f32,
    pub l1: f32,
    pub r0: f32,
    pub r1: f32,
}

/// Adds `parts` (sines) over `n` samples to `bl`/`br`, the phases `ph` (cycles, at the block
/// start) moved on to the block end.
pub fn magic_bank(n: usize, parts: &[MPart], ph: &mut [f32; NP], bl: &mut [f32], br: &mut [f32]) {
    let n = n.min(CHUNK).min(bl.len()).min(br.len());
    if n == 0 || parts.is_empty() {
        return;
    }
    let mut accl = [[0.0f32; W]; CHUNK];
    let mut accr = [[0.0f32; W]; CHUNK];
    let inv = 1.0 / n as f32;
    for g in parts.chunks(W) {
        let (mut s, mut c, mut e) = ([0.0f32; W], [0.0f32; W], [0.0f32; W]);
        let (mut al, mut ar, mut dl, mut dr) = ([0.0f32; W], [0.0f32; W], [0.0f32; W], [0.0f32; W]);
        for (l, p) in g.iter().enumerate() {
            let ph0 = ph[p.k];
            // s[i] = sin(θ0 + iω), c[i] = cos(θ0 + iω + ω/2), e = 2 sin(ω/2): then
            // s[i+1] = s[i] + e c[i] and c[i+1] = c[i] - e s[i+1] exactly (in exact arithmetic)
            s[l] = dsp::sin_cycles(ph0);
            c[l] = dsp::sin_cycles(ph0 + 0.25 + p.inc * 0.5);
            e[l] = 2.0 * dsp::sin_cycles(p.inc * 0.5);
            dl[l] = (p.l1 - p.l0) * inv;
            dr[l] = (p.r1 - p.r0) * inv;
            // the level reaches this block's at the last sample
            al[l] = p.l0 + dl[l];
            ar[l] = p.r0 + dr[l];
            // the phase at the block end (one multiply, not n rounded additions)
            let q = ph0 + (p.inc * n as f32).fract();
            ph[p.k] = q - q.floor();
        }
        for i in 0..n {
            let (ol, or) = (&mut accl[i], &mut accr[i]);
            for l in 0..W {
                ol[l] += al[l] * s[l];
                or[l] += ar[l] * s[l];
                s[l] += e[l] * c[l];
                c[l] -= e[l] * s[l];
                al[l] += dl[l];
                ar[l] += dr[l];
            }
        }
    }
    for i in 0..n {
        bl[i] += accl[i].iter().sum::<f32>();
        br[i] += accr[i].iter().sum::<f32>();
    }
}

// ---------------------------------------------------------------------------------------------
// Inverse-FFT spectral playback

/// Largest window (samples).
pub const NMAX: usize = 1024;
/// Blackman-Harris (4 term, −92 dB side lobes); its main lobe spans ±4 bins.
const BH: [f64; 4] = [0.35875, 0.48829, 0.14128, 0.01168];
/// Bins written either side of a partial's frequency.
const KW: f32 = 5.0;
/// Kernel table steps per bin.
const TSTEP: usize = 512;

/// The window for an FFT size: twiddles, bit reversal and the kernel W(δ) (the window's transform
/// δ bins off its centre, the window centred on the frame's middle so W is real).
struct Plan {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<u32>,
    kern: Vec<f32>,
    /// Output gains: tonal (1 / the windows' constant sum), random-phase at equal power, and
    /// Noise mode's (the old renderer's level jitter's power too).
    g_tone: f32,
    g_rand: f32,
    g_noise: f32,
}

impl Plan {
    fn new(n: usize) -> Plan {
        let bits = n.trailing_zeros();
        let rev = (0..n as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect();
        let tau = std::f64::consts::TAU;
        let cos = (0..n / 2).map(|k| (tau * k as f64 / n as f64).cos() as f32).collect();
        let sin = (0..n / 2).map(|k| (tau * k as f64 / n as f64).sin() as f32).collect();
        // D(x) = Σ_{d=-N/2}^{N/2-1} cos(2π x d / N), the centred rectangle's transform (real part)
        let m = (n / 2) as f64;
        let dirichlet = |x: f64| -> f64 {
            let a = tau * x / n as f64;
            let h = (a * 0.5).sin();
            if h.abs() < 1e-12 { 2.0 * m } else { ((m + 0.5) * a).sin() / h - (m * a).cos() }
        };
        let len = 2 * (KW as usize + 1) * TSTEP + 1;
        let kern = (0..len)
            .map(|i| {
                let d = i as f64 / TSTEP as f64 - (KW as f64 + 1.0);
                // the window about its centre: a0 + a1 cos + a2 cos 2 + a3 cos 3 (signs flip there)
                let mut w = BH[0] * dirichlet(d);
                for (k, a) in BH.iter().enumerate().skip(1) {
                    w += a * 0.5 * (dirichlet(d - k as f64) + dirichlet(d + k as f64));
                }
                w as f32
            })
            .collect();
        // hop N/4: Σ w = 4 a0 everywhere; Σ w² averages 4 (a0² + (a1² + a2² + a3²) / 2)
        let sum = 4.0 * BH[0];
        let sq = 4.0 * (BH[0] * BH[0] + (BH[1] * BH[1] + BH[2] * BH[2] + BH[3] * BH[3]) * 0.5);
        // Noise mode's old level jitter (0.2 … 1.8, uniform) carried 1.213 × the power
        let jitter = (0.04f64 + 0.32 + 2.56 / 3.0).sqrt();
        Plan { n, cos, sin, rev, kern, g_tone: (1.0 / sum) as f32, g_rand: (1.0 / sq.sqrt()) as f32, g_noise: (jitter / sq.sqrt()) as f32 }
    }

    fn get(n: usize) -> &'static Plan {
        static P: [OnceLock<Plan>; 4] = [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];
        let i = (n.trailing_zeros() as usize).saturating_sub(7).min(3);
        P[i].get_or_init(|| Plan::new(128 << i))
    }

    /// In-place inverse complex FFT (no 1/N).
    fn ifft(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i] as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..half {
                    // e^{+i 2π k / len}
                    let (wr, wi) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + half);
                    let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len *= 2;
        }
    }

    /// The kernel at `d` bins (|d| < KW + 1), linearly interpolated.
    #[inline]
    fn w(&self, d: f32) -> f32 {
        let x = (d + KW + 1.0) * TSTEP as f32;
        let i = (x as usize).min(self.kern.len() - 2);
        let f = x - i as f32;
        self.kern[i] + (self.kern[i + 1] - self.kern[i]) * f
    }
}

/// The FFT size for a sample rate: about 10.7 ms (512 at 44.1 / 48 kHz).
pub fn ifft_size(rate: f32) -> usize {
    let mut n = 256;
    while n < NMAX && (n as f32) < rate * 0.0107 {
        n *= 2;
    }
    n
}

/// One partial for `SpecIfft`: phase slot, step (cycles per sample), left / right levels and
/// whether it is noise (a fresh random phase each frame, at equal power).
#[derive(Clone, Copy, Debug, Default)]
pub struct IPart {
    pub k: usize,
    pub inc: f32,
    pub l: f32,
    pub r: f32,
    pub noise: bool,
}

/// A spectral element's overlap-add state (per source per voice).
#[derive(Clone)]
pub struct SpecIfft {
    n: usize,
    accl: [f32; NMAX],
    accr: [f32; NMAX],
    /// Samples of the current hop not yet played, and where they start in acc.
    left: usize,
    rd: usize,
    fresh: bool,
    rng: Rng,
}

impl Default for SpecIfft {
    fn default() -> Self {
        SpecIfft { n: 0, accl: [0.0; NMAX], accr: [0.0; NMAX], left: 0, rd: 0, fresh: true, rng: Rng::new(0x5EC7) }
    }
}

impl SpecIfft {
    /// A new note (or the renderer switched in): the next frame starts fresh with a pre-roll.
    pub fn reset(&mut self, seed: u32) {
        self.idle();
        self.rng = Rng::new(seed);
    }

    /// Not playing this block (the other renderer is): start over when it plays again.
    pub fn idle(&mut self) {
        self.fresh = true;
        self.left = 0;
        self.rd = 0;
    }

    /// Samples from a change to the frame centre it shapes most (half the window).
    pub fn latency(rate: f32) -> usize {
        ifft_size(rate) / 2
    }

    /// One frame (starting `at` samples after the block start; negative: earlier) of `parts`
    /// into `fr_l`/`fr_r` (N samples).
    fn frame(&mut self, plan: &Plan, at: f32, parts: &[IPart], ph: &[f32; NP], noise: bool, fr_l: &mut [f32], fr_r: &mut [f32]) {
        let n = plan.n;
        let nh = n / 2;
        let (mut xlr, mut xli, mut xrr, mut xri) = ([0.0f32; NMAX / 2 + 1], [0.0f32; NMAX / 2 + 1], [0.0f32; NMAX / 2 + 1], [0.0f32; NMAX / 2 + 1]);
        let nf = n as f32;
        let top = (nh - KW as usize - 2) as f32;
        // ½: each real sine is two complex halves; 1/N: the inverse transform's scale
        let gains = [plan.g_tone, plan.g_rand, plan.g_noise].map(|g| g * 0.5 / nf);
        for p in parts {
            let nu = p.inc * nf;
            if !(nu > 0.0 && nu < top) {
                continue;
            }
            // the partial's phase at the frame centre (a sine: cos(θ - π/2)), or a random one
            let rand = noise || p.noise;
            let g = gains[if noise { 2 } else { rand as usize }];
            let phase = if rand { self.rng.unit() } else { ph[p.k] + p.inc * (at + nh as f32) - 0.25 };
            let (cs, sn) = (dsp::sin_cycles(phase + 0.25), dsp::sin_cycles(phase));
            let (lr, li, rr, ri) = (p.l * g * cs, p.l * g * sn, p.r * g * cs, p.r * g * sn);
            let j0 = (nu - KW).ceil().max(0.0) as usize;
            let j1 = ((nu + KW).floor() as usize).min(nh);
            for j in j0..=j1 {
                let w = plan.w(j as f32 - nu);
                xlr[j] += lr * w;
                xli[j] += li * w;
                xrr[j] += rr * w;
                xri[j] += ri * w;
            }
            // the negative-frequency image reaching over 0 Hz (low partials)
            if nu < KW {
                for j in 0..=((KW - nu).floor() as usize).min(nh) {
                    let w = plan.w(j as f32 + nu);
                    xlr[j] += lr * w;
                    xli[j] -= li * w;
                    xrr[j] += rr * w;
                    xri[j] -= ri * w;
                }
            }
        }
        // both channels in one complex transform (left real, right imaginary), each half
        // spectrum mirrored, and (-1)^j moving the frame's centre to the middle
        for j in 0..=nh {
            let s = if j % 2 == 0 { 1.0 } else { -1.0 };
            fr_l[j] = (xlr[j] - xri[j]) * s;
            fr_r[j] = (xli[j] + xrr[j]) * s;
            if j > 0 && j < nh {
                fr_l[n - j] = (xlr[j] + xri[j]) * s;
                fr_r[n - j] = (xrr[j] - xli[j]) * s;
            }
        }
        plan.ifft(&mut fr_l[..n], &mut fr_r[..n]);
    }

    /// Adds `parts` over `n` samples to `bl`/`br`; `ph` holds the partials' phases at the block
    /// start (the caller moves them on).
    pub fn render(&mut self, rate: f32, n: usize, parts: &[IPart], ph: &[f32; NP], noise: bool, bl: &mut [f32], br: &mut [f32]) {
        let size = ifft_size(rate);
        if size != self.n {
            self.n = size;
            self.fresh = true;
        }
        let plan = Plan::get(size);
        let hop = size / 4;
        let (mut fl, mut fr) = ([0.0f32; NMAX], [0.0f32; NMAX]);
        let mut i = 0;
        while i < n {
            if self.left == 0 {
                if self.fresh {
                    // pre-roll: the three earlier frames' tails, as if the note had been playing
                    self.accl[..size].fill(0.0);
                    self.accr[..size].fill(0.0);
                    for k in (1..4).rev() {
                        self.frame(plan, i as f32 - (k * hop) as f32, parts, ph, noise, &mut fl, &mut fr);
                        for m in 0..size - k * hop {
                            self.accl[m] += fl[m + k * hop];
                            self.accr[m] += fr[m + k * hop];
                        }
                    }
                    self.fresh = false;
                } else {
                    self.accl.copy_within(hop..size, 0);
                    self.accr.copy_within(hop..size, 0);
                    self.accl[size - hop..size].fill(0.0);
                    self.accr[size - hop..size].fill(0.0);
                }
                self.frame(plan, i as f32, parts, ph, noise, &mut fl, &mut fr);
                for m in 0..size {
                    self.accl[m] += fl[m];
                    self.accr[m] += fr[m];
                }
                self.left = hop;
                self.rd = 0;
            }
            let take = (n - i).min(self.left);
            for t in 0..take {
                bl[i + t] += self.accl[self.rd + t];
                br[i + t] += self.accr[self.rd + t];
            }
            self.rd += take;
            self.left -= take;
            i += take;
        }
    }
}

/// Phase locking for spectral data: the partials (bins) `0..n` split at the level valleys into
/// regions around each peak; a tonal bin in a peak's region playing within 0.5 % (or 8 Hz) of
/// the peak's frequency (bins without measured frequencies sit 86 Hz apart and never are) is the same tone leaking into its neighbour: it takes the peak's
/// frequency and phase, and the region's locked levels are scaled so their coherent sum has the
/// power they had apart.
pub fn lock_peaks(n: usize, amp: &mut [f32; NP], freq: &mut [f32; NP], noisy: &[bool; NP], ph: &mut [f32; NP]) {
    let n = n.min(NP);
    let mut lo = 0;
    while lo < n {
        // the region: up to the next valley after a peak
        let mut p = lo;
        let mut k = lo;
        while k + 1 < n && amp[k + 1] >= amp[k] {
            k += 1;
        }
        p = p.max(k);
        while k + 1 < n && amp[k + 1] < amp[k] {
            k += 1;
        }
        let hi = k;
        if amp[p] > 2e-4 && !noisy[p] {
            let fp = freq[p];
            let tol = (fp * 0.005).max(8.0);
            let (mut pow, mut sum) = (0.0f32, 0.0f32);
            for j in lo..=hi {
                if amp[j] > 2e-4 && !noisy[j] && (freq[j] - fp).abs() < tol {
                    pow += amp[j] * amp[j];
                    sum += amp[j];
                }
            }
            if sum > amp[p] {
                let g = pow.sqrt() / sum;
                for j in lo..=hi {
                    if amp[j] > 2e-4 && !noisy[j] && (freq[j] - fp).abs() < tol {
                        amp[j] *= g;
                        freq[j] = fp;
                        ph[j] = ph[p];
                    }
                }
            }
        }
        lo = hi + 1;
    }
}

/// Warms the FFT plans (call off the audio thread).
pub fn warm(rate: f32) {
    let _ = Plan::get(ifft_size(rate));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_is_the_window_transform() {
        let p = Plan::get(512);
        // at its centre: Σ w = N a0
        assert!((p.w(0.0) - 512.0 * 0.35875).abs() < 0.01, "{}", p.w(0.0));
        // main lobe ±4 bins, then below −90 dB
        assert!(p.w(4.5).abs() / p.w(0.0) < 3e-5, "{}", p.w(4.5) / p.w(0.0));
        assert!((p.w(1.3) - p.w(-1.3)).abs() < 1e-3);
    }

    #[test]
    fn ifft_inverts() {
        let p = Plan::get(256);
        let (mut re, mut im) = ([0.0f32; 256], [0.0f32; 256]);
        // one bin → a complex exponential
        re[3] = 1.0;
        p.ifft(&mut re, &mut im);
        for (m, (r, i)) in re.iter().zip(im.iter()).enumerate() {
            let a = std::f32::consts::TAU * 3.0 * m as f32 / 256.0;
            assert!((r - a.cos()).abs() < 1e-4 && (i - a.sin()).abs() < 1e-4);
        }
    }
}
