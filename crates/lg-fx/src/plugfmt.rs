//! Plug-in formats (Logic's "Plug-in formats overview" and "Surround effects"): which input and
//! output channel layouts a plug-in can be inserted as on a channel strip, the default, the
//! names the plug-in menu's format submenu shows ("Stereo to 5.1"), what the strip's format
//! becomes after the insert, and the automatic down- and up-mix (a quadraphonic plug-in on a
//! 5.1 bus).

use lg_dsp::surround::{downmix_matrix, Ch, Format};
use lg_dsp::{Effect, Param, Plugin};

/// The channel format of a strip at an insert point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strip {
    Mono,
    Stereo,
    Surround(Format),
}

/// A plug-in format.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pf {
    Mono,
    Stereo,
    /// Mono in, stereo out: the strip is stereo from here on.
    MonoToStereo,
    /// Mono in, the project's surround format out.
    MonoToSurround,
    /// Stereo in, the project's surround format out.
    StereoToSurround,
    /// A native surround version in this format.
    Surround(Format),
    /// Two instances, one per side of a stereo strip.
    DualMono,
    /// One instance per channel (or linked pair) of a surround strip.
    MultiMono,
}

/// What decides the formats a plug-in comes in.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    /// The strip's format at the insert point.
    pub strip: Strip,
    /// The project's surround format (None: not a surround project).
    pub project: Option<Format>,
    /// The strip's output already goes to a surround bus or output.
    pub to_surround: bool,
    /// A software instrument (its slot), not an effect.
    pub instrument: bool,
    /// The plug-in has native surround versions.
    pub native: bool,
    /// Option-click on the slot: every format, not only those matching the strip.
    pub alt: bool,
}

/// Every format of the project's surround format and narrower ones, the project's first.
fn surrounds(project: Format) -> Vec<Format> {
    let mut v = vec![project];
    v.extend(Format::ALL.into_iter().filter(|f| *f != project && f.n() < project.n()));
    v
}

/// The formats the plug-in menu's submenu lists, in order: the first is what choosing the
/// plug-in without opening the submenu inserts (the default).
pub fn available(c: &Ctx) -> Vec<Pf> {
    let mut v = Vec::new();
    if c.instrument {
        // instruments: stereo by default, mono and the project's surround format too
        v.push(Pf::Stereo);
        v.push(Pf::Mono);
        if let Some(p) = c.project {
            v.push(Pf::Surround(p));
        }
        return v;
    }
    match c.strip {
        Strip::Mono => {
            v.extend([Pf::Mono, Pf::MonoToStereo]);
            if c.to_surround && c.project.is_some() {
                v.push(Pf::MonoToSurround);
            }
        }
        Strip::Stereo => {
            v.extend([Pf::Stereo, Pf::DualMono]);
            if c.to_surround && c.project.is_some() {
                v.push(Pf::StereoToSurround);
            }
        }
        Strip::Surround(f) => {
            if c.native {
                v.push(Pf::Surround(f));
            }
            v.push(Pf::MultiMono);
        }
    }
    // Option-click: everything, but only once the strip's output goes to a surround bus or
    // output (or the strip is surround already)
    if c.alt && (c.to_surround || matches!(c.strip, Strip::Surround(_))) {
        if let Some(p) = c.project {
            let mut all = Vec::new();
            for x in [Pf::Mono, Pf::MonoToStereo, Pf::Stereo, Pf::DualMono, Pf::MonoToSurround, Pf::StereoToSurround] {
                if !v.contains(&x) {
                    all.push(x);
                }
            }
            if c.native {
                for f in surrounds(p) {
                    if !v.contains(&Pf::Surround(f)) {
                        all.push(Pf::Surround(f));
                    }
                }
            }
            if !v.contains(&Pf::MultiMono) {
                all.push(Pf::MultiMono);
            }
            v.extend(all);
        }
    }
    v
}

/// The format the plug-in is inserted as when its name is chosen without the submenu.
pub fn default_format(c: &Ctx) -> Pf {
    available(&Ctx { alt: false, ..*c }).first().copied().unwrap_or(Pf::Stereo)
}

