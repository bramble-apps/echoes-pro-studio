//! The engine's strips rendered across the cores (lg_dsp::pool), as Logic spreads its tracks
//! over its audio threads: each track's sound (instrument or SoundFont, audio regions, input
//! format, EQ and insert effects) is made on a worker into the track's own buffer; the render
//! loop then takes it in the routing's order and does the rest (fader, pan, sends, meters,
//! the sums) on the audio thread as before. Auxes whose buses only tracks feed run their
//! effects the same way once the tracks are in.
//!
//! What stays serial, and why: tracks reading a side chain or feeding one through an effect's
//! Side Chain (the order matters), monitored or frozen tracks, Multi Output instruments,
//! instruments sending MIDI (Internal MIDI In), MPE notes on SoundFont tracks (they need the
//! whole engine), hosted third-party plug-ins (their audio-thread expectations), surround
//! projects, and while an I/O Utility is in use (its hardware send is per thread). A block with
//! fewer than three such tracks (two auxes) renders serially: the hand-off isn't worth it.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Off: every block renders serially (the engine check compares the two).
pub static PARALLEL: AtomicBool = AtomicBool::new(true);

const MIN_TRACKS: usize = 3;
const MIN_AUXES: usize = 2;

/// Starts the worker pool (outside the audio callback: opening the output, an offline render).
pub fn start_pool() {
    lg_dsp::pool::start(lg_dsp::pool::default_workers(), Some(raise_priority));
}

/// A worker's scheduling: real-time (one below the device callback's, rtprio.rs) where there
/// are cores to spare (four or more); else left as it is. (A worker that took a job and was then
/// put aside for another program held up the whole block: the callback waits for every job.)
fn raise_priority() {
    if std::thread::available_parallelism().map_or(1, |n| n.get()) < 4 {
        return;
    }
    crate::rtprio::request(crate::rtprio::tid(), crate::rtprio::WORKER);
}

#[derive(Default)]
pub(crate) struct Par {
    /// Per track this block: made by the pool (any sound, audible, gain reduction).
    pub(crate) track: Vec<Option<(bool, bool, f32)>>,
    pub(crate) bufs: Vec<(Vec<f32>, Vec<f32>)>,
    bypass: Vec<Vec<bool>>,
    /// Per aux this block: its effects run by the pool (gain reduction), and its sound.
    pub(crate) aux: Vec<Option<f32>>,
    pub(crate) aux_bufs: Vec<(Vec<f32>, Vec<f32>)>,
    pub(crate) quiet: Quiet,
}

/// What every job of a block reads.
struct Ctx<'a> {
    tracks: &'a [PlayTrack],
    param_auto: &'a [Vec<crate::automation::ParamLane>],
    strips: &'a [crate::mixengine::StripDsp],
    inst_fmt: &'a [u8],
    frames: usize,
    at: lg_dsp::Transport,
    start_tick: f64,
    tps: f64,
    vs: f64,
    playing: bool,
    rolling: bool,
    sa_mode: u8,
    bar_quarters: f64,
}

struct TrackJob<'a> {
    i: usize,
    u: &'a mut Units,
    synth: Option<&'a mut rustysynth::Synthesizer>,
    eq: &'a mut Option<crate::eq::Eq>,
    buf: &'a mut (Vec<f32>, Vec<f32>),
    bypass: &'a [bool],
    audible: bool,
    out: (bool, f32),
}

struct AuxJob<'a> {
    bus: usize,
    u: &'a mut Units,
    bypass: &'a [bool],
    buf: &'a mut (Vec<f32>, Vec<f32>),
    g: f32,
}

/// The jobs of one run, each taken by exactly one thread (by its index).
struct Jobs<T>(*mut T);
unsafe impl<T: std::marker::Send> Sync for Jobs<T> {}

impl<T> Jobs<T> {
    /// SAFETY: each `k` taken by one thread only, while the jobs live.
    #[allow(clippy::mut_from_ref)]
    unsafe fn at(&self, k: usize) -> &mut T {
        unsafe { &mut *self.0.add(k) }
    }
}

