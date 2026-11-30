//! Novation Launchpad as a Live Loops controller (Logic's Launchpad module): the 8 x 8 pad grid
//! triggers cells (column = channel strip, row = scene), the scene buttons in the ninth column
//! trigger scenes, and the pads light with each cell's state (empty, has a cell, queued, playing).
//!
//! Group and device parameters: Live Loops Column Bank (the group's horizontal banking: the first
//! channel strip the columns control), Live Loops Scene Offset (per device: the first scene its rows
//! control; a device added to a group after a loop-triggering one starts after the scenes of the
//! devices before it), Launchpad Orientation (the grid rotated 90 degrees left or right). Several
//! Launchpads of a group all control channel strips 1 to 8 (plus the Column Bank) whatever their
//! scene offset. Device parameters are kept with the group's parameters (surfext gx) under
//! "<name> <column of the device in its group>", so they save with the control surface setup.

use crate::app::App;
use crate::surfaces::Model;

pub const COMMANDS: &[&str] = &[];

pub const SCENE_OFFSET: &str = "Live Loops Scene Offset";
pub const ORIENTATION: &str = "Launchpad Orientation";
pub const ORIENTATIONS: [&str; 3] = ["Normal", "Rotated Left", "Rotated Right"];

/// What a pad is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pad {
    /// A cell: channel strip (track) and scene.
    Cell(usize, usize),
    Scene(usize),
}

fn key(name: &str, col: usize) -> String {
    format!("{name} {col}")
}

/// The first scene device `d`'s rows control: its Live Loops Scene Offset when set, else eight
/// scenes for each Launchpad before it in its group.
pub fn scene_offset(app: &App, d: usize) -> i32 {
    let s = &app.hub.surf;
    let dev = &s.devices[d];
    if crate::surfext::gx_is_set(app, dev.row, &key(SCENE_OFFSET, dev.col)) {
        return crate::surfext::gx(app, dev.row, &key(SCENE_OFFSET, dev.col)).max(0);
    }
    8 * s.devices.iter().filter(|o| o.row == dev.row && o.col < dev.col && o.model == Model::Launchpad).count() as i32
}

pub fn set_scene_offset(app: &mut App, d: usize, v: i32) {
    let dev = app.hub.surf.devices[d].clone();
    crate::surfext::set_gx(app, dev.row, &key(SCENE_OFFSET, dev.col), v.max(0));
}

pub fn orientation(app: &App, d: usize) -> i32 {
    let dev = &app.hub.surf.devices[d];
    crate::surfext::gx(app, dev.row, &key(ORIENTATION, dev.col)).clamp(0, 2)
}

pub fn set_orientation(app: &mut App, d: usize, v: i32) {
    let dev = app.hub.surf.devices[d].clone();
    crate::surfext::set_gx(app, dev.row, &key(ORIENTATION, dev.col), v.clamp(0, 2));
}

/// The grid position (row, column; the scene column is 8) of a Launchpad note, as the grid shows
/// it after the orientation turns it.
pub fn grid_of(note: u8, orientation: i32) -> Option<(usize, usize)> {
    let (r, c) = ((note / 16) as usize, (note % 16) as usize);
    if r > 7 || c > 8 {
        return None;
    }
    if c == 8 {
        return Some((r, 8));
    }
    Some(match orientation {
        1 => (7 - c, r),
        2 => (c, 7 - r),
        _ => (r, c),
    })
}

/// The note of a grid position (the inverse of grid_of).
pub fn note_of(pos: (usize, usize), orientation: i32) -> u8 {
    let (r, c) = pos;
    if c == 8 {
        return (r * 16 + 8) as u8;
    }
    let (pr, pc) = match orientation {
        1 => (c, 7 - r),
        2 => (7 - c, r),
        _ => (r, c),
    };
    (pr * 16 + pc) as u8
}

/// What a note controls on device `d`.
pub fn pad(app: &App, d: usize, note: u8) -> Option<Pad> {
    let (r, c) = grid_of(note, orientation(app, d))?;
    let scene = (scene_offset(app, d) as usize) + r;
    if c == 8 {
        return Some(Pad::Scene(scene));
    }
    let row = app.hub.surf.devices[d].row;
    let strip = crate::surfext::gx(app, row, "Live Loops Column Bank").max(0) as usize + c;
    Some(Pad::Cell(strip, scene))
}

/// A message from Launchpad `d`: a pad pressed triggers its cell or scene.
pub fn input(app: &mut App, d: usize, bytes: &[u8]) {
    if bytes.len() < 3 || bytes[0] & 0xF0 != 0x90 || bytes[2] == 0 {
        return;
    }
    match pad(app, d, bytes[1]) {
        Some(Pad::Cell(t, s)) => crate::liveloops::trigger(app, t, s, false),
        Some(Pad::Scene(s)) => crate::liveloops::trigger_scene(app, s),
        None => {}
    }
}

