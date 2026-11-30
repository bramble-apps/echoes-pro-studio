//! Logic's Bass Player and Keyboard Player (Session Players) on instrument tracks: each region's
//! settings (style, the XY pad, the knobs), its performance made by lg-players over the song's
//! chords (the Chord global track; Logic's default C – Am – F – G until chords are set), and the
//! editor for the bottom pane (Main / Details), laid out as the Drummer's.

use lg_core::TrackKind;
use lg_players::bass::BassParams;
use lg_players::chords::{parse_bars_in_key, ChordAt};
use lg_players::keys::KeysParams;
use lg_players::RegionSpec;

use crate::app::App;

/// A Session Player track's player.
#[derive(Clone, Debug, PartialEq)]
pub enum Player {
    Bass(BassParams),
    Keys(KeysParams),
}

impl Player {
    pub fn style_name(&self) -> String {
        match self {
            Player::Bass(p) => p.style.id().to_string(),
            Player::Keys(p) => p.style.id().to_string(),
        }
    }

    /// The name Logic gives a new region: the player, then the style ("Bass Player - Pop
    /// Songwriter").
    pub fn region_name(&self) -> String {
        match self {
            Player::Bass(p) => format!("{} - {}", if p.style.synth().is_some() { "Synth Bass Player" } else { "Bass Player" }, p.style.name()),
            Player::Keys(p) => format!("{} - {}", if p.style.synth().is_some() { "Synth Keyboard Player" } else { "Keyboard Player" }, p.style.name()),
        }
    }
}

/// The chords the players follow: the chord track's (one per bar from bar 1), repeated to cover
/// `until`.
pub fn chords(app: &App, until: u32) -> Vec<ChordAt> {
    if let Some(v) = crate::chordtrk::playing(app) {
        return v;
    }
    let bar = app.bar_ticks();
    let text = if app.chord_text.trim().is_empty() { "C Am F G" } else { app.chord_text.as_str() };
    let (key, minor) = crate::spx::project_key(app);
    let one = parse_bars_in_key(text, 0, bar, key, minor);
    if one.is_empty() {
        return Vec::new();
    }
    let span = one.len() as u32 * bar;
    let mut out = Vec::new();
    let mut off = 0;
    while off < until.max(span) {
        out.extend(one.iter().map(|c| ChordAt { pos: c.pos + off, ..*c }));
        off += span;
    }
    out
}

/// Makes a player region's performance (its notes, and its pitch-bend and controller events:
/// slides, the Synth Player LFO, envelope and ducking, the sustain pedal).
pub fn regenerate(app: &mut App, t: usize, r: usize) {
    let Some(mut player) = app.players.get(&(t, r)).cloned() else { return };
    // Mute Offset offsets the Studio Bass Mute slider (no effect while it's at zero)
    if let Player::Bass(b) = &mut player {
        b.studio_mute = studio_bass_mute(app, t).unwrap_or(1.0);
    }
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let ch = crate::spx::region_chords(app, t, r);
    let bpm = app.project.as_ref().map_or(120.0, |p| p.tempo as f32);
    let follow = crate::spx::follow_onsets(app, t, r);
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        let mut spec = RegionSpec::new(rg.start, rg.length, sig);
        spec.bpm = bpm;
        spec.follow = follow;
        let perf = match &player {
            Player::Bass(p) => lg_players::bass::generate_perf(p, &spec, &ch),
            Player::Keys(p) => lg_players::keys::generate_perf(p, &spec, &ch),
        };
        let mpe = matches!(&player, Player::Bass(b) if b.style.synth().is_some() && b.synth.slides.mono_mode > 0);
        rg.notes = perf.notes;
        if !mpe {
            for n in &mut rg.notes {
                n.channel = 0;
            }
        }
        let start = rg.start;
        rg.ext.events = perf.controls.iter().map(|c| lg_core::events::Control { pos: c.pos.saturating_sub(start), channel: if mpe { c.channel } else { 0 }, ..*c }).collect();
    }
    crate::spx::after_generate(app, t, r);
    app.load_engine();
}

