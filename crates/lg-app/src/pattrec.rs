//! Live recording into a pattern cell (Logic Pro 13, Step Sequencer: "For a pattern cell, live
//! recording continues until the cell stops"). A pattern region records while the project plays
//! through the region; a pattern cell has no place on the timeline, so the Cell Editor's Step
//! Sequencer follows the cell's own playback: the position inside the cell, looping with it,
//! until the cell stops (stopped, replaced by another cell on the track, or the transport
//! stops).

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// The cell position (cell ticks) the playing cell `c` (started at song tick `start`, playing
/// from `from`) has reached at song tick `pos`; None once it has stopped (`stop`: the tick it
/// was set to stop at) or never was playing.
pub fn tick_in(c: &crate::liveloops::Cell, from: Option<u32>, start: u32, stop: Option<u32>, pos: u32) -> Option<u32> {
    if stop.is_some_and(|s| pos >= s) || pos < start {
        return None;
    }
    let c = from.map_or_else(|| c.clone(), |f| crate::liveloops::with_from(c, f));
    crate::liveloops::cell_pos(&c, None, start, pos)
}

/// For the pattern cell the Cell Editor shows on track `t`: its position now while it plays,
/// else None (Live Record then waits for the cell to start again).
pub fn cell_tick(app: &App, t: usize) -> Option<u32> {
    let key = crate::celledit::current(app).filter(|k| k.0 == t)?;
    let play = app.live_loops.plays.get(&t)?;
    let (sc, start, stop) = play.current?;
    if sc != key.1 || !app.engine.lock().map(|e| e.playing).unwrap_or(false) {
        return None;
    }
    let cell = app.live_loops.cells.get(&key)?;
    tick_in(cell, play.from, start, stop, app.position() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liveloops::Cell;

    #[test]
    fn recording_follows_the_cell_until_it_stops() {
        let c = Cell { length: 3840, looped: true, ..Default::default() };
        // started at bar 2: its first pass, then the loop again
        assert_eq!(tick_in(&c, None, 3840, None, 3840 + 960), Some(960));
        assert_eq!(tick_in(&c, None, 3840, None, 3840 + 3840 + 480), Some(480));
        // before it starts, and after it was set to stop
        assert_eq!(tick_in(&c, None, 3840, None, 100), None);
        assert_eq!(tick_in(&c, None, 3840, Some(7680), 7680), None);
        // a cell that doesn't loop ends by itself
        let once = Cell { looped: false, ..c };
        assert_eq!(tick_in(&once, None, 0, None, 3840 + 10), None);
    }

    #[test]
    fn no_cell_no_tick() {
        let app = crate::tm::test_app();
        assert_eq!(cell_tick(&app, 0), None);
    }
}
