//! The granular element's loop mode: where grains are taken from. The source's playback
//! position moves with Speed; the Loop Mode (None, Continuous, Sustain, Forward/Back, Start/End,
//! Start/Length, All) and the loop points decide what happens at the loop end. Each time the
//! position goes round the loop the taps start over (a looped area retriggers its taps).

/// The position after one step (`d`: its move this block, as a fraction of the sample; speed
/// sign included): (position, direction, went round the loop).
/// `mode` is the Loop Mode, `ls`/`le` the loop points (0–1), `held` the key is down.
pub fn step(pos: f32, dir: f32, d: f32, mode: u8, ls: f32, le: f32, held: bool) -> (f32, f32, bool) {
    let (ls, le) = {
        let a = ls.clamp(0.0, 1.0);
        let b = le.clamp(0.0, 1.0);
        if mode == 6 { (0.0, 1.0) } else { (a.min(b), a.max(b)) }
    };
    let looping = match mode {
        0 => false,
        2 => held,
        _ => true,
    };
    let span = (le - ls).max(1e-4);
    let mut dir = if dir < 0.0 { -1.0 } else { 1.0 };
    let mv = d * dir;
    let mut p = pos + mv;
    let mut wrapped = false;
    if !looping {
        // runs on to the end (or the start, backwards) and stays there
        return (p.clamp(0.0, 1.0), dir, false);
    }
    if mode == 3 {
        // forward / back: bounces between the loop points
        for _ in 0..4 {
            if p > le && pos <= le + 1e-6 {
                p = le - (p - le);
                dir = -1.0;
                wrapped = true;
            } else if p < ls && pos >= ls - 1e-6 {
                p = ls + (ls - p);
                dir = 1.0;
            } else {
                break;
            }
        }
        return (p.clamp(0.0, 1.0), dir, wrapped);
    }
    if mv >= 0.0 && p > le && pos <= le {
        p = ls + (p - le) % span;
        wrapped = true;
    } else if mv < 0.0 && p < ls && pos >= ls {
        p = le - (ls - p) % span;
        wrapped = true;
    } else if p > 1.0 || p < 0.0 {
        p = p.rem_euclid(1.0);
        wrapped = true;
    }
    (p, dir, wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_runs_to_the_end_and_stays() {
        let (p, _, w) = step(0.95, 1.0, 0.2, 0, 0.2, 0.6, true);
        assert_eq!(p, 1.0);
        assert!(!w);
    }

    #[test]
    fn continuous_wraps_in_the_loop() {
        let (p, _, w) = step(0.55, 1.0, 0.1, 1, 0.2, 0.6, true);
        assert!(w);
        assert!((p - 0.25).abs() < 1e-5, "{p}");
        // before the loop it plays on into it
        let (p, _, w) = step(0.1, 1.0, 0.05, 1, 0.2, 0.6, true);
        assert!(!w && (p - 0.15).abs() < 1e-6);
    }

    #[test]
    fn sustain_loops_only_while_held() {
        assert!(step(0.55, 1.0, 0.1, 2, 0.2, 0.6, true).2);
        let (p, _, w) = step(0.55, 1.0, 0.1, 2, 0.2, 0.6, false);
        assert!(!w && (p - 0.65).abs() < 1e-6);
    }

    #[test]
    fn forward_back_bounces() {
        let (p, d, w) = step(0.58, 1.0, 0.04, 3, 0.2, 0.6, true);
        assert!(w && d < 0.0 && (p - 0.58).abs() < 1e-5, "{p} {d}");
        let (p, d, _) = step(0.22, -1.0, 0.04, 3, 0.2, 0.6, true);
        assert!(d > 0.0 && (p - 0.22).abs() < 1e-5, "{p} {d}");
    }

    #[test]
    fn all_loops_the_whole_sample() {
        let (p, _, w) = step(0.95, 1.0, 0.1, 6, 0.4, 0.5, true);
        assert!(w && (p - 0.05).abs() < 1e-5, "{p}");
    }
}
