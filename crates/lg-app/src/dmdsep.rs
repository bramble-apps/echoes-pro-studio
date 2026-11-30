//! Separate Pattern Region by Kit Piece on a Drum Machine Designer track: the separated
//! regions are placed on the matching kit piece subtracks of the DMD track stack (Logic Pro 13,
//! Step Sequencer with Drum Machine Designer). A kit piece with no subtrack keeps its region on
//! the main track.

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// The track a separated region for the kit piece on `pitch` goes on: the pad's subtrack when
/// `t` is a Drum Machine Designer main track that has one, else `t` itself.
pub fn target(app: &App, t: usize, pitch: u8) -> usize {
    let is_main = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.extra.dmd.is_some());
    if is_main {
        crate::dmdstack::sub_at(app, t, pitch).unwrap_or(t)
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separated_regions_go_to_the_pads_subtracks() {
        let mut app = crate::tm::test_app();
        // an ordinary track keeps its regions
        assert_eq!(target(&app, 0, 36), 0);
        crate::dmdstack::make_main(&mut app, 0);
        // a main track without that pad's subtrack: stays
        assert_eq!(target(&app, 0, 36), 0);
        let sub = crate::dmdstack::new_sub(&mut app, 0, 36, "Kick").unwrap();
        assert_eq!(target(&app, 0, 36), sub);
        assert_eq!(target(&app, 0, 38), 0);
    }
}
