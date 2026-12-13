//! Alchemy's spectral data per source (what the Spectral edit window shows and edits, and what the
//! spectral element plays when it has some): a spectrogram of 256 bins from 0 Hz to 22.05 kHz, a
//! column every 5.8 ms, a level per bin (0 silence … 1 loudest, a 60 dB range) for the left and
//! right channels. Made by spectral analysis of imported audio (`analyze`), from a PNG
//! (`import_image`: placed at the far left, scaled to full height, brightness as level, colour
//! discarded, data past its right edge kept; 256 lines = one pixel per bin), or painted: brushes
//! (Blurred Circle, Circle, Horizontal Line, Vertical Line, Transient, Custom from a lasso
//! selection or a PNG at its own size), Size, Color (level) and the Normal / Add / Multiply modes,
//! Erase, and Mask mode (the image covered, painting or a lasso selection reveals what plays).

pub const BINS: usize = 256;
pub const TOP_HZ: f32 = 22050.0;
/// Seconds per column.
pub const HOP: f32 = 256.0 / 44100.0;
/// The Spectral edit window's canvas height in lines (Logic: 381).
pub const LINES: usize = 381;
pub const BRUSHES: &[&str] = &["Blurred Circle", "Circle", "Horizontal Line", "Vertical Line", "Transient", "Custom"];
pub const MODES: &[&str] = &["Normal", "Add", "Multiply"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpecData {
    pub cols: usize,
    /// Levels (0–1), column-major: `[c * BINS + b]`.
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    /// The key that plays the data at its own pitch.
    pub root: u8,
    /// Mask mode: 0 covered … 1 revealed per cell (both channels); None: no mask.
    pub mask: Option<Vec<f32>>,
    /// Warp markers (seconds).
    pub markers: Vec<f32>,
    /// Each analysed cell's phase (cycles 0..1, `[c * BINS + b]`, the first channel); empty for
    /// painted canvases.
    pub phase: Vec<f32>,
}

/// Which channel an edit acts on: both (mono view) or one lane of the stereo view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chan {
    Both,
    Left,
    Right,
}

/// What a stamp does to the cells under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Brush modes (Draw mode): replace, add (builds with each coat), multiply.
    Normal,
    Add,
    Multiply,
    /// Erase removes content.
    Erase,
    /// Mask mode: the brush scrapes the mask off; Erase covers it again.
    Reveal,
    Cover,
}

/// A brush: weights (0–1) in cells (columns × bins), anchored at (ax, ay) (bins upward).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brush {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
    pub ax: usize,
    pub ay: usize,
    /// Custom brushes (lasso selection or image) carry their own levels and ignore Size.
    pub custom: bool,
}

impl Brush {
    /// A built-in brush (index into BRUSHES, not Custom) of radius `size` cells.
    pub fn shape(kind: usize, size: f32) -> Brush {
        let r = size.clamp(1.0, 64.0);
        let ri = r.ceil() as usize;
        let d = 2 * ri + 1;
        let mut b = Brush { w: d, h: d, v: vec![0.0; d * d], ax: ri, ay: ri, custom: false };
        match kind {
            2 => {
                // a horizontal line: one bin, across time (a steady tone)
                b = Brush { w: d, h: 1, v: vec![1.0; d], ax: ri, ay: 0, custom: false };
            }
            3 => {
                // a vertical line: one column, across frequency (a click)
                b = Brush { w: 1, h: d, v: vec![1.0; d], ax: 0, ay: ri, custom: false };
            }
            4 => {
                // Transient: a vertical edge fading to the right, like a drum hit
                let w = ri + 1;
                b = Brush { w, h: d, v: vec![0.0; w * d], ax: 0, ay: ri, custom: false };
                for y in 0..d {
                    for x in 0..w {
                        b.v[y * w + x] = (-(x as f32) * 4.0 / r).exp();
                    }
                }
            }
            _ => {
                for y in 0..d {
                    for x in 0..d {
                        let (dx, dy) = (x as f32 - ri as f32, y as f32 - ri as f32);
                        let q = (dx * dx + dy * dy).sqrt() / r;
                        b.v[y * d + x] = if kind == 1 {
                            if q <= 1.0 { 1.0 } else { 0.0 }
                        } else if q <= 1.0 {
                            (-3.0 * q * q).exp()
                        } else {
                            0.0
                        };
                    }
                }
            }
        }
        b
    }
    /// A brush from a picture at its own size (one pixel per cell), brightness as weight.
    pub fn from_image(w: usize, h: usize, luma: &dyn Fn(usize, usize) -> f32) -> Brush {
        let mut v = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                // image rows run downward; brush rows upward in frequency
                v[(h - 1 - y) * w + x] = luma(x, y).clamp(0.0, 1.0);
            }
        }
        Brush { w, h, v, ax: w / 2, ay: h / 2, custom: true }
    }
    fn at(&self, x: usize, y: usize) -> f32 {
        self.v[y * self.w + x]
    }
}