/// The submenu text ("Stereo to 5.1", "Mono -> Stereo", "5.1", "Multi Mono").
pub fn name(f: Pf, project: Option<Format>) -> String {
    let p = project.map_or("Surround", |p| p.short());
    match f {
        Pf::Mono => "Mono".into(),
        Pf::Stereo => "Stereo".into(),
        Pf::MonoToStereo => "Mono -> Stereo".into(),
        Pf::MonoToSurround => format!("Mono to {p}"),
        Pf::StereoToSurround => format!("Stereo to {p}"),
        Pf::Surround(s) => s.short().into(),
        Pf::DualMono => "Dual Mono".into(),
        Pf::MultiMono => "Multi Mono".into(),
    }
}

/// The strip's format after a plug-in of this format: Mono -> Stereo and the "to Surround"
/// formats change it from there on; others leave it.
pub fn strip_after(strip: Strip, f: Pf, project: Option<Format>) -> Strip {
    match f {
        Pf::MonoToStereo => Strip::Stereo,
        Pf::MonoToSurround | Pf::StereoToSurround => project.map_or(strip, Strip::Surround),
        _ => strip,
    }
}

/// The format a plug-in's insert is stored with (0: the default for the strip).
pub fn encode(f: Pf) -> u32 {
    match f {
        Pf::MultiMono => 1,
        Pf::Mono => 10,
        Pf::Stereo => 11,
        Pf::MonoToStereo => 12,
        Pf::MonoToSurround => 13,
        Pf::StereoToSurround => 14,
        Pf::DualMono => 15,
        Pf::Surround(s) => 100 + Format::ALL.iter().position(|x| *x == s).unwrap_or(0) as u32,
    }
}

pub fn decode(code: u32) -> Option<Pf> {
    Some(match code {
        1 => Pf::MultiMono,
        10 => Pf::Mono,
        11 => Pf::Stereo,
        12 => Pf::MonoToStereo,
        13 => Pf::MonoToSurround,
        14 => Pf::StereoToSurround,
        15 => Pf::DualMono,
        c if c >= 100 => Pf::Surround(*Format::ALL.get((c - 100) as usize)?),
        _ => return None,
    })
}

/// The layout a surround plug-in of this format works on.
pub fn layout_of(f: Pf, bus: &[Ch]) -> Vec<Ch> {
    match f {
        Pf::Surround(s) => s.channels().to_vec(),
        _ => bus.to_vec(),
    }
}

/// A plug-in whose format is narrower than the bus it sits on: the bus is folded down to the
/// plug-in's format, processed, and what the plug-in changed is added back on the bus
/// (a quadraphonic plug-in on a 5.1 bus: automatic downmix to Quad and upmix back to 5.1;
/// the channels it doesn't have, C and LFE, pass through).
pub struct FormatAdapter {
    inner: Box<dyn Effect>,
    plug: Vec<Ch>,
}

impl FormatAdapter {
    pub fn new(inner: Box<dyn Effect>, plug: Vec<Ch>) -> FormatAdapter {
        FormatAdapter { inner, plug }
    }

    pub fn plug_layout(&self) -> &[Ch] {
        &self.plug
    }
}

impl Plugin for FormatAdapter {
    fn params(&self) -> &[Param] {
        self.inner.params()
    }
    fn get(&self, id: u32) -> f32 {
        self.inner.get(id)
    }
    fn set(&mut self, id: u32, value: f32) {
        self.inner.set(id, value)
    }
    fn reset(&mut self) {
        self.inner.reset()
    }
    fn tail(&self) -> f32 {
        self.inner.tail()
    }
    fn value_text(&self, id: u32, value: f32) -> Option<String> {
        self.inner.value_text(id, value)
    }
    fn load_floats(&mut self, floats: &[f32]) {
        self.inner.load_floats(floats)
    }
}

