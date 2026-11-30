//! Tests of Ultrabeat's step automation beyond the first four lanes (every automatable
//! parameter of a sound can have a lane), of old four-lane patterns loading unchanged, and of
//! the pattern export (swing, step automation and accents as polyphonic aftertouch).
//! The lane data itself lives in `ultrabeat_seq::Cell` (`ext`), the engine side in
//! `ultrabeat::step_lanes`, the export in `Ultrabeat::pattern_export`.

#[cfg(test)]
mod tests {
    use crate::ultrabeat::{self as ub, cell_id, ext_id, step_lanes, vid, Cell, Ultrabeat};
    use lg_dsp::Plugin;

    fn autos() -> Vec<u32> {
        (0..256).filter(|&k| ub::automatable(k)).collect()
    }

    fn setcell(u: &mut Ultrabeat, p: usize, v: usize, f: impl FnOnce(&mut Cell)) {
        let mut c = u.cell(p, v).clone();
        f(&mut c);
        for (id, x) in u.cell_pairs(p, v, &c) {
            u.set(id, x);
        }
    }

    #[test]
    fn every_automatable_parameter_gets_a_lane() {
        let ks = autos();
        assert!(ks.len() > 20, "{}", ks.len());
        let mut c = Cell::default();
        for &k in &ks {
            let l = c.lane_for(k).expect("a lane for every automatable parameter");
            c.set_off(l, 3, 5);
            assert_eq!(c.lane_param(l) as u32, k + 1);
        }
        assert_eq!(c.lane_slots(), ks.len().max(4));
        // asking again gives the same lane; each lane keeps its own offsets
        for (n, &k) in ks.iter().enumerate() {
            assert_eq!(c.lane_index(k), Some(n));
            assert_eq!(c.off(n, 3), 5);
            assert_eq!(c.off(n, 4), 0);
        }
        // the words give the same cell back
        let mut d = Cell::default();
        for w in 0..64 {
            d.set_word(w, c.word(w));
        }
        for e in 0..c.ext.len() {
            for j in 0..10 {
                d.set_ext_word(e, j, c.ext_word(e, j));
            }
        }
        assert_eq!(d, c);
    }

    #[test]
    fn extra_lanes_delete_mute_solo_and_reuse() {
        let ks = autos();
        let mut c = Cell::default();
        for &k in ks.iter().take(7) {
            c.lane_for(k).unwrap();
        }
        c.set_off(5, 0, 9);
        c.set_off(6, 0, 4);
        assert!(c.lane_heard(5) && c.lane_heard(6));
        c.toggle_mute(5);
        assert!(c.lane_muted(5) && !c.lane_heard(5) && c.lane_heard(6));
        c.toggle_mute(5);
        c.toggle_solo(6);
        assert!(c.lane_soloed(6) && c.lane_heard(6) && !c.lane_heard(5) && !c.lane_heard(0));
        c.toggle_solo(6);
        c.delete_lane(6);
        assert_eq!(c.lane_slots(), 6, "trailing empty lanes are dropped");
        c.delete_lane(4);
        assert_eq!(c.lane_param(4), 0);
        assert_eq!(c.lane_for(ks[10]), Some(4), "an emptied lane is reused");
        c.zero_lane(5);
        assert_eq!(c.off(5, 0), 0);
        for l in (0..c.lane_slots()).rev() {
            c.delete_lane(l);
        }
        assert!(c.is_empty());
    }

    #[test]
    fn many_lanes_reach_the_hit_and_the_saved_state() {
        let ks = autos();
        let mut u = Ultrabeat::new(48000.0);
        let n = 12;
        setcell(&mut u, 0, 0, |c| {
            c.set_trig(2, true);
            for &k in ks.iter().take(n) {
                let l = c.lane_for(k).unwrap();
                c.set_off(l, 2, 3);
            }
        });
        let hit = step_lanes(u.cell(0, 0), 2);
        assert_eq!(hit.iter().count(), n);
        assert_eq!(step_lanes(u.cell(0, 0), 3).iter().count(), 0);
        // saved and loaded into a new instance
        let saved: Vec<(u32, f32)> = u.params().iter().map(|p| (p.id, u.get(p.id))).collect();
        assert!(saved.iter().any(|(id, _)| *id >= ub::EXT_BASE));
        let mut v = Ultrabeat::new(48000.0);
        for (id, x) in &saved {
            v.set(*id, *x);
        }
        assert_eq!(v.cell(0, 0), u.cell(0, 0));
        assert_eq!(ub::EXT_BASE.min(ub::PAT_BASE + 48), ub::PAT_BASE + 48, "new ids come after the old ones");
    }