fn _strips_move_between_threads() {
    fn send<T: std::marker::Send>() {}
    send::<Units>();
    send::<rustysynth::Synthesizer>();
    send::<crate::eq::Eq>();
}

fn on() -> Option<&'static lg_dsp::pool::Pool> {
    if !PARALLEL.load(Ordering::Relaxed) || lg_fx::io_util::active() {
        return None;
    }
    lg_dsp::pool::get()
}

fn clean(u: &mut Units) -> bool {
    u.instrument.as_mut().is_none_or(|i| !i.sends_midi() && i.hosted().is_none()) && u.inserts.iter_mut().all(|fx| fx.hosted().is_none())
}

/// Hands out a mutable reference per wanted index (the rest None).
fn pick<'a, T>(v: &'a mut [T], want: &[bool]) -> Vec<Option<&'a mut T>> {
    let mut out: Vec<Option<&'a mut T>> = v.iter_mut().enumerate().map(|(i, x)| want.get(i).copied().unwrap_or(false).then_some(x)).collect();
    out.resize_with(want.len(), || None);
    out
}

/// Before the render loop: the tracks the pool can make, made (`e.par.track` says which).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tracks(e: &mut Engine, frames: usize, at: lg_dsp::Transport, start_tick: f64, tps: f64, vs: f64, rolling: bool, sa_mode: u8) {
    let n = e.tracks.len();
    e.par.track.clear();
    e.par.track.resize(n, None);
    let Some(pool) = on().filter(|_| e.surround.is_none() && n >= MIN_TRACKS) else { return };
    let mut want = vec![false; n];
    for (i, w) in want.iter_mut().enumerate() {
        let Some(u) = e.units.get_mut(i) else { continue };
        *w = e.side_src.get(i).copied().flatten().filter(|s| *s != SideSrc::Track(i)).is_none()
            && !e.fx_side.keys().any(|k| k.0 == FxStrip::Track(i))
            && !e.rec.monitored.iter().any(|m| m.0 == i)
            && e.ext.tracks.get(i).is_none_or(|s| s.frozen.is_none())
            && !matches!(e.multi.get(i), Some((true, _)))
            && (u.instrument.is_some() || !e.ext.mpe.sf.keys().any(|k| k.0 == i))
            && !e.par.quiet.asleep.get(i).copied().unwrap_or(false)
            && clean(u);
    }
    if want.iter().filter(|w| **w).count() < MIN_TRACKS {
        return;
    }
    // (the inserts each track skips, as the loop works them out)
    e.par.bypass.resize_with(n, Vec::new);
    e.par.bufs.resize_with(n, Default::default);
    let mut audible = vec![false; n];
    for i in (0..n).filter(|i| want[*i]) {
        audible[i] = e.audible(i);
        if !audible[i] {
            continue;
        }
        let bypass = e.track_bypass.get(i).cloned().unwrap_or_default();
        let lat: Vec<(usize, usize)> = e.units.get(i).map(|u| u.inserts.iter().zip(u.insert_index.iter()).map(|(fx, k)| (*k, fx.latency())).collect()).unwrap_or_default();
        e.par.bypass[i] = e.ext.bypass(i, bypass, &lat);
    }
    let Engine { tracks, param_auto, ext, inst_fmt, units, synths, eqs, par, bar_quarters, playing, .. } = e;
    let ctx = Ctx { tracks, param_auto, strips: &ext.tracks, inst_fmt, frames, at, start_tick, tps, vs, playing: *playing, rolling, sa_mode, bar_quarters: *bar_quarters };
    let mut jobs: Vec<TrackJob> = Vec::with_capacity(n);
    let synth_want: Vec<bool> = (0..n).map(|i| want[i] && units.get(i).is_some_and(|u| u.instrument.is_none())).collect();
    for (i, (((u, sy), eq), buf)) in pick(units, &want).into_iter().zip(pick(synths, &synth_want)).zip(pick(eqs, &want)).zip(pick(&mut par.bufs, &want)).enumerate() {
        let (Some(u), Some(eq), Some(buf)) = (u, eq, buf) else { continue };
        let synth = sy.and_then(|s| s.as_mut());
        jobs.push(TrackJob { i, u, synth, eq, buf, bypass: &par.bypass[i], audible: audible[i], out: (false, 0.0) });
    }
    let jp = Jobs(jobs.as_mut_ptr());
    pool.run(jobs.len(), &|k| {
        // SAFETY: the pool runs each index once, and `jobs` outlives the run
        let j = unsafe { jp.at(k) };
        render_track(j, &ctx);
    });
    for j in &jobs {
        par.track[j.i] = Some((j.out.0, j.audible, j.out.1));
    }
}

