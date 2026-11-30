//! Environment / surround facts that needed small additions of their own: the surround format
//! indicator beside a region's name, and the checks of Environment facts the model already
//! meets (bank numbers, the Physical Input's 65 outlets).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{pos2, Align2, Color32, Painter};
use lg_core::Region;
use lg_dsp::surround::Format;

use crate::look;

/// Logic command names this file makes work (none: it adds display and checks).
pub const COMMANDS: &[&str] = &[];

thread_local! {
    static CHANNELS: RefCell<HashMap<PathBuf, Option<u16>>> = RefCell::new(HashMap::new());
}

/// The channel count of an audio file (its header is read once).
fn channels_of(p: &Path) -> Option<u16> {
    CHANNELS.with(|c| *c.borrow_mut().entry(p.to_path_buf()).or_insert_with(|| crate::projaudio::file_info(p).map(|i| i.channels)))
}

/// The surround format of an audio region's file (None: mono, stereo, or not audio).
pub fn region_surround(r: &Region, project: Format) -> Option<Format> {
    let a = r.audio.as_ref()?;
    crate::surrind::format_of_channels(channels_of(&a.file)? as usize, project)
}

/// The indicator and the format's name at `x` on the region header's middle line `cy`; the name
/// only when it fits before `right`.
pub fn paint_region_indicator(p: &Painter, x: f32, cy: f32, f: Format, color: Color32, right: f32) {
    if x + 12.0 > right {
        return;
    }
    crate::surrind::paint(p, pos2(x + 5.5, cy), 11.0, f, color);
    let label = crate::surrind::label(f);
    let w = label.len() as f32 * 6.0;
    if x + 14.0 + w < right {
        p.text(pos2(x + 14.0, cy), Align2::LEFT_CENTER, label, look::regular(9.5), color);
    }
}

