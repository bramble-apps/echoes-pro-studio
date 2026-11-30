//! Pattern regions on audio tracks (Logic Pro 13, Step Sequencer: "Pattern regions, but not
//! pattern cells, can be used on audio tracks to automate effect and channel strip
//! parameters"). Create Pattern Region on an audio track makes a pattern with no note rows (an
//! audio track plays no notes): Add Row ▸ Automation (or Row Assignment ▸ Automation, or
//! Learn) gives it automation rows for the track's channel strip and effect parameters.
//! Pattern cells stay for software instrument tracks.

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

pub const CELL_NOTICE: &str = "Pattern cells go in software instrument tracks' cells; on an audio track use a pattern region to automate its parameters";

/// Whether track `t` is an audio track.
pub fn is_audio(app: &App, t: usize) -> bool {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_audio_tracks_pattern_region_has_automation_rows_only() {
        let mut app = crate::tm::test_app();
        let ctx = app.ctx.clone();
        app.project.as_mut().unwrap().tracks.push(lg_core::Track::new("Audio 1", lg_core::TrackKind::Audio));
        app.programs.push(0);
        let t = app.project.as_ref().unwrap().tracks.iter().position(|x| x.kind == lg_core::TrackKind::Audio).unwrap();
        assert!(is_audio(&app, t));
        crate::stepseq::new_pattern_region(&mut app, &ctx, t, 0);
        let r = app.project.as_ref().unwrap().tracks[t].regions.len() - 1;
        assert!(crate::stepseq::is_pattern(&ctx, t, r));
        let rows = crate::stepseq::with_pattern(&ctx, t, r, |p| p.rows.len()).unwrap();
        assert_eq!(rows, 0, "no note rows to play");
        // an instrument track keeps its rows
        let inst = app.project.as_ref().unwrap().tracks.iter().position(|x| x.kind == lg_core::TrackKind::Instrument).unwrap();
        crate::stepseq::new_pattern_region(&mut app, &ctx, inst, 0);
        let r = app.project.as_ref().unwrap().tracks[inst].regions.len() - 1;
        assert!(crate::stepseq::with_pattern(&ctx, inst, r, |p| p.rows.len()).unwrap() > 0);
    }
}
