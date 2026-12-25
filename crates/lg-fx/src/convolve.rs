//! Zero-latency partitioned convolution: a direct FIR for the first taps, then two levels of
//! FFT partitions (short blocks near the start of the response, long blocks for the tail), each
//! level delivering its part exactly when it is due. Buffers are sized once for the longest
//! response; `process` never allocates. Also a small radix-2 FFT used by it.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C {
    pub re: f32,
    pub im: f32,
}

impl C {
    #[inline]
    fn mul(self, o: C) -> C {
        C { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
}

/// An in-place radix-2 FFT of a fixed size.
pub struct Fft {
    n: usize,
    /// Unit-stride twiddles packed per butterfly stage (length n - 1).
    tw_fwd: Vec<C>,
    tw_inv: Vec<C>,
    rev: Vec<u32>,
}

impl Fft {
    pub fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two());
        let mut tw_fwd = Vec::with_capacity(n.saturating_sub(1));
        let mut tw_inv = Vec::with_capacity(n.saturating_sub(1));
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            for k in 0..half {
                let a = -std::f64::consts::TAU * k as f64 / len as f64;
                let (s, c) = a.sin_cos();
                tw_fwd.push(C { re: c as f32, im: s as f32 });
                tw_inv.push(C { re: c as f32, im: -s as f32 });
            }
            len *= 2;
        }
        let bits = n.trailing_zeros();
        let rev = (0..n as u32).map(|i| if bits == 0 { 0 } else { i.reverse_bits() >> (32 - bits) }).collect();
        Fft { n, tw_fwd, tw_inv, rev }
    }

    /// Forward (inverse = false) or inverse (unscaled) transform.
    pub fn run(&self, x: &mut [C], inverse: bool) {
        let n = self.n;
        for (i, &rev) in self.rev.iter().enumerate().take(n) {
            let j = rev as usize;
            if j > i {
                x.swap(i, j);
            }
        }
        let tw_all = if inverse { &self.tw_inv } else { &self.tw_fwd };
        let mut tw_off = 0;
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let tw = &tw_all[tw_off..tw_off + half];
            tw_off += half;
            for chunk in x[..n].chunks_exact_mut(len) {
                let (lo, hi) = chunk.split_at_mut(half);
                for k in 0..half {
                    let a = lo[k];
                    let b = hi[k].mul(tw[k]);
                    lo[k] = C { re: a.re + b.re, im: a.im + b.im };
                    hi[k] = C { re: a.re - b.re, im: a.im - b.im };
                }
            }
            len *= 2;
        }
    }
}

/// Real-to-complex / complex-to-real transform of size 2B backed by a half-size complex FFT(B).
struct RealFft {
    b: usize,
    fft: Fft,
    /// W_{2B}^k = exp(-i * pi * k / B) for k = 0..=B/2.
    tw: Vec<C>,
}

impl RealFft {
    fn new(b: usize) -> RealFft {
        assert!(b >= 2 && b.is_power_of_two());
        let tw = (0..=b / 2)
            .map(|k| {
                let a = -std::f64::consts::PI * k as f64 / b as f64;
                C { re: a.cos() as f32, im: a.sin() as f32 }
            })
            .collect();
        RealFft { b, fft: Fft::new(b), tw }
    }

    /// Forward DFT of `2*b` real samples into `b + 1` non-redundant complex bins.
    fn forward(&self, input: &[f32], scratch: &mut [C], out: &mut [C]) {
        let b = self.b;
        for (dst, &[re, im]) in scratch[..b].iter_mut().zip(input[..2 * b].as_chunks::<2>().0) {
            *dst = C { re, im };
        }
        self.fft.run(scratch, false);
        let z0 = scratch[0];
        out[0] = C { re: z0.re + z0.im, im: 0.0 };
        out[b] = C { re: z0.re - z0.im, im: 0.0 };
        let mid = b / 2;
        for k in 1..mid {
            let zk = scratch[k];
            let zm = scratch[b - k];
            let a = C { re: 0.5 * (zk.re + zm.re), im: 0.5 * (zk.im - zm.im) };
            let d = C { re: 0.5 * (zk.re - zm.re), im: 0.5 * (zk.im + zm.im) };
            // O[k] = -i * d = (d.im, -d.re)
            let odd = C { re: d.im, im: -d.re };
            let t = self.tw[k].mul(odd);
            out[k] = C { re: a.re + t.re, im: a.im + t.im };
            out[b - k] = C { re: a.re - t.re, im: -(a.im - t.im) };
        }
        let zmid = scratch[mid];
        out[mid] = C { re: zmid.re, im: -zmid.im };
    }