/// One track's sound up to its fader: the render loop's track branch, for a track the pool
/// can make (no side chains, monitoring, freezing, Multi Output, MIDI out or surround).
fn render_track(j: &mut TrackJob, c: &Ctx) {
    let (i, frames) = (j.i, c.frames);
    let (l, r) = (&mut j.buf.0, &mut j.buf.1);
    l.clear();
    l.resize(frames, 0.0);
    r.clear();
    r.resize(frames, 0.0);
    if c.playing {
        if let Some(lanes) = c.param_auto.get(i).filter(|l| !l.is_empty()) {
            crate::automation::apply_params(lanes, j.u, c.start_tick);
        }
    }
    let mut any = false;
    if let Some(ins) = j.u.instrument.as_mut() {
        ins.set_transport(c.at);
        if let Some(d) = ins.as_any_mut().and_then(|a| a.downcast_mut::<lg_synth::drums::StudioDrumKit>()) {
            d.set_meter(c.bar_quarters);
        }
        ins.set_multi_output(false);
        let fmt = c.inst_fmt.get(i).copied().unwrap_or(crate::instfmt::AUTO);
        ins.render(l, r);
        if fmt == crate::instfmt::MONO {
            crate::instfmt::fold_mono(l, r);
        }
        any = true;
    } else if let Some(sy) = j.synth.as_mut() {
        sy.render(l, r);
        any = true;
    }
    if c.playing {
        let (tps, vs) = (c.tps, c.vs);
        for (at, samples) in &c.tracks[i].audio {
            for k in 0..frames {
                let tick = c.start_tick + k as f64 * tps - *at as f64;
                if tick < 0.0 {
                    continue;
                }
                if vs == 1.0 {
                    let frame = (tick / tps) as usize;
                    if 2 * frame + 1 >= samples.len() {
                        break;
                    }
                    l[k] += samples[2 * frame];
                    r[k] += samples[2 * frame + 1];
                } else {
                    let fpos = tick / (tps / vs);
                    let frame = fpos as usize;
                    if 2 * frame + 3 >= samples.len() {
                        break;
                    }
                    let f = (fpos - frame as f64) as f32;
                    l[k] += samples[2 * frame] * (1.0 - f) + samples[2 * frame + 2] * f;
                    r[k] += samples[2 * frame + 1] * (1.0 - f) + samples[2 * frame + 3] * f;
                }
                any = true;
            }
        }
    }
    if let Some(s) = c.strips.get(i) {
        if crate::mixengine::EngineExt::source_strip(s, c.rolling, c.start_tick, c.tps, l, r) {
            any = true;
        }
    }
    if !any || !j.audible {
        j.out = (any, 0.0);
        return;
    }
    match (&c.tracks[i].eq, &mut *j.eq) {
        (Some(p), Some(e)) => {
            if e.params != *p {
                e.set(*p);
            }
            e.process(l, r);
        }
        (Some(p), slot) => {
            let mut e = crate::eq::Eq::new(*p);
            e.process(l, r);
            *slot = Some(e);
        }
        (None, slot) => *slot = None,
    }
    let mut sur = None;
    let lanes = c.param_auto.get(i).filter(|l| c.playing && !l.is_empty());
    let parts = crate::sampleacc::slices(c.sa_mode, lanes.is_some(), frames);
    let g = match lanes {
        Some(lanes) if parts.len() > 1 => {
            let mut g = 0f32;
            for (a, b) in parts {
                let t = c.start_tick + a as f64 * c.tps;
                crate::automation::apply_params(lanes, j.u, t);
                let at2 = lg_dsp::Transport { beats: t / PPQ as f64, ..c.at };
                g = g.max(crate::stripfmt::run(j.u, j.bypass, &mut l[a..b], &mut r[a..b], at2, &mut sur, None));
            }
            g
        }
        _ => crate::stripfmt::run(j.u, j.bypass, l, r, c.at, &mut sur, None),
    };
    j.out = (true, g);
}

