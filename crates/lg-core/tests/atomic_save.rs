use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lg-core-atomic-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn write_atomic_creates_and_replaces_without_leftover_temps() {
    let dir = scratch("replace");
    let target = dir.join("ProjectData");
    lg_core::save::write_atomic(&target, b"first version").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"first version");

    lg_core::save::write_atomic(&target, b"second version longer").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"second version longer");

    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(entries.len(), 1, "no temporary files remain: {entries:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_atomic_missing_parent_returns_error() {
    let dir = scratch("missing");
    let target = dir.join("no-such-dir").join("ProjectData");
    assert!(lg_core::save::write_atomic(&target, b"data").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