    #[test]
    fn old_four_lane_patterns_still_load() {
        // a cell as the four-lane format saved it: words 16.. hold lane, then 8 words of offsets
        let (k, lane) = (ub::F_CUT, 1usize);
        let mut u = Ultrabeat::new(48000.0);
        let base = 16 + lane * 9;
        u.set(cell_id(1, 2, 0), 1.0); // step 0 trigger
        u.set(cell_id(1, 2, base), (k + 1) as f32);
        let packed = 4u32 | (63u32 << 6) | (31u32 << 18); // offsets 4, -1, 0, 31
        u.set(cell_id(1, 2, base + 1), packed as f32);
        u.set(cell_id(1, 2, 52), 0.0);
        let c = u.cell(1, 2);
        assert!(c.trig(0));
        assert_eq!(c.lane[lane], (k + 1) as u8);
        assert_eq!(&c.offs[lane][..4], &[4, -1, 0, 31]);
        assert!(c.ext.is_empty());
        assert_eq!(c.lane_index(k), Some(lane));
        assert_eq!(c.words()[base], (k + 1) as f32);
        assert_eq!(c.words()[base + 1], packed as f32);
        // no extra-lane words are written for it
        assert!(u.cell_pairs(1, 2, c).is_empty());
        assert_eq!(u.get(ext_id(1, 2, 0, 0)), 0.0);
        let hit = step_lanes(c, 0);
        assert_eq!(hit.iter().count(), 1);
    }

    #[test]
    fn export_has_swing_automation_and_accent_aftertouch() {
        let mut u = Ultrabeat::new(48000.0);
        u.set(vid(0, ub::ACC_EN), 1.0);
        u.set(vid(0, ub::SWING_EN), 1.0);
        u.set(ub::G_SWING, 0.5);
        u.set(ub::pat_len_id(0), 8.0);
        // parameters whose value isn't at an end of its range, so an offset shows
        let ks: Vec<u32> = autos().into_iter().filter(|&k| ub::vspec(k).is_some_and(|s| (s.def - s.min) / (s.max - s.min) > 0.2 && (s.max - s.def) / (s.max - s.min) > 0.2)).collect();
        assert!(ks.len() >= 6);
        setcell(&mut u, 0, 0, |c| {
            c.set_trig(0, true);
            c.set_trig(1, true);
            c.set_accent(1, true);
            for &k in ks.iter().take(6) {
                let l = c.lane_for(k).unwrap();
                c.set_off(l, 1, 10);
            }
        });
        let ex = u.pattern_export(0);
        assert_eq!(ex.notes, u.pattern_notes(0));
        assert_eq!(ex.accents.len(), 1);
        assert_eq!(ex.accents[0].1, 36);
        assert!(ex.accents[0].2 > 64);
        assert_eq!(ex.accents[0].0, ex.notes[1].0, "the accent sits on its (swung) note");
        assert!(ex.notes[1].0 > u.step_beats(0), "swing moves the off-beat later");
        assert_eq!(ex.auto.len(), 6, "a lane per automated parameter, past the fourth too");
        for (id, pts) in &ex.auto {
            assert!((vid(0, 0)..vid(0, 0) + 256).contains(id));
            // the value changes on step 1 and goes back on step 2
            assert_eq!(pts.len(), 3, "{pts:?}");
            assert_ne!(pts[0].1, pts[1].1);
            assert_eq!(pts[0].1, pts[2].1);
            assert_eq!(pts[1].0, ex.notes[1].0);
        }
        // a muted lane isn't exported
        setcell(&mut u, 0, 0, |c| c.toggle_mute(0));
        assert_eq!(u.pattern_export(0).auto.len(), 5);
        // no accent flag, no aftertouch
        u.set(vid(0, ub::ACC_EN), 0.0);
        assert!(u.pattern_export(0).accents.is_empty());
    }
}