    /// Inverse DFT of `b + 1` conjugate-symmetric bins, adding the second half (`b` real samples)
    /// scaled by `1/(2b)` into power-of-two ring buffer `out` starting at `start`.
    fn inverse_second_half_add(&self, spec: &[C], scratch: &mut [C], out: &mut [f32], start: usize) {
        let b = self.b;
        let mid = b / 2;
        scratch[0] = C { re: spec[0].re + spec[b].re, im: spec[0].re - spec[b].re };
        for k in 1..mid {
            let xk = spec[k];
            let xm = spec[b - k];
            let a = C { re: xk.re + xm.re, im: xk.im - xm.im };
            let t = C { re: xk.re - xm.re, im: xk.im + xm.im };
            let w = self.tw[k];
            let w_conj = C { re: w.re, im: -w.im };
            let u = w_conj.mul(t);
            // d = i * u = (-u.im, u.re)
            let d = C { re: -u.im, im: u.re };
            scratch[k] = C { re: a.re + d.re, im: a.im + d.im };
            scratch[b - k] = C { re: a.re - d.re, im: -(a.im - d.im) };
        }
        let xmid = spec[mid];
        scratch[mid] = C { re: 2.0 * xmid.re, im: -2.0 * xmid.im };
        self.fft.run(scratch, true);
        let scale = 0.5 / b as f32;
        let mask = out.len() - 1;
        debug_assert!(out.len().is_power_of_two());
        for m in 0..mid {
            let c = scratch[mid + m];
            let idx = start + 2 * m;
            out[idx & mask] += c.re * scale;
            out[(idx + 1) & mask] += c.im * scale;
        }
    }
}

#[inline]
fn mac_add(acc: &mut [C], xs: &[C], hs: &[C]) {
    for ((a, x), h) in acc.iter_mut().zip(xs).zip(hs) {
        a.re += x.re * h.re - x.im * h.im;
        a.im += x.re * h.im + x.im * h.re;
    }
}

/// One level of uniformly partitioned convolution (overlap-save, real FFT size 2B), for the taps
/// from `offset` on (offset >= B), into an output ring.
struct Level {
    b: usize,
    stride: usize,
    offset: usize,
    parts: usize,
    used: usize,
    rfft: RealFft,
    /// partition spectra (parts x (B + 1))
    h: Vec<C>,
    /// frequency-domain delay line of input spectra (parts x (B + 1)), newest at `fdl_pos`
    fdl: Vec<C>,
    fdl_pos: usize,
    /// the last 2B input samples
    inbuf: Vec<f32>,
    fill: usize,
    /// next past-partition index (1..used) to accumulate during the current B-sample window
    sched_p: usize,
    work: Vec<C>,
    acc: Vec<C>,
}

const SLICE: usize = 64;

impl Level {
    fn new(b: usize, offset: usize, max_taps: usize) -> Level {
        let parts = max_taps.saturating_sub(offset).div_ceil(b).max(1);
        let stride = b + 1;
        Level {
            b,
            stride,
            offset,
            parts,
            used: 0,
            rfft: RealFft::new(b),
            h: vec![C::default(); parts * stride],
            fdl: vec![C::default(); parts * stride],
            fdl_pos: 0,
            inbuf: vec![0.0; 2 * b],
            fill: 0,
            sched_p: 1,
            work: vec![C::default(); b],
            acc: vec![C::default(); stride],
        }
    }

    /// Loads the taps [offset, offset + parts*B) of `ir`.
    fn load(&mut self, ir: &[f32]) {
        let b = self.b;
        let stride = self.stride;
        self.used = 0;
        for p in 0..self.parts {
            let start = self.offset + p * b;
            let seg = &mut self.h[p * stride..(p + 1) * stride];
            seg.fill(C::default());
            if start >= ir.len() {
                continue;
            }
            let end = (start + b).min(ir.len());
            self.inbuf.fill(0.0);
            let mut any = false;
            for (k, &v) in ir[start..end].iter().enumerate() {
                self.inbuf[k] = v;
                any |= v != 0.0;
            }
            if any {
                self.used = p + 1;
                self.rfft.forward(&self.inbuf, &mut self.work, seg);
            }
        }
        self.inbuf.fill(0.0);
    }

    fn clear(&mut self) {
        self.fdl.fill(C::default());
        self.inbuf.fill(0.0);
        self.acc.fill(C::default());
        self.fdl_pos = 0;
        self.fill = 0;
        self.sched_p = 1;
    }

    /// Accumulates past partitions `self.sched_p..target_p` using the delay line before it rotates.
    #[inline]
    fn mac_past(&mut self, target_p: usize) {
        let stride = self.stride;
        for p in self.sched_p..target_p {
            let xi = (self.fdl_pos + p - 1) % self.parts;
            let xs = &self.fdl[xi * stride..(xi + 1) * stride];
            let hs = &self.h[p * stride..(p + 1) * stride];
            mac_add(&mut self.acc, xs, hs);
        }
        self.sched_p = target_p;
    }

