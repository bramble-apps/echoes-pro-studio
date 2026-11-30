//! Fades on a marquee selection (Apply Last Edited Fade Again with a marquee): the marquee's
//! borders say what is made on each track it covers, as in Logic:
//! - it encloses one junction of two adjacent regions: an equal-power crossfade across the
//!   marquee, its pivot on the junction;
//! - it starts inside a region and reaches its end (or encloses the end, a gap following): a
//!   fade-out from the marquee start to the region end;
//! - it encloses a region start (after a gap) or starts at it, ending inside: a fade-in from
//!   the region start to the marquee end.

use crate::app::App;
use crate::audioedit;
use lg_audio::fade::FadeType;

/// What one marquee makes on a track (region indices, ticks).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plan {
    Out { r: usize, from: u32 },
    In { r: usize, to: u32 },
    Cross { a: usize, b: usize, from: u32, to: u32 },
}

/// Regions closer than this count as adjacent.
const TOUCH: u32 = 2;

/// The fades a marquee `from..to` makes on a track's audio regions: (index, start, end).
pub fn plan(regions: &[(usize, u32, u32)], from: u32, to: u32) -> Vec<Plan> {
    let mut rs = regions.to_vec();
    rs.sort_by_key(|x| x.1);
    let mut out = Vec::new();
    let (mut done_out, mut done_in) = (Vec::new(), Vec::new());
    for w in rs.windows(2) {
        let (a, b) = (w[0], w[1]);
        let junction = b.1;
        if a.2 + TOUCH >= b.1 && a.2 <= b.1 + TOUCH && from < junction && to > junction && from >= a.1 && to <= b.2 {
            out.push(Plan::Cross { a: a.0, b: b.0, from, to });
            done_out.push(a.0);
            done_in.push(b.0);
        }
    }
    for &(r, s, e) in &rs {
        if !done_out.contains(&r) && from > s && from < e && to >= e {
            out.push(Plan::Out { r, from });
        }
        if !done_in.contains(&r) && from <= s && to > s && to < e {
            out.push(Plan::In { r, to });
        }
    }
    out
}

fn ms(app: &App, a: u32, b: u32) -> u16 {
    ((app.seconds_at(b as f64) - app.seconds_at(a as f64)) * 1000.0).round().clamp(1.0, u16::MAX as f64) as u16
}

