//! Settings ▸ Audio ▸ Sampler into the Sampler's engine: Sample Storage (Original keeps samples
//! at the file's bit depth, made float as they play; 32-bit Float converts them once on load),
//! Virtual Memory Active (only each sample's attack in RAM, the rest streamed from disk; off:
//! everything decoded into RAM, so projects take longer to load) and its Buffer Range (how much
//! of each attack stays resident).

use std::sync::atomic::Ordering;

use crate::settings::Values;

pub const STORAGE: &str = "Audio / Sampler / Sample Storage:";
pub const VM_ACTIVE: &str = "Audio / Sampler / Active";
pub const VM_BUFFER: &str = "Audio / Sampler / Buffer Range:";

/// Frames of each sample's attack kept in RAM for a Buffer Range.
pub fn attack_frames(range: &str) -> usize {
    match range {
        "Small" => 1 << 15,
        "Large" => 1 << 17,
        _ => 1 << 16,
    }
}

pub fn sync(v: &Values) {
    lg_synth::sampler::FLOAT_STORAGE.store(v.get(STORAGE) == "32-bit Float", Ordering::Relaxed);
    let vm = v.get(VM_ACTIVE) != "0";
    lg_synth::sampler_stream::VIRTUAL_MEMORY.store(vm, Ordering::Relaxed);
    let attack = attack_frames(&v.get(VM_BUFFER));
    lg_synth::sampler_stream::ATTACK_FRAMES.store(attack, Ordering::Relaxed);
    // (anything longer than a few attacks streams: its attack resident, the rest read as it plays)
    lg_synth::sampler_stream::MIN_STREAM_BYTES.store((attack as u64) * 4 * 2 * 4, Ordering::Relaxed);
}

pub const KEEP_COMMON: &str = "Audio / Sampler / Keep common samples in memory when switching projects";

static HELD_AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// A project is about to replace the open one: with Keep common samples in memory when
/// switching projects, the samples in memory are held until the new project's instruments
/// have loaded (they reuse the shared ones), then the rest are let go.
pub fn switching_projects(v: &Values) {
    if v.get(KEEP_COMMON) != "0" && lg_synth::sampler::hold_cached() > 0 {
        if let Ok(mut h) = HELD_AT.lock() {
            *h = Some(std::time::Instant::now());
        }
    }
}

/// Each frame: the held samples go once the new project has had time to load its own.
pub fn frame() {
    let Ok(mut h) = HELD_AT.lock() else { return };
    if h.is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(30)) {
        *h = None;
        lg_synth::sampler::release_held();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sampler_settings_reach_the_engine() {
        use std::sync::atomic::Ordering;
        let mut v = crate::settings::Values::default();
        v.0.insert(super::STORAGE.into(), "32-bit Float".into());
        v.0.insert(super::VM_ACTIVE.into(), "0".into());
        v.0.insert(super::VM_BUFFER.into(), "Large".into());
        super::sync(&v);
        assert!(lg_synth::sampler::FLOAT_STORAGE.load(Ordering::Relaxed));
        assert!(!lg_synth::sampler_stream::VIRTUAL_MEMORY.load(Ordering::Relaxed));
        assert_eq!(lg_synth::sampler_stream::ATTACK_FRAMES.load(Ordering::Relaxed), 1 << 17);
        super::sync(&crate::settings::Values::default());
        assert!(!lg_synth::sampler::FLOAT_STORAGE.load(Ordering::Relaxed));
        assert!(lg_synth::sampler_stream::VIRTUAL_MEMORY.load(Ordering::Relaxed));
    }
}
