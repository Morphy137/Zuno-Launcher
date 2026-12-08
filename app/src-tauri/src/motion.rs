//! Native window motion (open / close fade and rise, animated resize) driven by the theme's
//! `--zuno-motion-*` tokens, so it matches the CSS motion of the pages. A short-lived thread ticks
//! the animation and runs each frame on the UI thread; nothing runs once it has finished.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::state::AppState;
use tauri::{AppHandle, Manager, Runtime};

/// Frame interval of a native animation.
const FRAME: Duration = Duration::from_millis(8);

/// A CSS `cubic-bezier(x1, y1, x2, y2)` timing function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bezier([f64; 4]);

impl Bezier {
    pub const LINEAR: Bezier = Bezier([0.0, 0.0, 1.0, 1.0]);

    pub fn parse(value: &str) -> Option<Self> {
        let inner = value.trim().strip_prefix("cubic-bezier(")?.strip_suffix(')')?;
        let v: Vec<f64> = inner.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
        <[f64; 4]>::try_from(v).ok().map(Bezier)
    }

    /// Eased progress at time fraction `x` (0..=1).
    pub fn at(&self, x: f64) -> f64 {
        let [x1, y1, x2, y2] = self.0;
        if x <= 0.0 || x >= 1.0 {
            return x.clamp(0.0, 1.0);
        }
        let axis = |a: f64, b: f64, s: f64| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if axis(x1, x2, mid) < x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        axis(y1, y2, (lo + hi) / 2.0)
    }
}

/// Duration token (`"faster"`, `"fast"`, `"normal"`, `"slow"`); 0 when motion is off (the
/// Personalization option, or Windows' "Animation effects" when it follows them).
pub fn duration<R: Runtime>(app: &AppHandle<R>, size: &str) -> Duration {
    if !app.state::<AppState>().animations() {
        return Duration::ZERO;
    }
    let key = format!("duration{}{}", size[..1].to_uppercase(), &size[1..]);
    let ms = app
        .state::<AppState>()
        .window_theme()
        .motion
        .get(&key)
        .and_then(|v| v.trim().strip_suffix("ms")?.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    Duration::from_secs_f64(ms.max(0.0) / 1000.0)
}

/// Easing token (`"enter"`, `"exit"`, `"standard"`).
pub fn easing<R: Runtime>(app: &AppHandle<R>, kind: &str) -> Bezier {
    let key = format!("easing{}{}", kind[..1].to_uppercase(), &kind[1..]);
    app.state::<AppState>().window_theme().motion.get(&key).and_then(|v| Bezier::parse(v)).unwrap_or(Bezier::LINEAR)
}

/// Runs `step(progress)` on the UI thread every frame for `duration`, then `done`. Starting another
/// animation on the same `channel` cancels this one (neither its steps nor `done` run any more).
pub fn run<R: Runtime>(
    app: &AppHandle<R>,
    channel: &'static AtomicU64,
    duration: Duration,
    ease: Bezier,
    step: impl Fn(f64) + Send + Sync + 'static,
    done: impl FnOnce() + Send + 'static,
) {
    let generation = channel.fetch_add(1, Ordering::SeqCst) + 1;
    let current = move || channel.load(Ordering::SeqCst) == generation;
    let step = Arc::new(step);
    let app = app.clone();
    if duration.is_zero() {
        let _ = app.run_on_main_thread(move || {
            if current() {
                step(1.0);
                done();
            }
        });
        return;
    }
    thread::spawn(move || {
        let start = Instant::now();
        loop {
            if !current() {
                return;
            }
            let t = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
            let progress = ease.at(t);
            let frame = step.clone();
            let _ = app.run_on_main_thread(move || {
                if current() {
                    frame(progress);
                }
            });
            if t >= 1.0 {
                break;
            }
            thread::sleep(FRAME);
        }
        let _ = app.run_on_main_thread(move || {
            if current() {
                done();
            }
        });
    });
}

/// Linear interpolation between two physical coordinates.
pub fn lerp(from: i32, to: i32, progress: f64) -> i32 {
    from + ((to - from) as f64 * progress).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_css_cubic_bezier() {
        assert_eq!(Bezier::parse("cubic-bezier(0.1, 0.9, 0.2, 1)"), Some(Bezier([0.1, 0.9, 0.2, 1.0])));
        assert_eq!(Bezier::parse("ease"), None);
    }

    #[test]
    fn easing_is_monotonic_and_pinned_at_the_ends() {
        let ease = Bezier([0.22, 0.9, 0.32, 1.0]);
        assert_eq!(ease.at(0.0), 0.0);
        assert_eq!(ease.at(1.0), 1.0);
        let samples: Vec<f64> = (0..=20).map(|i| ease.at(i as f64 / 20.0)).collect();
        assert!(samples.windows(2).all(|w| w[1] >= w[0]));
        assert!((Bezier::LINEAR.at(0.3) - 0.3).abs() < 1e-3);
    }

    #[test]
    fn lerps_physical_pixels() {
        assert_eq!(lerp(100, 200, 0.5), 150);
        assert_eq!(lerp(200, 100, 0.25), 175);
    }

    #[test]
    fn overshoot_easing_exceeds_one_and_settles() {
        let bounce = Bezier::parse("cubic-bezier(0.22, 1.22, 0.36, 1)").expect("valid bounce curve");
        assert_eq!(bounce.at(0.0), 0.0);
        assert_eq!(bounce.at(1.0), 1.0);
        let peak = (1..20).map(|i| bounce.at(i as f64 / 20.0)).fold(0.0_f64, f64::max);
        assert!(peak > 1.0, "expected bounce overshoot > 1.0, got {peak}");
    }
}
