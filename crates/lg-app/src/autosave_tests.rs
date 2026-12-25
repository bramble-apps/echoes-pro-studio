use std::path::PathBuf;

use super::replace_dir_staged;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lg-app-autosave-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn staged_dir_replace_preserves_previous_autosave_on_failure() {
    let root = scratch("preserve");
    let dest = root.join("Untitled-1.logicx");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("ProjectData"), b"good previous autosave").unwrap();

    let err = replace_dir_staged(&dest, |stage| {
        std::fs::create_dir_all(stage)?;
        std::fs::write(stage.join("ProjectData"), b"partial")?;
        Err(std::io::Error::other("simulated disk full"))
    });
    assert!(err.is_err());
    assert_eq!(std::fs::read(dest.join("ProjectData")).unwrap(), b"good previous autosave");
    let entries: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(entries.len(), 1, "staging dir cleaned up on failure: {entries:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn staged_dir_replace_swaps_and_cleans_up_previous() {
    let root = scratch("swap");
    let dest = root.join("Untitled-2.logicx");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("ProjectData"), b"old").unwrap();

    replace_dir_staged(&dest, |stage| {
        std::fs::create_dir_all(stage)?;
        std::fs::write(stage.join("ProjectData"), b"new")
    })
    .unwrap();
    assert_eq!(std::fs::read(dest.join("ProjectData")).unwrap(), b"new");
    let entries: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(entries.len(), 1, "only destination remains: {entries:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn leftover_untitled_ignores_staging_directories() {
    let projects = scratch("ignore-stage");
    let root = lg_core::session::autosave_root(&projects);
    std::fs::create_dir_all(root.join(".Untitled-1.logicx.99.0.stage.tmp")).unwrap();
    std::fs::create_dir_all(root.join("Untitled-1.logicx")).unwrap();
    let found = lg_core::session::leftover_untitled(&projects);
    assert_eq!(found, vec![root.join("Untitled-1.logicx")]);
    let _ = std::fs::remove_dir_all(&projects);
}