    /// Takes one input sample; spreads past-partition MACs across 64-sample slices and finishes
    /// the current block's FFT/IFFT when B samples are collected.
    #[inline]
    fn push(&mut self, x: f32, out: &mut [f32], now: usize) {
        let b = self.b;
        self.inbuf[b + self.fill] = x;
        self.fill += 1;
        if self.fill < b {
            // Spread past partitions (p = 1..used) evenly across 64-sample slices so long
            // Level-2 IRs do not spike on a single audio block.
            if self.used > 1 && self.fill & (SLICE - 1) == 0 {
                let slices = b / SLICE;
                let done = self.fill / SLICE;
                let target = 1 + ((self.used - 1) * done) / slices;
                if target > self.sched_p {
                    self.mac_past(target);
                }
            }
            return;
        }
        self.fill = 0;
        if self.used == 0 {
            self.inbuf.copy_within(b.., 0);
            return;
        }
        if self.sched_p < self.used {
            self.mac_past(self.used);
        }
        // Rotate delay line so `fdl_pos` holds the new spectrum X_m (prior X_{m-p} sits at fdl_pos + p).
        self.fdl_pos = (self.fdl_pos + self.parts - 1) % self.parts;
        let stride = self.stride;
        let slot = &mut self.fdl[self.fdl_pos * stride..(self.fdl_pos + 1) * stride];
        self.rfft.forward(&self.inbuf, &mut self.work, slot);
        self.inbuf.copy_within(b.., 0);
        mac_add(&mut self.acc, slot, &self.h[..stride]);
        self.rfft.inverse_second_half_add(&self.acc, &mut self.work, out, now + self.offset - b);
        self.acc.fill(C::default());
        self.sched_p = 1;
    }
}

/// A mono convolver for one channel.
pub struct Convolver {
    head: Vec<f32>,
    head_len: usize,
    /// the head taps back to front (rhead[HEAD - 1 - k] = head[k]), for a forward dot product
    rhead: Vec<f32>,
    /// the last HEAD inputs, twice over (hist[i] = hist[i + HEAD]), so they read as one slice
    hist: Vec<f32>,
    hpos: usize,
    l1: Level,
    l2: Level,
    out: Vec<f32>,
    now: usize,
}

const HEAD: usize = 128;
const B1: usize = 128;
const P1: usize = 16;
const B2: usize = 2048;

impl Convolver {
    /// Room for responses up to `max_taps` long.
    pub fn new(max_taps: usize) -> Convolver {
        let l2_off = HEAD + B1 * P1;
        Convolver {
            head: vec![0.0; HEAD],
            head_len: 0,
            rhead: vec![0.0; HEAD],
            hist: vec![0.0; 2 * HEAD],
            hpos: 0,
            l1: Level::new(B1, HEAD, l2_off),
            l2: Level::new(B2, l2_off, max_taps.max(l2_off + 1)),
            out: vec![0.0; (B2 * 4).next_power_of_two() * 2],
            now: 0,
        }
    }

    pub fn max_taps(&self) -> usize {
        self.l2.offset + self.l2.parts * B2
    }

    pub fn load(&mut self, ir: &[f32]) {
        let ir = &ir[..ir.len().min(self.max_taps())];
        self.head.iter_mut().for_each(|x| *x = 0.0);
        self.head_len = ir.len().min(HEAD);
        self.head[..self.head_len].copy_from_slice(&ir[..self.head_len]);
        for k in 0..HEAD {
            self.rhead[HEAD - 1 - k] = self.head[k];
        }
        self.l1.load(ir);
        self.l2.load(ir);
        self.clear();
    }

    pub fn clear(&mut self) {
        self.hist.iter_mut().for_each(|x| *x = 0.0);
        self.out.iter_mut().for_each(|x| *x = 0.0);
        self.l1.clear();
        self.l2.clear();
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        // direct part
        self.hpos = (self.hpos + 1) % HEAD;
        self.hist[self.hpos] = x;
        self.hist[self.hpos + HEAD] = x;
        // y = Σ head[k] · x[n - k], as eight running sums (the compiler can vectorise them)
        let from = (HEAD - self.head_len) / 8 * 8;
        let win = &self.hist[self.hpos + 1 + from..self.hpos + 1 + HEAD];
        let mut acc = [0.0f32; 8];
        for (h, w) in self.rhead[from..].chunks_exact(8).zip(win.chunks_exact(8)) {
            for j in 0..8 {
                acc[j] += h[j] * w[j];
            }
        }
        let mut y = ((acc[0] + acc[4]) + (acc[1] + acc[5])) + ((acc[2] + acc[6]) + (acc[3] + acc[7]));
        let n = self.out.len();
        let i = self.now % n;
        y += self.out[i];
        self.out[i] = 0.0;
        self.now = self.now.wrapping_add(1);
        // the partitions (their output lands from the next sample on)
        self.l1.push(x, &mut self.out, self.now);
        self.l2.push(x, &mut self.out, self.now);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_direct_convolution() {
        let mut nz = crate::util::Noise(17);
        let ir: Vec<f32> = (0..9000).map(|i| nz.next() * (-(i as f32) / 3000.0).exp()).collect();
        let x: Vec<f32> = (0..12000).map(|_| nz.next()).collect();
        let mut c = Convolver::new(20000);
        c.load(&ir);
        let y: Vec<f32> = x.iter().map(|v| c.run(*v)).collect();
        for n in [0usize, 1, 127, 128, 129, 2175, 2176, 2177, 5000, 11999] {
            let mut d = 0.0f64;
            for k in 0..ir.len().min(n + 1) {
                d += ir[k] as f64 * x[n - k] as f64;
            }
            assert!((y[n] as f64 - d).abs() < 1e-3, "n {n}: {} vs {d}", y[n]);
        }
    }
}
