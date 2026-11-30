//! The Session Player Editor's type switch between Keyboard Player, Bass Player and Drummer
//! (Logic Pro 13: the Session Player button / dialog changes the region's player; a track has
//! one instrument, so every Session Player region on the track changes with it). Bass and
//! Keyboard Players are instrument-track regions with a player; a Drummer is the track's kind.

use lg_core::TrackKind;
use lg_players::bass::BassParams;
use lg_players::keys::KeysParams;

use crate::app::App;
use crate::players::Player;

pub const COMMANDS: &[&str] = &[];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Keys,
    Bass,
    Drummer,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Keys => "Keyboard Player",
            Kind::Bass => "Bass Player",
            Kind::Drummer => "Drummer",
        }
    }
}

/// What kind of Session Player the region is, if it is one.
pub fn kind_of(app: &App, t: usize, r: usize) -> Option<Kind> {
    match app.players.get(&(t, r)) {
        Some(Player::Keys(_)) => Some(Kind::Keys),
        Some(Player::Bass(_)) => Some(Kind::Bass),
        None => app.project.as_ref()?.tracks.get(t).filter(|tr| tr.kind == TrackKind::Drummer && r < tr.regions.len()).map(|_| Kind::Drummer),
    }
}

fn pending_id() -> egui::Id {
    egui::Id::new("lg-spswitch")
}

/// The editor's pop-ups ask for a switch (done at the start of the next editor frame, so the
/// pop-up's own copy of the settings doesn't overwrite it).
pub fn request(ctx: &egui::Context, to: Kind) {
    ctx.data_mut(|d| d.insert_temp(pending_id(), to));
}

/// Does a requested switch on the selected region's track; true when it changed something.
pub fn apply_pending(app: &mut App, ctx: &egui::Context) -> bool {
    let Some(to) = ctx.data_mut(|d| d.remove_temp::<Kind>(pending_id())) else { return false };
    let Some((t, r)) = app.selected_region else { return false };
    switch(app, t, r, to)
}

/// Changes the Session Player regions of `t` to `to` (the region `r` being edited; the others
/// follow, as the track has one instrument). One undo step.
pub fn switch(app: &mut App, t: usize, r: usize, to: Kind) -> bool {
    if kind_of(app, t, r).is_none_or(|k| k == to) {
        return false;
    }
    let Some(n) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.regions.len()) else { return false };
    let regions: Vec<usize> = (0..n).filter(|&k| kind_of(app, t, k).is_some()).collect();
    app.checkpoint("Change Session Player");
    let old_default = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
    for &k in &regions {
        // the region's own player data goes with the old type
        app.players.remove(&(t, k));
        app.drum_params.remove(&(t, k));
        app.spdrum.manual.remove(&(t, k));
        app.spx.hands.remove(&(t, k));
        app.spx.patterns.remove(&(t, k));
        app.spx.follow_track.remove(&(t, k));
        match to {
            Kind::Keys => {
                app.players.insert((t, k), Player::Keys(KeysParams::default()));
            }
            Kind::Bass => {
                app.players.insert((t, k), Player::Bass(BassParams::default()));
            }
            Kind::Drummer => {
                app.drum_params.insert((t, k), crate::drummer::Params::default());
            }
        }
    }
    let new_name = match to {
        Kind::Keys => "Keyboard Player".to_string(),
        Kind::Bass => "Bass Player".to_string(),
        Kind::Drummer => crate::drummer::Params::default().character().name.to_string(),
    };
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        tr.kind = if to == Kind::Drummer { TrackKind::Drummer } else { TrackKind::Instrument };
        // (a track still named for its old player is named for the new one)
        let was_default = ["Keyboard Player", "Bass Player"].contains(&old_default.as_str()) || lg_players::character::Character::find(&old_default).is_some();
        if was_default {
            tr.name = new_name;
        }
        for &k in &regions {
            if let Some(rg) = tr.regions.get_mut(k) {
                rg.ext.events.clear();
            }
        }
    }
    match to {
        Kind::Keys | Kind::Bass => {
            let keys = to == Kind::Keys;
            // (Keyboard Player: Studio Piano, Bass Player: Studio Bass)
            let (inst, prog) = crate::spx::player_type_instrument(keys);
            app.instrument_choice.insert(t, inst.into());
            if let Some(p) = app.programs.get_mut(t) {
                *p = prog;
            }
            for &k in &regions {
                crate::spx::init_region_chords(app, t, k);
                crate::players::regenerate(app, t, k);
            }
        }
        Kind::Drummer => {
            if let Some(p) = app.programs.get_mut(t) {
                *p = 0;
            }
            for &k in &regions {
                crate::drummer::regenerate(app, t, k);
            }
        }
    }
    app.dirty = true;
    app.load_engine();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_track_switches_between_the_three_players() {
        let mut app = crate::tm::test_app();
        crate::players::new_track(&mut app, true);
        let t = app.selected_track.unwrap();
        assert_eq!(kind_of(&app, t, 0), Some(Kind::Keys));
        assert!(!switch(&mut app, t, 0, Kind::Keys), "already one");
        assert!(switch(&mut app, t, 0, Kind::Drummer));
        assert_eq!(kind_of(&app, t, 0), Some(Kind::Drummer));
        assert!(app.players.get(&(t, 0)).is_none());
        let tr = &app.project.as_ref().unwrap().tracks[t];
        assert_eq!(tr.kind, TrackKind::Drummer);
        assert!(!tr.regions[0].notes.is_empty(), "the drummer played the region");
        assert!(switch(&mut app, t, 0, Kind::Bass));
        assert!(matches!(app.players.get(&(t, 0)), Some(Player::Bass(_))));
        let tr = &app.project.as_ref().unwrap().tracks[t];
        assert_eq!(tr.kind, TrackKind::Instrument);
        assert_eq!(tr.name, "Bass Player");
        assert!(!tr.regions[0].notes.is_empty());
    }
}
