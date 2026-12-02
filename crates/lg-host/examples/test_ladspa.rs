//! A tiny LADSPA plug-in for lg-host's tests: "Test LADSPA Gain", mono in / out, a Gain control
//! (dB, -24..12, default 0), an Invert toggle and a latency output of 4 samples (the input is
//! delayed by 4).

use std::ffi::{c_char, c_ulong, c_void};

#[repr(C)]
pub struct RangeHint {
    hint: i32,
    lower: f32,
    upper: f32,
}

#[repr(C)]
pub struct Descriptor {
    unique_id: c_ulong,
    label: *const c_char,
    properties: i32,
    name: *const c_char,
    maker: *const c_char,
    copyright: *const c_char,
    port_count: c_ulong,
    port_descriptors: *const i32,
    port_names: *const *const c_char,
    port_range_hints: *const RangeHint,
    implementation_data: *mut c_void,
    instantiate: unsafe extern "C" fn(*const Descriptor, c_ulong) -> *mut c_void,
    connect_port: unsafe extern "C" fn(*mut c_void, c_ulong, *mut f32),
    activate: Option<unsafe extern "C" fn(*mut c_void)>,
    run: unsafe extern "C" fn(*mut c_void, c_ulong),
    run_adding: Option<unsafe extern "C" fn(*mut c_void, c_ulong)>,
    set_run_adding_gain: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    deactivate: Option<unsafe extern "C" fn(*mut c_void)>,
    cleanup: unsafe extern "C" fn(*mut c_void),
}

struct Sync<T>(T);
unsafe impl<T> std::marker::Sync for Sync<T> {}

static PORTS: [i32; 5] = [1 | 8, 2 | 8, 1 | 4, 1 | 4, 2 | 4];
static NAMES: Sync<[*const c_char; 5]> = Sync([c"In".as_ptr(), c"Out".as_ptr(), c"Gain".as_ptr(), c"Invert".as_ptr(), c"latency".as_ptr()]);
static HINTS: [RangeHint; 5] = [
    RangeHint { hint: 0, lower: 0.0, upper: 0.0 },
    RangeHint { hint: 0, lower: 0.0, upper: 0.0 },
    // bounded both sides, default 0
    RangeHint { hint: 0x1 | 0x2 | 0x200, lower: -24.0, upper: 12.0 },
    // toggled, default 0
    RangeHint { hint: 0x4 | 0x200, lower: 0.0, upper: 0.0 },
    RangeHint { hint: 0, lower: 0.0, upper: 0.0 },
];

struct Gain {
    ports: [*mut f32; 5],
    delay: [f32; 4],
}

unsafe extern "C" fn instantiate(_: *const Descriptor, _rate: c_ulong) -> *mut c_void {
    Box::into_raw(Box::new(Gain { ports: [std::ptr::null_mut(); 5], delay: [0.0; 4] })) as *mut c_void
}
unsafe extern "C" fn connect_port(h: *mut c_void, port: c_ulong, data: *mut f32) {
    unsafe { (*(h as *mut Gain)).ports[port as usize] = data };
}
unsafe extern "C" fn activate(h: *mut c_void) {
    unsafe { (*(h as *mut Gain)).delay = [0.0; 4] };
}
unsafe extern "C" fn run(h: *mut c_void, n: c_ulong) {
    let g = unsafe { &mut *(h as *mut Gain) };
    unsafe {
        let k = 10f32.powf(*g.ports[2] / 20.0) * if *g.ports[3] > 0.5 { -1.0 } else { 1.0 };
        *g.ports[4] = 4.0;
        for i in 0..n as usize {
            let x = *g.ports[0].add(i);
            let y = g.delay[0];
            g.delay.rotate_left(1);
            g.delay[3] = x;
            *g.ports[1].add(i) = y * k;
        }
    }
}
unsafe extern "C" fn cleanup(h: *mut c_void) {
    drop(unsafe { Box::from_raw(h as *mut Gain) });
}

static DESC: Sync<Descriptor> = Sync(Descriptor {
    unique_id: 4242,
    label: c"test_gain".as_ptr(),
    properties: 0,
    name: c"Test LADSPA Gain".as_ptr(),
    maker: c"Bramble Test".as_ptr(),
    copyright: c"None".as_ptr(),
    port_count: 5,
    port_descriptors: PORTS.as_ptr(),
    port_names: &NAMES.0 as *const _ as *const *const c_char,
    port_range_hints: HINTS.as_ptr(),
    implementation_data: std::ptr::null_mut(),
    instantiate,
    connect_port,
    activate: Some(activate),
    run,
    run_adding: None,
    set_run_adding_gain: None,
    deactivate: None,
    cleanup,
});

#[unsafe(no_mangle)]
pub extern "C" fn ladspa_descriptor(i: c_ulong) -> *const Descriptor {
    if i == 0 { &DESC.0 } else { std::ptr::null() }
}
