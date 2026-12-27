//! The slow motion of a moving background: each glow goes round a figure of eight about its place
//! and never stops. Windows runs it, so Zuno itself does nothing meanwhile.

use std::{f32::consts::TAU, time::Duration};

use windows::{
    UI::Composition::{AnimationIterationBehavior, Compositor, SpriteVisual},
    core::{HSTRING, Result},
};
use windows_numerics::{Vector2, Vector3};

/// How far a glow goes, in window sizes, and how long one round takes.
pub struct Way {
    across: f32,
    down: f32,
    round: Duration,
}

const fn way(across: f32, down: f32, seconds: u64) -> Way {
    Way { across, down, round: Duration::from_secs(seconds) }
}

/// The two lights, then Aurora's three clouds. Rounds of different lengths never line up, so the
/// background does not visibly repeat.
pub const WAYS: [Way; 5] =
    [way(0.26, 0.16, 34), way(-0.24, 0.18, 43), way(0.12, 0.09, 31), way(-0.10, 0.12, 38), way(0.14, -0.08, 47)];

/// Places a second. Windows draws everything behind again for each one, and at the display's own
/// rate that takes several times the GPU for a motion too slow and soft to tell apart.
const RATE: u32 = 12;

/// How long a glow takes to come back when the motion is turned off.
const RETURN: Duration = Duration::from_millis(700);

const PLACE: &str = "RelativeOffsetAdjustment";

/// Where a glow is after `t` (0..=1) of its round.
fn along(home: Vector3, way: &Way, t: f32) -> Vector3 {
    let (sin, twice) = ((t * TAU).sin(), (2.0 * t * TAU).sin());
    Vector3 { X: home.X + way.across * sin, Y: home.Y + way.down * twice, Z: 0.0 }
}

pub fn start(c: &Compositor, glow: &SpriteVisual, home: Vector3, way: &Way) -> Result<()> {
    let animation = c.CreateVector3KeyFrameAnimation()?;
    let easing = c.CreateStepEasingFunctionWithStepCount(1)?;
    let steps = way.round.as_secs() as u32 * RATE;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        animation.InsertKeyFrameWithEasingFunction(t, along(home, way, t), &easing)?;
    }
    animation.SetDuration(way.round.into())?;
    animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    glow.StartAnimation(&HSTRING::from(PLACE), &animation)
}

/// Takes a glow back home from wherever it is.
pub fn stop(c: &Compositor, glow: &SpriteVisual, home: Vector3) -> Result<()> {
    let animation = c.CreateVector3KeyFrameAnimation()?;
    let easing = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.33, Y: 0.0 }, Vector2 { X: 0.2, Y: 1.0 })?;
    animation.InsertKeyFrameWithEasingFunction(1.0, home, &easing)?;
    animation.SetDuration(RETURN.into())?;
    glow.StartAnimation(&HSTRING::from(PLACE), &animation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_starts_and_ends_at_home_and_stays_near_it() {
        let home = Vector3 { X: 0.1, Y: -0.2, Z: 0.0 };
        for way in &WAYS {
            for t in [0.0, 1.0] {
                let at = along(home, way, t);
                assert!((at.X - home.X).abs() < 1e-4 && (at.Y - home.Y).abs() < 1e-4);
            }
            for step in 0..100 {
                let at = along(home, way, step as f32 / 100.0);
                assert!((at.X - home.X).abs() <= way.across.abs() + 1e-4);
                assert!((at.Y - home.Y).abs() <= way.down.abs() + 1e-4);
            }
        }
    }
}
