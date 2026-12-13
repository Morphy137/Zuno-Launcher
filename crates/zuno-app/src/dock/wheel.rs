//! Turns mouse wheel notches and touchpad / touch pans into discrete steps (sections, volume).

use std::time::{Duration, Instant};

use zuno_shell::gpui::{ScrollDelta, TouchPhase};

/// Pan distance, logical px, that makes one step.
const PAN_STEP: f32 = 40.0;
/// A pan with no event for this long is over, even if its end never arrived.
const PAN_IDLE: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(super) struct WheelSteps {
    /// Wheel lines not yet turned into a step (high-resolution wheels send fractions of a notch).
    lines: f32,
    /// Pan px not yet turned into a step.
    pan: f32,
    /// The current pan already gave its step.
    latched: bool,
    last: Option<Instant>,
}

impl WheelSteps {
    /// Steps for one scroll event: positive towards the next item (wheel down, two fingers up),
    /// at most one per event. With `once`, a pan gives a single step until it ends (its inertia
    /// included), so a flick never runs through every item.
    pub fn feed(&mut self, delta: ScrollDelta, phase: TouchPhase, once: bool, now: Instant) -> i32 {
        let stale = self.last.is_none_or(|t| now.duration_since(t) > PAN_IDLE);
        self.last = Some(now);
        match delta {
            ScrollDelta::Lines(lines) => {
                let v = dominant(lines.x, lines.y);
                if stale || v.signum() != self.lines.signum() {
                    self.lines = 0.0;
                }
                self.pan = 0.0;
                self.latched = false;
                self.lines += v;
                if self.lines.abs() < 1.0 {
                    return 0;
                }
                let step = -self.lines.signum() as i32;
                self.lines = 0.0;
                step
            }
            ScrollDelta::Pixels(pixels) => {
                if stale || phase == TouchPhase::Started {
                    self.pan = 0.0;
                    self.latched = false;
                }
                if phase == TouchPhase::Ended {
                    self.pan = 0.0;
                    self.latched = false;
                    return 0;
                }
                self.lines = 0.0;
                let v = dominant(f32::from(pixels.x), f32::from(pixels.y));
                if v.signum() != self.pan.signum() && !self.latched {
                    self.pan = 0.0;
                }
                self.pan += v;
                if self.latched || self.pan.abs() < PAN_STEP {
                    return 0;
                }
                let step = -self.pan.signum() as i32;
                if once {
                    self.latched = true;
                } else {
                    self.pan += step as f32 * PAN_STEP;
                }
                step
            }
        }
    }
}

/// The axis that moved more: a horizontal swipe counts like a vertical one.
fn dominant(x: f32, y: f32) -> f32 {
    if x.abs() > y.abs() { x } else { y }
}

#[cfg(test)]
mod tests {
    use zuno_shell::gpui::{point, px};

    use super::*;

    fn lines(y: f32) -> ScrollDelta {
        ScrollDelta::Lines(point(0.0, y))
    }

    fn pan(x: f32, y: f32) -> ScrollDelta {
        ScrollDelta::Pixels(point(px(x), px(y)))
    }

    #[test]
    fn one_wheel_notch_is_one_step() {
        let mut w = WheelSteps::default();
        let t = Instant::now();
        assert_eq!(w.feed(lines(-3.0), TouchPhase::Moved, true, t), 1, "wheel down: next");
        assert_eq!(w.feed(lines(-3.0), TouchPhase::Moved, true, t), 1, "every notch counts");
        assert_eq!(w.feed(lines(3.0), TouchPhase::Moved, true, t), -1, "wheel up: previous");
    }

    #[test]
    fn high_resolution_wheel_fractions_add_up() {
        let mut w = WheelSteps::default();
        let t = Instant::now();
        assert_eq!(w.feed(lines(-0.4), TouchPhase::Moved, true, t), 0);
        assert_eq!(w.feed(lines(-0.4), TouchPhase::Moved, true, t), 0);
        assert_eq!(w.feed(lines(-0.4), TouchPhase::Moved, true, t), 1);
        assert_eq!(
            w.feed(lines(-0.4), TouchPhase::Moved, true, t + Duration::from_secs(1)),
            0,
            "stale fraction dropped"
        );
    }

    #[test]
    fn a_pan_gives_one_step_until_it_ends() {
        let mut w = WheelSteps::default();
        let t = Instant::now();
        assert_eq!(w.feed(pan(0.0, -10.0), TouchPhase::Started, true, t), 0);
        assert_eq!(w.feed(pan(0.0, -35.0), TouchPhase::Moved, true, t), 1, "two fingers up: next");
        for _ in 0..20 {
            assert_eq!(w.feed(pan(0.0, -50.0), TouchPhase::Moved, true, t), 0, "inertia does not overscroll");
        }
        assert_eq!(w.feed(pan(0.0, 0.0), TouchPhase::Ended, true, t), 0);
        assert_eq!(w.feed(pan(0.0, 45.0), TouchPhase::Started, true, t), -1, "a new pan steps again");
    }

    #[test]
    fn a_pan_with_no_end_expires() {
        let mut w = WheelSteps::default();
        let t = Instant::now();
        assert_eq!(w.feed(pan(0.0, -45.0), TouchPhase::Moved, true, t), 1);
        assert_eq!(w.feed(pan(0.0, -45.0), TouchPhase::Moved, true, t + Duration::from_millis(500)), 1);
    }

    #[test]
    fn repeated_steps_follow_the_pan_distance() {
        let mut w = WheelSteps::default();
        let t = Instant::now();
        let steps: i32 = (0..10).map(|_| w.feed(pan(0.0, 20.0), TouchPhase::Moved, false, t)).sum();
        assert_eq!(steps, -5, "200 px is five 40 px steps");
    }

    #[test]
    fn a_horizontal_swipe_counts() {
        let mut w = WheelSteps::default();
        assert_eq!(w.feed(pan(-50.0, 4.0), TouchPhase::Started, true, Instant::now()), 1);
    }
}