/// At the first aux in the routing's order, once every track is in: the auxes only tracks
/// feed run their effects on the pool (`e.par.aux` says which).
pub(crate) fn auxes(e: &mut Engine, frames: usize, at: lg_dsp::Transport) {
    let n_aux = e.auxes.len();
    let n_tracks = e.tracks.len();
    e.par.aux.clear();
    e.par.aux.resize(n_aux, None);
    let Some(pool) = on().filter(|_| e.surround.is_none() && n_aux >= MIN_AUXES) else { return };
    let fed_by_aux = |bus: usize| e.plan_for.iter().skip(n_tracks).any(|nd| nd.outs.contains(&lg_dsp::routing::Dest::Bus(bus)));
    let want: Vec<bool> = (0..n_aux).map(|a| !fed_by_aux(e.auxes[a].bus) && !e.fx_side.keys().any(|k| k.0 == FxStrip::Aux(a))).collect();
    let mut want = want;
    for (a, w) in want.iter_mut().enumerate() {
        *w = *w && !e.par.quiet.aux_asleep.get(a).copied().unwrap_or(false) && e.aux_units.get_mut(a).is_some_and(|u| !u.inserts.is_empty() && clean(u));
    }
    if want.iter().filter(|w| **w).count() < MIN_AUXES {
        return;
    }
    e.par.aux_bufs.resize_with(n_aux, Default::default);
    let Engine { auxes, aux_units, buses, par, .. } = e;
    let mut jobs: Vec<AuxJob> = Vec::with_capacity(n_aux);
    for (a, (u, buf)) in pick(aux_units, &want).into_iter().zip(pick(&mut par.aux_bufs, &want)).enumerate() {
        let (Some(u), Some(buf)) = (u, buf) else { continue };
        jobs.push(AuxJob { bus: auxes[a].bus, u, bypass: &auxes[a].bypass, buf, g: 0.0 });
    }
    let buses: &[(Vec<f32>, Vec<f32>)] = buses;
    let jp = Jobs(jobs.as_mut_ptr());
    pool.run(jobs.len(), &|k| {
        // SAFETY: as in `tracks`
        let j = unsafe { jp.at(k) };
        let (l, r) = (&mut j.buf.0, &mut j.buf.1);
        l.clear();
        l.resize(frames, 0.0);
        r.clear();
        r.resize(frames, 0.0);
        if let Some((bl, br)) = buses.get(j.bus) {
            l.copy_from_slice(bl);
            r.copy_from_slice(br);
        }
        j.g = crate::stripfmt::run(j.u, j.bypass, l, r, at, &mut None, None);
    });
    let mut k = 0;
    for (a, w) in want.iter().enumerate() {
        if *w {
            par.aux[a] = Some(jobs[k].g);
            k += 1;
        }
    }
}

/// Off: silent strips render as usual (the engine check compares the two).
pub static SKIP_SILENT: AtomicBool = AtomicBool::new(true);

/// Below this (-120 dBFS) a strip's output counts as silent.
const SILENT: f32 = 1e-6;
/// A strip sleeps after this long silent at least (seconds), longer with long effect tails.
const MIN_HOLD: f32 = 2.0;

