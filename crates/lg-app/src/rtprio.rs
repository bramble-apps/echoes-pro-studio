//! Real-time scheduling for the audio threads (the device callback and the engine's workers),
//! as PipeWire and JACK clients get theirs: SCHED_RR straight away where the system allows it
//! (RLIMIT_RTPRIO), else asked of RealtimeKit (rtkit, over D-Bus with `busctl`, or `dbus-send`),
//! which desktop Linux runs for exactly this. Without it the audio threads are ordinary threads:
//! any other busy program (a build, a browser) delays them by milliseconds at a time, past the
//! device's few-millisecond deadline: dropouts and System Overload on projects the engine
//! renders offline at a few percent of real time.
//!
//! rtkit wants RLIMIT_RTTIME set (a real-time thread that runs that long without sleeping is
//! stopped): here 200 ms hard, and at the 100 ms soft limit (SIGXCPU) every thread made real-time
//! here goes back to normal scheduling instead of the process being killed. Only when rtkit is
//! asked: where the system grants SCHED_RR itself the limit is left as it is.
//! LG_AUDIO_RT=0: never asked.

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};

    /// The device callback's priority; the workers one below (rtkit allows up to 20; PipeWire's
    /// own data thread takes 20).
    pub const CALLBACK: u32 = 15;
    pub const WORKER: u32 = 14;

    const SCHED_RESET_ON_FORK: i32 = 0x4000_0000;
    const RTTIME_SOFT_US: u64 = 100_000;
    const RTTIME_HARD_US: u64 = 200_000;

    /// The threads made real-time (for the SIGXCPU fallback; 0: free).
    static TIDS: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
    static DEMOTED: AtomicBool = AtomicBool::new(false);

    pub fn tid() -> i64 {
        // SAFETY: gettid has no arguments and cannot fail
        unsafe { libc::syscall(libc::SYS_gettid) as i64 }
    }

    fn enabled() -> bool {
        std::env::var_os("LG_AUDIO_RT").is_none_or(|v| v != "0")
    }

    pub fn is_realtime(tid: i64) -> bool {
        // SAFETY: reads a thread's policy
        let p = unsafe { libc::sched_getscheduler(tid as libc::pid_t) };
        p >= 0 && (p & !SCHED_RESET_ON_FORK) != libc::SCHED_OTHER
    }

    extern "C" fn on_xcpu(_: libc::c_int) {
        // (a real-time audio thread ran 100 ms without sleeping: all back to normal scheduling,
        // async-signal-safe: atomics and the syscall only)
        let p = libc::sched_param { sched_priority: 0 };
        for t in &TIDS {
            let tid = t.load(Relaxed);
            if tid != 0 {
                // SAFETY: a plain syscall on a thread of this process
                unsafe { libc::sched_setscheduler(tid as libc::pid_t, libc::SCHED_OTHER, &p) };
            }
        }
        DEMOTED.store(true, Relaxed);
    }

    /// RLIMIT_RTTIME as rtkit requires it, and the SIGXCPU fallback (once).
    fn limit_rttime() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe {
            // SAFETY: the process's own limit and signal disposition
            let mut cur = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            libc::getrlimit(libc::RLIMIT_RTTIME, &mut cur);
            let hard = (cur.rlim_max as u64).min(RTTIME_HARD_US);
            let lim = libc::rlimit { rlim_cur: RTTIME_SOFT_US.min(hard) as libc::rlim_t, rlim_max: hard as libc::rlim_t };
            libc::setrlimit(libc::RLIMIT_RTTIME, &lim);
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_xcpu as *const () as usize;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(libc::SIGXCPU, &sa, std::ptr::null_mut());
        });
    }

    fn remember(tid: i64) {
        for t in &TIDS {
            if t.compare_exchange(0, tid, Relaxed, Relaxed).is_ok() || t.load(Relaxed) == tid {
                return;
            }
        }
    }

    /// SCHED_RR straight away, else rtkit with the RLIMIT_RTTIME it wants (set only then).
    pub(super) fn promote(direct: impl FnOnce() -> bool, limit: impl FnOnce(), rtkit: impl FnOnce() -> bool) -> bool {
        direct() || {
            limit();
            rtkit()
        }
    }

    fn direct(tid: i64, prio: u32) -> bool {
        let p = libc::sched_param { sched_priority: prio as i32 };
        // SAFETY: sets one thread of this process's policy
        unsafe { libc::sched_setscheduler(tid as libc::pid_t, libc::SCHED_RR | SCHED_RESET_ON_FORK, &p) == 0 }
    }

    fn rtkit(tid: i64, prio: u32) -> bool {
        use std::process::{Command, Stdio};
        let pid = std::process::id().to_string();
        let (t, p) = (tid.to_string(), prio.to_string());
        let quiet = |c: &mut Command| c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        let busctl = || quiet(Command::new("busctl").args(["call", "--system", "org.freedesktop.RealtimeKit1", "/org/freedesktop/RealtimeKit1", "org.freedesktop.RealtimeKit1", "MakeThreadRealtimeWithPID", "ttu", &pid, &t, &p]));
        let dbus_send = || {
            quiet(Command::new("dbus-send").args([
                "--system",
                "--print-reply",
                "--dest=org.freedesktop.RealtimeKit1",
                "/org/freedesktop/RealtimeKit1",
                "org.freedesktop.RealtimeKit1.MakeThreadRealtimeWithPID",
                &format!("uint64:{pid}"),
                &format!("uint64:{t}"),
                &format!("uint32:{p}"),
            ]))
        };
        // (in the Flatpak the system bus's rtkit is out of reach and busctl isn't there: the desktop's
        // Realtime portal asks rtkit for it, with the sandbox's process and thread ids)
        let portal = || {
            quiet(Command::new("dbus-send").args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Realtime.MakeThreadRealtimeWithPID",
                &format!("uint64:{pid}"),
                &format!("uint64:{t}"),
                &format!("uint32:{p}"),
            ]))
        };
        (busctl() || dbus_send() || portal()) && is_realtime(tid)
    }

    /// Makes thread `tid` (of this process) real-time; may block (rtkit's round trip), so never
    /// on an audio thread itself. True when it is.
    pub fn make_realtime(tid: i64, prio: u32) -> bool {
        if !enabled() || DEMOTED.load(Relaxed) {
            return false;
        }
        if is_realtime(tid) {
            return true;
        }
        // (RLIMIT_RTTIME only for rtkit: set on a system that grants SCHED_RR itself, it is
        // inherited by every plug-in and scanner process, and yabridge warns about it in each)
        let ok = promote(|| direct(tid, prio), limit_rttime, || rtkit(tid, prio));
        if ok {
            remember(tid);
        }
        ok
    }

    /// `make_realtime` on a helper thread (the caller goes on at once).
    pub fn request(tid: i64, prio: u32) {
        if !enabled() {
            return;
        }
        let _ = std::thread::Builder::new().name("audio-rt".into()).spawn(move || {
            let ok = make_realtime(tid, prio);
            if crate::audiotrace::on() {
                eprintln!("audio-trace: thread {tid} real-time (priority {prio}): {ok}");
            }
        });
    }

    /// The device callback's thread, reported by the callback itself (an atomic store) and made
    /// real-time by a helper that waits for it.
    pub fn watch_callback(slot: std::sync::Arc<AtomicI64>) {
        if !enabled() {
            return;
        }
        let _ = std::thread::Builder::new().name("audio-rt".into()).spawn(move || {
            // (the device starts pulling within a moment; give up after a minute)
            for _ in 0..3000 {
                let tid = slot.load(Relaxed);
                if tid > 0 {
                    let ok = make_realtime(tid, CALLBACK);
                    if crate::audiotrace::on() {
                        eprintln!("audio-trace: device callback thread {tid} real-time (priority {CALLBACK}): {ok}");
                    }
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    pub const CALLBACK: u32 = 0;
    pub const WORKER: u32 = 0;
    pub fn tid() -> i64 {
        0
    }
    pub fn request(_: i64, _: u32) {}
    pub fn watch_callback(_: std::sync::Arc<std::sync::atomic::AtomicI64>) {}
}

pub use imp::*;

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::cell::Cell;

    /// Where the system grants SCHED_RR itself, RLIMIT_RTTIME is left alone (yabridge warns in
    /// every bridged plug-in otherwise); only the rtkit fallback sets it, before asking.
    #[test]
    fn the_rttime_limit_is_set_only_for_rtkit() {
        let limited = Cell::new(false);
        assert!(super::imp::promote(|| true, || limited.set(true), || unreachable!()));
        assert!(!limited.get());
        let asked_after_limit = Cell::new(false);
        assert!(super::imp::promote(|| false, || limited.set(true), || {
            asked_after_limit.set(limited.get());
            true
        }));
        assert!(asked_after_limit.get());
    }
}
