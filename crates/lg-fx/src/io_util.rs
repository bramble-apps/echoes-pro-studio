//! Logic's I/O utility (Utility > I/O): an external hardware effect used like an internal one.
//! The insert's signal goes out of a hardware output (or output pair) at the Output Volume, the
//! external unit's return comes in through a hardware input (or pair) at the Input Volume, and
//! Dry/Wet mixes the direct signal (delayed by the latency, so both line up) with the return.
//! Latency Detection (Ping) sends one click out and counts the samples until it comes back in;
//! the count becomes the Latency Offset (editable by hand), which the insert reports as its
//! latency so plug-in delay compensation keeps the other channels in time. Stereo instances can
//! send and return Mid/Side instead of Left/Right.
//!
//! The hardware side is per audio thread: the engine hands each block's device input to
//! `begin_block` and adds `take_send` (what the I/O inserts sent out) to the device output.
//! Without an engine block (offline, tests) the return is silent, as with no unit connected.

use lg_dsp::{db_to_gain, Effect, Param, Plugin, Unit};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const NAME: &str = "I/O";

pub const OUT_VOL: u32 = 0;
pub const OUTPUT: u32 = 1;
pub const INPUT: u32 = 2;
pub const IN_VOL: u32 = 3;
pub const LATENCY: u32 = 4;
pub const DRY_WET: u32 = 5;
pub const FORMAT: u32 = 6;
/// Set to 1 to start a latency detection (the window's Ping button; not saved: back to 0).
pub const PING: u32 = 7;

/// The device's channels (Studio opens a stereo device): pairs and single channels.
pub const OUTPUTS: &[&str] = &["Output 1-2", "Output 1", "Output 2"];
pub const INPUTS: &[&str] = &["Input 1-2", "Input 1", "Input 2"];
pub const FORMATS: &[&str] = &["Stereo", "Mid/Side"];
/// How many inputs the active audio interface has (set when an input device is opened; 2 until
/// one is): the Input pop-up only exists with more than one.
static INPUT_CHANNELS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(2);

pub fn set_input_channels(n: usize) {
    INPUT_CHANNELS.store(n.max(1), std::sync::atomic::Ordering::Relaxed);
}

/// Whether the I/O utility shows its Input pop-up (an interface with several inputs is active).
pub fn input_popup_shown() -> bool {
    INPUT_CHANNELS.load(std::sync::atomic::Ordering::Relaxed) > 1
}

/// The longest round trip Ping waits for (samples at 48 kHz: one second).
const PING_WAIT: usize = 48_000;
const MAX_LATENCY: f32 = 9600.0;

pub static PARAMS: &[Param] = &[
    Param::new(OUT_VOL, "Output Volume", -60.0, 12.0, 0.0, Unit::Db),
    Param::menu(OUTPUT, "Output", OUTPUTS, 0.0),
    Param::menu(INPUT, "Input", INPUTS, 0.0),
    Param::new(IN_VOL, "Input Volume", -60.0, 12.0, 0.0, Unit::Db),
    Param::new(LATENCY, "Latency Offset", 0.0, MAX_LATENCY, 0.0, Unit::None),
    Param::new(DRY_WET, "Dry/Wet", 0.0, 100.0, 100.0, Unit::Percent),
    Param::menu(FORMAT, "Format", FORMATS, 0.0),
    Param::new(PING, "Latency Detection (Ping)", 0.0, 1.0, 0.0, Unit::OnOff).hide(),
];

#[derive(Default)]
struct Hw {
    block: u64,
    frames: usize,
    input: Vec<f32>,
    send: Vec<f32>,
}

thread_local! {
    static HW: RefCell<Hw> = RefCell::new(Hw::default());
}

static LIVE: AtomicUsize = AtomicUsize::new(0);

/// True while any I/O utility exists (the engine then reads the device input).
pub fn active() -> bool {
    LIVE.load(Ordering::Relaxed) > 0
}

/// A new engine block: this block's device input (interleaved stereo; None: no input).
pub fn begin_block(input: Option<&[f32]>, frames: usize) {
    HW.with(|h| {
        let mut h = h.borrow_mut();
        h.block += 1;
        h.frames = frames;
        h.input.clear();
        h.input.resize(frames * 2, 0.0);
        if let Some(x) = input {
            let n = x.len().min(frames * 2);
            h.input[..n].copy_from_slice(&x[..n]);
        }
        h.send.clear();
        h.send.resize(frames * 2, 0.0);
    });
}