/// Silent strips skipped (as Logic does with idle tracks): a track whose sound after its
/// effects has stayed below -120 dBFS for its tails' length (two seconds at least), with no
/// note held, no region or automation under way and nothing played to it since, isn't made
/// at all until something wakes it (a note, live input, a parameter set); an aux likewise
/// while its bus is silent. Never: tracks with side chains, monitoring, a freeze file, Multi
/// Output, MPE SoundFont notes, hosted plug-ins or a sequencer of their own (Ultrabeat).
#[derive(Default)]
pub(crate) struct Quiet {
    /// Frames each track's output has been silent; live keys held per track (pitch bits).
    silent: Vec<usize>,
    held: Vec<u128>,
    pub(crate) asleep: Vec<bool>,
    aux_silent: Vec<usize>,
    pub(crate) aux_asleep: Vec<bool>,
}

fn peak(l: &[f32], r: &[f32]) -> f32 {
    l.iter().chain(r.iter()).fold(0f32, |m, x| m.max(x.abs()))
}

/// How long a strip must stay silent before it sleeps (frames): its plug-ins' tails.
fn hold_frames(u: &Units) -> usize {
    let tails = u.instrument.as_ref().map_or(0.0, |i| i.tail()) + u.inserts.iter().map(|fx| fx.tail()).sum::<f32>();
    ((tails + 0.25).clamp(MIN_HOLD, 65.0) * crate::audio::rate() as f32) as usize
}

fn min_hold() -> usize {
    (MIN_HOLD * crate::audio::rate() as f32) as usize
}

impl Engine {
    /// Something reached track `t` (a note, a controller, a parameter): it renders again.
    pub(crate) fn wake(&mut self, t: usize) {
        if let Some(s) = self.par.quiet.silent.get_mut(t) {
            *s = 0;
        }
    }

    /// A live key on track `t` (held keys keep it awake).
    pub(crate) fn wake_key(&mut self, t: usize, pitch: u8, down: bool) {
        self.wake(t);
        if let Some(h) = self.par.quiet.held.get_mut(t) {
            let bit = 1u128 << (pitch & 127);
            if down { *h |= bit } else { *h &= !bit }
        }
    }

    pub(crate) fn wake_strip(&mut self, s: FxStrip) {
        match s {
            FxStrip::Track(t) => self.wake(t),
            FxStrip::Aux(a) => {
                if let Some(x) = self.par.quiet.aux_silent.get_mut(a) {
                    *x = 0;
                }
            }
            FxStrip::Master => {}
        }
    }

    /// Every strip renders again (a new project, rebuilt plug-ins, all notes off).
    pub(crate) fn wake_all(&mut self) {
        let q = &mut self.par.quiet;
        q.silent.iter_mut().chain(q.aux_silent.iter_mut()).for_each(|s| *s = 0);
        q.held.iter_mut().for_each(|h| *h = 0);
    }
}

/// Before the render loop: which tracks sleep this block (`e.par.quiet.asleep`).
pub(crate) fn plan_sleep(e: &mut Engine) {
    let n = e.tracks.len();
    let q = &mut e.par.quiet;
    if q.silent.len() != n {
        q.silent.clear();
        q.silent.resize(n, 0);
        q.held.clear();
        q.held.resize(n, 0);
    }
    q.asleep.clear();
    q.asleep.resize(n, false);
    if !SKIP_SILENT.load(Ordering::Relaxed) || e.surround.is_some() {
        return;
    }
    for i in 0..n {
        let q = &e.par.quiet;
        if q.silent[i] < min_hold() || q.held[i] != 0 || e.sounding.iter().any(|s| s.0 == i) {
            continue;
        }
        if e.playing && (!e.tracks[i].audio.is_empty() || e.param_auto.get(i).is_some_and(|l| !l.is_empty())) {
            continue;
        }
        if e.side_src.get(i).copied().flatten().is_some()
            || e.fx_side.keys().any(|k| k.0 == FxStrip::Track(i))
            || e.rec.monitored.iter().any(|m| m.0 == i)
            || e.ext.tracks.get(i).is_some_and(|s| s.frozen.is_some())
            || matches!(e.multi.get(i), Some((true, _)))
            || e.ext.mpe.sf.keys().any(|k| k.0 == i)
            || e.voices.iter().any(|v| v.track == i)
        {
            continue;
        }
        let Some(u) = e.units.get_mut(i) else { continue };
        if !clean(u) || u.instrument.as_ref().is_some_and(|x| x.as_any().is_some_and(|a| a.is::<lg_synth::ultrabeat::Ultrabeat>())) {
            continue;
        }
        if e.par.quiet.silent[i] >= hold_frames(u) {
            e.par.quiet.asleep[i] = true;
        }
    }
}

