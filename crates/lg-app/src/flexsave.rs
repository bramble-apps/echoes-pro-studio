//! Flex saved with the project (the project settings file, as the pattern regions are): each
//! track's Flex on/off and algorithm, and each audio region's flex markers. Restored when the
//! project opens.

use crate::app::App;

const TRACK: &str = "State / Flex / Track ";
const REGION: &str = "State / Flex / Region ";

/// Markers as text: "source:destination" pairs (frames) separated by spaces.
pub fn markers_text(flex: &[(usize, usize)]) -> String {
    flex.iter().map(|(s, d)| format!("{s}:{d}")).collect::<Vec<_>>().join(" ")
}

pub fn markers_from(text: &str) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = text.split_whitespace().filter_map(|p| {
        let (s, d) = p.split_once(':')?;
        Some((s.parse().ok()?, d.parse().ok()?))
    }).collect();
    v.sort_by_key(|m| m.0);
    v
}

/// The project saved: its Flex settings and markers with it.
pub fn store(app: &mut App) {
    app.proj.0.retain(|k, _| !k.starts_with(TRACK) && !k.starts_with(REGION));
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    for t in 0..n {
        if let Some(f) = app.flex.tracks.get(&t) {
            app.proj.0.insert(format!("{TRACK}{t}"), format!("{};{}", f.on as u8, f.mode.name()));
        }
    }
    let regs: Vec<((usize, usize), String)> = app.audio_edit.regions.iter().filter(|(_, x)| !x.flex.is_empty()).map(|(k, x)| (*k, markers_text(&x.flex))).collect();
    for ((t, r), text) in regs {
        // (only for a region still on that file)
        let same = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)?.audio.as_ref()).is_some_and(|a| app.audio_edit.regions.get(&(t, r)).is_some_and(|x| x.file == a.file));
        if same {
            app.proj.0.insert(format!("{REGION}{t},{r}"), text);
        }
    }
}

/// A project opened: its Flex back.
pub fn after_open(app: &mut App) {
    let saved: Vec<(String, String)> = app.proj.0.iter().filter(|(k, _)| k.starts_with(TRACK) || k.starts_with(REGION)).map(|(k, v)| (k.clone(), v.clone())).collect();
    for (k, v) in saved {
        if let Some(t) = k.strip_prefix(TRACK).and_then(|t| t.parse::<usize>().ok()) {
            let (on, mode) = v.split_once(';').unwrap_or((&v, ""));
            let f = crate::flex::track(app, t);
            let mode = lg_audio::flex::Mode::from_label(mode).unwrap_or(f.mode);
            app.flex.tracks.insert(t, crate::flex::TrackFlex { on: on == "1", mode, ..f });
        } else if let Some((t, r)) = k.strip_prefix(REGION).and_then(|s| s.split_once(',')).and_then(|(t, r)| Some((t.parse::<usize>().ok()?, r.parse::<usize>().ok()?))) {
            if app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)?.audio.as_ref()).is_none() {
                continue;
            }
            // (a region not edited yet this session: its offset and fades as the project has them)
            let fresh = !app.audio_edit.regions.contains_key(&(t, r));
            let mut x = crate::audioedit::extras(app, t, r);
            if fresh {
                if let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) {
                    x.offset = rg.props.audio_offset as usize;
                    (x.fades.in_ms, x.fades.in_curve) = rg.props.fade_in;
                    (x.fades.out_ms, x.fades.out_curve) = rg.props.fade_out;
                }
            }
            x.flex = markers_from(&v);
            crate::audioedit::set_extras(app, t, r, x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_round_trip() {
        let m = vec![(100, 120), (2000, 1900)];
        assert_eq!(markers_from(&markers_text(&m)), m);
        assert!(markers_from("").is_empty());
    }

    #[test]
    fn flex_is_saved_and_restored() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut tr = lg_core::Track::new("Audio", lg_core::TrackKind::Audio);
        tr.regions.push(lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "x.wav".into(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(tr);
        app.after_edit();
        app.flex.tracks.insert(0, crate::flex::TrackFlex { on: true, mode: lg_audio::flex::Mode::Slicing, ..Default::default() });
        let mut x = crate::audioedit::extras(&app, 0, 0);
        x.flex = vec![(1000, 1200)];
        crate::audioedit::set_extras(&mut app, 0, 0, x);
        store(&mut app);
        app.flex.tracks.clear();
        app.audio_edit.regions.clear();
        after_open(&mut app);
        assert_eq!(crate::flex::track(&app, 0).mode, lg_audio::flex::Mode::Slicing);
        assert!(crate::flex::track(&app, 0).on);
        assert_eq!(crate::audioedit::extras(&app, 0, 0).flex, vec![(1000, 1200)]);
    }
}
