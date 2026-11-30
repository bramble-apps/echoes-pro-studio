//! Session Player region ▸ Convert ▸ Convert to Pattern Region, as Logic's: the performance
//! becomes pattern regions for the Step Sequencer. A pattern region holds at most four bars,
//! so a longer Session Player region becomes several pattern regions one after another, each
//! with that part's notes. One undo step.

use crate::app::App;

/// The pieces (start, length) a region at `start` of `length` ticks is cut into, each at most
/// `max` ticks.
pub fn pieces(start: u32, length: u32, max: u32) -> Vec<(u32, u32)> {
    let max = max.max(1);
    let mut v = Vec::new();
    let mut at = 0;
    while at < length.max(1) {
        let len = max.min(length.max(1) - at);
        v.push((start + at, len));
        at += len;
    }
    v
}

/// Converts the selected Session Player regions. False when none is selected.
pub fn convert(app: &mut App, ctx: &egui::Context) -> bool {
    let mut sel: Vec<(usize, usize)> = app.region_selection().into_iter().chain(app.selected_region).filter(|x| app.players.contains_key(x)).collect();
    sel.sort_unstable();
    sel.dedup();
    if sel.is_empty() {
        return false;
    }
    app.checkpoint("Convert to Pattern Region");
    let max = app.bar_ticks() * 4;
    let mut made = Vec::new();
    for (t, r) in sel {
        app.players.remove(&(t, r));
        app.spx.patterns.remove(&(t, r));
        app.spx.hands.remove(&(t, r));
        let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { continue };
        let parts = pieces(rg.start, rg.length, max);
        let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { continue };
        let mut ks = Vec::new();
        for (k, &(s, l)) in parts.iter().enumerate() {
            let mut nr = rg.clone();
            nr.start = s;
            nr.length = l;
            nr.notes = rg.notes.iter().filter(|n| n.pos >= s && n.pos < s + l).map(|n| lg_core::events::Note { len: n.len.min(s + l - n.pos), ..*n }).collect();
            if k == 0 {
                tr.regions[r] = nr;
                ks.push(r);
            } else {
                // (after the track's other regions, as Split puts its pieces)
                nr.source = None;
                tr.regions.push(nr);
                ks.push(tr.regions.len() - 1);
            }
        }
        made.extend(ks.into_iter().map(|k| (t, k)));
    }
    for &(t, k) in &made {
        crate::stepseq::convert_in_place(app, ctx, t, k);
    }
    app.selected_region = made.first().copied();
    app.selected_regions = made;
    app.after_edit();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_most_four_bars_each() {
        let bar = 3840;
        assert_eq!(pieces(0, 4 * bar, 4 * bar), vec![(0, 4 * bar)]);
        assert_eq!(pieces(bar, 10 * bar, 4 * bar), vec![(bar, 4 * bar), (5 * bar, 4 * bar), (9 * bar, 2 * bar)]);
        assert_eq!(pieces(0, 100, 4 * bar), vec![(0, 100)]);
    }

    #[test]
    fn a_long_player_region_becomes_several_pattern_regions() {
        let mut app = crate::tm::test_app();
        let ctx = app.ctx.clone();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut tr = lg_core::Track::new("Keys", lg_core::TrackKind::Instrument);
        let bar = 3840;
        let notes = (0..8).map(|b| lg_core::events::Note { pos: b * bar, len: 480, pitch: 60, velocity: 100, channel: 0, muted: false }).collect();
        tr.regions.push(lg_core::Region { name: "Player".into(), start: 0, length: 8 * bar, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(tr);
        app.after_edit();
        app.players.insert((0, 0), crate::players::Player::Keys(Default::default()));
        app.selected_region = Some((0, 0));
        let undo = app.undo.len();
        assert!(convert(&mut app, &ctx));
        assert_eq!(app.undo.len(), undo + 1, "one undo step");
        let regs = &app.project.as_ref().unwrap().tracks[0].regions;
        assert_eq!(regs.iter().map(|r| (r.start, r.length)).collect::<Vec<_>>(), vec![(0, 4 * bar), (4 * bar, 4 * bar)]);
        assert!(app.players.is_empty());
        assert!(crate::stepseq::is_pattern(&ctx, 0, 0) && crate::stepseq::is_pattern(&ctx, 0, 1));
        // the second piece plays the second half's notes
        assert_eq!(regs[1].notes.iter().filter(|n| n.pitch == 60).count(), 4);
    }
}