/// A level (0–1) as linear amplitude: a 60 dB range, 0 silent.
pub fn amp(v: f32) -> f32 {
    if v <= 1e-3 { 0.0 } else { 10f32.powf((v.min(1.0) - 1.0) * 3.0) }
}

/// Amplitude (relative to the loudest) as a level.
pub fn level(a: f32) -> f32 {
    if a <= 1e-9 { 0.0 } else { (1.0 + a.log10() / 3.0).clamp(0.0, 1.0) }
}

/// A bin's centre frequency.
pub fn bin_hz(b: usize) -> f32 {
    (b as f32 + 0.5) * TOP_HZ / BINS as f32
}

/// The canvas's vertical position (0 bottom … 1 top) of a frequency: linear (11 kHz at the
/// middle) or logarithmic (about 1 kHz at the middle, 45 Hz at the bottom).
pub fn y_of_hz(hz: f32, log: bool) -> f32 {
    if log {
        let lo = 1000.0f32 * 1000.0 / TOP_HZ;
        ((hz.max(lo) / lo).ln() / (TOP_HZ / lo).ln()).clamp(0.0, 1.0)
    } else {
        (hz / TOP_HZ).clamp(0.0, 1.0)
    }
}

pub fn hz_of_y(y: f32, log: bool) -> f32 {
    if log {
        let lo = 1000.0f32 * 1000.0 / TOP_HZ;
        lo * (TOP_HZ / lo).powf(y.clamp(0.0, 1.0))
    } else {
        y.clamp(0.0, 1.0) * TOP_HZ
    }
}

/// The bin (fractional) at a frequency.
pub fn bin_of_hz(hz: f32) -> f32 {
    (hz / TOP_HZ * BINS as f32 - 0.5).clamp(0.0, BINS as f32 - 1.0)
}

/// Display colour of a level: black silence, shades of blue, white loudest (50 % mid-blue).
pub fn color(v: f32) -> [u8; 3] {
    let v = v.clamp(0.0, 1.0);
    if v < 0.5 {
        let t = v / 0.5;
        [(20.0 * t) as u8, (70.0 * t) as u8, (200.0 * t) as u8]
    } else {
        let t = (v - 0.5) / 0.5;
        [(20.0 + 235.0 * t) as u8, (70.0 + 185.0 * t) as u8, (200.0 + 55.0 * t) as u8]
    }
}

impl SpecData {
    pub fn is_empty(&self) -> bool {
        self.cols == 0
    }
    pub fn duration(&self) -> f32 {
        self.cols as f32 * HOP
    }
    /// The analysed phase (cycles) of bin `b` at time `t`; None without analysed phases.
    pub fn phase_at(&self, t: f32, b: usize) -> Option<f32> {
        if self.cols == 0 || b >= BINS {
            return None;
        }
        let c = ((t / HOP).round().max(0.0) as usize).min(self.cols - 1);
        self.phase.get(c * BINS + b).copied()
    }
    /// The analysed column `true_hz` reads at time `t` (None without analysed phases).
    pub fn pv_column(&self, t: f32) -> Option<usize> {
        if self.cols < 4 || self.phase.len() != self.cols * BINS {
            return None;
        }
        // the first and last few columns' analysis windows hang over the audio's ends (their
        // phases are off): read the nearest whole ones
        let edge = if self.cols >= 16 { 4 } else { 1 };
        Some(((t / HOP).floor().max(0.0) as usize).clamp(edge, self.cols - 2 - edge))
    }