impl Effect for FormatAdapter {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.inner.process(left, right)
    }
    fn side_chain(&mut self, l: &[f32], r: &[f32]) {
        self.inner.side_chain(l, r)
    }
    fn has_side_chain(&self) -> bool {
        self.inner.has_side_chain()
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.inner.set_tempo(bpm)
    }
    fn latency(&self) -> usize {
        self.inner.latency()
    }
    fn gain_reduction(&self) -> f32 {
        self.inner.gain_reduction()
    }
    fn set_transport(&mut self, t: lg_dsp::Transport) {
        self.inner.set_transport(t)
    }
    fn readouts(&self) -> Vec<(&'static str, f32)> {
        self.inner.readouts()
    }
    fn curve(&self, name: &str) -> Vec<f32> {
        self.inner.curve(name)
    }

    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<Ch>) -> bool {
        if *layout == self.plug {
            return self.inner.process_surround(chans, layout);
        }
        let n = chans.first().map_or(0, |c| c.len());
        let from_fmt = Format::of_channels(layout).unwrap_or_default();
        let m = downmix_matrix(layout, &self.plug, from_fmt, 1.0, 1.0, 0.0);
        // the plug-in's channels the bus has go in as they are; the ones it lacks are folded
        // from the bus channels the plug-in doesn't have
        let mut down: Vec<Vec<f32>> = Vec::with_capacity(self.plug.len());
        for (d, c) in self.plug.iter().enumerate() {
            if let Some(k) = layout.iter().position(|x| x == c) {
                down.push(chans[k].clone());
                continue;
            }
            let mut o = vec![0f32; n];
            for (s, g) in m[d].iter().enumerate() {
                if *g != 0.0 && !self.plug.contains(&layout[s]) {
                    for (x, y) in o.iter_mut().zip(&chans[s]) {
                        *x += g * y;
                    }
                }
            }
            down.push(o);
        }
        let before = down.clone();
        let mut pl = self.plug.clone();
        if !self.inner.process_surround(&mut down, &mut pl) {
            return false;
        }
        // upmix: what the plug-in changed goes back to the bus; the channels it doesn't have
        // (C and LFE for a Quad plug-in on 5.1) pass through
        for (d, c) in self.plug.iter().enumerate() {
            let delta: Vec<f32> = (0..n).map(|i| down[d][i] - before[d][i]).collect();
            if let Some(k) = layout.iter().position(|x| x == c) {
                for i in 0..n {
                    chans[k][i] += delta[i];
                }
            } else {
                for (s, g) in m[d].iter().enumerate() {
                    if *g != 0.0 && !self.plug.contains(&layout[s]) {
                        for i in 0..n {
                            chans[s][i] += g * delta[i];
                        }
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(strip: Strip) -> Ctx {
        Ctx { strip, project: Some(Format::S51), to_surround: true, instrument: false, native: false, alt: false }
    }

    #[test]
    fn formats_follow_strip_project_and_capability() {
        let a = |c: Ctx| available(&c).iter().map(|f| name(*f, c.project)).collect::<Vec<_>>();
        assert_eq!(a(ctx(Strip::Mono)), vec!["Mono", "Mono -> Stereo", "Mono to 5.1"]);
        assert_eq!(a(ctx(Strip::Stereo)), vec!["Stereo", "Dual Mono", "Stereo to 5.1"]);
        assert_eq!(a(Ctx { project: Some(Format::S71), ..ctx(Strip::Stereo) })[2], "Stereo to 7.1");
        // a stereo strip not routed to surround offers no surround formats
        assert_eq!(a(Ctx { to_surround: false, ..ctx(Strip::Stereo) }), vec!["Stereo", "Dual Mono"]);
        // a surround strip: native versions first, else Multi Mono only
        assert_eq!(a(Ctx { native: true, ..ctx(Strip::Surround(Format::S51)) }), vec!["5.1", "Multi Mono"]);
        assert_eq!(a(ctx(Strip::Surround(Format::S51))), vec!["Multi Mono"]);
    }

    #[test]
    fn first_format_is_the_default_and_instruments_default_to_stereo() {
        let c = ctx(Strip::Mono);
        assert_eq!(default_format(&c), Pf::Mono);
        assert_eq!(default_format(&Ctx { alt: true, ..c }), Pf::Mono);
        let i = Ctx { instrument: true, ..ctx(Strip::Stereo) };
        assert_eq!(available(&i), vec![Pf::Stereo, Pf::Mono, Pf::Surround(Format::S51)]);
        assert_eq!(default_format(&i), Pf::Stereo);
    }

    #[test]
    fn pedalboard_comes_as_mono_mono_to_stereo_or_stereo() {
        assert_eq!(&available(&ctx(Strip::Mono))[..2], &[Pf::Mono, Pf::MonoToStereo]);
        assert_eq!(available(&ctx(Strip::Stereo))[0], Pf::Stereo);
        // the mono-to-stereo instance exists on the board itself
        let mut b = crate::pedalboard::Board::new(48000.0);
        b.set(crate::pedalboard::MONO_IN, 1.0);
        assert_eq!(lg_dsp::Plugin::get(&b, crate::pedalboard::MONO_IN), 1.0);
    }

    #[test]
    fn option_click_lists_all_formats_only_for_surround_routed_strips() {
        let c = Ctx { alt: true, native: true, ..ctx(Strip::Stereo) };
        let all = available(&c);
        for f in [Pf::Mono, Pf::MonoToStereo, Pf::MonoToSurround, Pf::StereoToSurround, Pf::Surround(Format::S51), Pf::Surround(Format::Quad), Pf::MultiMono] {
            assert!(all.contains(&f), "{f:?}");
        }
        assert_eq!(all[0], Pf::Stereo);
        let plain = Ctx { to_surround: false, ..c };
        assert_eq!(available(&plain), vec![Pf::Stereo, Pf::DualMono]);
    }

    #[test]
    fn strip_format_changes_from_the_insert_on() {
        let p = Some(Format::S71);
        assert_eq!(strip_after(Strip::Mono, Pf::MonoToStereo, p), Strip::Stereo);
        assert_eq!(strip_after(Strip::Mono, Pf::MonoToSurround, p), Strip::Surround(Format::S71));
        assert_eq!(strip_after(Strip::Stereo, Pf::StereoToSurround, p), Strip::Surround(Format::S71));
        assert_eq!(strip_after(Strip::Stereo, Pf::DualMono, p), Strip::Stereo);
        for f in [Pf::Mono, Pf::MultiMono, Pf::DualMono, Pf::Surround(Format::Quad), Pf::StereoToSurround] {
            assert_eq!(decode(encode(f)), Some(f));
        }
        assert_eq!(decode(0), None);
    }

    #[test]
    fn quad_plugin_on_a_5_1_bus_is_down_and_upmixed() {
        let g = || crate::by_logic_name("Gain", 48000.0);
        let bus = Format::S51.channels().to_vec();
        let mk = |db: f32| {
            let mut x = vec![vec![0.5f32; 4800]; 6];
            x[1] = vec![0.25; 4800];
            x[5] = vec![0.1; 4800];
            let mut a = FormatAdapter::new(Box::new(crate::surround::MultiMono::new(Box::new(g)).map(|mut m| {
                m.configure(Format::Quad.channels());
                m.set(crate::surround::MM_COUPLE, 1.0);
                m.set(4, db);
                m
            }).unwrap()), Format::Quad.channels().to_vec());
            let mut lay = bus.clone();
            assert!(a.process_surround(&mut x, &mut lay));
            x
        };
        // 0 dB: untouched (identity round trip); C and LFE pass through
        let same = mk(0.0);
        assert!((same[0][4799] - 0.5).abs() < 1e-4 && (same[1][4799] - 0.25).abs() < 1e-4 && (same[5][4799] - 0.1).abs() < 1e-4);
        // -96 dB on the quad: the quad channels go silent, C and LFE stay
        let quiet = mk(-96.0);
        assert!(quiet[0][4799].abs() < 1e-3 && quiet[2][4799].abs() < 1e-3 && quiet[4][4799].abs() < 1e-3, "the quad channels follow the quad plug-in");
        assert!((quiet[1][4799] - 0.25).abs() < 1e-3 && (quiet[5][4799] - 0.1).abs() < 1e-3);
    }
}