/// A pad's colour (Launchpad velocity: red bits 0-1, green bits 4-5, 0x0C: normal).
pub const OFF: u8 = 0x0C;
pub const HAS: u8 = 0x0D;
pub const QUEUED: u8 = 0x3F;
pub const PLAYING: u8 = 0x3C;
pub const RECORDING: u8 = 0x0F;
pub const SCENE_HAS: u8 = 0x1C;

fn colour(app: &App, p: Pad) -> u8 {
    let ll = &app.live_loops;
    match p {
        Pad::Cell(t, s) => {
            if ll.rec.is_some_and(|r| r.track == t && r.scene == s) {
                return RECORDING;
            }
            let play = ll.plays.get(&t);
            if play.and_then(|p| p.current).is_some_and(|c| c.0 == s) {
                PLAYING
            } else if play.and_then(|p| p.next).is_some_and(|n| n.0 == s) {
                QUEUED
            } else if ll.cells.contains_key(&(t, s)) {
                HAS
            } else {
                OFF
            }
        }
        Pad::Scene(s) => {
            if ll.focused_scene == Some(s) {
                PLAYING
            } else if ll.cells.keys().any(|k| k.1 == s) {
                SCENE_HAS
            } else {
                OFF
            }
        }
    }
}

/// The pad lights of Launchpad `d`: (note, velocity) for all 72 pads.
pub fn leds(app: &App, d: usize) -> Vec<(u8, u8)> {
    let o = orientation(app, d);
    let mut v = Vec::new();
    for r in 0..8 {
        for c in 0..9 {
            let note = note_of((r, c), o);
            v.push((note, pad(app, d, note).map_or(OFF, |p| colour(app, p))));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::Device;

    fn lp(col: usize) -> Device {
        Device { model: Model::Launchpad, in_port: format!("lp{col}"), out_port: String::new(), row: 0, col, color: 0, version: String::new(), transport_click: false, touchless: false, backlight_min: 0, serial: String::new(), touch_sens: 3, light: Default::default() }
    }

    #[test]
    fn rotation_is_reversible() {
        for o in 0..3 {
            for note in (0..8).flat_map(|r| (0..9).map(move |c| (r * 16 + c) as u8)) {
                let g = grid_of(note, o).unwrap();
                assert_eq!(note_of(g, o), note, "orientation {o}");
            }
        }
        // rotated left: the pad at the top-left corner is the grid's bottom-left
        assert_eq!(grid_of(0, 1), Some((7, 0)));
        assert_eq!(grid_of(0, 2), Some((0, 7)));
        assert_eq!(grid_of(0x08, 1), Some((0, 8)), "scene buttons stay");
        assert_eq!(grid_of(0x09, 0), None);
    }

    #[test]
    fn pads_trigger_cells_and_scenes_with_offsets() {
        let mut app = crate::tm::test_app();
        app.hub.surf.devices = vec![lp(0), lp(1)];
        app.hub.surf.groups = vec![Default::default()];
        crate::surfaces::test_prepare(&mut app);
        // the second Launchpad starts after the first one's eight scenes; both control strips 1-8
        assert_eq!(scene_offset(&app, 0), 0);
        assert_eq!(scene_offset(&app, 1), 8);
        assert_eq!(pad(&app, 0, 0x23), Some(Pad::Cell(3, 2)));
        assert_eq!(pad(&app, 1, 0x23), Some(Pad::Cell(3, 10)));
        assert_eq!(pad(&app, 1, 0x38), Some(Pad::Scene(11)));
        // an explicit Live Loops Scene Offset wins; the Column Bank shifts the columns
        set_scene_offset(&mut app, 1, 3);
        crate::surfext::set_gx(&mut app, 0, "Live Loops Column Bank", 2);
        assert_eq!(pad(&app, 1, 0x23), Some(Pad::Cell(5, 5)));
        set_orientation(&mut app, 0, 2);
        assert_eq!(pad(&app, 0, 0x00), Some(Pad::Cell(2 + 7, 0)));
        // a pad press triggers its cell (queued to start with the transport)
        set_orientation(&mut app, 0, 0);
        app.live_loops.cells.insert((2, 1), crate::liveloops::Cell::default());
        assert_eq!(colour(&app, Pad::Cell(2, 1)), HAS);
        input(&mut app, 0, &[0x90, 0x10, 127]);
        assert_ne!(colour(&app, Pad::Cell(2, 1)), HAS, "queued or playing");
        assert!(leds(&app, 0).len() == 72);
    }
}