/// Every player region again (after the chords change).
/// The track's Studio Bass Mute slider (0..1), when its instrument is Studio Bass.
pub fn studio_bass_mute(app: &App, t: usize) -> Option<f32> {
    if app.instrument_for(t).as_deref() != Some("Studio Bass") {
        return None;
    }
    let (params, vals) = crate::instwin::values(app, t)?;
    let k = params.iter().position(|p| p.name == "Mute")?;
    vals.get(k).copied()
}

pub fn regenerate_all(app: &mut App) {
    let keys: Vec<(usize, usize)> = app.players.keys().copied().collect();
    for (t, r) in keys {
        regenerate(app, t, r);
    }
}

/// File ▸ New Track ▸ Session Player ▸ Bass Player / Keyboard Player: a track with an 8-bar
/// region at the playhead's bar.
pub fn new_track(app: &mut App, keys: bool) {
    app.checkpoint(if keys { "New Keyboard Player Track" } else { "New Bass Player Track" });
    let bar = app.bar_ticks();
    let at = (app.position() as u32 / bar) * bar;
    let player = if keys { Player::Keys(KeysParams::default()) } else { Player::Bass(BassParams::default()) };
    let (name, patch) = if keys { ("Keyboard Player", "Steinway Grand Piano") } else { ("Bass Player", "Fingerstyle Bass") };
    let Some(p) = app.project.as_mut() else { return };
    let row = p.tracks.len() as u32 + 1;
    // with arrangement markers: one region per marker, its name and length (Logic's); else
    // eight bars at the playhead's bar
    let spans = region_spans(&p.arrangement, at, 8 * bar);
    let regions: Vec<lg_core::Region> = spans.iter().map(|(s, l, n)| lg_core::Region { name: n.clone().unwrap_or_else(|| player.region_name()), start: *s, length: *l, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }).collect();
    let n = regions.len();
    p.tracks.push(lg_core::Track { name: name.into(), kind: TrackKind::Instrument, channel: 0, row, regions, volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() });
    let t = p.tracks.len() - 1;
    app.programs.push(if keys { 0 } else { 33 });
    app.instrument_choice.insert(t, patch.into());
    for r in 0..n {
        app.players.insert((t, r), player.clone());
    }
    app.selected_track = Some(t);
    app.selected_region = Some((t, 0));
    app.bottom = crate::app::Bottom::PianoRoll;
    app.drum_tab = 0;
    for r in 0..n {
        crate::spx::init_region_chords(app, t, r);
        regenerate(app, t, r);
    }
}

/// A new Session Player track's regions: (start, length, name) per arrangement marker, else
/// one region of `len` at `at`.
pub fn region_spans(arrangement: &[(u32, u32, String)], at: u32, len: u32) -> Vec<(u32, u32, Option<String>)> {
    if arrangement.is_empty() {
        return vec![(at, len, None)];
    }
    arrangement.iter().filter(|a| a.1 > 0).map(|(s, l, n)| (*s, *l, Some(n.clone()))).collect()
}

/// The editor for a Bass / Keyboard Player region (spedit.rs: Logic 13's Session Player
/// Editor).
pub fn show(app: &mut App, ui: &mut egui::Ui, area: egui::Rect, t: usize, r: usize) {
    // (the type pop-up chose another Session Player: spswitch.rs)
    if crate::spswitch::apply_pending(app, ui.ctx()) {
        ui.ctx().request_repaint();
        return;
    }
    crate::spedit::show(app, ui, area, t, r);
}

#[cfg(test)]
mod tests {
    #[test]
    fn new_player_track_regions_follow_arrangement_markers() {
        assert_eq!(super::region_spans(&[], 3840, 30720), vec![(3840, 30720, None)]);
        let arr = vec![(0, 15360, "Intro".to_string()), (15360, 30720, "Verse".to_string())];
        assert_eq!(super::region_spans(&arr, 0, 1), vec![(0, 15360, Some("Intro".into())), (15360, 30720, Some("Verse".into()))]);
    }
}
