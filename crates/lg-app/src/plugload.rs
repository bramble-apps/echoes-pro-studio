//! Plug-ins built outside the engine lock: while the app holds the engine (audiotrace.rs's
//! `Held`), `program_changes` only notes the instruments, insert chains and SoundFont
//! synthesizers it needs (the strips keep what they had meanwhile); when the app lets go, they
//! are built on the app's thread with the engine free (the audio thread renders on), then put
//! in with a short lock, and what they replace is dropped after it. Building a project's
//! plug-ins (Alchemy's tables, the Sampler's zones, a reverb's buffers) took the audio thread's
//! engine for up to 0.75 s: an underrun on opening a project, a dropout on changing an
//! instrument while playing. Engines nobody shares (offline renders, checks) build at once.

use super::*;

/// One plug-in or chain a strip needs.
pub(crate) enum Want {
    Instrument { track: usize, name: String, floats: Vec<f32>, state: Option<(lg_synth::logic_state::Kind, Arc<Vec<u8>>)> },
    Inserts { strip: FxStrip, list: Vec<(String, Vec<f32>)> },
    Synth { track: usize },
}

/// What `build` made of a Want.
pub(crate) enum Built {
    Instrument { track: usize, name: String, ins: Option<Box<dyn lg_dsp::Instrument>> },
    Inserts { strip: FxStrip, names: Vec<String>, fx: Vec<Box<dyn lg_dsp::Effect>>, at: Vec<usize> },
    Synth { track: usize, synth: Option<rustysynth::Synthesizer> },
}

#[derive(Default)]
pub(crate) struct Loads {
    /// Set while the app holds the engine: builds are noted, not made.
    pub(crate) defer: bool,
    pub(crate) wanted: Vec<Want>,
}

impl Loads {
    fn has_instrument(&self, track: usize, name: &str) -> bool {
        self.wanted.iter().any(|w| matches!(w, Want::Instrument { track: t, name: n, .. } if *t == track && n == name))
    }
    fn has_inserts(&self, strip: FxStrip, list: &[(String, Vec<f32>)]) -> bool {
        self.wanted.iter().any(|w| matches!(w, Want::Inserts { strip: s, list: l } if *s == strip && l.as_slice() == list))
    }
}

/// What the engine needs for the deferred builds (taken while it's still held).
pub(crate) struct Job {
    wanted: Vec<Want>,
    tempo: f64,
    sf: Option<Arc<rustysynth::SoundFont>>,
}

impl Engine {
    /// Defers this engine's plug-in builds (the app holding it) or builds at once again.
    pub(crate) fn defer_loads(&mut self, on: bool) {
        self.loads.defer = on;
    }

    /// The builds noted while deferring (None: none).
    pub(crate) fn take_loads(&mut self) -> Option<Job> {
        self.loads.defer = false;
        if self.loads.wanted.is_empty() {
            return None;
        }
        Some(Job { wanted: std::mem::take(&mut self.loads.wanted), tempo: self.tempo, sf: self.sf.clone() })
    }

    /// A track's instrument is to be built (`build_units`): now, or noted.
    pub(crate) fn want_instrument(&mut self, i: usize) {
        let Some(t) = self.tracks.get(i) else { return };
        let Some(name) = t.instrument.clone() else {
            // (no instrument: nothing to build)
            let u = &mut self.units[i];
            u.instrument = None;
            u.built_for = None;
            return;
        };
        if self.loads.defer {
            if !self.loads.has_instrument(i, &name) {
                self.loads.wanted.push(Want::Instrument { track: i, name, floats: t.instrument_floats.clone(), state: t.instrument_state.clone() });
            }
            return;
        }
        let ins = build_instrument(&name, &t.instrument_floats, t.instrument_state.as_ref());
        self.put_instrument(i, name, ins);
    }

    /// A strip's insert chain is to be built: now, or noted.
    pub(crate) fn want_inserts(&mut self, strip: FxStrip, list: &[(String, Vec<f32>)]) {
        if list.is_empty() || !self.loads.defer {
            let (fx, at) = build_inserts(list, self.tempo);
            let names = list.iter().map(|x| x.0.clone()).collect();
            drop(self.put_inserts(strip, names, fx, at));
            return;
        }
        if !self.loads.has_inserts(strip, list) {
            self.loads.wanted.push(Want::Inserts { strip, list: list.to_vec() });
        }
    }

    /// A SoundFont synthesizer for track `i`: now, or noted (false: noted, none yet).
    pub(crate) fn want_synth(&mut self, i: usize, sf: &Arc<rustysynth::SoundFont>) -> bool {
        if self.loads.defer {
            if !self.loads.wanted.iter().any(|w| matches!(w, Want::Synth { track } if *track == i)) {
                self.loads.wanted.push(Want::Synth { track: i });
            }
            return false;
        }
        self.synths[i] = new_synth(sf);
        true
    }

    fn put_instrument(&mut self, i: usize, name: String, ins: Option<Box<dyn lg_dsp::Instrument>>) -> Option<Box<dyn lg_dsp::Instrument>> {
        let z = self.ext.mpe.zones(i);
        let tempo = self.tempo;
        let u = self.units.get_mut(i)?;
        let mut ins = ins;
        if let Some(x) = ins.as_mut() {
            x.set_tempo(tempo);
            // (the MPE zones the track's input set up)
            if z.any() {
                x.mpe_zones(z);
            }
        }
        u.built_for = Some(name);
        std::mem::replace(&mut u.instrument, ins)
    }