/// A crossfade over `from..to` with its pivot on the junction of `a` and `b`: `a` runs on to
/// `to`, `b` starts at `from` (as far as their files have audio), both fade over the overlap.
fn cross(app: &mut App, t: usize, a: usize, b: usize, from: u32, to: u32) {
    let Some(tr) = app.project.as_ref().map(|p| &p.tracks[t]) else { return };
    let (ra, rb) = (tr.regions[a].clone(), tr.regions[b].clone());
    let (Some(fa), Some(fb)) = (ra.audio.as_ref().map(|x| x.file.clone()), rb.audio.as_ref().map(|x| x.file.clone())) else { return };
    let (xa, xb) = (audioedit::extras(app, t, a), audioedit::extras(app, t, b));
    let junction = rb.start;
    let secs = |x: u32, y: u32| app.seconds_at(y as f64) - app.seconds_at(x as f64);
    let ticks_in = |at: u32, s: f64| -> u32 {
        // ticks covering `s` seconds from `at`
        let t0 = app.seconds_at(at as f64);
        let mut lo = 0u32;
        let mut hi = to.saturating_sub(from).max(1) * 2;
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if app.seconds_at((at + mid) as f64) - t0 <= s + 1e-9 {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    };
    let (Some((rate_a, len_a)), Some((rate_b, _))) = (crate::regionops::file_info_pub(app, &fa), crate::regionops::file_info_pub(app, &fb)) else { return };
    // room in the files: after a's end, before b's start
    let room_a = (len_a - xa.offset as f64 / rate_a as f64 - secs(ra.start, ra.start + ra.length)).max(0.0);
    let room_b = xb.offset as f64 / rate_b as f64;
    let want_a = secs(junction, to).min(room_a);
    let want_b = secs(from, junction).min(room_b);
    let (da, db) = (ticks_in(ra.start + ra.length, want_a), ticks_in(from, want_b).min(junction.saturating_sub(from)));
    let db_secs = secs(junction - db, junction);
    if let Some(tr) = app.project.as_mut().map(|p| &mut p.tracks[t]) {
        tr.regions[a].length += da;
        tr.regions[b].start -= db;
        tr.regions[b].length += db;
    }
    let mut nb = xb.clone();
    nb.offset = nb.offset.saturating_sub((db_secs * rate_b as f64) as usize);
    let mut na = xa.clone();
    let len = ms(app, junction - db, (ra.start + ra.length + da).max(junction)).max(1);
    lg_audio::fade::crossfade(&mut na.fades, &mut nb.fades, len, FadeType::EqP);
    audioedit::set_extras(app, t, a, na);
    audioedit::set_extras(app, t, b, nb);
}

/// Apply Last Edited Fade Again on the marquee: Out or EqP Crossfade per track, the curve of
/// the last fade edited (0 when none). False without a marquee or anything to fade.
pub fn apply(app: &mut App, curve: i8) -> bool {
    let Some(m) = app.ta.regions.marquee.clone() else { return false };
    let mut work = Vec::new();
    for &t in &m.tracks {
        let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { continue };
        let rs: Vec<(usize, u32, u32)> = tr.regions.iter().enumerate().filter(|(_, r)| r.audio.is_some()).map(|(k, r)| (k, r.start, r.start + r.length)).collect();
        for p in plan(&rs, m.from, m.to) {
            work.push((t, p));
        }
    }
    if work.is_empty() {
        return false;
    }
    audioedit::checkpoint(app, "Apply Last Edited Fade Again");
    for (t, p) in work {
        match p {
            Plan::Out { r, from } => {
                let end = app.project.as_ref().map_or(0, |p| p.tracks[t].regions[r].start + p.tracks[t].regions[r].length);
                let mut x = audioedit::extras(app, t, r);
                x.fades.out_ms = ms(app, from, end);
                x.fades.out_type = FadeType::Out;
                x.fades.out_curve = curve;
                audioedit::set_extras(app, t, r, x);
            }
            Plan::In { r, to } => {
                let start = app.project.as_ref().map_or(0, |p| p.tracks[t].regions[r].start);
                let mut x = audioedit::extras(app, t, r);
                x.fades.in_ms = ms(app, start, to);
                x.fades.in_type = FadeType::Out;
                x.fades.in_curve = curve;
                audioedit::set_extras(app, t, r, x);
            }
            Plan::Cross { a, b, from, to } => cross(app, t, a, b, from, to),
        }
    }
    app.after_edit();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marquee_over_a_region_end_and_a_gap_is_a_fade_out() {
        // region 0..1000, gap, region 2000..3000
        let rs = [(0, 0, 1000), (1, 2000, 3000)];
        assert_eq!(plan(&rs, 600, 1500), vec![Plan::Out { r: 0, from: 600 }]);
        // ending exactly at the region end
        assert_eq!(plan(&rs, 600, 1000), vec![Plan::Out { r: 0, from: 600 }]);
    }

    #[test]
    fn marquee_over_a_region_start_after_a_gap_is_a_fade_in() {
        let rs = [(0, 0, 1000), (1, 2000, 3000)];
        assert_eq!(plan(&rs, 1500, 2400), vec![Plan::In { r: 1, to: 2400 }]);
        assert_eq!(plan(&rs, 2000, 2400), vec![Plan::In { r: 1, to: 2400 }], "starting at the region start");
        // across the gap: both
        assert_eq!(plan(&rs, 600, 2400), vec![Plan::Out { r: 0, from: 600 }, Plan::In { r: 1, to: 2400 }]);
    }

    #[test]
    fn marquee_over_a_junction_is_an_equal_power_crossfade() {
        let rs = [(1, 1000, 2000), (0, 0, 1000)];
        assert_eq!(plan(&rs, 700, 1200), vec![Plan::Cross { a: 0, b: 1, from: 700, to: 1200 }]);
        // inside one region: nothing
        assert!(plan(&rs, 100, 900).is_empty());
    }
}
