//! The modulation effects' Distribution (Phaser, Tremolo, Modulation Delay in surround, as
//! Logic's): how the LFO phase offsets spread over a surround bus's channels: circular (around
//! the speaker circle), left-right, front-rear, random (a saved random spread: a setting recalls
//! it), or new random (a fresh spread each time it is chosen). Only surround instances show it
//! (lg_fx::avail); there each channel runs its own copy of the effect with its LFO offset.

use lg_dsp::surround::{Ch, Format, position};
use lg_dsp::Effect;

/// Logic's Distribution pop-up.
pub const CHOICES: &[&str] = &["circular", "left-right", "front-rear", "random", "new random"];
pub const NEW_RANDOM: usize = 4;

/// Each channel's offset (0..1) of the LFO phase spread for this Distribution.
pub fn offsets(layout: &[Ch], mode: usize, seed: u32) -> Vec<f32> {
    layout
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let (az, _) = position(Format::S714, *c);
            let a = az.to_radians();
            match mode {
                0 => (az.rem_euclid(360.0)) / 360.0,
                1 => (a.sin() + 1.0) * 0.5,
                2 => (1.0 - a.cos()) * 0.5,
                _ => {
                    // a deterministic hash of (seed, channel)
                    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ (k as u32).wrapping_mul(0x85EB_CA6B);
                    h ^= h >> 15;
                    h = h.wrapping_mul(0x2C1B_3C6D);
                    h ^= h >> 12;
                    (h % 10_000) as f32 / 10_000.0
                }
            }
        })
        .collect()
}

/// A fresh seed for new random.
pub fn new_seed() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(1);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    (t ^ N.fetch_add(0x6D2B_79F5, Ordering::Relaxed)) % 1_000_000 + 1
}

/// Per-channel copies of an effect for a surround bus.
pub struct PerChannel<T> {
    pub subs: Vec<T>,
    key: (usize, u32, i32, usize),
}

impl<T> Default for PerChannel<T> {
    fn default() -> Self {
        PerChannel { subs: Vec::new(), key: (usize::MAX, 0, 0, 0) }
    }
}

impl<T: Effect> PerChannel<T> {
    /// Runs channel `c` through copy `c`: `make(offset)` builds a copy whose LFO starts at that
    /// phase offset (rebuilt when the Distribution, its seed, the spread or the layout change);
    /// `sync` copies the parameters onto a copy before each block.
    pub fn run(&mut self, chans: &mut [Vec<f32>], layout: &[Ch], mode: usize, seed: u32, spread: f32, make: impl Fn(f32) -> T, sync: impl Fn(&mut T)) {
        let key = (mode, seed, (spread * 1000.0) as i32, layout.len());
        if key != self.key || self.subs.len() != chans.len() {
            self.key = key;
            self.subs = offsets(layout, mode, seed).into_iter().map(|o| make((o * spread).rem_euclid(1.0))).collect();
        }
        for (ch, sub) in chans.iter_mut().zip(self.subs.iter_mut()) {
            sync(sub);
            let mut r = ch.clone();
            sub.process(ch, &mut r);
        }
    }

    /// `run`, with the channel's number given to `sync` (a copy whose settings depend on where
    /// its channel sits in the layout).
    pub fn run_indexed(&mut self, chans: &mut [Vec<f32>], layout: &[Ch], mode: usize, seed: u32, spread: f32, make: impl Fn(f32) -> T, sync: impl Fn(usize, &mut T)) {
        let key = (mode, seed, (spread * 1000.0) as i32, layout.len());
        if key != self.key || self.subs.len() != chans.len() {
            self.key = key;
            self.subs = offsets(layout, mode, seed).into_iter().map(|o| make((o * spread).rem_euclid(1.0))).collect();
        }
        for (c, (ch, sub)) in chans.iter_mut().zip(self.subs.iter_mut()).enumerate() {
            sync(c, sub);
            let mut r = ch.clone();
            sub.process(ch, &mut r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distributions_spread_offsets() {
        let l = [Ch::L, Ch::R, Ch::C, Ch::Ls, Ch::Rs];
        let lr = offsets(&l, 1, 0);
        assert!(lr[0] < 0.5 && lr[1] > 0.5 && (lr[2] - 0.5).abs() < 1e-4);
        let fr = offsets(&l, 2, 0);
        assert!(fr[2] < 1e-4 && fr[3] > fr[0]);
        let circ = offsets(&l, 0, 0);
        assert!(circ.iter().all(|o| (0.0..1.0).contains(o)));
        // random: the seed recalls the same spread; another seed gives another
        assert_eq!(offsets(&l, 3, 7), offsets(&l, 3, 7));
        assert_ne!(offsets(&l, 3, 7), offsets(&l, 3, 8));
        assert_ne!(new_seed(), 0);
    }
}
