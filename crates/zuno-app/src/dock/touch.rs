//! How the controls of the row answer the pointer: one eased hover and one press per control,
//! so everything in the dock lights up, goes down and comes back the same way. The dock hit-tests
//! itself (its controls are not GPUI buttons), so this is also where those states live.

use std::time::{Duration, Instant};

use zuno_core::tokens::Motion;

use super::{
    Control,
    motion::{Curve, MotionExt as _, Value},
    tokens::press as tok,
};

struct Press {
    control: Control,
    /// 0 at rest → 1 all the way down.
    depth: Value,
    held: bool,
    /// A click shorter than the way down still goes all the way before it comes back.
    down_until: Instant,
}

#[derive(Default)]
pub(super) struct Touch {
    hover: Vec<(Control, Value)>,
    presses: Vec<Press>,
}

impl Touch {
    /// The controls under the pointer now, and the one held down on (if any): called on every
    /// frame. Everything else heads back to rest.
    pub(super) fn sync(&mut self, hot: &[Control], held: Option<Control>, m: &Motion, now: Instant) {
        for control in hot {
            if !self.hover.iter().any(|(c, _)| c == control) {
                self.hover.push((*control, Value::new(0.0)));
            }
        }
        for (control, value) in &mut self.hover {
            let on = hot.contains(control);
            value.go(f32::from(u8::from(on)), hover_curve(on, m), now);
        }
        self.hover.retain(|(c, v)| hot.contains(c) || v.running(now));

        let down = m.duration_normal().mul_f32(tok::DOWN);
        if let Some(control) = held
            && !self.presses.iter().any(|p| p.control == control && p.held)
        {
            let mut depth = self.take(control).unwrap_or(Value::new(0.0));
            depth.go(1.0, Curve::new(Duration::ZERO, down, m.standard), now);
            self.presses.push(Press { control, depth, held: true, down_until: now + down });
        }
        for press in &mut self.presses {
            press.held &= held == Some(press.control);
            if !press.held && press.depth.target() > 0.5 && now >= press.down_until {
                let up = m.duration_normal().mul_f32(1.0 - tok::DOWN);
                press.depth.go(0.0, Curve::new(Duration::ZERO, up, m.enter), now);
            }
        }
        self.presses.retain(|p| p.held || p.depth.target() > 0.5 || p.depth.running(now));
    }

    fn take(&mut self, control: Control) -> Option<Value> {
        let i = self.presses.iter().position(|p| p.control == control)?;
        Some(self.presses.remove(i).depth)
    }

    /// 0 at rest → 1 with the pointer on `control`.
    pub(super) fn hover(&self, control: Control, now: Instant) -> f32 {
        self.hover.iter().find(|(c, _)| *c == control).map_or(0.0, |(_, v)| v.at(now))
    }

    /// Controls with any light on them, the ones still fading included.
    pub(super) fn lit(&self, now: Instant) -> impl Iterator<Item = (Control, f32)> + '_ {
        self.hover.iter().map(move |(c, v)| (*c, v.at(now)))
    }

    /// 0 at rest → 1 while `control` is held down.
    pub(super) fn depth(&self, control: Control, now: Instant) -> f32 {
        self.presses.iter().find(|p| p.control == control).map_or(0.0, |p| p.depth.at(now).clamp(0.0, 1.0))
    }

    /// The size a pressed `control` is drawn at, down to `to`.
    pub(super) fn scale(&self, control: Control, to: f32, now: Instant) -> f32 {
        1.0 - (1.0 - to) * self.depth(control, now)
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        self.hover.iter().any(|(_, v)| v.running(now))
            // A click let go early still has to come back up.
            || self.presses.iter().any(|p| p.depth.running(now) || (!p.held && p.depth.target() > 0.5))
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Lights up at once and settles softly; goes out in less.
pub(super) fn hover_curve(on: bool, m: &Motion) -> Curve {
    if on {
        Curve::new(Duration::ZERO, m.duration_fast(), m.enter)
    } else {
        Curve::new(Duration::ZERO, m.duration_faster(), m.standard)
    }
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::{Appearance, MotionPref},
        theme::Theme as Palette,
        tokens::ResolvedTheme,
    };

    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;
    const ITEM: Control = Control::Item(0);

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    #[test]
    fn a_held_control_stays_down_and_costs_no_frames_until_it_is_let_go() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.sync(&[ITEM], Some(ITEM), &m, t0);
        assert!(touch.depth(ITEM, t0 + MS(20)) > 0.0, "it answers at once");
        touch.sync(&[ITEM], Some(ITEM), &m, t0 + MS(600));
        assert_eq!(touch.depth(ITEM, t0 + MS(600)), 1.0);
        assert!(!touch.running(t0 + MS(600)));
        touch.sync(&[ITEM], None, &m, t0 + MS(700));
        assert!(touch.running(t0 + MS(701)));
        touch.sync(&[ITEM], None, &m, t0 + MS(1200));
        assert_eq!(touch.depth(ITEM, t0 + MS(1200)), 0.0);
        assert!(!touch.running(t0 + MS(1200)));
    }

    #[test]
    fn a_quick_click_goes_all_the_way_down_before_it_comes_back() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.sync(&[ITEM], Some(ITEM), &m, t0);
        let (mut deepest, mut last) = (0.0f32, 0.0f32);
        for ms in (10..500).step_by(10) {
            touch.sync(&[ITEM], None, &m, t0 + MS(ms));
            let depth = touch.depth(ITEM, t0 + MS(ms));
            assert!((depth - last).abs() < 0.35, "no jump at {ms} ms");
            (deepest, last) = (deepest.max(depth), depth);
        }
        assert!(deepest > 0.95, "{deepest}");
        assert!(!touch.running(t0 + MS(500)));
    }

    #[test]
    fn leaving_the_control_while_holding_lets_it_go() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.sync(&[ITEM], Some(ITEM), &m, t0);
        touch.sync(&[], None, &m, t0 + MS(200));
        touch.sync(&[], None, &m, t0 + MS(800));
        assert_eq!((touch.depth(ITEM, t0 + MS(800)), touch.hover(ITEM, t0 + MS(800))), (0.0, 0.0));
    }

    #[test]
    fn with_motion_off_everything_is_instant() {
        let m = motion(MotionPref::Off);
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.sync(&[ITEM], Some(ITEM), &m, t0);
        assert_eq!((touch.depth(ITEM, t0), touch.hover(ITEM, t0)), (1.0, 1.0));
        assert!(!touch.running(t0));
        touch.sync(&[], None, &m, t0);
        assert_eq!((touch.depth(ITEM, t0), touch.hover(ITEM, t0)), (0.0, 0.0));
    }
}
