//! LG_AUDIO_TRACE=1 (or =/path/to/file): the live engine's timing, once a second, on stderr
//! (or appended to that file): blocks rendered, late ones, the longest wait for the engine
//! lock, the longest render, device callbacks (runs of blocks pulled back to back) that took
//! longer than the audio they made, the time owed and overloads; on the app's side its frames
//! and who held the engine lock longest (`EngineHandle::lock`, by source line).
//! LG_AUDIO_TRACE_PLAY=secs: playback starts once the project is open and the app quits after
//! that many seconds (headless measurements); LG_AUDIO_TRACE_EDIT=secs: an edit (the engine
//! reloaded, as after any change) that often while it plays, with LG_AUDIO_TRACE_SWAP=1 the
//! first instrument track's instrument changed each time.
//!
//! Off (the default) it costs a flag read per lock and per block.

use crate::audio::Engine;
use std::sync::atomic::{AtomicU32, AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LockResult, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LG_AUDIO_TRACE").is_some_and(|v| v != "0"))
}

#[derive(Default)]
struct Stats {
    blocks: AtomicU64,
    late: AtomicU64,
    wait_max: AtomicU64,
    wait_sum: AtomicU64,
    waits_1ms: AtomicU64,
    render_max: AtomicU64,
    render_sum: AtomicU64,
    cb: AtomicU64,
    cb_late: AtomicU64,
    cb_max_over: AtomicU64,
    owed_max: AtomicU64,
    overloads: AtomicU64,
    frames: AtomicU64,
    frame_max: AtomicU64,
    /// The loudest output sample this second (f32 bits), to see that sound comes out.
    peak: AtomicU32,
}

fn stats() -> &'static Stats {
    static S: OnceLock<Stats> = OnceLock::new();
    S.get_or_init(Stats::default)
}

static TOTALS: OnceLock<Mutex<[u64; 6]>> = OnceLock::new();

/// One block on the audio thread: the wait for the lock, its render, its length (µs) and the
/// time owed after it.
/// LG_AUDIO_TRACE_TONE=1: a quiet 440 Hz tone added to every stereo block, so a check can hear the
/// way from the engine to the sound system (a sandbox, a device) without a project that plays.
pub fn tone(buf: &mut [f32], rate: u32) {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("LG_AUDIO_TRACE_TONE").is_some()) {
        return;
    }
    static PHASE: AtomicU64 = AtomicU64::new(0);
    let mut n = PHASE.load(Relaxed);
    for f in buf.chunks_mut(2) {
        let x = 0.2 * (std::f64::consts::TAU * 440.0 * n as f64 / rate.max(1) as f64).sin() as f32;
        for c in f {
            *c += x;
        }
        n += 1;
    }
    PHASE.store(n, Relaxed);
}

/// A rendered block's loudest sample (the output level in the per-second line).
pub fn peak(x: f32) {
    stats().peak.fetch_max(x.to_bits(), Relaxed);
}

pub fn block(wait: Duration, render: Duration, budget_us: u64, owed: u32, overload: bool) {
    let s = stats();
    let (w, r) = (wait.as_micros() as u64, render.as_micros() as u64);
    s.blocks.fetch_add(1, Relaxed);
    if w + r > budget_us {
        s.late.fetch_add(1, Relaxed);
    }
    s.wait_max.fetch_max(w, Relaxed);
    s.wait_sum.fetch_add(w, Relaxed);
    if w >= 1000 {
        s.waits_1ms.fetch_add(1, Relaxed);
    }
    s.render_max.fetch_max(r, Relaxed);
    s.render_sum.fetch_add(r, Relaxed);
    s.owed_max.fetch_max(owed as u64, Relaxed);
    if overload {
        s.overloads.fetch_add(1, Relaxed);
    }
}

/// One device callback (blocks pulled back to back): how long it took against the audio it made.
pub fn callback(took_us: u64, audio_us: u64) {
    let s = stats();
    s.cb.fetch_add(1, Relaxed);
    if took_us > audio_us {
        s.cb_late.fetch_add(1, Relaxed);
        s.cb_max_over.fetch_max(took_us - audio_us, Relaxed);
    }
}

/// One app frame's length.
pub fn frame(took: Duration) {
    let s = stats();
    s.frames.fetch_add(1, Relaxed);
    s.frame_max.fetch_max(took.as_micros() as u64, Relaxed);
}

type Holds = std::collections::HashMap<(&'static str, u32), (u64, u64, u64)>;

fn holds() -> &'static Mutex<Holds> {
    static H: OnceLock<Mutex<Holds>> = OnceLock::new();
    H.get_or_init(Default::default)
}

/// The app's engine: `lock` as the Mutex's, the hold timed by caller while tracing.
pub struct EngineHandle(pub Arc<Mutex<Engine>>);

impl std::ops::Deref for EngineHandle {
    type Target = Arc<Mutex<Engine>>;
    fn deref(&self) -> &Arc<Mutex<Engine>> {
        &self.0
    }
}

