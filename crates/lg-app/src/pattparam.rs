//! A pattern region's and pattern cell's own settings in the Region inspector and Cell
//! inspector (Logic Pro 13: "Pattern region and cell parameters appear in the Region inspector
//! and Cell inspector"): the pattern's Step Rate and Playback mode, the same values the Step
//! Sequencer's pattern controls change.

use crate::app::App;
use crate::stepseq::{Play, StepPattern, RATES};

pub const COMMANDS: &[&str] = &[];

pub fn rate_names() -> Vec<&'static str> {
    RATES.iter().map(|r| r.0).collect()
}

pub fn play_names() -> Vec<&'static str> {
    Play::ALL.iter().map(|p| p.name()).collect()
}

/// (Step Rate index, Playback index) of a pattern.
pub fn indices(p: &StepPattern) -> (usize, usize) {
    (RATES.iter().position(|r| r.1 == p.rate).unwrap_or(6), Play::ALL.iter().position(|x| *x == p.play).unwrap_or(0))
}

pub fn set_rate(p: &mut StepPattern, i: usize) {
    if let Some(r) = RATES.get(i) {
        p.rate = r.1;
    }
}

pub fn set_play(p: &mut StepPattern, i: usize) {
    if let Some(x) = Play::ALL.get(i) {
        p.play = *x;
    }
}

/// A pattern region's settings for the Region inspector.
pub fn region_get(ctx: &egui::Context, t: usize, r: usize) -> Option<(usize, usize)> {
    crate::stepseq::with_pattern(ctx, t, r, |p| indices(p))
}

/// Changes every pattern region among `regions` (one undo step), their notes made again.
pub fn region_set(app: &mut App, ctx: &egui::Context, regions: &[(usize, usize)], f: impl Fn(&mut StepPattern)) {
    crate::audioedit::checkpoint(app, "Region Parameter");
    for &(t, r) in regions {
        if crate::stepseq::with_pattern(ctx, t, r, |p| f(p)).is_some() {
            crate::stepseq::rerender(app, ctx, t, r);
        }
    }
    app.after_edit();
}

/// A pattern cell's settings for the Cell inspector.
pub fn cell_get(c: &crate::liveloops::Cell) -> Option<(usize, usize)> {
    match &c.kind {
        crate::cellkinds::Kind::Pattern(text) => crate::stepseq::from_text(text).map(|p| indices(&p)),
        _ => None,
    }
}

/// Edits the pattern a cell holds (its notes are made again by the caller).
pub fn cell_edit(c: &mut crate::liveloops::Cell, f: impl FnOnce(&mut StepPattern)) {
    if let crate::cellkinds::Kind::Pattern(text) = &c.kind {
        if let Some(mut p) = crate::stepseq::from_text(text) {
            f(&mut p);
            c.kind = crate::cellkinds::Kind::Pattern(crate::stepseq::to_text(&p));
        }
    }
}

pub fn cell_set_rate(c: &mut crate::liveloops::Cell, i: usize) {
    cell_edit(c, |p| set_rate(p, i));
}

pub fn cell_set_play(c: &mut crate::liveloops::Cell, i: usize) {
    cell_edit(c, |p| set_play(p, i));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_and_playback_round_trip_through_a_cell() {
        let app = crate::tm::test_app();
        let p = crate::stepseq::fresh_pattern(&app, 0);
        let mut c = crate::liveloops::Cell { kind: crate::cellkinds::Kind::Pattern(crate::stepseq::to_text(&p)), length: 3840, ..Default::default() };
        let (ri, pi) = cell_get(&c).unwrap();
        assert_eq!(pi, 0);
        let eighth = RATES.iter().position(|r| r.0 == "/8").unwrap();
        assert_ne!(ri, eighth);
        cell_set_rate(&mut c, eighth);
        cell_set_play(&mut c, 2);
        assert_eq!(cell_get(&c), Some((eighth, 2)));
        // a MIDI cell has no pattern settings
        c.kind = crate::cellkinds::Kind::Midi;
        assert_eq!(cell_get(&c), None);
    }

    #[test]
    fn indices_of_an_unusual_rate_fall_back_to_sixteenths() {
        let mut p = StepPattern::melodic();
        p.rate = 7;
        assert_eq!(indices(&p).0, 6);
    }
}
