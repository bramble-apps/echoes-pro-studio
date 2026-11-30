//! Templates Studio writes new .logicx projects and tracks from: raw bytes of Logic's own
//! files (a new empty project, a new software-instrument channel strip, the default Compressor
//! unit). They are Apple's bytes, so the public source tree does not ship them: builds without
//! the `embed-templates` feature look for them at run time, in `$LG_TEMPLATES`,
//! `~/.local/share/bramble-studio/templates` or `<exe dir>/templates` (same relative paths as
//! `crates/lg-core/assets/`), and the features that need one report it missing instead.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

fn dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("LG_TEMPLATES") {
        v.push(PathBuf::from(d));
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    if let Some(d) = data {
        v.push(d.join("bramble-studio/templates"));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("templates"))) {
        v.push(d);
    }
    v
}

/// The bytes of template `rel` (e.g. "new-track/instrument.bin"): the embedded copy when this
/// build has one, else the file found on disk, else empty (the template isn't installed).
pub fn get(rel: &'static str, embedded: Option<&'static [u8]>) -> &'static [u8] {
    if let Some(b) = embedded {
        return b;
    }
    static CACHE: Mutex<Option<HashMap<&'static str, &'static [u8]>>> = Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(b) = m.get(rel) {
        return b;
    }
    let found: &'static [u8] = dirs().iter().find_map(|d| std::fs::read(d.join(rel)).ok()).map_or(&[], |v| Box::leak(v.into_boxed_slice()));
    m.insert(rel, found);
    found
}

/// The template at `assets/<rel>` (see the module note).
#[cfg(feature = "embed-templates")]
#[macro_export]
macro_rules! tpl {
    ($p:expr) => {
        $crate::tpl::get($p, Some(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $p))))
    };
}
#[cfg(not(feature = "embed-templates"))]
#[macro_export]
macro_rules! tpl {
    ($p:expr) => {
        $crate::tpl::get($p, None)
    };
}
