//! Alchemy's additive data (the Additive edit window's content): up to 600 partials, each with its
//! own envelope of points over time — amplitude, pitch (semitones off its harmonic) and pan — plus
//! a start phase. Between points every value moves in a straight line. Made by resynthesis of
//! imported audio (harmonic analysis on the FFT: a snapshot every 20 ms), from a PNG (a column per
//! snapshot at 20 per second, a row per partial from the bottom, brightness = amplitude) or drawn
//! from scratch. The voice reads the partial levels and pitches at its play position (Position,
//! Speed, the source's loop mode and loop points) instead of Studio's built-in banks.

/// Partials the data can hold (Logic's limit).
pub const MAXP: usize = 600;
/// Snapshots per second of a PNG import.
pub const PNG_RATE: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub t: f32,
    pub amp: f32,
    /// Semitones off the partial's harmonic frequency.
    pub tune: f32,
    pub pan: f32,
}

/// Which value of a partial an edit touches (Vol, Tune, Pan, Phase).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Field {
    #[default]
    Amp,
    Tune,
    Pan,
    Phase,
}

/// The Partial bar display's Mode: which partials a group edit moves with the selected one.
pub const MODES: &[&str] = &["One", "All", "Even", "Fifths", "Octaves", "Odd"];
/// Shape: how a group edit is weighted.
pub const SHAPES: &[&str] = &["Normal", "Flat", "Bright", "Dark"];
/// The Partial envelope's Mode (how a dragged point moves the others).
pub const ENV_MODES: &[&str] = &["Normal", "Slide", "Stretch"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddData {
    pub partials: Vec<Vec<Pt>>,
    pub phase: Vec<f32>,
    /// The analysed fundamental (Hz) and the key that plays it at its own pitch.
    pub f0: f32,
    pub root: u8,
    /// Warp markers (seconds).
    pub markers: Vec<f32>,
}

fn lerp(a: f32, b: f32, x: f32) -> f32 {
    a + (b - a) * x
}

/// A partial's values at time `t` (straight lines between its points; silent outside them).
pub fn eval(env: &[Pt], t: f32) -> Pt {
    match env.len() {
        0 => Pt { t, ..Default::default() },
        _ if t <= env[0].t => Pt { t, ..env[0] },
        _ if t >= env[env.len() - 1].t => Pt { t, ..env[env.len() - 1] },
        _ => {
            let j = env.partition_point(|p| p.t <= t);
            let (a, b) = (env[j - 1], env[j]);
            let x = if b.t > a.t { (t - a.t) / (b.t - a.t) } else { 0.0 };
            Pt { t, amp: lerp(a.amp, b.amp, x), tune: lerp(a.tune, b.tune, x), pan: lerp(a.pan, b.pan, x) }
        }
    }
}

/// The partials a group edit of partial `k` (0-based) moves: One, All, Even, Fifths, Octaves, Odd.
pub fn group(mode: usize, k: usize, n: usize) -> Vec<usize> {
    let h = k + 1;
    let mut out: Vec<usize> = match mode {
        1 => (0..n).collect(),
        2 => (0..n).filter(|i| (i + 1) % 2 == 0).collect(),
        3 | 4 => {
            // harmonics a fifth (3:2) or an octave (2:1) apart, up and down
            let (num, den) = if mode == 3 { (3usize, 2usize) } else { (2, 1) };
            let mut v = vec![k];
            let mut x = h;
            while x * num % den == 0 && x * num / den <= n {
                x = x * num / den;
                v.push(x - 1);
            }
            let mut x = h;
            while x * den % num == 0 && x * den / num >= 1 {
                x = x * den / num;
                v.push(x - 1);
            }
            v
        }
        5 => (0..n).filter(|i| (i + 1) % 2 == 1).collect(),
        _ => vec![k],
    };
    if mode == 2 || mode == 5 {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// A group edit's weight for partial `i` when partial `k` is dragged (Shape).
pub fn weight(shape: usize, i: usize, k: usize, n: usize) -> f32 {
    let n = n.max(1) as f32;
    match shape {
        // Normal: the selected partial and the grouped ones before it
        0 => {
            if i <= k {
                1.0
            } else {
                0.0
            }
        }
        2 => (i as f32 + 1.0) / n,
        3 => 1.0 - i as f32 / n,
        _ => 1.0,
    }
}

impl AddData {
    pub fn is_empty(&self) -> bool {
        self.partials.iter().all(|e| e.is_empty())
    }
    pub fn count(&self) -> usize {
        self.partials.len()
    }
    pub fn duration(&self) -> f32 {
        self.partials.iter().filter_map(|e| e.last()).map(|p| p.t).fold(0.0, f32::max)
    }
    /// Data for a sound made from scratch: a single harmonic (partial 1) one second long.
    pub fn scratch() -> AddData {
        let mut d = AddData { f0: crate::alchemy_add::c3(), root: 60, ..Default::default() };
        d.ensure(1);
        d.partials[0] = vec![Pt { t: 0.0, amp: 0.0, tune: 0.0, pan: 0.0 }, Pt { t: 0.05, amp: 1.0, tune: 0.0, pan: 0.0 }, Pt { t: 0.95, amp: 1.0, tune: 0.0, pan: 0.0 }, Pt { t: 1.0, amp: 0.0, tune: 0.0, pan: 0.0 }];
        d
    }
    /// At least `n` partials (new ones silent, on the snapshot times there are).
    pub fn ensure(&mut self, n: usize) {
        let n = n.min(MAXP);
        let times = self.times();
        while self.partials.len() < n {
            self.partials.push(times.iter().map(|&t| Pt { t, ..Default::default() }).collect());
        }
        self.phase.resize(self.partials.len(), 0.0);
    }
    /// Every envelope point's time (the snapshots), in order.
    pub fn times(&self) -> Vec<f32> {
        let mut v: Vec<f32> = self.partials.iter().flatten().map(|p| p.t).collect();
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
        v
    }
    pub fn value(&self, k: usize, t: f32, f: Field) -> f32 {
        if f == Field::Phase {
            return self.phase.get(k).copied().unwrap_or(0.0);
        }
        let p = eval(self.partials.get(k).map(|v| v.as_slice()).unwrap_or(&[]), t);
        match f {
            Field::Amp => p.amp,
            Field::Tune => p.tune,
            _ => p.pan,
        }
    }
    /// A partial's value averaged over the given times (Overall: over every snapshot).
    pub fn average(&self, k: usize, times: &[f32], f: Field) -> f32 {
        if f == Field::Phase || times.is_empty() {
            return self.value(k, 0.0, f);
        }
        times.iter().map(|&t| self.value(k, t, f)).sum::<f32>() / times.len() as f32
    }
    /// The index of partial `k`'s point at `t`, made (with the interpolated values) if missing.
    pub fn point_at(&mut self, k: usize, t: f32) -> usize {
        self.ensure(k + 1);
        let env = &mut self.partials[k];
        if let Some(j) = env.iter().position(|p| (p.t - t).abs() < 1e-5) {
            return j;
        }
        let v = eval(env, t);
        let j = env.partition_point(|p| p.t < t);
        env.insert(j, Pt { t, ..v });
        j
    }
    fn first_last_silent(&mut self) {
        for env in &mut self.partials {
            if let Some(p) = env.first_mut() {
                p.amp = 0.0;
            }
            if env.len() > 1
                && let Some(p) = env.last_mut()
            {
                p.amp = 0.0;
            }
        }
    }
    fn put(&mut self, k: usize, t: f32, f: Field, v: f32) {
        if f == Field::Phase {
            self.ensure(k + 1);
            self.phase[k] = v.rem_euclid(1.0);
            return;
        }
        let j = self.point_at(k, t);
        let p = &mut self.partials[k][j];
        match f {
            Field::Amp => p.amp = v.clamp(0.0, 1.0),
            Field::Tune => p.tune = v.clamp(-24.0, 24.0),
            _ => p.pan = v.clamp(-1.0, 1.0),
        }
    }
    /// Sets partial `k`'s `f` to `v` at `times` (Overall: every snapshot; the relative shape over
    /// time kept) and moves its group (`mode`, `shape`) by the same amount, keeping the
    /// differences between them; `log`: amplitudes scale instead (Command-drag).
    pub fn edit(&mut self, k: usize, f: Field, v: f32, times: &[f32], mode: usize, shape: usize, log: bool) {
        let n = self.count().max(k + 1);
        self.ensure(n);
        let old = self.average(k, times, f);
        let delta = v - old;
        let ratio = if old > 1e-6 { v / old } else { f32::NAN };
        let snap = self.times();
        for i in group(mode, k, n) {
            let w = if i == k { 1.0 } else { weight(shape, i, k, n) };
            if w <= 0.0 {
                continue;
            }
            let ts: Vec<f32> = if times.is_empty() || f == Field::Phase { vec![0.0] } else if times.len() == snap.len() { self.partials[i].iter().map(|p| p.t).collect() } else { times.to_vec() };
            for t in ts {
                let cur = self.value(i, t, f);
                let nv = if log && f == Field::Amp && ratio.is_finite() { cur * (1.0 + (ratio - 1.0) * w) } else { cur + delta * w };
                self.put(i, t, f, nv);
            }
        }
        if f == Field::Amp {
            self.first_last_silent();
        }
    }
    /// Zeroes a partial at the given times (Control-click / dragging below the baseline).
    pub fn zero(&mut self, k: usize, times: &[f32]) {
        let all = self.times().len() == times.len();
        if k >= self.count() {
            return;
        }
        if all {
            for p in &mut self.partials[k] {
                p.amp = 0.0;
            }
        } else {
            for &t in times {
                self.put(k, t, Field::Amp, 0.0);
            }
        }
    }
    /// Removes every partial (the Clear button).
    pub fn clear(&mut self) {
        self.partials.clear();
        self.phase.clear();
        self.markers.clear();
    }
    /// Adds a snapshot at `t` (every partial gets a point with its interpolated values).
    pub fn add_snapshot(&mut self, t: f32) {
        for k in 0..self.count() {
            self.point_at(k, t);
        }
    }
    /// Deletes the snapshot at `t` (not the first or last point of a partial).
    pub fn delete_snapshot(&mut self, t: f32) {
        for env in &mut self.partials {
            if env.len() > 2
                && let Some(j) = env.iter().position(|p| (p.t - t).abs() < 1e-5)
                && j > 0
                && j < env.len() - 1
            {
                env.remove(j);
            }
        }
    }
    /// Deletes partial `k`'s point `j` (not its first or last).
    pub fn delete_point(&mut self, k: usize, j: usize) {
        if let Some(env) = self.partials.get_mut(k)
            && j > 0
            && j + 1 < env.len()
        {
            env.remove(j);
        }
    }
    /// Moves the snapshot at `from` to `to` (every partial's point there; kept between its
    /// neighbours). Slide: later points move by the same amount. Stretch: the points between
    /// the first and the dragged one, and after it, are stretched so the total length stays.
    pub fn move_snapshot(&mut self, from: f32, to: f32, mode: usize) {
        let end = self.duration();
        for env in &mut self.partials {
            let Some(j) = env.iter().position(|p| (p.t - from).abs() < 1e-5) else { continue };
            move_point(env, j, to, mode, end);
        }
    }
    /// Moves partial `k`'s point `j` in time (by the envelope Mode) and sets its value.
    pub fn move_point(&mut self, k: usize, j: usize, to: f32, mode: usize) {
        let end = self.duration();
        if let Some(env) = self.partials.get_mut(k) {
            move_point(env, j, to, mode, end);
        }
    }
    /// The values the voice plays at `t`: amplitude, frequency ratio to the played note's
    /// frequency (`note_ratio`: the played note against the root key) and pan.
    pub fn at(&self, t: f32, amp: &mut [f32], ratio: &mut [f32], pan: &mut [f32]) {
        let rt = self.f0 / lg_dsp::midi_hz(self.root as f32);
        for k in 0..amp.len() {
            let Some(env) = self.partials.get(k) else {
                amp[k] = 0.0;
                ratio[k] = (k + 1) as f32 * rt;
                pan[k] = 0.0;
                continue;
            };
            let p = eval(env, t);
            amp[k] = p.amp;
            ratio[k] = (k + 1) as f32 * rt * 2f32.powf(p.tune / 12.0);
            pan[k] = p.pan;
        }
    }
    /// The partials (below Nyquist at the root, and above the noise floor) the analysis found:
    /// the Num Partials resynthesis sets.
    pub fn suggested_partials(&self) -> usize {
        let mut last = 0;
        for (k, env) in self.partials.iter().enumerate() {
            if !env.is_empty() && env.iter().map(|p| p.amp).sum::<f32>() / env.len() as f32 > 0.01 {
                last = k + 1;
            }
        }
        last.max(1)
    }
    /// Breakpoint menu: all partial data at time `t` (Copy Breakpoints).
    pub fn copy_breakpoint(&self, t: f32) -> Vec<Pt> {
        (0..self.count()).map(|k| eval(&self.partials[k], t)).collect()
    }
    /// Paste Breakpoints: the copied data to the points at `times`; `only`: just that value.
    pub fn paste_breakpoint(&mut self, clip: &[Pt], times: &[f32], only: Option<Field>) {
        self.ensure(clip.len());
        for &t in times {
            for (k, c) in clip.iter().enumerate() {
                let j = self.point_at(k, t);
                let p = &mut self.partials[k][j];
                match only {
                    Some(Field::Amp) => p.amp = c.amp,
                    Some(Field::Tune) => p.tune = c.tune,
                    Some(Field::Pan) => p.pan = c.pan,
                    _ => {
                        p.amp = c.amp;
                        p.tune = c.tune;
                        p.pan = c.pan;
                    }
                }
            }
        }
        self.first_last_silent();
    }
    /// PNG to additive: a column per snapshot (20 per second), a row per partial (the bottom row
    /// partial 1, so the height sets the count), brightness the amplitude (colour ignored).
    pub fn from_image(w: usize, h: usize, luma: &dyn Fn(usize, usize) -> f32) -> AddData {
        let h = h.min(MAXP);
        let mut d = AddData { f0: c3(), root: 60, ..Default::default() };
        for k in 0..h {
            let row = h - 1 - k;
            let mut env: Vec<Pt> = (0..w).map(|x| Pt { t: x as f32 / PNG_RATE, amp: luma(x, row).clamp(0.0, 1.0), ..Default::default() }).collect();
            if let Some(p) = env.last().copied() {
                env.push(Pt { t: p.t + 1.0 / PNG_RATE, amp: 0.0, ..p });
            }
            env.insert(0, Pt { t: 0.0, amp: 0.0, ..Default::default() });
            for (x, p) in env.iter_mut().enumerate().skip(1) {
                p.t = x as f32 / PNG_RATE;
            }
            d.partials.push(env);
        }
        d.phase = vec![0.0; d.partials.len()];
        d
    }
    /// Resynthesis: harmonic analysis of the audio (left, right: stereo gives each partial its
    /// pan) at fundamental `f0` Hz, a snapshot every 20 ms, up to `max` partials below Nyquist.
    pub fn analyze(left: &[f32], right: Option<&[f32]>, rate: f32, f0: f32, root: u8, max: usize) -> AddData {
        let f0 = f0.clamp(20.0, 4000.0);
        let nh = ((rate * 0.45 / f0) as usize).clamp(1, max.min(MAXP));
        let mut n = 1024usize;
        while (n as f32) < rate * 8.0 / f0 && n < 8192 {
            n *= 2;
        }
        let hop = (rate * 0.02) as usize;
        let frames = left.len() / hop.max(1) + 1;
        let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
        let wsum: f32 = win.iter().sum::<f32>() / 2.0;
        let bin_hz = rate / n as f32;
        let spectrum = |x: &[f32], c: usize, re: &mut Vec<f32>, im: &mut Vec<f32>| {
            re.clear();
            im.clear();
            for i in 0..n {
                let j = (c + i) as isize - (n / 2) as isize;
                re.push(if j >= 0 && (j as usize) < x.len() { x[j as usize] * win[i] } else { 0.0 });
                im.push(0.0);
            }
            crate::sample_alchemy_an::fft(re, im);
        };
        let mut d = AddData { f0, root, partials: vec![Vec::with_capacity(frames + 2); nh], phase: vec![0.0; nh], markers: Vec::new() };
        let (mut re, mut im, mut re2, mut im2) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut peak = 1e-9f32;
        for fi in 0..frames {
            let c = fi * hop;
            spectrum(left, c, &mut re, &mut im);
            if let Some(r) = right {
                spectrum(r, c, &mut re2, &mut im2);
            }
            for h in 0..nh {
                let target = f0 * (h + 1) as f32 / bin_hz;
                let b0 = target.round() as usize;
                // the strongest bin near the harmonic, then a parabolic peak for its frequency
                let reach = ((target * 0.03) as usize).clamp(1, 4);
                let mag = |re: &[f32], im: &[f32], b: usize| if b < n / 2 { (re[b] * re[b] + im[b] * im[b]).sqrt() } else { 0.0 };
                let mut b = b0;
                for x in b0.saturating_sub(reach)..=(b0 + reach) {
                    if mag(&re, &im, x) > mag(&re, &im, b) {
                        b = x;
                    }
                }
                let (m0, m1, m2) = (mag(&re, &im, b.saturating_sub(1)), mag(&re, &im, b), mag(&re, &im, b + 1));
                let den = m0 - 2.0 * m1 + m2;
                let off = if den.abs() > 1e-12 { (0.5 * (m0 - m2) / den).clamp(-0.5, 0.5) } else { 0.0 };
                let hz = (b as f32 + off) * bin_hz;
                let a = m1 / wsum;
                let (amp, pan) = if right.is_some() {
                    let r = mag(&re2, &im2, b) / wsum;
                    ((a + r) * 0.5, if a + r > 1e-9 { ((r - a) / (a + r)).clamp(-1.0, 1.0) } else { 0.0 })
                } else {
                    (a, 0.0)
                };
                let tune = if amp > 1e-4 && hz > 0.0 { (12.0 * (hz / (f0 * (h + 1) as f32)).log2()).clamp(-1.0, 1.0) } else { 0.0 };
                if fi == 0 {
                    d.phase[h] = (im[b].atan2(re[b]) / std::f32::consts::TAU).rem_euclid(1.0);
                }
                peak = peak.max(amp);
                d.partials[h].push(Pt { t: c as f32 / rate, amp, tune, pan });
            }
        }
        for env in &mut d.partials {
            for p in env.iter_mut() {
                p.amp /= peak;
            }
            if let Some(p) = env.last().copied() {
                env.push(Pt { t: p.t + 0.02, amp: 0.0, ..p });
            }
        }
        d.first_last_silent();
        d.auto_markers();
        d
    }
    /// Five warp markers placed after an analysis: start, attack end, loop start, loop end, end.
    pub fn auto_markers(&mut self) {
        let times = self.times();
        if times.len() < 2 {
            return;
        }
        let end = *times.last().unwrap_or(&0.0);
        let sum: Vec<f32> = times.iter().map(|&t| (0..self.count()).map(|k| eval(&self.partials[k], t).amp).sum()).collect();
        let pk = sum.iter().cloned().fold(0.0, f32::max);
        let att = times.iter().zip(&sum).find(|(_, s)| **s >= pk * 0.9).map(|(t, _)| *t).unwrap_or(0.0);
        self.markers = vec![0.0, att, att + (end - att) * 0.3, att + (end - att) * 0.8, end];
    }
}

/// Logic's C3 (MIDI 60) in Hz.
pub fn c3() -> f32 {
    lg_dsp::midi_hz(60.0)
}

/// The play time after `dt` seconds of playback (Speed applied) under the source's loop mode
/// (None, Continuous, Sustain, Forward/Back, Start/End, Start/Length, All) and loop points;
/// loop start = loop end is a sustain point holding that snapshot. Returns (time, direction).
pub fn advance(t: f32, dir: f32, dt: f32, mode: u8, ls: f32, le: f32, dur: f32, held: bool) -> (f32, f32) {
    let (lo, hi) = match mode {
        4 | 5 => (0.0, le),
        6 => (0.0, dur),
        _ => (ls.min(le), le.max(ls)),
    };
    let looping = match mode {
        0 => false,
        2 => held,
        _ => true,
    };
    if looping && t >= lo - 1e-6 && t <= hi + 1e-6 && hi - lo < 1e-4 {
        return (lo, dir);
    }
    if mode == 3 && looping && hi > lo {
        let mut t = t + dt * dir;
        let mut dir = dir;
        if t > hi {
            t = hi - (t - hi);
            dir = -1.0;
        }
        if t < lo && dir < 0.0 {
            t = lo + (lo - t);
            dir = 1.0;
        }
        return (t.clamp(lo, hi), dir);
    }
    let mut t = t + dt;
    if looping && hi > lo && t >= hi && t - dt < hi + 1e-6 {
        t = lo + (t - hi) % (hi - lo);
    }
    (t.min(dur), 1.0)
}

fn move_point(env: &mut [Pt], j: usize, to: f32, mode: usize, end: f32) {
    if j >= env.len() {
        return;
    }
    let from = env[j].t;
    match mode {
        1 => {
            // Slide: this and every later point move together
            let lo = if j > 0 { env[j - 1].t } else { 0.0 };
            let d = to.max(lo) - from;
            for p in &mut env[j..] {
                p.t = (p.t + d).max(0.0);
            }
        }
        2 => {
            // Stretch: the total length stays; the points before and after scale
            if j == 0 || j + 1 >= env.len() {
                return;
            }
            let (t0, t1) = (env[0].t, end.max(env[env.len() - 1].t));
            let to = to.clamp(t0 + 1e-4, t1 - 1e-4);
            for p in env.iter_mut() {
                p.t = if p.t <= from { t0 + (p.t - t0) * (to - t0) / (from - t0).max(1e-6) } else { to + (p.t - from) * (t1 - to) / (t1 - from).max(1e-6) };
            }
        }
        _ => {
            let lo = if j > 0 { env[j - 1].t + 1e-4 } else { 0.0 };
            let hi = if j + 1 < env.len() { env[j + 1].t - 1e-4 } else { f32::MAX };
            env[j].t = to.clamp(lo, hi.max(lo));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups() {
        assert_eq!(group(0, 2, 10), vec![2]);
        assert_eq!(group(4, 1, 16), vec![0, 1, 3, 7, 15]); // harmonic 2: 1, 2, 4, 8, 16
        assert_eq!(group(3, 1, 10), vec![1, 2]); // 2 → 3 (a fifth up); 9/2 not whole
        assert_eq!(group(2, 0, 6), vec![0, 1, 3, 5]);
        assert_eq!(group(5, 1, 6), vec![0, 1, 2, 4]);
    }

    #[test]
    fn group_edit_keeps_differences() {
        let mut d = AddData::scratch();
        d.ensure(4);
        let ts = d.times();
        d.edit(3, Field::Amp, 0.4, &ts, 0, 1, false);
        d.edit(1, Field::Amp, 0.2, &ts, 0, 1, false);
        let all = d.times();
        let a3 = d.value(3, 0.5, Field::Amp);
        // All + Flat: everything moves by the same amount
        d.edit(1, Field::Amp, d.value(1, 0.5, Field::Amp) + 0.1, &[0.5], 1, 1, false);
        assert!((d.value(3, 0.5, Field::Amp) - a3 - 0.1).abs() < 0.02);
        // first and last points stay silent
        assert!(d.partials.iter().all(|e| e[0].amp == 0.0 && e[e.len() - 1].amp == 0.0));
    }

    #[test]
    fn analysis_finds_harmonics() {
        let rate = 48000.0;
        let f0 = 220.0;
        let x: Vec<f32> = (0..24000).map(|i| {
            let t = i as f32 / rate;
            (std::f32::consts::TAU * f0 * t).sin() * 0.5 + (std::f32::consts::TAU * f0 * 3.0 * t).sin() * 0.25
        }).collect();
        let d = AddData::analyze(&x, None, rate, f0, 57, 600);
        let mid = 0.25;
        let a1 = d.value(0, mid, Field::Amp);
        let a2 = d.value(1, mid, Field::Amp);
        let a3 = d.value(2, mid, Field::Amp);
        assert!(a1 > 0.9 && (a3 / a1 - 0.5).abs() < 0.08 && a2 < 0.05, "{a1} {a2} {a3}");
        assert!(d.value(2, mid, Field::Tune).abs() < 0.1);
        assert_eq!(d.markers.len(), 5);
        assert_eq!(d.suggested_partials(), 3);
    }

    #[test]
    fn png_rows_and_columns() {
        let d = AddData::from_image(4, 3, &|x, y| if y == 2 && x == 1 { 1.0 } else { 0.0 });
        assert_eq!(d.count(), 3);
        // bottom row (y = 2) is partial 1; column 1 is the second snapshot (0.05 s)
        assert!((d.value(0, 1.0 / PNG_RATE + 1.0 / PNG_RATE, Field::Amp) - 1.0).abs() < 1e-5);
        assert_eq!(d.value(1, 0.1, Field::Amp), 0.0);
    }

    #[test]
    fn envelope_modes() {
        let mut env = vec![Pt { t: 0.0, ..Default::default() }, Pt { t: 1.0, ..Default::default() }, Pt { t: 2.0, ..Default::default() }, Pt { t: 4.0, ..Default::default() }];
        let mut s = env.clone();
        move_point(&mut s, 1, 1.5, 1, 4.0);
        assert_eq!(s.iter().map(|p| p.t).collect::<Vec<_>>(), vec![0.0, 1.5, 2.5, 4.5]);
        move_point(&mut env, 1, 2.0, 2, 4.0);
        assert!((env[3].t - 4.0).abs() < 1e-5 && (env[1].t - 2.0).abs() < 1e-5);
        let mut n = vec![Pt { t: 0.0, ..Default::default() }, Pt { t: 1.0, ..Default::default() }, Pt { t: 2.0, ..Default::default() }];
        move_point(&mut n, 1, 5.0, 0, 2.0);
        assert!(n[1].t < 2.0);
    }

    #[test]
    fn loop_modes() {
        // Continuous loops between the loop points; None runs to the end
        let (t, _) = advance(0.95, 1.0, 0.1, 1, 0.5, 1.0, 2.0, false);
        assert!((t - 0.55).abs() < 1e-4);
        assert_eq!(advance(1.95, 1.0, 0.1, 0, 0.5, 1.0, 2.0, true).0, 2.0);
        // Sustain: loops while held, plays on after the release
        assert!(advance(0.95, 1.0, 0.1, 2, 0.5, 1.0, 2.0, true).0 < 1.0);
        assert!(advance(0.95, 1.0, 0.1, 2, 0.5, 1.0, 2.0, false).0 > 1.0);
        // Forward/Back turns round; a sustain point holds
        assert_eq!(advance(0.95, 1.0, 0.1, 3, 0.5, 1.0, 2.0, true).1, -1.0);
        assert_eq!(advance(0.6, 1.0, 0.1, 1, 0.6, 0.6, 2.0, true).0, 0.6);
        // Speed 0 halts at the Position point
        assert_eq!(advance(0.3, 1.0, 0.0, 1, 0.5, 1.0, 2.0, true).0, 0.3);
    }

    #[test]
    fn breakpoints_copy_paste() {
        let mut d = AddData::scratch();
        d.ensure(2);
        d.add_snapshot(0.5);
        d.edit(1, Field::Tune, 3.0, &[0.5], 0, 0, false);
        let clip = d.copy_breakpoint(0.5);
        let all = d.times();
        d.paste_breakpoint(&clip, &all, Some(Field::Tune));
        assert!(all.iter().all(|&t| (d.value(1, t, Field::Tune) - 3.0).abs() < 1e-5));
    }
}
