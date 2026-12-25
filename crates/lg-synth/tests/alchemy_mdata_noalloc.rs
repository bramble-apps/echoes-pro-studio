use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use lg_dsp::{Instrument, Plugin};
use lg_synth::alchemy::{Alchemy, MORPH};
use lg_synth::alchemy_add::{AddData, Pt};
use lg_synth::alchemy_zones::ZoneDoc;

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

fn make_add(amp: f32, dur: f32) -> Arc<AddData> {
    let env = vec![
        Pt { t: 0.0, amp: 0.0, tune: 0.0, pan: 0.0 },
        Pt { t: 0.05, amp, tune: 0.0, pan: 0.0 },
        Pt { t: dur, amp, tune: 0.0, pan: 0.0 },
    ];
    Arc::new(AddData {
        partials: vec![env.clone(), env],
        phase: vec![0.0; 2],
        f0: 261.63,
        root: 60,
        markers: vec![0.0, 0.05, dur * 0.5, dur - 0.05, dur],
    })
}

#[test]
fn alchemy_morphed_additive_render_is_allocation_free() {
    let mut a = Alchemy::new(48_000.0);
    a.set(277, 1.0);
    a.set(278, 1.0);
    a.set(293, 1.0);
    a.set(294, 1.0);
    a.set(MORPH, 3.0);
    a.set(75, 0.5);
    let mut doc = ZoneDoc::default();
    doc.src[0].add = Some(make_add(0.8, 1.0));
    doc.src[1].add = Some(make_add(0.5, 1.5));
    a.set_zones(Arc::new(doc));
    a.note_on(60, 100);
    a.note_on(64, 95);

    let mut l = vec![0.0f32; 64];
    let mut r = vec![0.0f32; 64];
    a.render(&mut l, &mut r);

    COUNT.store(0, Ordering::SeqCst);
    ARMED.store(true, Ordering::SeqCst);
    for _ in 0..64 {
        a.render(&mut l, &mut r);
    }
    ARMED.store(false, Ordering::SeqCst);
    assert_eq!(COUNT.load(Ordering::SeqCst), 0, "morphed additive render allocated on the heap");
}
