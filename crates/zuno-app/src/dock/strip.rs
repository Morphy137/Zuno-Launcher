//! Where the parts of the row are on their way to. Each part heads for its place from wherever it
//! is: the wells slide over when one comes, goes or changes width, when another set is wider or
//! narrower and while one is dragged; a new well opens in the room the others make and one taken
//! away fades out where it was. The dragged well is held by the pointer and slides into its slot
//! when it is let go.

use std::time::{Duration, Instant};

use zuno_core::tokens::Motion;

use super::{
    layout::{PartKind, Row},
    motion::{Curve, MotionExt as _, Spring, Value},
    tokens::strip as tok,
};

/// The others make room for a dragged well on a spring (without its bounce in reduced motion).
const MAKE_ROOM: Spring = Spring::new(0.03, 0.5);

struct Part {
    kind: PartKind,
    /// Left edge on the canvas before scrolling, and width; window px.
    x: Value,
    w: Value,
    /// 0 gone → 1 here: its opacity.
    shown: Value,
    leaving: bool,
}

/// A part this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seen {
    pub x: f32,
    pub w: f32,
    pub alpha: f32,
}

#[derive(Default)]
pub(super) struct Strip {
    parts: Vec<Part>,
    /// Zoom and canvas width the places were worked out for: another one applies at once.
    scale: Option<(f32, f32)>,
    /// The well held by the pointer, or on its way down after it: how high it is.
    lifted: Option<(PartKind, Value)>,
    /// Left edge of the slot the held well falls into.
    slot: Option<Value>,
}

/// What the strip follows on a frame.
pub(super) struct Aim<'a> {
    pub row: &'a Row,
    /// Left edge of the row, window px.
    pub left: f32,
    pub zoom: f32,
    pub screen: f32,
    /// The well held by the pointer and its left edge.
    pub held: Option<(PartKind, f32)>,
}

