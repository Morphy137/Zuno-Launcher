//! Motion tokens: durations, cubic-bezier easings and the on/off switch.

use std::time::Duration;

/// A CSS `cubic-bezier(x1, y1, x2, y2)` curve; the end points are fixed at (0, 0) and (1, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const LINEAR: Self = Self::new(0.0, 0.0, 1.0, 1.0);

    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let args = value.trim().strip_prefix("cubic-bezier(")?.strip_suffix(')')?;
        let n = args.split(',').map(|p| p.trim().parse::<f32>().ok()).collect::<Option<Vec<_>>>()?;
        let [x1, y1, x2, y2] = n[..] else { return None };
        (0.0..=1.0).contains(&x1).then_some(())?;
        (0.0..=1.0).contains(&x2).then_some(())?;
        Some(Self::new(x1, y1, x2, y2))
    }

    #[cfg(test)]
    pub fn css(&self) -> String {
        format!("cubic-bezier({}, {}, {}, {})", self.x1, self.y1, self.x2, self.y2)
    }

    /// The control points as `[x1, y1, x2, y2]`.
    pub fn points(&self) -> [f32; 4] {
        [self.x1, self.y1, self.x2, self.y2]
    }

    /// Eased progress for linear time `x` in 0..=1 (overshoot curves go past 1). Solves x(s) = `x`
    /// by bisection, like `easing()` in `app/src/lib/motion.ts`.
    pub fn ease(&self, x: f32) -> f32 {
        if x <= 0.0 || x >= 1.0 {
            return x;
        }
        let axis = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if axis(self.x1, self.x2, mid) < x { lo = mid } else { hi = mid }
        }
        axis(self.y1, self.y2, (lo + hi) / 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationToken {
    Faster,
    Fast,
    Normal,
    Slow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EasingToken {
    Enter,
    Exit,
    Standard,
    Spring,
    Bounce,
}

pub(super) fn parse_ms(value: &str) -> Option<Duration> {
    let ms: f64 = value.trim().strip_suffix("ms")?.trim().parse().ok()?;
    (ms >= 0.0).then(|| Duration::from_micros((ms * 1000.0).round() as u64))
}

#[cfg(test)]
pub(super) fn css_ms(duration: Duration) -> String {
    format!("{}ms", (duration.as_secs_f64() * 1000.0).round())
}

/// Durations and easings after the motion option: all durations are zero and `enabled` is false
/// when nothing animates; with reduced motion they are 60 % and the overshoot curves become
/// the enter curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    /// Anything animates (the motion option, or Windows' "Animation effects").
    pub enabled: bool,
    pub faster: Duration,
    pub fast: Duration,
    pub normal: Duration,
    pub slow: Duration,
    pub enter: CubicBezier,
    pub exit: CubicBezier,
    pub standard: CubicBezier,
    pub spring: CubicBezier,
    pub bounce: CubicBezier,
}

impl Motion {
    /// Zero when motion is off, whatever the token says.
    pub fn duration(&self, token: DurationToken) -> Duration {
        if !self.enabled {
            return Duration::ZERO;
        }
        match token {
            DurationToken::Faster => self.faster,
            DurationToken::Fast => self.fast,
            DurationToken::Normal => self.normal,
            DurationToken::Slow => self.slow,
        }
    }

    pub fn easing(&self, token: EasingToken) -> CubicBezier {
        match token {
            EasingToken::Enter => self.enter,
            EasingToken::Exit => self.exit,
            EasingToken::Standard => self.standard,
            EasingToken::Spring => self.spring,
            EasingToken::Bounce => self.bounce,
        }
    }

    /// Delay before the dock content fades in while the surface grows (`normal` × 0.4).
    pub fn dock_content_delay(&self) -> Duration {
        Duration::from_micros((self.normal.as_micros() as f64 * 0.4).round() as u64)
    }

    /// Per-item delay of the hub's staggered entrance (`faster` / 12).
    pub fn stagger(&self) -> Duration {
        self.faster / 12
    }
}