    /// Every bin's frequency in column `c` (from `pv_column`) from the analysed phases (a
    /// phase-vocoder estimate: the phase advance from one column to the next, unwrapped about the
    /// bin's centre, so within ±86 Hz of it), and whether it is a tone (its phase coherent from
    /// column to column, even while its frequency glides or wobbles) or noise. Bin 0 is left as
    /// it is.
    pub fn pv(&self, c: usize, freq: &mut [f32; BINS], tonal: &mut [bool; BINS]) {
        let est = |c: usize, b: usize| {
            let d = self.phase[(c + 1) * BINS + b] - self.phase[c * BINS + b];
            let expect = bin_hz(b) * HOP;
            (expect + (d - expect + 0.5).rem_euclid(1.0) - 0.5) / HOP
        };
        let peak = self.peaks(c);
        // coherence, not steadiness: a tone's estimate follows a smooth path (steady, gliding or
        // with vibrato: small second differences, with now and then a glitch where it hands over
        // between FFT bins), noise's jumps about; and a prominent spectral peak (`peaks`) is a
        // tone whatever its estimate does while it changes bins. Noise only when neither holds
        let (lo, hi) = (c.saturating_sub(4).max(1), (c + 4).min(self.cols - 3));
        for b in 1..BINS {
            freq[b] = est(c, b);
            if peak[b] {
                tonal[b] = true;
                continue;
            }
            let mut d2 = [0.0f32; 9];
            let mut m = 0;
            let (mut a, mut b2) = (est(lo - 1, b), est(lo, b));
            for j in lo..=hi {
                let e = est(j + 1, b);
                d2[m] = (e - 2.0 * b2 + a).abs();
                m += 1;
                (a, b2) = (b2, e);
            }
            let d2 = &mut d2[..m];
            d2.sort_unstable_by(f32::total_cmp);
            tonal[b] = d2[m / 2] < 5.0;
        }
    }

    /// Bin `b`'s frequency and tonality at time `t` (see `pv`); None without analysed phases.
    pub fn true_hz(&self, t: f32, b: usize) -> Option<(f32, bool)> {
        let c = self.pv_column(t)?;
        if b == 0 || b >= BINS {
            return None;
        }
        let (mut f, mut tn) = ([0.0; BINS], [false; BINS]);
        self.pv(c, &mut f, &mut tn);
        Some((f[b], tn[b]))
    }

    /// The bins of column `c` on a prominent peak: the column split at its level valleys, a
    /// region's peak standing 9 dB over the higher of its two valleys, and the region's bins
    /// within 6 dB of the top.
    fn peaks(&self, c: usize) -> [bool; BINS] {
        let mut lv = [0.0f32; BINS];
        for (b, v) in lv.iter_mut().enumerate() {
            *v = self.cell(Chan::Both, c, b);
        }
        let mut out = [false; BINS];
        let mut lo = 0;
        while lo < BINS {
            let mut k = lo;
            while k + 1 < BINS && lv[k + 1] >= lv[k] {
                k += 1;
            }
            let p = k;
            while k + 1 < BINS && lv[k + 1] < lv[k] {
                k += 1;
            }
            let hi = k;
            let top = lv[p];
            // the left valley is the last bin of the region before
            let left = if lo > 0 { lv[lo - 1].min(lv[lo]) } else { lv[lo] };
            if top - left.max(lv[hi]) > 0.15 {
                for b in lo..=hi {
                    out[b] = lv[b] >= top - 0.1;
                }
            }
            lo = hi + 1;
        }
        out
    }