impl Strip {
    /// Forgets everything: the next [`Self::sync`] shows the row at rest.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn sync(&mut self, aim: &Aim, m: &Motion, now: Instant) {
        let Aim { row, left, zoom, screen, held } = *aim;
        if self.scale.replace((zoom, screen)) != Some((zoom, screen)) {
            self.parts.clear();
            self.lifted = None;
        }
        let rest = self.parts.is_empty();
        let slide = if held.is_some() {
            Curve::new(Duration::ZERO, m.duration_fast(), m.spring(MAKE_ROOM))
        } else {
            Curve::new(Duration::ZERO, m.duration_fast(), m.enter)
        };
        for part in &mut self.parts {
            if !part.leaving && row.part(part.kind).is_none() {
                part.leaving = true;
                part.shown.go(0.0, Curve::new(Duration::ZERO, m.duration_faster(), m.exit), now);
            }
        }
        let faster = m.duration_faster();
        let enter = Curve::new(faster.mul_f32(tok::ENTER_AFTER), m.duration_fast(), m.enter);
        for part in &row.parts {
            let (x, w) = (left + part.x * zoom, part.width * zoom);
            let grip = held.filter(|(kind, _)| *kind == part.kind).map(|(_, x)| x);
            let Some(known) = self.parts.iter_mut().find(|p| p.kind == part.kind) else {
                let mut new = Part {
                    kind: part.kind,
                    x: Value::new(x),
                    w: Value::new(w),
                    shown: Value::new(1.0),
                    leaving: false,
                };
                if !rest {
                    let narrow = if part.kind.widget_kind().is_some() { w * tok::OPEN_FROM } else { w };
                    (new.x, new.w, new.shown) =
                        (Value::new(x + (w - narrow) / 2.0), Value::new(narrow), Value::new(0.0));
                    new.x.go(x, enter, now);
                    new.w.go(w, enter, now);
                    new.shown.go(1.0, enter, now);
                }
                self.parts.push(new);
                continue;
            };
            if std::mem::take(&mut known.leaving) {
                known.shown.go(1.0, Curve::new(Duration::ZERO, m.duration_fast(), m.enter), now);
            }
            match grip {
                Some(at) => known.x.set(at),
                None if (known.x.target() - x).abs() > 0.01 => known.x.go(x, slide, now),
                None => {}
            }
            if (known.w.target() - w).abs() > 0.01 {
                known.w.go(w, slide, now);
            }
            if grip.is_some() {
                let slot = self.slot.get_or_insert(Value::new(x));
                if (slot.target() - x).abs() > 0.01 {
                    slot.go(x, slide, now);
                }
            }
        }
        self.parts.retain(|p| !p.leaving || p.shown.running(now));
        match (held, &mut self.lifted) {
            (Some((kind, _)), Some((lifted, height))) if *lifted == kind => {
                height.go(1.0, Curve::new(Duration::ZERO, faster, m.enter), now);
            }
            (Some((kind, _)), lifted) => {
                let mut height = Value::new(0.0);
                height.go(1.0, Curve::new(Duration::ZERO, faster, m.enter), now);
                *lifted = Some((kind, height));
            }
            (None, Some((_, height))) => {
                height.go(0.0, Curve::new(Duration::ZERO, m.duration_fast(), m.enter), now);
                if !height.running(now) {
                    self.lifted = None;
                }
            }
            (None, None) => {}
        }
        if self.lifted.is_none() {
            self.slot = None;
        }
    }

    /// Everything but the pinned parts jumps by `dx`: the row was scrolled back without moving.
    pub(super) fn shift(&mut self, dx: f32, now: Instant) {
        for part in self.parts.iter_mut().filter(|p| !p.kind.is_pinned()) {
            part.x.set(part.x.at(now) + dx);
        }
    }

    /// The well `kind` heads for `x`, let go by the pointer.
    pub(super) fn drop_at(&mut self, kind: PartKind, x: f32, m: &Motion, now: Instant) {
        if let Some(part) = self.parts.iter_mut().find(|p| p.kind == kind) {
            part.x.go(x, Curve::new(Duration::ZERO, m.duration_fast(), m.enter), now);
        }
    }

    /// Where `kind` is, also while it fades out.
    pub(super) fn seen(&self, kind: PartKind, now: Instant) -> Option<Seen> {
        let part = self.parts.iter().find(|p| p.kind == kind)?;
        Some(Seen { x: part.x.at(now), w: part.w.at(now).max(0.0), alpha: part.shown.at(now).clamp(0.0, 1.0) })
    }

    pub(super) fn leaving(&self, kind: PartKind) -> bool {
        self.parts.iter().any(|p| p.kind == kind && p.leaving)
    }

    /// The lifted well, how high it is (0 → 1) and the left edge of the slot it falls into.
    pub(super) fn lifted(&self, now: Instant) -> Option<(PartKind, f32, f32)> {
        let (kind, height) = self.lifted.as_ref()?;
        Some((*kind, height.at(now).clamp(0.0, 1.0), self.slot.as_ref()?.at(now)))
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        self.parts.iter().any(|p| [&p.x, &p.w, &p.shown].iter().any(|v| v.running(now)))
            || self.lifted.as_ref().is_some_and(|(_, height)| height.running(now))
            || self.slot.as_ref().is_some_and(|slot| slot.running(now))
    }
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::{Appearance, MotionPref},
        theme::Theme as Palette,
        tokens::ResolvedTheme,
        widgets::WidgetKind,
    };

    use super::{
        super::layout::{self, Content},
        *,
    };

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    fn row(running: bool, order: &[WidgetKind]) -> Row {
        layout::row(&Content {
            apps: 3,
            running,
            discord: Some(114.0),
            github: Some(200.0),
            well_order: order.to_vec(),
            ..Content::default()
        })
    }

    fn aim(row: &Row, held: Option<(PartKind, f32)>) -> Aim<'_> {
        Aim { row, left: 100.0, zoom: 1.0, screen: 1920.0, held }
    }

    #[test]
    fn a_well_that_comes_opens_in_the_room_the_others_make() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let (without, with) = (row(false, &[]), row(true, &[]));
        let mut strip = Strip::default();
        strip.sync(&aim(&without, None), &m, t0);
        assert!(!strip.running(t0), "the first row is at rest");
        let before = strip.seen(PartKind::Discord, t0).unwrap();
        strip.sync(&aim(&with, None), &m, t0);
        assert_eq!(strip.seen(PartKind::Discord, t0), Some(before), "nothing jumps");
        assert_eq!(strip.seen(PartKind::Running, t0).unwrap().alpha, 0.0);
        let end = t0 + MS(600);
        strip.sync(&aim(&with, None), &m, end);
        let rest = with.part(PartKind::Running).unwrap();
        assert_eq!(strip.seen(PartKind::Running, end), Some(Seen { x: 100.0 + rest.x, w: rest.width, alpha: 1.0 }));
        assert!(!strip.running(end));

        strip.sync(&aim(&without, None), &m, end);
        assert!(strip.leaving(PartKind::Running) && strip.seen(PartKind::Running, end).unwrap().alpha == 1.0);
        strip.sync(&aim(&without, None), &m, end + MS(600));
        assert_eq!(strip.seen(PartKind::Running, end + MS(600)), None);
    }

    #[test]
    fn a_dragged_well_follows_the_pointer_and_lands_in_its_slot() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let first = row(false, &[WidgetKind::Discord, WidgetKind::Github]);
        let second = row(false, &[WidgetKind::Github, WidgetKind::Discord]);
        let mut strip = Strip::default();
        strip.sync(&aim(&first, None), &m, t0);
        let held = |x| Some((PartKind::Discord, x));
        strip.sync(&aim(&first, held(300.0)), &m, t0);
        assert_eq!(strip.seen(PartKind::Discord, t0).unwrap().x, 300.0);
        let github = strip.seen(PartKind::Github, t0).unwrap().x;
        strip.sync(&aim(&second, held(420.0)), &m, t0 + MS(100));
        assert_eq!(strip.seen(PartKind::Github, t0 + MS(100)).unwrap().x, github);
        let (kind, height, slot) = strip.lifted(t0 + MS(300)).unwrap();
        let place = 100.0 + second.part(PartKind::Discord).unwrap().x;
        assert_eq!((kind, height, slot), (PartKind::Discord, 1.0, place));
        let drop = t0 + MS(400);
        strip.sync(&aim(&second, None), &m, drop);
        assert_eq!(strip.seen(PartKind::Discord, drop).unwrap().x, 420.0, "it starts from where it was let go");
        strip.sync(&aim(&second, None), &m, drop + MS(400));
        assert_eq!(strip.seen(PartKind::Discord, drop + MS(400)).unwrap().x, place);
        assert!(strip.lifted(drop + MS(400)).is_none() && !strip.running(drop + MS(400)));
    }

    #[test]
    fn another_scale_and_motion_off_apply_at_once() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut strip = Strip::default();
        strip.sync(&aim(&row(false, &[]), None), &m, t0);
        strip.sync(&Aim { zoom: 1.25, ..aim(&row(false, &[]), None) }, &m, t0);
        assert!(!strip.running(t0));

        let off = motion(MotionPref::Off);
        let mut strip = Strip::default();
        strip.sync(&aim(&row(false, &[]), None), &off, t0);
        strip.sync(&aim(&row(true, &[]), None), &off, t0);
        assert!(!strip.running(t0));
        assert_eq!(strip.seen(PartKind::Running, t0).unwrap().alpha, 1.0);
        strip.sync(&aim(&row(false, &[]), None), &off, t0);
        assert!(strip.seen(PartKind::Running, t0).is_none());
    }
}