#[cfg(test)]
thread_local! {
    static LOCK_CALLERS: std::cell::RefCell<Vec<(&'static str, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub fn lock_count() -> u64 {
    LOCK_CALLERS.with(|c| c.borrow().len() as u64)
}

#[cfg(test)]
pub fn lock_callers() -> Vec<(&'static str, u32)> {
    LOCK_CALLERS.with(|c| c.borrow().clone())
}

#[cfg(test)]
pub fn reset_lock_count() {
    LOCK_CALLERS.with(|c| c.borrow_mut().clear());
}

impl EngineHandle {
    /// The engine, held by the app: plug-ins its changes need are built once it lets go, with
    /// the engine free (plugload.rs).
    #[track_caller]
    pub fn lock(&self) -> LockResult<Held<'_>> {
        let at = std::panic::Location::caller();
        #[cfg(test)]
        LOCK_CALLERS.with(|c| c.borrow_mut().push((at.file(), at.line())));
        match self.0.lock() {
            Ok(g) => Ok(self.held(g, at)),
            Err(p) => Err(PoisonError::new(self.held(p.into_inner(), at))),
        }
    }

    fn held<'a>(&'a self, mut g: MutexGuard<'a, Engine>, at: &'static std::panic::Location<'static>) -> Held<'a> {
        // (LG_PLUGLOAD_SYNC=1: built under the lock as before, to compare)
        static SYNC: OnceLock<bool> = OnceLock::new();
        g.defer_loads(!*SYNC.get_or_init(|| std::env::var_os("LG_PLUGLOAD_SYNC").is_some()));
        Held { g: std::mem::ManuallyDrop::new(g), m: &self.0, t0: if on() { Some(Instant::now()) } else { None }, at }
    }
}

pub struct Held<'a> {
    g: std::mem::ManuallyDrop<MutexGuard<'a, Engine>>,
    m: &'a Mutex<Engine>,
    t0: Option<Instant>,
    at: &'static std::panic::Location<'static>,
}

impl std::ops::Deref for Held<'_> {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        &self.g
    }
}

impl std::ops::DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut Engine {
        &mut self.g
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let job = self.g.take_loads();
        // SAFETY: dropped once, here, and not used after
        unsafe { std::mem::ManuallyDrop::drop(&mut self.g) };
        self.held();
        if let Some(job) = job {
            let t0 = Instant::now();
            let held = crate::audio::plugload::finish(self.m, job);
            if on() {
                eprintln!("audio-trace: plug-ins built outside the engine lock in {:.1} ms, put in with the lock held {:.3} ms ({}:{})", t0.elapsed().as_secs_f64() * 1e3, held.as_secs_f64() * 1e3, self.at.file().rsplit('/').next().unwrap_or(""), self.at.line());
            }
        }
    }
}

impl Held<'_> {
    fn held(&self) {
        let Some(t0) = self.t0 else { return };
        let us = t0.elapsed().as_micros() as u64;
        if let Ok(mut h) = holds().lock() {
            let e = h.entry((self.at.file(), self.at.line())).or_default();
            e.0 += 1;
            e.1 += us;
            e.2 = e.2.max(us);
        }
    }
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the once-a-second report (tracing only).
pub fn start() {
    if !on() || STARTED.swap(true, Relaxed) {
        return;
    }
    let _ = TOTALS.set(Mutex::new([0; 6]));
    let _ = std::thread::Builder::new().name("audio-trace".into()).spawn(|| {
        let dest = std::env::var("LG_AUDIO_TRACE").ok().filter(|v| v.contains('/'));
        let mut out: Box<dyn std::io::Write> = match dest.and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()) {
            Some(f) => Box::new(f),
            None => Box::new(std::io::stderr()),
        };
        let t_start = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let s = stats();
            let take = |a: &AtomicU64| a.swap(0, Relaxed);
            let (blocks, late, wmax, wsum, w1, rmax, rsum) = (take(&s.blocks), take(&s.late), take(&s.wait_max), take(&s.wait_sum), take(&s.waits_1ms), take(&s.render_max), take(&s.render_sum));
            let (cb, cbl, cbo, owed, ov, fr, fmax) = (take(&s.cb), take(&s.cb_late), take(&s.cb_max_over), take(&s.owed_max), take(&s.overloads), take(&s.frames), take(&s.frame_max));
            let mut top: Vec<((&str, u32), (u64, u64, u64))> = holds().lock().map(|mut h| std::mem::take(&mut *h).into_iter().collect()).unwrap_or_default();
            top.sort_by_key(|x| std::cmp::Reverse(x.1.2));
            let top: Vec<String> = top.iter().take(4).map(|((f, l), (n, sum, max))| format!("{}:{l} n{n} sum{:.1}ms max{:.2}ms", f.rsplit('/').next().unwrap_or(f), *sum as f64 / 1e3, *max as f64 / 1e3)).collect();
            if let Some(t) = TOTALS.get().and_then(|t| t.lock().ok()).as_deref_mut() {
                t[0] += blocks;
                t[1] += late;
                t[2] = t[2].max(wmax);
                t[3] += cbl;
                t[4] += ov;
                t[5] = t[5].max(owed);
            }
            let _ = writeln!(
                out,
                "t{:>4}s peak {:.3} blocks {blocks} late {late} | lock wait max {:.2}ms avg {:.0}us >=1ms {w1} | render max {:.2}ms avg {:.0}us | callbacks {cb} late {cbl} worst +{:.2}ms | owed max {:.1}ms overloads {ov} | ui frames {fr} max {:.1}ms | holds: {}",
                t_start.elapsed().as_secs(),
                f32::from_bits(stats().peak.swap(0, Relaxed)),
                wmax as f64 / 1e3,
                wsum as f64 / blocks.max(1) as f64,
                rmax as f64 / 1e3,
                rsum as f64 / blocks.max(1) as f64,
                cbo as f64 / 1e3,
                owed as f64 / 1e3,
                fmax as f64 / 1e3,
                top.join("; ")
            );
            let _ = out.flush();
        }
    });
}

/// The run's totals (blocks, late blocks, max lock wait µs, late callbacks, overloads, max owed µs).
pub fn totals() -> [u64; 6] {
    TOTALS.get().and_then(|t| t.lock().ok().map(|t| *t)).unwrap_or_default()
}
