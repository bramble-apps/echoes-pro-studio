//! Ultrabeat's envelope display zoom: the time axis is logarithmic (1 ms … 10 s, fraction 0…1);
//! a `View` is the part of it shown across the display. Zoom to Fit shows the whole envelope,
//! Zoom A only the attack phase, Zoom D only the decay phase, and the scroll field resizes the
//! visible part by dragging it sideways.

pub const T_MIN: f32 = 1e-3;

/// A time (seconds) as a fraction of the full axis.
pub fn axis(t: f32) -> f32 {
    ((t.max(T_MIN) / T_MIN).log10() / 4.0).clamp(0.0, 1.0)
}

/// The time (seconds) at a fraction of the full axis.
pub fn time(f: f32) -> f32 {
    T_MIN * 10f32.powf(4.0 * f)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub lo: f32,
    pub hi: f32,
}

impl Default for View {
    fn default() -> View {
        View { lo: 0.0, hi: 1.0 }
    }
}

impl View {
    pub fn is_full(&self) -> bool {
        *self == View::default()
    }
    /// Where an axis fraction falls across the display (0…1 inside the view).
    pub fn show(&self, f: f32) -> f32 {
        (f - self.lo) / (self.hi - self.lo).max(1e-6)
    }
    /// The axis fraction under a display position (0…1 across; beyond is clamped to the axis).
    pub fn axis_at(&self, x: f32) -> f32 {
        (self.lo + x * (self.hi - self.lo)).clamp(0.0, 1.0)
    }
    /// Zoom to fit: the whole envelope (attack + decay) across the display.
    pub fn fit(a: f32, d: f32) -> View {
        View { lo: 0.0, hi: (axis(a + d) + 0.05).clamp(0.15, 1.0) }
    }
    /// Zoom A: just the attack phase.
    pub fn attack(a: f32) -> View {
        View { lo: 0.0, hi: (axis(a) + 0.08).clamp(0.15, 1.0) }
    }
    /// Zoom D: just the decay phase, from the end of the attack.
    pub fn decay(a: f32, d: f32) -> View {
        let lo = (axis(a) - 0.01).max(0.0);
        View { lo, hi: (axis(a + d) + 0.05).clamp(lo + 0.1, 1.0) }
    }
    /// The scroll field dragged sideways by `dx` points: the visible part grows or shrinks.
    pub fn resized(&self, dx: f32) -> View {
        let w = (self.hi - self.lo + dx * 0.004).clamp(0.08, 1.0);
        let lo = self.lo.min(1.0 - w);
        View { lo, hi: lo + w }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_time_are_inverse() {
        for t in [0.001, 0.01, 0.5, 9.0] {
            assert!((time(axis(t)) - t).abs() / t < 1e-3);
        }
    }

    #[test]
    fn fit_attack_and_decay_show_their_phase_across_the_display() {
        let (a, d) = (0.02, 0.3);
        let fit = View::fit(a, d);
        assert!(fit.hi < 1.0 && fit.show(axis(a + d)) < 1.0 && fit.show(axis(a + d)) > 0.8);
        let at = View::attack(a);
        assert!(at.show(axis(a)) > 0.7 && at.show(axis(a)) < 1.0);
        let de = View::decay(a, d);
        assert!(de.show(axis(a)) < 0.1 && de.show(axis(a + d)) > 0.8);
    }

    #[test]
    fn dragging_the_scroll_field_resizes_the_view() {
        let v = View { lo: 0.0, hi: 0.5 };
        assert!(v.resized(50.0).hi > 0.5);
        assert!(v.resized(-50.0).hi < 0.5);
        assert!(View::default().resized(100.0).is_full());
        assert!(v.resized(-10000.0).hi - 0.0 >= 0.08 - 1e-6);
    }

    #[test]
    fn a_full_view_maps_like_the_fixed_axis() {
        let v = View::default();
        assert!((v.show(0.3) - 0.3).abs() < 1e-6);
        assert!((v.axis_at(0.7) - 0.7).abs() < 1e-6);
    }
}
