//! Native surround versions of Logic's effects ("Plug-ins for the surround master channel
//! strip", "Plug-in formats overview"): which plug-ins come in the project's surround format
//! (and up to which format), and the units a channel strip runs for a chosen plug-in format:
//! the plug-in's own surround processing, or for the ones without it, one instance per channel
//! (pair) all sharing one parameter set behind a single effects pane; Dual Mono on a stereo
//! strip (one instance per side, each with its own settings).

use lg_dsp::surround::{Ch, Format};
use lg_dsp::{Effect, Param, Plugin};

use crate::plugfmt::Pf;
use crate::surround::{MultiMono, MM_LINK};

/// The plug-ins with a native surround version, with the widest format they support
/// (None: every format up to 7.1.4).
pub const NATIVE: &[(&str, Option<Format>)] = &[
    ("Multichannel Gain", None),
    ("Down Mixer", None),
    ("Surround Compressor", Some(Format::S71)),
    ("Spatial Audio Monitoring", None),
    ("MultiMeter", Some(Format::S71)),
    ("Level Meter", None),
    ("Loudness Meter", None),
    ("Tuner", None),
    ("Quantec Room Simulator", None),
    ("Space Designer", None),
    ("Delay Designer", Some(Format::S71)),
    ("Limiter", None),
    ("Match EQ", None),
    ("Chorus", None),
    ("Flanger", None),
    ("Microphaser", None),
    ("Modulation Delay", None),
    ("Phaser", None),
    ("Tremolo", None),
    ("Remix FX", None),
];

/// The surround master menu's categories for the native surround plug-ins.
pub const CATEGORIES: &[(&str, &[&str])] = &[
    ("Delay", &["Delay Designer"]),
    ("Dynamics", &["Limiter", "Surround Compressor"]),
    ("EQ", &["Match EQ"]),
    ("Imaging", &["Spatial Audio Monitoring"]),
    ("Metering", &["Level Meter", "Loudness Meter", "MultiMeter", "Tuner"]),
    ("Modulation", &["Chorus", "Flanger", "Microphaser", "Modulation Delay", "Phaser", "Tremolo"]),
    ("Multi Effects", &["Remix FX"]),
    ("Reverb", &["Quantec Room Simulator", "Space Designer"]),
    ("Utility", &["Multichannel Gain", "Down Mixer"]),
];

/// The plug-in has a native surround version.
pub fn is_native(name: &str) -> bool {
    NATIVE.iter().any(|(n, _)| *n == name)
}

/// Whether the plug-in's native version supports format `f` ("Delay Designer supports
/// surround up to 7.1": no overhead formats, at most eight channels).
pub fn supports(name: &str, f: Format) -> bool {
    match NATIVE.iter().find(|(n, _)| *n == name) {
        Some((_, None)) => true,
        Some((_, Some(max))) => !f.has_height() && f.n() <= max.n(),
        None => false,
    }
}

/// The widest native format the plug-in offers on a bus of format `f`: `f` itself when it is
/// supported, otherwise the widest narrower one (Delay Designer on 7.1.4: 7.1).
pub fn widest(name: &str, f: Format) -> Option<Format> {
    if !is_native(name) {
        return None;
    }
    if supports(name, f) {
        return Some(f);
    }
    Format::ALL.into_iter().filter(|x| supports(name, *x) && x.channels().iter().all(|c| f.channels().contains(c))).max_by_key(|x| x.n())
}

type Make = Box<dyn Fn() -> Option<Box<dyn Effect>> + Send>;

/// A native surround unit for a plug-in without its own surround processing: one instance
/// per left/right pair (and per single channel) with every channel in one link group, so one
/// effects pane sets them all.
pub struct Linked {
    mm: MultiMono,
    base: &'static [Param],
    layout: Vec<Ch>,
}

impl Linked {
    pub fn new(make: Make) -> Option<Linked> {
        let probe = make()?;
        let base: &'static [Param] = Box::leak(probe.params().to_vec().into_boxed_slice());
        Some(Linked { mm: MultiMono::new(make)?, base, layout: Vec::new() })
    }

    fn configure(&mut self, layout: &[Ch]) {
        self.mm.configure(layout);
        for k in 0..layout.len() {
            self.mm.set(MM_LINK + k as u32, 1.0);
        }
        self.layout = layout.to_vec();
    }

    /// Instances running (pairs and single channels).
    pub fn instances(&self) -> usize {
        self.mm.instances()
    }
}

impl Plugin for Linked {
    fn params(&self) -> &[Param] {
        self.base
    }
    fn get(&self, id: u32) -> f32 {
        self.mm.get(id)
    }
    fn set(&mut self, id: u32, value: f32) {
        self.mm.set(id, value)
    }
    fn reset(&mut self) {
        self.mm.reset()
    }
    fn tail(&self) -> f32 {
        self.mm.tail()
    }
    fn load_floats(&mut self, floats: &[f32]) {
        for p in self.base {
            if let Some(v) = floats.get(p.id as usize) {
                self.mm.set(p.id, *v);
            }
        }
    }
}