/// Adds what the I/O inserts sent to the hardware outputs this block to the device output.
pub fn mix_send(out: &mut [f32]) {
    HW.with(|h| {
        let h = h.borrow();
        for (o, s) in out.iter_mut().zip(h.send.iter()) {
            *o += *s;
        }
    });
}

pub struct IoUtility {
    vals: [f32; 8],
    /// the direct signal, delayed by the latency
    dry: VecDeque<(f32, f32)>,
    block: u64,
    pos: usize,
    /// Ping: samples since the click went out (None: not waiting); the last result and a count
    ping: Option<usize>,
    detected: f32,
    pings: f32,
}

impl IoUtility {
    pub fn new(_rate: f32) -> IoUtility {
        LIVE.fetch_add(1, Ordering::Relaxed);
        IoUtility { vals: std::array::from_fn(|i| PARAMS[i].default), dry: VecDeque::new(), block: 0, pos: 0, ping: None, detected: -1.0, pings: 0.0 }
    }
    fn latency_samples(&self) -> usize {
        self.vals[LATENCY as usize].clamp(0.0, MAX_LATENCY).round() as usize
    }
}

impl Drop for IoUtility {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Plugin for IoUtility {
    fn params(&self) -> &[Param] {
        PARAMS
    }
    fn get(&self, id: u32) -> f32 {
        self.vals.get(id as usize).copied().unwrap_or(0.0)
    }
    fn set(&mut self, id: u32, v: f32) {
        if id == PING {
            if v >= 0.5 {
                self.ping = Some(0);
            }
            return;
        }
        if let Some(x) = self.vals.get_mut(id as usize) {
            *x = v;
        }
    }
    fn reset(&mut self) {
        self.dry.clear();
        self.ping = None;
    }
}

/// Mid/Side encode (and, the same sum/difference, decode) at unity gain.
fn ms(l: f32, r: f32) -> (f32, f32) {
    ((l + r) * std::f32::consts::FRAC_1_SQRT_2, (l - r) * std::f32::consts::FRAC_1_SQRT_2)
}

impl Effect for IoUtility {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let out_g = db_to_gain(self.vals[OUT_VOL as usize]);
        let in_g = db_to_gain(self.vals[IN_VOL as usize]);
        let wet = (self.vals[DRY_WET as usize] / 100.0).clamp(0.0, 1.0);
        let msf = self.vals[FORMAT as usize] >= 0.5;
        let (out_sel, in_sel) = (self.vals[OUTPUT as usize].round() as usize, self.vals[INPUT as usize].round() as usize);
        let lat = self.latency_samples();
        HW.with(|h| {
            let mut h = h.borrow_mut();
            if h.block != self.block {
                self.block = h.block;
                self.pos = 0;
            }
            let has_hw = h.block > 0;
            for f in 0..left.len() {
                let (l, r) = (left[f], right[f]);
                let at = self.pos + f;
                // out to the hardware (a click instead while pinging)
                let (mut a, mut b) = if msf { ms(l, r) } else { (l, r) };
                if self.ping == Some(0) {
                    (a, b) = (0.5, 0.5);
                } else if self.ping.is_some() {
                    (a, b) = (0.0, 0.0);
                }
                if has_hw && at < h.frames {
                    let (a, b) = (a * out_g, b * out_g);
                    match out_sel {
                        1 => h.send[2 * at] += a,
                        2 => h.send[2 * at + 1] += a,
                        _ => {
                            h.send[2 * at] += a;
                            h.send[2 * at + 1] += b;
                        }
                    }
                }
                // back from the hardware
                let (il, ir) = if has_hw && at < h.frames { (h.input[2 * at], h.input[2 * at + 1]) } else { (0.0, 0.0) };
                let (il, ir) = match in_sel {
                    1 => (il, il),
                    2 => (ir, ir),
                    _ => (il, ir),
                };
                if let Some(n) = self.ping {
                    if n > 0 && (il.abs() > 0.05 || ir.abs() > 0.05) {
                        self.detected = n as f32;
                        self.vals[LATENCY as usize] = (n as f32).min(MAX_LATENCY);
                        self.pings += 1.0;
                        self.ping = None;
                    } else if n >= PING_WAIT {
                        self.detected = -1.0;
                        self.pings += 1.0;
                        self.ping = None;
                    } else {
                        self.ping = Some(n + 1);
                    }
                }
                let (mut rl, mut rr) = (il * in_g, ir * in_g);
                if msf && in_sel == 0 {
                    (rl, rr) = ms(rl, rr);
                }
                // the direct signal, delayed by the latency so it lines up with the return
                self.dry.push_back((l, r));
                let (dl, dr) = if self.dry.len() > lat { self.dry.pop_front().unwrap_or((0.0, 0.0)) } else { (0.0, 0.0) };
                while self.dry.len() > lat {
                    self.dry.pop_front();
                }
                left[f] = dl * (1.0 - wet) + rl * wet;
                right[f] = dr * (1.0 - wet) + rr * wet;
            }
            self.pos += left.len();
        });
    }
    fn latency(&self) -> usize {
        self.latency_samples()
    }
    fn readouts(&self) -> Vec<(&'static str, f32)> {
        vec![("Pinging", if self.ping.is_some() { 1.0 } else { 0.0 }), ("Detected Latency", self.detected), ("Pings", self.pings), ("Latency Offset", self.vals[LATENCY as usize])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One engine block through the insert, with `input` as the device input; returns what the
    /// insert sent out and its output.
    fn block(io: &mut IoUtility, x: &[f32], input: &[f32]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let n = x.len();
        begin_block(Some(input), n);
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        io.process(&mut l, &mut r);
        let mut out = vec![0.0; 2 * n];
        mix_send(&mut out);
        (out, l, r)
    }

    #[test]
    fn sends_out_and_returns_in() {
        let mut io = IoUtility::new(48000.0);
        io.set(OUT_VOL, -6.0206);
        let x = vec![0.5f32; 64];
        let inp: Vec<f32> = (0..128).map(|i| if i % 2 == 0 { 0.25 } else { -0.25 }).collect();
        let (out, l, r) = block(&mut io, &x, &inp);
        assert!((out[0] - 0.25).abs() < 1e-3 && (out[1] - 0.25).abs() < 1e-3);
        assert!((l[10] - 0.25).abs() < 1e-6 && (r[10] + 0.25).abs() < 1e-6);
        // Output 2 only, Input 1 only
        io.set(OUTPUT, 2.0);
        io.set(INPUT, 1.0);
        let (out, l, r) = block(&mut io, &x, &inp);
        assert_eq!(out[0], 0.0);
        assert!(out[1] > 0.2);
        assert!((l[3] - 0.25).abs() < 1e-6 && (r[3] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn dry_wet_and_latency_line_up() {
        let mut io = IoUtility::new(48000.0);
        io.set(DRY_WET, 0.0);
        io.set(LATENCY, 10.0);
        assert_eq!(io.latency(), 10);
        let mut x = vec![0.0f32; 64];
        x[0] = 1.0;
        let (_, l, _) = block(&mut io, &x, &[0.0; 128]);
        assert_eq!(l[10], 1.0);
        assert_eq!(l[0], 0.0);
    }

    #[test]
    fn ping_measures_the_round_trip() {
        let mut io = IoUtility::new(48000.0);
        io.set(PING, 1.0);
        // a loop of 37 samples: the click sent at 0 comes back at 37
        let x = vec![0.0f32; 128];
        let mut inp = vec![0.0f32; 256];
        inp[2 * 37] = 0.5;
        let (out, ..) = block(&mut io, &x, &inp);
        assert!(out[0] > 0.4 && out[2].abs() < 1e-6);
        assert_eq!(io.get(LATENCY), 37.0);
        assert_eq!(io.latency(), 37);
        assert!(io.readouts().iter().any(|r| r.0 == "Pings" && r.1 == 1.0));
    }

    #[test]
    fn mid_side_round_trip() {
        let mut io = IoUtility::new(48000.0);
        io.set(FORMAT, 1.0);
        let (mut l, mut r) = (vec![0.6f32; 8], vec![0.2f32; 8]);
        begin_block(Some(&[0.0; 16]), 8);
        io.process(&mut l, &mut r);
        let mut out = vec![0.0; 16];
        mix_send(&mut out);
        // sent as Mid/Side; a loop-back of that decodes to Left/Right again
        let (m, s) = (out[0], out[1]);
        let (dl, dr) = ms(m, s);
        assert!((dl - 0.6).abs() < 1e-5 && (dr - 0.2).abs() < 1e-5);
    }
}
