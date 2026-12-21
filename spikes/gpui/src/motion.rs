//! Zuno motion tokens in Rust: the CSS cubic-bezier curves and a no-overshoot spring.

use gpui::SpringConfig;

/// Critically damped: settles in ~190 ms without overshoot (hover scale, label glide).
pub const SPRING: SpringConfig = SpringConfig::new(900., 60., 1.);

/// `cubic-bezier(0.22, 0.9, 0.32, 1)`
pub fn enter(t: f32) -> f32 {
    cubic_bezier(0.22, 0.9, 0.32, 1., t)
}

/// `cubic-bezier(0.55, 0, 0.8, 0.4)`
pub fn exit(t: f32) -> f32 {
    cubic_bezier(0.55, 0., 0.8, 0.4, t)
}

fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let bez = |a: f32, b: f32, t: f32| 3. * a * t * (1. - t).powi(2) + 3. * b * t * t * (1. - t) + t.powi(3);
    // Bisection on x(t): monotonic for valid CSS curves.
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.;
        if bez(x1, x2, mid) < x { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.)
}
