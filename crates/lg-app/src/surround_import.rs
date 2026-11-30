//! Import object and bed tracks from Spatial Audio projects (Track Import): the source
//! project's surround state is read from the settings Studio saved with it; opening a Spatial
//! Audio project while this one is not Spatial Audio offers its Spatial Audio settings (Dolby
//! Atmos, its surround format, 24 fps); a track imported with its I/O box ticked keeps its bed
//! (Surround Panner) or object (3D Object Panner) routing and panner settings.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use lg_dsp::surround::{Format, Object, Pan};

use crate::app::App;
use crate::audio::Out;

/// Logic command names this file makes work (none: Track Import's commands are trackimport.rs's).
pub const COMMANDS: &[&str] = &[];

/// A source project's surround state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SrcSurround {
    pub atmos: bool,
    pub format: Format,
    /// Strip routings: only Surround (bed) and Object ones.
    pub outs: BTreeMap<usize, Out>,
    pub pans: BTreeMap<usize, Pan>,
    pub objects: BTreeMap<usize, Object>,
}

/// The surround state from a project's settings values.
pub fn from_values(vals: &BTreeMap<String, String>) -> SrcSurround {
    let (st, outs) = crate::surround::from_values(vals);
    SrcSurround { atmos: st.atmos, format: st.format, outs: outs.into_iter().collect(), pans: st.pans, objects: st.objects }
}

/// The surround state of the project at `path` (None: it keeps no Studio settings).
pub fn read_source(path: &Path) -> Option<SrcSurround> {
    crate::projsettings::settings_of(path).map(|v| from_values(&v.0))
}

impl SrcSurround {
    /// Is the track an object track / a bed track of its project?
    pub fn is_object(&self, t: usize) -> bool {
        self.atmos && self.outs.get(&t) == Some(&Out::Object)
    }

    pub fn is_bed(&self, t: usize) -> bool {
        self.outs.get(&t) == Some(&Out::Surround)
    }
}

/// Does opening this source offer its Spatial Audio settings? (It is Spatial Audio and the open
/// project is not.)
pub fn needs_offer(app: &App, src: &SrcSurround) -> bool {
    src.atmos && !app.sur.atmos
}

/// Imports the source's Spatial Audio settings: Spatial Audio to Dolby Atmos, the surround
/// format the source's (when Atmos allows it) and the frame rate 24 fps.
pub fn import_settings(app: &mut App, src: &SrcSurround) {
    if !app.sur.atmos {
        crate::surround::set_atmos(app, true);
    }
    if Format::ATMOS_BEDS.contains(&src.format) {
        crate::surround::set_format(app, src.format);
    }
    app.proj.0.insert("Synchronization / General / Frame Rate:".into(), "24".into());
    crate::projsettings::apply(app);
}

/// A track imported with its I/O box ticked: the source track `from` keeps its bed or object
/// routing and panner on the new track `to`. An object track needs Spatial Audio here (else it
/// arrives as a bed track). Returns the routing given.
pub fn bring_track(app: &mut App, src: &SrcSurround, from: usize, to: usize) -> Option<Out> {
    let out = *src.outs.get(&from).filter(|o| matches!(o, Out::Surround | Out::Object))?;
    let out = if out == Out::Object && !app.sur.atmos { Out::Surround } else { out };
    app.mix.outputs.insert(to, out);
    app.sur.pans.remove(&to);
    app.sur.objects.remove(&to);
    match out {
        Out::Object => {
            if let Some(o) = src.objects.get(&from) {
                app.sur.objects.insert(to, *o);
            }
        }
        _ => {
            if let Some(p) = src.pans.get(&from) {
                app.sur.pans.insert(to, *p);
            }
        }
    }
    Some(out)
}

// ---- the dialog ----------------------------------------------------------------------------------

thread_local! {
    static OFFER: RefCell<Option<SrcSurround>> = const { RefCell::new(None) };
}

/// Track Import opened a project: when it is Spatial Audio and this one is not, the dialog asks.
pub fn offer(app: &App, path: &Path) {
    if let Some(src) = read_source(path).filter(|s| needs_offer(app, s)) {
        OFFER.with(|o| *o.borrow_mut() = Some(src));
    }
}