    fn put_inserts(&mut self, strip: FxStrip, names: Vec<String>, fx: Vec<Box<dyn lg_dsp::Effect>>, at: Vec<usize>) -> Vec<Box<dyn lg_dsp::Effect>> {
        let u = match strip {
            FxStrip::Track(i) => self.units.get_mut(i),
            FxStrip::Aux(a) => self.aux_units.get_mut(a),
            FxStrip::Master => Some(&mut self.master_units),
        };
        let Some(u) = u else { return fx };
        u.insert_index = at;
        u.inserts_for = names;
        std::mem::replace(&mut u.inserts, fx)
    }

    /// The insert list a strip wants now.
    fn strip_list(&self, strip: FxStrip) -> Option<&[(String, Vec<f32>)]> {
        match strip {
            FxStrip::Track(i) => self.tracks.get(i).map(|t| t.inserts.as_slice()),
            FxStrip::Aux(a) => self.auxes.get(a).map(|x| x.inserts.as_slice()),
            FxStrip::Master => Some(self.master_inserts.as_slice()),
        }
    }

    fn strip_built_for(&self, strip: FxStrip) -> Option<&[String]> {
        match strip {
            FxStrip::Track(i) => self.units.get(i),
            FxStrip::Aux(a) => self.aux_units.get(a),
            FxStrip::Master => Some(&self.master_units),
        }
        .map(|u| u.inserts_for.as_slice())
    }

    /// Puts in what `build` made, where the strip still wants it; returns what it replaced (and
    /// anything no longer wanted), to drop once the engine is let go.
    pub(crate) fn install(&mut self, built: Vec<Built>) -> Vec<Box<dyn std::any::Any>> {
        let mut old: Vec<Box<dyn std::any::Any>> = Vec::new();
        for b in built {
            match b {
                Built::Instrument { track, name, ins } => {
                    let wanted = self.tracks.get(track).is_some_and(|t| t.instrument.as_deref() == Some(name.as_str())) && self.units.get(track).is_some_and(|u| u.built_for.as_deref() != Some(name.as_str()));
                    if wanted {
                        if let Some(x) = self.put_instrument(track, name, ins) {
                            old.push(Box::new(x));
                        }
                    } else if let Some(x) = ins {
                        old.push(Box::new(x));
                    }
                }
                Built::Inserts { strip, names, fx, at } => {
                    let now: Option<Vec<String>> = self.strip_list(strip).map(|l| l.iter().map(|x| x.0.clone()).collect());
                    if now.as_ref() == Some(&names) && self.strip_built_for(strip) != Some(names.as_slice()) {
                        old.push(Box::new(self.put_inserts(strip, names, fx, at)));
                    } else {
                        old.push(Box::new(fx));
                    }
                }
                Built::Synth { track, synth } => {
                    if self.sf.is_some() && self.synths.get(track).is_some_and(|s| s.is_none()) {
                        self.synths[track] = synth;
                        if let (Some(s), Some(t)) = (self.synths[track].as_mut(), self.tracks.get(track)) {
                            s.process_midi_message(t.channel as i32, 0xC0, t.program as i32, 0);
                            let z = self.ext.mpe.zones(track);
                            if z.any() {
                                crate::mpe::soundfont_zones(s, t.program, z);
                            }
                        }
                    } else if let Some(s) = synth {
                        old.push(Box::new(s));
                    }
                }
            }
        }
        self.wake_all();
        old
    }
}

fn build_instrument(name: &str, floats: &[f32], state: Option<&(lg_synth::logic_state::Kind, Arc<Vec<u8>>)>) -> Option<Box<dyn lg_dsp::Instrument>> {
    crate::units::instrument_loaded(name, floats, state, crate::audio::rate() as f32)
}

fn new_synth(sf: &Arc<rustysynth::SoundFont>) -> Option<rustysynth::Synthesizer> {
    rustysynth::Synthesizer::new(sf, &rustysynth::SynthesizerSettings::new(crate::audio::rate() as i32)).ok()
}

/// Builds a job's plug-ins (no engine held).
pub(crate) fn build(job: Job) -> Vec<Built> {
    job.wanted
        .into_iter()
        .map(|w| match w {
            Want::Instrument { track, name, floats, state } => {
                let ins = build_instrument(&name, &floats, state.as_ref());
                Built::Instrument { track, name, ins }
            }
            Want::Inserts { strip, list } => {
                let (fx, at) = build_inserts(&list, job.tempo);
                Built::Inserts { strip, names: list.iter().map(|x| x.0.clone()).collect(), fx, at }
            }
            Want::Synth { track } => Built::Synth { track, synth: job.sf.as_ref().and_then(new_synth) },
        })
        .collect()
}

/// After the app let go of the engine: builds what it noted, puts it in with a short lock
/// (returned: how long that lock was held).
pub(crate) fn finish(m: &std::sync::Mutex<Engine>, job: Job) -> std::time::Duration {
    let built = build(job);
    let (old, held) = {
        let mut e = m.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = std::time::Instant::now();
        // (changes the install itself needs, e.g. a SoundFont swapped meanwhile, build at once)
        e.defer_loads(false);
        (e.install(built), t0.elapsed())
    };
    drop(old);
    held
}
