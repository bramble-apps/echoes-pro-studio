use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use lg_app::audio::{AuxBus, Engine, Out, PlayTrack, Send};

struct Counting;
static ARMED: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if ARMED.load(Ordering::Relaxed) {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if ARMED.load(Ordering::Relaxed) {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if ARMED.load(Ordering::Relaxed) {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn make_engine() -> Engine {
    let mut e = Engine::new();
    e.tempo = 120.0;
    let audio_clip = Arc::new(vec![0.1f32; 2 * 4096]);
    e.tracks = (0..6)
        .map(|k| {
            let notes = (0..32u32).map(|b| (b * 480, b * 480 + 240, 60 + (k as u8 % 12), 100)).collect();
            PlayTrack {
                channel: k as u8,
                program: 0,
                notes,
                audio: if k == 5 { vec![(0, audio_clip.clone()), (9600, audio_clip.clone())] } else { Vec::new() },
                volume: 0.4,
                pan: 0.0,
                mute: false,
                solo: false,
                eq: None,
                instrument: if k < 5 { Some(if k % 2 == 0 { "Retro Synth" } else { "Alchemy" }.into()) } else { None },
                instrument_floats: Vec::new(),
                instrument_state: None,
                inserts: vec![("Compressor".into(), Vec::new()), ("Channel EQ".into(), Vec::new())],
                sends: vec![Send { bus: 0, gain: 0.25, pre: false }, Send { bus: 1, gain: 0.15, pre: true }],
                auto_volume: vec![(0, 0.4), (3840, 0.8)],
                auto_pan: Vec::new(),
            }
        })
        .collect();
    e.auxes = vec![
        AuxBus { bus: 0, volume: 1.0, pan: 0.0, mute: false, inserts: vec![("ChromaVerb".into(), Vec::new())], bypass: Vec::new(), output: Out::Stereo, sends: Vec::new(), auto_volume: Vec::new() },
        AuxBus { bus: 1, volume: 1.0, pan: 0.0, mute: false, inserts: vec![("Stereo Delay".into(), Vec::new())], bypass: Vec::new(), output: Out::Stereo, sends: Vec::new(), auto_volume: Vec::new() },
    ];
    e.program_changes();
    e.playing = true;
    e
}

#[test]
fn steady_state_render_is_allocation_free_serial_and_parallel() {
    lg_app::audio::partrack::start_pool();
    for parallel in [false, true] {
        lg_app::audio::partrack::PARALLEL.store(parallel, Ordering::Relaxed);
        let mut e = make_engine();
        let mut buf = vec![0.0f32; 128];
        // Warm up caches, routing plan, and internal Vec capacities.
        for _ in 0..8 {
            e.render(&mut buf);
        }
        COUNT.store(0, Ordering::SeqCst);
        ARMED.store(true, Ordering::SeqCst);
        for _ in 0..64 {
            e.render(&mut buf);
        }
        ARMED.store(false, Ordering::SeqCst);
        let allocs = COUNT.load(Ordering::SeqCst);
        assert_eq!(allocs, 0, "parallel={parallel}: Engine::render performed {allocs} heap operations in 64 blocks");
    }
}