/// Auditioned stereo samples through the preview channel strip's pan and effect (its fader is
/// the preview volume, applied live). None: the strip does nothing more to them.
pub fn through_strip(app: &crate::app::App, samples: &[f32]) -> Option<Vec<f32>> {
    let mix = crate::envstrip::PreviewMix { gain: 1.0, pair: 0, ..crate::envstrip::preview_mix(app) };
    if mix.is_plain() {
        return None;
    }
    Some(crate::envstrip::render(samples.to_vec(), &mix, 2).0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::environment::{bank_messages, instrument_setup, Env, Ev, Kind};

    fn wav(path: &Path, channels: u16) {
        let data = vec![0u8; channels as usize * 2 * 100];
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(channels.to_le_bytes());
        b.extend(48000u32.to_le_bytes());
        b.extend((48000 * channels as u32 * 2).to_le_bytes());
        b.extend((channels * 2).to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn surround_regions_get_the_indicator_format() {
        let dir = std::env::temp_dir().join(format!("lg-envsur-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (six, two) = (dir.join("six.wav"), dir.join("two.wav"));
        wav(&six, 6);
        wav(&two, 2);
        let mut r = Region { name: "Bed".into(), start: 0, length: 960, notes: vec![], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        assert_eq!(region_surround(&r, Format::S51), None, "a MIDI region has none");
        r.audio = Some(lg_core::project::AudioRef { file: six, seconds: 0.1 });
        assert_eq!(region_surround(&r, Format::S51), Some(Format::S51));
        r.audio = Some(lg_core::project::AudioRef { file: two, seconds: 0.1 });
        assert_eq!(region_surround(&r, Format::S51), None, "stereo shows no indicator");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_previews_play_through_the_preview_strip() {
        use lg_core::envscore as es;
        let mut app = crate::tm::test_app();
        let src: Vec<f32> = (0..2000).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 }).collect();
        let env = &mut app.hub.env.env;
        let id = match env.objects.iter().find(|o| es::is_preview(o)).map(|o| o.id) {
            Some(id) => id,
            None => {
                let layer = env.layers.iter().position(|l| l == "Mixer").unwrap_or(0);
                let id = env.add(Kind::ChannelStrip, layer, 0.0, 0.0);
                env.obj_mut(id).unwrap().set("type", es::PREVIEW);
                id
            }
        };
        env.obj_mut(id).unwrap().set("pan", 64);
        env.obj_mut(id).unwrap().set("pfx", 0);
        assert_eq!(through_strip(&app, &src), None, "a centred strip with no effect leaves the audio as it is");
        app.hub.env.env.obj_mut(id).unwrap().set("pan", 127);
        let o = through_strip(&app, &src).expect("panned");
        assert!(o[0].abs() < 0.05 && o[1].abs() > 0.4, "{} {}", o[0], o[1]);
        app.hub.env.env.obj_mut(id).unwrap().set("pan", 64);
        app.hub.env.env.obj_mut(id).unwrap().set("pfx", 2);
        assert_ne!(through_strip(&app, &src).unwrap(), src, "its effect");
    }

    #[test]
    fn macros_copy_between_layers_and_projects() {
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        let s = &mut app.hub.env;
        let a = s.env.add(Kind::Monitor, 2, 10.0, 10.0);
        let b = s.env.add(Kind::Monitor, 2, 60.0, 10.0);
        s.env.connect_next(a, b);
        let (m, _) = s.env.make_macro(&[a, b]).unwrap();
        s.wins[0].layer = 2;
        s.wins[0].sel = vec![m];
        crate::envwin::edit_op(&mut app, &ctx, 0, "Copy");
        // onto another layer
        let other = app.hub.env.env.layers.len() - 1;
        assert!(other >= 2);
        app.hub.env.wins[0].layer = other;
        app.hub.env.wins[0].sel.clear();
        crate::envwin::paste(&mut app, 0, false);
        let pasted = app.hub.env.wins[0].sel.clone();
        assert_eq!(pasted.len(), 3, "the macro and its two members");
        let nm = *pasted.iter().find(|i| app.hub.env.env.obj(**i).unwrap().kind == Kind::Macro).unwrap();
        assert_ne!(nm, m);
        assert_eq!(app.hub.env.env.members(nm).len(), 2, "the copy's members belong to the new macro");
        assert!(app.hub.env.env.macro_in(nm).is_some());
        assert_eq!(app.hub.env.env.members(m).len(), 2, "the original keeps its own");
        // into another project (its Environment; the clipboard stays)
        app.hub.env.env = Env::new();
        app.hub.env.wins[0].layer = 2;
        crate::envwin::paste(&mut app, 0, false);
        let nm2 = *app.hub.env.wins[0].sel.iter().find(|i| app.hub.env.env.obj(**i).unwrap().kind == Kind::Macro).unwrap();
        assert_eq!(app.hub.env.env.members(nm2).len(), 2);
    }

    #[test]
    fn instruments_have_16_banks_0_to_15() {
        for (kind, pre) in [(Kind::Instrument, ""), (Kind::MultiInstrument, "s3"), (Kind::MappedInstrument, "")] {
            let mut e = Env::new();
            let id = e.add(kind, 2, 0.0, 0.0);
            let o = e.obj_mut(id).unwrap();
            let k = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}.{n}") };
            o.set(&k("prog_on"), 1);
            for b in 0..16 {
                o.set(&k("bank"), b);
                assert_eq!(o.p(&k("bank")), b, "{kind:?} bank {b}");
                // every bank selects with its own number (Control 32 by default)
                assert!(instrument_setup(o, pre).contains(&Ev::new(0xB0, if pre.is_empty() { (o.p("ch") - 1).max(0) as u8 } else { 2 }, 32, b as u8)), "{kind:?} bank {b}");
            }
            o.set(&k("bank"), 16);
            assert_eq!(o.p(&k("bank")), 15, "{kind:?} has no bank 16");
            let _ = bank_messages(o, 15, 0);
        }
    }

    #[test]
    fn the_physical_input_has_65_outputs() {
        let mut e = Env::new();
        let pi = e.add(Kind::PhysicalInput, 2, 0.0, 0.0);
        assert!(e.fixed_outlets(pi));
        let mons: Vec<_> = (0..65).map(|k| e.add(Kind::Monitor, 2, 100.0, k as f32 * 20.0)).collect();
        for (k, m) in mons.iter().enumerate() {
            assert!(e.connect(pi, k as u16, *m));
        }
        let mut outlets: Vec<u16> = e.cables_from(pi).iter().map(|c| c.outlet).collect();
        outlets.sort();
        assert_eq!(outlets, (0..65).collect::<Vec<u16>>(), "SUM and ports 1 to 64");
    }
}