/// After a track's strip (asleep or made): its silence so far.
pub(crate) fn note_track(e: &mut Engine, i: usize, l: &[f32], r: &[f32]) {
    if let Some(s) = e.par.quiet.silent.get_mut(i) {
        *s = if peak(l, r) < SILENT { s.saturating_add(l.len()) } else { 0 };
    }
}

/// At the first aux, every track in: which auxes sleep this block (`e.par.quiet.aux_asleep`).
pub(crate) fn plan_aux_sleep(e: &mut Engine) {
    let (n_aux, n_tracks) = (e.auxes.len(), e.tracks.len());
    let q = &mut e.par.quiet;
    q.aux_silent.resize(n_aux, 0);
    q.aux_silent.truncate(n_aux);
    q.aux_asleep.clear();
    q.aux_asleep.resize(n_aux, false);
    if !SKIP_SILENT.load(Ordering::Relaxed) || e.surround.is_some() {
        return;
    }
    for a in 0..n_aux {
        let bus = e.auxes[a].bus;
        let quiet_in = e.buses.get(bus).is_none_or(|(l, r)| peak(l, r) < SILENT);
        if !quiet_in {
            e.par.quiet.aux_silent[a] = 0;
            continue;
        }
        if e.par.quiet.aux_silent[a] < min_hold() || e.plan_for.iter().skip(n_tracks).any(|nd| nd.outs.contains(&lg_dsp::routing::Dest::Bus(bus))) || e.fx_side.keys().any(|k| k.0 == FxStrip::Aux(a)) {
            continue;
        }
        let Some(u) = e.aux_units.get_mut(a) else { continue };
        if clean(u) && e.par.quiet.aux_silent[a] >= hold_frames(u) {
            e.par.quiet.aux_asleep[a] = true;
        }
    }
}

/// After an aux's effects (or skipping them): its silence so far.
pub(crate) fn note_aux(e: &mut Engine, a: usize, l: &[f32], r: &[f32]) {
    if let Some(s) = e.par.quiet.aux_silent.get_mut(a) {
        *s = if peak(l, r) < SILENT { s.saturating_add(l.len()) } else { 0 };
    }
}

