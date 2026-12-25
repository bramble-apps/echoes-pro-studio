use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use lg_dsp::surround::Format;
use lg_dsp::{Effect, Plugin};
use lg_fx::natsur::Linked;
use lg_fx::surround::{MultiMono, MM_LINK, MM_PANE};

struct CountingAlloc;

static LIVE_ALLOCS: AtomicIsize = AtomicIsize::new(0);
static LIVE_BYTES: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            LIVE_ALLOCS.fetch_add(1, Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size() as isize, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE_ALLOCS.fetch_sub(1, Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

fn make_eq() -> Box<dyn Fn() -> Option<Box<dyn Effect>> + Send> {
    Box::new(|| lg_fx::by_logic_name("Channel EQ", 48_000.0))
}

fn cycle_surround_wrappers() {
    let layout_51 = Format::S51.channels();
    let mut mm = MultiMono::new(make_eq()).unwrap();
    mm.configure(layout_51);
    mm.set(MM_LINK, 0.0);
    mm.set(MM_LINK, 1.0);
    let pane_choices = mm.params().iter().find(|p| p.id == MM_PANE).unwrap().choices;
    assert!(!pane_choices.is_empty());
    drop(mm);

    let mut linked = Linked::new(make_eq()).unwrap();
    let mut chans = vec![vec![0.0f32; 64]; layout_51.len()];
    let mut lay = layout_51.to_vec();
    assert!(linked.process_surround(&mut chans, &mut lay));
    assert!(!linked.params().is_empty());
    drop(linked);
}

#[test]
fn repeated_multi_mono_and_linked_do_not_leak() {
    // Warm up one cycle so any bounded intern caches are populated.
    cycle_surround_wrappers();

    let allocs_before = LIVE_ALLOCS.load(Ordering::SeqCst);
    let bytes_before = LIVE_BYTES.load(Ordering::SeqCst);

    for _ in 0..25 {
        cycle_surround_wrappers();
    }

    let leaked_allocs = LIVE_ALLOCS.load(Ordering::SeqCst) - allocs_before;
    let leaked_bytes = LIVE_BYTES.load(Ordering::SeqCst) - bytes_before;
    assert_eq!(
        leaked_allocs, 0,
        "expected 0 leaked allocations across 25 cycles, leaked {leaked_allocs} allocs ({leaked_bytes} bytes)"
    );
    assert_eq!(
        leaked_bytes, 0,
        "expected 0 leaked bytes across 25 cycles, leaked {leaked_bytes} bytes"
    );
}