    /// An empty canvas `secs` long (painting into a source without data).
    pub fn blank(secs: f32) -> SpecData {
        let mut d = SpecData { root: 60, ..Default::default() };
        d.ensure((secs / HOP).ceil() as usize);
        d
    }
    pub fn ensure(&mut self, cols: usize) {
        if cols > self.cols {
            self.cols = cols;
            self.l.resize(cols * BINS, 0.0);
            self.r.resize(cols * BINS, 0.0);
            if let Some(m) = self.mask.as_mut() {
                m.resize(cols * BINS, 0.0);
            }
        }
    }
    /// The Clear button: all data removed, leaving silence (the length kept).
    pub fn clear(&mut self) {
        self.l.iter_mut().for_each(|x| *x = 0.0);
        self.r.iter_mut().for_each(|x| *x = 0.0);
        self.mask = None;
    }
    /// A cell as shown (mono: the louder channel), before the mask.
    pub fn cell(&self, ch: Chan, c: usize, b: usize) -> f32 {
        if c >= self.cols || b >= BINS {
            return 0.0;
        }
        let i = c * BINS + b;
        match ch {
            Chan::Left => self.l[i],
            Chan::Right => self.r[i],
            Chan::Both => self.l[i].max(self.r[i]),
        }
    }
    pub fn mask_at(&self, c: usize, b: usize) -> f32 {
        self.mask.as_ref().map_or(1.0, |m| m.get(c * BINS + b).copied().unwrap_or(0.0))
    }
    /// Mask mode on: the image covered (nothing plays until revealed). Off: the mask applied to
    /// the data (only what was revealed stays) and removed.
    pub fn set_mask_mode(&mut self, on: bool) {
        if on {
            if self.mask.is_none() {
                self.mask = Some(vec![0.0; self.cols * BINS]);
            }
        } else if let Some(m) = self.mask.take() {
            for (i, k) in m.iter().enumerate() {
                self.l[i] *= k;
                self.r[i] *= k;
            }
        }
    }
    /// The linear amplitudes of every bin at time `t` (between columns interpolated), the mask
    /// applied. Returns false past the end.
    pub fn frame(&self, t: f32, l: &mut [f32], r: &mut [f32]) -> bool {
        if self.cols == 0 || t < 0.0 {
            return false;
        }
        let x = t / HOP;
        let c0 = x.floor() as usize;
        if c0 >= self.cols {
            return false;
        }
        // the first and last warp markers are the start and end points
        if self.markers.len() >= 2 && (t + 1e-4 < self.markers[0] || t > self.markers[self.markers.len() - 1] + 1e-4) {
            return false;
        }
        let c1 = (c0 + 1).min(self.cols - 1);
        let f = x - c0 as f32;
        for b in 0..BINS.min(l.len()).min(r.len()) {
            let m0 = self.mask_at(c0, b);
            let m1 = self.mask_at(c1, b);
            let (i0, i1) = (c0 * BINS + b, c1 * BINS + b);
            l[b] = amp(self.l[i0]) * m0 * (1.0 - f) + amp(self.l[i1]) * m1 * f;
            r[b] = amp(self.r[i0]) * m0 * (1.0 - f) + amp(self.r[i1]) * m1 * f;
        }
        true
    }
    /// One brush stamp with its anchor at column `c`, bin `b` (fractional: the pointer).
    pub fn stamp(&mut self, ch: Chan, c: f32, b: f32, brush: &Brush, op: Op, color: f32) {
        let (c0, b0) = (c.round() as isize - brush.ax as isize, b.round() as isize - brush.ay as isize);
        for y in 0..brush.h {
            for x in 0..brush.w {
                let (cc, bb) = (c0 + x as isize, b0 + y as isize);
                if cc < 0 || bb < 0 || cc as usize >= self.cols || bb as usize >= BINS {
                    continue;
                }
                let w = brush.at(x, y);
                if w <= 0.0 {
                    continue;
                }
                let i = cc as usize * BINS + bb as usize;
                // a custom brush paints its own levels (scaled by Color)
                let col = if brush.custom { color * w } else { color };
                let wt = if brush.custom { if w > 0.0 { 1.0 } else { 0.0 } } else { w };
                if matches!(op, Op::Reveal | Op::Cover) {
                    if let Some(m) = self.mask.as_mut() {
                        m[i] = if op == Op::Reveal { m[i].max(wt) } else { m[i] * (1.0 - wt) };
                    }
                    continue;
                }
                let f = |x: f32| -> f32 {
                    match op {
                        Op::Normal => x + (col - x) * wt,
                        Op::Add => (x + col * wt).min(1.0),
                        Op::Multiply => x * (1.0 - wt + wt * col),
                        _ => x * (1.0 - wt),
                    }
                };
                if ch != Chan::Right {
                    self.l[i] = f(self.l[i]);
                }
                if ch != Chan::Left {
                    self.r[i] = f(self.r[i]);
                }
            }
        }
    }
    /// A painted stroke from one point to the next: stamps along the line (no gaps).
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(&mut self, ch: Chan, from: (f32, f32), to: (f32, f32), brush: &Brush, op: Op, color: f32) {
        let n = (to.0 - from.0).abs().max((to.1 - from.1).abs()).ceil().max(1.0) as usize;
        for k in 1..=n {
            let f = k as f32 / n as f32;
            self.stamp(ch, from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f, brush, op, color);
        }
    }
    /// The cells inside a lasso (a polygon of (column, bin) points).
    pub fn lasso(&self, poly: &[(f32, f32)]) -> Vec<(usize, usize)> {
        if poly.len() < 3 {
            return Vec::new();
        }
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for &(x, y) in poly {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        let mut out = Vec::new();
        for c in x0.max(0.0).floor() as usize..=(x1.ceil() as usize).min(self.cols.saturating_sub(1)) {
            for b in y0.max(0.0).floor() as usize..=(y1.ceil() as usize).min(BINS - 1) {
                if inside(poly, c as f32, b as f32) {
                    out.push((c, b));
                }
            }
        }
        out
    }
    /// Mask mode with a lasso selection: only the selection plays.
    pub fn mask_to(&mut self, cells: &[(usize, usize)]) {
        let mut m = vec![0.0; self.cols * BINS];
        for &(c, b) in cells {
            if c < self.cols {
                m[c * BINS + b] = 1.0;
            }
        }
        self.mask = Some(m);
    }
    /// Draw mode with a lasso selection: the selected content as a Custom brush.
    pub fn brush_from(&self, ch: Chan, cells: &[(usize, usize)]) -> Option<Brush> {
        let c0 = cells.iter().map(|x| x.0).min()?;
        let c1 = cells.iter().map(|x| x.0).max()?;
        let b0 = cells.iter().map(|x| x.1).min()?;
        let b1 = cells.iter().map(|x| x.1).max()?;
        let (w, h) = (c1 - c0 + 1, b1 - b0 + 1);
        let mut v = vec![0.0; w * h];
        for &(c, b) in cells {
            v[(b - b0) * w + (c - c0)] = self.cell(ch, c, b).max(1e-3);
        }
        Some(Brush { w, h, v, ax: w / 2, ay: h / 2, custom: true })
    }
    /// Image ▸ Import Image: the picture at the far left, scaled to the canvas's full height
    /// (256 lines: one pixel per bin), its brightness as level; colour discarded; what lies past
    /// its right edge is kept.
    pub fn import_image(&mut self, w: usize, h: usize, luma: &dyn Fn(usize, usize) -> f32) {
        if w == 0 || h == 0 {
            return;
        }
        let scale = BINS as f32 / h as f32;
        let cols = ((w as f32 * scale).round() as usize).max(1);
        self.ensure(cols);
        for c in 0..cols {
            let x = ((c as f32 / scale) as usize).min(w - 1);
            for b in 0..BINS {
                let y = h - 1 - ((b as f32 / scale) as usize).min(h - 1);
                let v = luma(x, y).clamp(0.0, 1.0);
                self.l[c * BINS + b] = v;
                self.r[c * BINS + b] = v;
            }
        }
    }
    /// Spectral analysis of audio (left, optional right) into the canvas: a 50 %-overlapping
    /// Hann FFT per column, each bin the strongest FFT bin in its band, levels relative to the
    /// loudest cell. `root`: the key that plays it back at its own pitch.
    pub fn analyze(left: &[f32], right: Option<&[f32]>, rate: f32, root: u8) -> SpecData {
        let mut n = 512usize;
        while (n as f32) < rate / 43.0 {
            n *= 2;
        }
        let hop = (rate * HOP).max(1.0);
        let cols = (left.len() as f32 / hop).ceil() as usize + 1;
        let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
        let fft_hz = rate / n as f32;
        let mut d = SpecData { cols, l: vec![0.0; cols * BINS], r: vec![0.0; cols * BINS], root, mask: None, markers: Vec::new(), phase: vec![0.0; cols * BINS] };
        let (mut re, mut im) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut peak = 1e-9f32;
        let chans: Vec<&[f32]> = match right {
            Some(r) => vec![left, r],
            None => vec![left],
        };
        for (ci, x) in chans.iter().enumerate() {
            for c in 0..cols {
                let centre = (c as f32 * hop) as isize;
                for i in 0..n {
                    let j = centre + i as isize - (n / 2) as isize;
                    re[i] = if j >= 0 && (j as usize) < x.len() { x[j as usize] * win[i] } else { 0.0 };
                    im[i] = 0.0;
                }
                crate::sample_alchemy_an::fft(&mut re, &mut im);
                for b in 0..BINS {
                    let lo = (b as f32 * TOP_HZ / BINS as f32 / fft_hz).floor() as usize;
                    let hi = (((b + 1) as f32 * TOP_HZ / BINS as f32 / fft_hz).ceil() as usize).max(lo + 1).min(n / 2);
                    let (mut m, mut at) = (0.0f32, lo);
                    for k in lo..hi {
                        let v = (re[k] * re[k] + im[k] * im[k]).sqrt();
                        if v > m {
                            m = v;
                            at = k;
                        }
                    }
                    peak = peak.max(m);
                    let i = c * BINS + b;
                    if ci == 0 {
                        // the bin's phase (its strongest FFT bin's), with its level
                        // the bin's phase at the frame's centre (the column's own time): the
                        // transform measures it at the frame's start, n/2 earlier, so odd FFT
                        // bins turn half a cycle; then a tone's phase is the same in whichever
                        // FFT bin of its main lobe is strongest
                        d.phase[i] = if at < n { (im[at].atan2(re[at]) / std::f32::consts::TAU + 0.5 * (at % 2) as f32).rem_euclid(1.0) } else { 0.0 };
                        d.l[i] = m;
                        d.r[i] = m;
                    } else {
                        d.r[i] = m;
                    }
                }
            }
        }
        for v in d.l.iter_mut().chain(d.r.iter_mut()) {
            *v = level(*v / peak);
        }
        d.auto_markers();
        d
    }
    /// Five warp markers after an analysis: start, attack end, loop start, loop end, end.
    pub fn auto_markers(&mut self) {
        if self.cols < 2 {
            return;
        }
        let sums: Vec<f32> = (0..self.cols).map(|c| (0..BINS).map(|b| amp(self.cell(Chan::Both, c, b))).sum()).collect();
        let pk = sums.iter().cloned().fold(0.0, f32::max);
        let att = sums.iter().position(|s| *s >= pk * 0.9).unwrap_or(0) as f32 * HOP;
        let end = self.duration();
        self.markers = vec![0.0, att, att + (end - att) * 0.3, att + (end - att) * 0.8, end];
    }
}

fn inside(poly: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut c = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_finds_a_sine_in_its_bin() {
        let rate = 44100.0;
        let x: Vec<f32> = (0..22050).map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / rate).sin() * 0.5).collect();
        let d = SpecData::analyze(&x, None, rate, 60);
        let c = d.cols / 2;
        let b = bin_of_hz(1000.0).round() as usize;
        assert!(d.cell(Chan::Left, c, b) > 0.95);
        assert!(d.cell(Chan::Left, c, b + 20) < 0.3);
        assert_eq!(d.markers.len(), 5);
        // each bin stores its phase with its level: a cosine and a sine a quarter cycle apart
        let y: Vec<f32> = (0..22050).map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / rate).cos() * 0.5).collect();
        let e = SpecData::analyze(&y, None, rate, 60);
        let (p, q) = (d.phase_at(c as f32 * HOP, b).unwrap(), e.phase_at(c as f32 * HOP, b).unwrap());
        let diff = (p - q).rem_euclid(1.0);
        assert!((diff - 0.75).abs() < 0.05 || (diff - 0.25).abs() < 0.05, "{p} {q}");
        let mut l = [0.0; BINS];
        let mut r = [0.0; BINS];
        assert!(d.frame(0.25, &mut l, &mut r));
        assert!(l[b] > 0.5 && l[b + 20] < 0.01);
        // trimmed by the end marker
        let mut e = d.clone();
        let n = e.markers.len();
        e.markers[n - 1] = 0.2;
        assert!(!e.frame(0.25, &mut l, &mut r));
    }

    #[test]
    fn display_axes() {
        assert!((hz_of_y(0.5, false) - 11025.0).abs() < 1.0);
        let mid = hz_of_y(0.5, true);
        assert!((mid - 1000.0).abs() < 1.0, "{mid}");
        assert!((y_of_hz(1000.0, true) - 0.5).abs() < 1e-3);
        assert_eq!(color(0.0), [0, 0, 0]);
        assert_eq!(color(1.0), [255, 255, 255]);
        let m = color(0.5);
        assert!(m[2] > m[0] && m[2] > 150);
    }

    #[test]
    fn brush_modes_and_erase() {
        let mut d = SpecData::blank(0.5);
        let b = Brush::shape(1, 3.0);
        d.stamp(Chan::Both, 10.0, 50.0, &b, Op::Normal, 0.5);
        assert!((d.cell(Chan::Left, 10, 50) - 0.5).abs() < 1e-6);
        d.stamp(Chan::Both, 10.0, 50.0, &b, Op::Add, 0.3);
        assert!((d.cell(Chan::Left, 10, 50) - 0.8).abs() < 1e-6);
        d.stamp(Chan::Both, 10.0, 50.0, &b, Op::Multiply, 0.5);
        assert!((d.cell(Chan::Left, 10, 50) - 0.4).abs() < 1e-6);
        // stereo view: one lane only
        d.stamp(Chan::Right, 30.0, 50.0, &b, Op::Normal, 1.0);
        assert_eq!(d.cell(Chan::Left, 30, 50), 0.0);
        assert_eq!(d.cell(Chan::Right, 30, 50), 1.0);
        d.stamp(Chan::Both, 10.0, 50.0, &b, Op::Erase, 1.0);
        assert_eq!(d.cell(Chan::Left, 10, 50), 0.0);
        // Transient: a vertical edge fading to the right
        let t = Brush::shape(4, 8.0);
        assert!(t.at(0, t.ay) > t.at(4, t.ay) && t.h > t.w);
        let h = Brush::shape(2, 4.0);
        assert_eq!(h.h, 1);
        let v = Brush::shape(3, 4.0);
        assert_eq!(v.w, 1);
    }

    #[test]
    fn mask_reveals_and_lasso() {
        let mut d = SpecData::blank(0.5);
        let b = Brush::shape(1, 2.0);
        d.stamp(Chan::Both, 20.0, 20.0, &b, Op::Normal, 1.0);
        d.set_mask_mode(true);
        let mut l = [0.0; BINS];
        let mut r = [0.0; BINS];
        d.frame(20.0 * HOP, &mut l, &mut r);
        assert_eq!(l[20], 0.0, "covered");
        d.stamp(Chan::Both, 20.0, 20.0, &b, Op::Reveal, 1.0);
        d.frame(20.0 * HOP, &mut l, &mut r);
        assert!(l[20] > 0.9);
        let sel = d.lasso(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        assert!(sel.contains(&(5, 5)) && !sel.contains(&(20, 20)));
        d.mask_to(&sel);
        d.frame(20.0 * HOP, &mut l, &mut r);
        assert_eq!(l[20], 0.0, "only the selection plays");
        let br = d.brush_from(Chan::Both, &sel).unwrap();
        assert!(br.custom && br.w >= 10, "{}", br.w);
    }

    #[test]
    fn image_import_keeps_the_rest() {
        let mut d = SpecData::blank(2.0);
        let cols = d.cols;
        d.stamp(Chan::Both, (cols - 5) as f32, 10.0, &Brush::shape(1, 1.0), Op::Normal, 1.0);
        // a 256-line image: one pixel per bin, white top row = highest bin
        d.import_image(100, 256, &|_, y| if y == 0 { 1.0 } else { 0.0 });
        assert_eq!(d.cell(Chan::Left, 50, BINS - 1), 1.0);
        assert_eq!(d.cell(Chan::Left, 50, 0), 0.0);
        assert_eq!(d.cell(Chan::Left, cols - 5, 10), 1.0, "data past the image kept");
        // a 128-line image is scaled to full height (and width)
        let mut e = SpecData::default();
        e.import_image(10, 128, &|_, _| 0.5);
        assert_eq!(e.cols, 20);
        let br = Brush::from_image(4, 2, &|x, _| x as f32 / 3.0);
        assert!(br.custom && br.w == 4 && br.h == 2);
        e.clear();
        assert!(e.l.iter().all(|x| *x == 0.0));
    }
}