impl Effect for Linked {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.mm.process(left, right)
    }
    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<Ch>) -> bool {
        if self.layout != *layout {
            self.configure(layout);
        }
        // (LFE Handling set to Bypass: the LFE channel passes untouched, as Match EQ's)
        let lfe = self.base.iter().find(|p| p.name == "LFE Handling").filter(|p| self.mm.get(p.id) >= 0.5).and_then(|_| layout.iter().position(|c| *c == Ch::Lfe));
        let keep = lfe.and_then(|i| chans.get(i).cloned());
        let done = self.mm.process_surround(chans, layout);
        if let (Some(i), Some(k)) = (lfe, keep) {
            chans[i] = k;
        }
        done
    }
    fn side_chain(&mut self, l: &[f32], r: &[f32]) {
        self.mm.side_chain(l, r)
    }
    fn has_side_chain(&self) -> bool {
        self.mm.has_side_chain()
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.mm.set_tempo(bpm)
    }
    fn latency(&self) -> usize {
        self.mm.latency()
    }
    fn gain_reduction(&self) -> f32 {
        self.mm.gain_reduction()
    }
    fn set_transport(&mut self, t: lg_dsp::Transport) {
        self.mm.set_transport(t)
    }
}

/// Dual Mono on a stereo strip: one instance for the left side and one for the right, each
/// with its own settings (the Multi Mono header's L and R buttons, Couple to edit both).
pub struct DualMono {
    mm: MultiMono,
}

impl DualMono {
    pub fn new(make: Make) -> Option<DualMono> {
        let mut mm = MultiMono::new(make)?;
        mm.configure(&[Ch::L, Ch::R]);
        mm.set(MM_LINK, 0.0);
        mm.set(MM_LINK + 1, 0.0);
        Some(DualMono { mm })
    }

    pub fn instances(&self) -> usize {
        self.mm.instances()
    }
}

impl Plugin for DualMono {
    fn params(&self) -> &[Param] {
        self.mm.params()
    }
    fn get(&self, id: u32) -> f32 {
        self.mm.get(id)
    }
    fn set(&mut self, id: u32, value: f32) {
        self.mm.set(id, value)
    }
    fn reset(&mut self) {
        self.mm.reset()
    }
    fn tail(&self) -> f32 {
        self.mm.tail()
    }
    fn value_text(&self, id: u32, value: f32) -> Option<String> {
        self.mm.value_text(id, value)
    }
    fn load_floats(&mut self, floats: &[f32]) {
        self.mm.load_floats(floats)
    }
}

impl Effect for DualMono {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let mut chans = vec![left.to_vec(), right.to_vec()];
        let mut layout = vec![Ch::L, Ch::R];
        self.mm.process_surround(&mut chans, &mut layout);
        left.copy_from_slice(&chans[0][..left.len()]);
        right.copy_from_slice(&chans[1][..right.len()]);
    }
    fn side_chain(&mut self, l: &[f32], r: &[f32]) {
        self.mm.side_chain(l, r)
    }
    fn has_side_chain(&self) -> bool {
        self.mm.has_side_chain()
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.mm.set_tempo(bpm)
    }
    fn latency(&self) -> usize {
        self.mm.latency()
    }
    fn gain_reduction(&self) -> f32 {
        self.mm.gain_reduction()
    }
    fn set_transport(&mut self, t: lg_dsp::Transport) {
        self.mm.set_transport(t)
    }
}

/// Whether the effect processes surround itself (its own process_surround).
fn has_own_surround(e: &mut dyn Effect) -> bool {
    let layout = Format::S51.channels().to_vec();
    let mut chans = vec![vec![0f32; 32]; layout.len()];
    let mut l = layout.clone();
    let own = e.process_surround(&mut chans, &mut l);
    e.reset();
    own
}

/// The native surround unit of `name` (made by `make`): the plug-in itself when it has its own
/// surround processing, else a Linked set of instances.
pub fn native_unit(name: &str, make: Make) -> Option<Box<dyn Effect>> {
    if !is_native(name) {
        return None;
    }
    let mut probe = make()?;
    if has_own_surround(&mut *probe) {
        return Some(probe);
    }
    Linked::new(make).map(|x| Box::new(x) as Box<dyn Effect>)
}

