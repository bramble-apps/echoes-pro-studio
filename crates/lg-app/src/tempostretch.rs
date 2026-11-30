//! Tempo Operations ▸ Stretch Existing Tempo Changes: the new end point is a bar, an SMPTE time or
//! a Stretch percentage; changing any of the three moves the other two.

use lg_core::timeline::Map;

/// The stretch of the range `from`..`to` (ticks) that ends at `new_end`, in percent.
pub fn percent_of(from: u32, to: u32, new_end: u32) -> f64 {
    new_end.saturating_sub(from) as f64 / to.saturating_sub(from).max(1) as f64 * 100.0
}

/// The end point (ticks) of a range stretched to `pct` percent of its length (at least a tick).
pub fn end_for_percent(from: u32, to: u32, pct: f64) -> u32 {
    from + ((to.saturating_sub(from)) as f64 * pct.max(0.0) / 100.0).round().max(1.0) as u32
}

/// An SMPTE time "hh:mm:ss:ff" (also with ; or .) in seconds.
pub fn parse_smpte(t: &str, fps: f64) -> Option<f64> {
    let f: Vec<f64> = t.split([':', ';', '.']).map(|x| x.trim().parse().ok()).collect::<Option<Vec<f64>>>()?;
    (f.len() >= 3).then(|| f[0] * 3600.0 + f[1] * 60.0 + f[2] + f.get(3).copied().unwrap_or(0.0) / fps.round().max(1.0))
}

/// The end point (ticks, after `from`) that an SMPTE time names; `bar1` is the SMPTE time of bar 1.
pub fn end_for_smpte(map: &Map, text: &str, bar1: f64, fps: f64, from: u32) -> Option<u32> {
    let secs = parse_smpte(text, fps)? - bar1;
    Some((map.tick_at(secs.max(0.0)).round() as u32).max(from + 1))
}

/// The SMPTE text of a tick.
pub fn smpte_of(map: &Map, tick: u32, bar1: f64, fps: f64, drop: bool) -> String {
    crate::projsettings::smpte_text(map.secs_at(tick as f64) + bar1, fps, drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_and_end_agree() {
        assert_eq!(end_for_percent(1920, 3840, 50.0), 2880);
        assert!((percent_of(1920, 3840, 2880) - 50.0).abs() < 1e-9);
        assert_eq!(end_for_percent(0, 100, 0.0), 1, "never an empty range");
    }

    #[test]
    fn an_smpte_end_point_becomes_a_tick_and_back() {
        let m = Map::tempo(120.0);
        // 120 bpm: a second is two quarters
        let t = end_for_smpte(&m, "00:00:02:00", 0.0, 25.0, 0).unwrap();
        assert_eq!(t, 4 * 960);
        assert_eq!(smpte_of(&m, t, 0.0, 25.0, false), "00:00:02:00");
        // bar 1 at 01:00:00:00: the same text names the very start
        assert_eq!(end_for_smpte(&m, "01:00:02:00", 3600.0, 25.0, 0).unwrap(), 4 * 960);
        assert!(end_for_smpte(&m, "nonsense", 0.0, 25.0, 0).is_none());
    }
}