/// `bramble-studio --engine-check`: the engine's load on synthetic projects (serial, across the
/// cores, with silent strips skipped) and the outputs compared (serial against parallel must
/// match; skipping may only cut inaudible tails). Prints a report; false on a mismatch.
pub fn engine_check() -> bool {
    start_pool();
    lg_dsp::pool::flush_denormals();
    let workers = lg_dsp::pool::get().map_or(0, |p| p.workers());
    println!("engine check: {} cores, {workers} audio workers, {BLOCK}-frame blocks at {} Hz", std::thread::available_parallelism().map_or(1, |n| n.get()), crate::audio::rate());
    let bar = 4 * PPQ;
    // 16 synth tracks (Alchemy / Retro Synth) of four-note chords, two effects each, sends to a
    // reverb aux and a delay aux; `sparse`: four tracks at a time, two bars each
    let project = |sparse: bool, bars: u32| -> Engine {
        let mut e = Engine::new();
        e.tempo = 120.0;
        let chords: [[u8; 4]; 4] = [[48, 55, 60, 64], [45, 52, 57, 60], [41, 48, 53, 57], [43, 50, 55, 59]];
        e.tracks = (0..16)
            .map(|k| {
                let mut notes = Vec::new();
                for b in 0..bars {
                    if sparse && (b / 2) % 4 != (k / 4) as u32 {
                        continue;
                    }
                    for p in chords[(b % 4) as usize] {
                        let pitch = p + 12 * (k % 3) as u8;
                        notes.push((b * bar, b * bar + bar - PPQ / 4, pitch, 90 + k as u8));
                    }
                }
                PlayTrack { channel: (k % 9) as u8, program: 0, notes, audio: Vec::new(), volume: 0.2, pan: (k as f32 / 7.5) - 1.0, mute: false, solo: false, eq: None, instrument: Some(if k % 2 == 0 { "Alchemy" } else { "Retro Synth" }.into()), instrument_floats: Vec::new(), instrument_state: None, inserts: vec![("Compressor".into(), Vec::new()), ("Channel EQ".into(), Vec::new())], sends: vec![super::Send { bus: 0, gain: 0.3, pre: false }, super::Send { bus: 1, gain: 0.2, pre: false }], auto_volume: Vec::new(), auto_pan: Vec::new() }
            })
            .collect();
        let aux = |bus, fx: &str| AuxBus { bus, volume: 1.0, pan: 0.0, mute: false, inserts: vec![(fx.into(), Vec::new())], bypass: Vec::new(), output: Out::Stereo, sends: Vec::new(), auto_volume: Vec::new() };
        e.auxes = vec![aux(0, "ChromaVerb"), aux(1, "Stereo Delay")];
        e.program_changes();
        e
    };
    // (parallel, skip silent): the block loads (render time / real time) and the sound
    // (each run on a fresh thread; `ftz` false: denormals as before this check's changes)
    let run_on = |e: Engine, par: bool, skip: bool, bars: u32, paced: bool, ftz: bool| -> (Vec<f64>, Vec<f32>) {
        std::thread::scope(|s| {
            s.spawn(move || {
                if ftz {
                    lg_dsp::pool::flush_denormals();
                }
                run_in(e, par, skip, bars, paced)
            })
            .join()
            .unwrap()
        })
    };
    let run = |e: Engine, par: bool, skip: bool, bars: u32, paced: bool| run_on(e, par, skip, bars, paced, true);
    fn run_in(mut e: Engine, par: bool, skip: bool, bars: u32, paced: bool) -> (Vec<f64>, Vec<f32>) {
        let bar = 4 * PPQ;
        PARALLEL.store(par, Ordering::Relaxed);
        SKIP_SILENT.store(skip, Ordering::Relaxed);
        e.playing = true;
        let budget = BLOCK as f64 / crate::audio::rate() as f64;
        let mut buf = vec![0f32; 2 * BLOCK];
        let (mut loads, mut out) = (Vec::new(), Vec::new());
        let t_start = std::time::Instant::now();
        let mut k = 0usize;
        while e.pos < (bars * bar) as f64 {
            let t0 = std::time::Instant::now();
            e.render(&mut buf);
            loads.push(t0.elapsed().as_secs_f64() / budget);
            out.extend_from_slice(&buf);
            k += 1;
            // (paced: a 256-frame device buffer in real time, the workers parking between)
            if paced && k % 4 == 0 {
                let due = std::time::Duration::from_secs_f64(k as f64 * budget);
                if let Some(w) = due.checked_sub(t_start.elapsed()) {
                    std::thread::sleep(w);
                }
            }
        }
        (loads, out)
    }
    let stats = |l: &[f64]| {
        let mut s = l.to_vec();
        s.sort_by(|a, b| a.total_cmp(b));
        let mean = s.iter().sum::<f64>() / s.len().max(1) as f64;
        let p99 = s[(s.len() * 99 / 100).min(s.len() - 1)];
        let over = s.iter().filter(|x| **x > 1.0).count();
        format!("mean {:5.1}%  p99 {:5.1}%  max {:6.1}%  late blocks {over}/{}", mean * 100.0, p99 * 100.0, s.last().copied().unwrap_or(0.0) * 100.0, s.len())
    };
    let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).fold(if a.len() == b.len() { 0f32 } else { f32::INFINITY }, |m, (x, y)| m.max((x - y).abs()));
    let mut ok = true;
    let bars = 8;
    println!("\nheavy: 16 synth tracks playing chords throughout, 2 effects each, reverb + delay auxes ({bars} bars)");
    let (lb, _) = run_on(project(false, bars), false, false, bars, false, false);
    println!("  before (serial, no flush-to-zero) {}", stats(&lb));
    let (ls, os) = run(project(false, bars), false, false, bars, false);
    println!("  serial            {}", stats(&ls));
    let (lp, op) = run(project(false, bars), true, false, bars, false);
    println!("  parallel          {}", stats(&lp));
    let (lpp, _) = run(project(false, 4), true, false, 4, true);
    println!("  parallel, paced   {}", stats(&lpp));
    let d = diff(&os, &op);
    println!("  serial vs parallel: max sample difference {d:e}");
    ok &= d == 0.0;
    println!("\nsparse: the same 16 tracks, four at a time in turn ({bars} bars)");
    let (lb, _) = run_on(project(true, bars), false, false, bars, false, false);
    println!("  before (serial, no flush-to-zero) {}", stats(&lb));
    let (ls, os) = run(project(true, bars), false, false, bars, false);
    println!("  serial            {}", stats(&ls));
    let (lk, ok_) = run(project(true, bars), false, true, bars, false);
    println!("  serial, skip      {}", stats(&lk));
    let (lpk, opk) = run(project(true, bars), true, true, bars, false);
    println!("  parallel, skip    {}", stats(&lpk));
    let (lpkp, _) = run(project(true, 4), true, true, 4, true);
    println!("  parallel, skip, paced {}", stats(&lpkp));
    let d1 = diff(&ok_, &opk);
    let d2 = diff(&os, &ok_);
    println!("  serial vs parallel (skipping): max difference {d1:e}");
    println!("  skipping vs not: max difference {d2:e} ({:.1} dBFS)", 20.0 * d2.max(1e-12).log10());
    ok &= d1 == 0.0 && d2 < 1e-4;
    // the demo song through the offline path, serial and parallel
    let demo = || {
        let p = crate::demo::song();
        let mut e = Engine::new();
        e.tempo = p.tempo;
        e.tracks = p
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| PlayTrack {
                channel: if t.kind == lg_core::TrackKind::Drummer { 9 } else { (i % 9) as u8 },
                program: crate::app::program_for(&t.name, t.kind),
                notes: t.regions.iter().flat_map(|r| r.notes.iter().map(|n| (n.pos, n.pos + n.len.max(1), n.pitch, n.velocity))).collect(),
                audio: Vec::new(),
                volume: 1.0,
                pan: 0.0,
                mute: false,
                solo: false,
                eq: None,
                instrument: (t.kind != lg_core::TrackKind::Audio).then(|| t.plugins.iter().find(|u| u.slot == 2 && !u.name.is_empty()).map(|u| u.name.clone()).unwrap_or_else(|| t.name.clone())),
                instrument_floats: Vec::new(), instrument_state: None,
                inserts: t.plugins.iter().filter(|u| u.slot >= 3 && !u.name.is_empty()).map(|u| (u.name.clone(), u.params.clone())).collect(),
                sends: Vec::new(),
                auto_volume: Vec::new(),
                auto_pan: Vec::new(),
            })
            .collect();
        e.load_soundfont(None);
        e
    };
    let (ser, par): (Vec<f32>, Vec<f32>) = {
        PARALLEL.store(false, Ordering::Relaxed);
        SKIP_SILENT.store(false, Ordering::Relaxed);
        let a = render_offline(demo(), 0, 4 * bar, 2.0, false);
        PARALLEL.store(true, Ordering::Relaxed);
        let b = render_offline(demo(), 0, 4 * bar, 2.0, false);
        (a, b)
    };
    let d = diff(&ser, &par);
    let rms = (ser.iter().map(|x| x * x).sum::<f32>() / ser.len().max(1) as f32).sqrt();
    println!("\ndemo song, 4 bars offline: {} tracks, rms {rms:.3}, serial vs parallel max difference {d:e}", demo().tracks.len());
    ok &= d == 0.0 && rms > 0.0;
    PARALLEL.store(true, Ordering::Relaxed);
    SKIP_SILENT.store(true, Ordering::Relaxed);
    println!("\n{}", if ok { "engine check: OK" } else { "engine check: MISMATCH" });
    ok
}