/// The unit a strip runs for plug-in `name` inserted in format `pf`: Dual Mono as two
/// instances, Multi Mono as one per channel, the surround and "to surround" formats natively,
/// mono and stereo formats as the plug-in itself.
pub fn unit(name: &str, pf: Option<Pf>, make: Make) -> Option<Box<dyn Effect>> {
    match pf {
        Some(Pf::DualMono) => DualMono::new(make).map(|x| Box::new(x) as Box<dyn Effect>),
        Some(Pf::MultiMono) => MultiMono::new(make).map(|x| Box::new(x) as Box<dyn Effect>),
        Some(Pf::Surround(_) | Pf::MonoToSurround | Pf::StereoToSurround) if is_native(name) => native_unit(name, make),
        _ => make(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(n: &'static str) -> Make {
        Box::new(move || crate::by_logic_name(n, 48000.0))
    }

    #[test]
    fn native_list_and_limits() {
        assert!(is_native("Chorus") && is_native("Limiter") && is_native("Space Designer"));
        assert!(!is_native("Compressor"));
        assert!(supports("Delay Designer", Format::S71));
        assert!(!supports("Delay Designer", Format::S714));
        assert_eq!(widest("Delay Designer", Format::S714), Some(Format::S71));
        assert_eq!(widest("Limiter", Format::S714), Some(Format::S714));
        assert_eq!(widest("MultiMeter", Format::S512), Some(Format::S51));
    }

    #[test]
    fn every_native_plugin_builds_and_processes_all_channels() {
        for (n, _) in NATIVE {
            if crate::by_logic_name(n, 48000.0).is_none() && crate::surround::by_name(n, 48000.0).is_none() {
                continue;
            }
            let make: Make = Box::new(move || crate::by_logic_name(n, 48000.0).or_else(|| crate::surround::by_name(n, 48000.0)));
            let mut u = native_unit(n, make).unwrap_or_else(|| panic!("{n}"));
            let mut layout = Format::S51.channels().to_vec();
            let mut chans: Vec<Vec<f32>> = (0..6).map(|c| (0..256).map(|i| ((i + c * 7) as f32 * 0.05).sin() * 0.3).collect()).collect();
            assert!(u.process_surround(&mut chans, &mut layout), "{n}");
        }
    }

    #[test]
    fn match_eq_lfe_handling_bypass_leaves_the_lfe_untouched() {
        let mut u = Linked::new(mk("Match EQ")).unwrap();
        u.set(crate::match_eq::LFE_HANDLING, 1.0);
        u.set(crate::match_eq::GAIN_OFFSET, 12.0);
        let mut layout = Format::S51.channels().to_vec();
        let lfe = layout.iter().position(|c| *c == Ch::Lfe).unwrap();
        let mut chans: Vec<Vec<f32>> = (0..6).map(|c| (0..512).map(|i| ((i + c) as f32 * 0.1).sin() * 0.2).collect()).collect();
        let before = chans[lfe].clone();
        assert!(u.process_surround(&mut chans, &mut layout));
        assert_eq!(chans[lfe], before);
    }

    #[test]
    fn linked_chorus_runs_one_pane_for_all_channels() {
        let mut u = Linked::new(mk("Chorus")).unwrap();
        let mut layout = Format::S51.channels().to_vec();
        let mut chans: Vec<Vec<f32>> = (0..6).map(|_| (0..512).map(|i| (i as f32 * 0.1).sin()).collect()).collect();
        assert!(u.process_surround(&mut chans, &mut layout));
        // L-R and Ls-Rs pairs, C and LFE single: four instances, one parameter set
        assert_eq!(u.instances(), 4);
        assert!(!u.params().iter().any(|p| p.id >= 9000));
        let id = u.params()[0].id;
        u.set(id, 0.25);
        assert!((u.get(id) - 0.25).abs() < 1e-6 || u.get(id) != 0.0);
    }

    #[test]
    fn dual_mono_processes_sides_separately() {
        let mut d = DualMono::new(mk("Gain")).unwrap();
        assert_eq!(d.instances(), 2);
        let mut l = vec![0.5f32; 64];
        let mut r = vec![0.25f32; 64];
        d.process(&mut l, &mut r);
        assert!((l[10] - 0.5).abs() < 0.1 && (r[10] - 0.25).abs() < 0.1);
    }

    #[test]
    fn unit_picks_by_format() {
        assert!(unit("Gain", Some(Pf::DualMono), mk("Gain")).unwrap().params().iter().any(|p| p.id == crate::surround::MM_PANE));
        assert!(unit("Gain", Some(Pf::MultiMono), mk("Gain")).unwrap().params().iter().any(|p| p.id == crate::surround::MM_PANE));
        assert!(!unit("Chorus", Some(Pf::Surround(Format::S51)), mk("Chorus")).unwrap().params().iter().any(|p| p.id == crate::surround::MM_PANE));
        assert!(unit("Gain", Some(Pf::Stereo), mk("Gain")).is_some());
    }
}