pub fn offering() -> bool {
    OFFER.with(|o| o.borrow().is_some())
}

/// The dialog (drawn every frame by trackimport::keys).
pub fn dialog(app: &mut App, ctx: &egui::Context) {
    let Some(src) = OFFER.with(|o| o.borrow().clone()) else { return };
    let mut answer = None;
    egui::Window::new("Spatial Audio").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -40.0)).show(ctx, |ui| {
        ui.label("The project to import from uses Spatial Audio with Dolby Atmos.");
        ui.label(format!("Import its Spatial Audio settings ({} bed, 24 fps)?", src.format.short()));
        ui.horizontal(|ui| {
            if ui.button("Don't Import").clicked() {
                answer = Some(false);
            }
            if ui.button("Import Settings").clicked() {
                answer = Some(true);
            }
        });
    });
    if let Some(yes) = answer {
        OFFER.with(|o| *o.borrow_mut() = None);
        if yes {
            import_settings(app, &src);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> SrcSurround {
        let mut vals = BTreeMap::new();
        vals.insert("Surround /  / Spatial Audio".to_string(), "Dolby Atmos".to_string());
        vals.insert("Surround /  / Format".to_string(), Format::S71.name().to_string());
        vals.insert("Surround / out / 0".to_string(), "Surround".to_string());
        vals.insert("Surround / out / 1".to_string(), "Object".to_string());
        from_values(&vals)
    }

    #[test]
    fn the_source_tells_bed_and_object_tracks() {
        let s = source();
        assert!(s.atmos && s.format == Format::S71);
        assert!(s.is_bed(0) && !s.is_object(0));
        assert!(s.is_object(1) && !s.is_bed(1));
        assert!(!s.is_bed(2) && !s.is_object(2));
    }

    #[test]
    fn settings_import_sets_atmos_format_and_24_fps() {
        let mut app = crate::tm::test_app();
        let s = source();
        assert!(needs_offer(&app, &s));
        import_settings(&mut app, &s);
        assert!(app.sur.atmos);
        assert_eq!(app.sur.format, Format::S71);
        assert_eq!(app.proj.0.get("Synchronization / General / Frame Rate:").map(|s| s.as_str()), Some("24"));
        assert!(!needs_offer(&app, &s));
    }

    #[test]
    fn the_offer_waits_for_an_answer_and_a_project_double_click_opens_track_import() {
        let mut app = crate::tm::test_app();
        OFFER.with(|o| *o.borrow_mut() = Some(source()));
        assert!(offering());
        OFFER.with(|o| *o.borrow_mut() = None);
        // with a project open, double-clicking another project shows its tracks (Track Import)
        crate::allfiles::open_item(&mut app, Path::new("/nonexistent-lg/other.logicx"), true);
        assert!(app.message.as_ref().is_some_and(|m| m.0.starts_with("Couldn't read the project")), "{:?}", app.message);
    }

    #[test]
    fn io_routing_comes_along_as_bed_and_object() {
        let mut app = crate::tm::test_app();
        let mut s = source();
        s.pans.insert(0, Pan::default());
        s.objects.insert(1, Object { x: 0.5, y: 0.25, z: 0.0, size: 0.1, spread: 0.0 });
        // not Spatial Audio here: the object track arrives as a bed track
        assert_eq!(bring_track(&mut app, &s, 1, 3), Some(Out::Surround));
        import_settings(&mut app, &s);
        assert_eq!(bring_track(&mut app, &s, 0, 2), Some(Out::Surround));
        assert_eq!(app.mix.outputs.get(&2), Some(&Out::Surround));
        assert!(app.sur.pans.contains_key(&2));
        assert_eq!(bring_track(&mut app, &s, 1, 4), Some(Out::Object));
        assert_eq!(app.mix.outputs.get(&4), Some(&Out::Object));
        assert_eq!(app.sur.objects.get(&4).map(|o| o.x), Some(0.5));
        // a track the source routes elsewhere keeps what it has
        assert_eq!(bring_track(&mut app, &s, 9, 5), None);
    }
}
