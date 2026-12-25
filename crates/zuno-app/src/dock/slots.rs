//! The app icons of the active set. Every icon keeps its own motion under its own identity, not
//! its place in the row: the hovered one grows and its neighbours lean in, an app added to the
//! set grows in and one taken out shrinks away while the rest slide over, and another set rolls
//! in the way its dot lies, the old icons leaving as the new ones come in one after the other.
//! Everything starts from where it is, so nothing jumps when it is interrupted.

use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

use zuno_core::{dock::view::DockItem, tokens::Motion};
use zuno_shell::gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, prelude::FluentBuilder as _, px,
};
use zuno_ui::{Theme, components::AppIcon, i18n::t_with, style::mix, theme::hsla};

use super::{
    Control, Dock, layout,
    motion::{Curve, MotionExt as _, Value},
    tokens::{icons as tok, press},
    touch::hover_curve,
    view::item_kind,
};

/// Distance between the left edges of two slots, page px.
const STEP: f32 = layout::SLOT_W + layout::SLOT_GAP;

/// How the inline label (T4) moves the icons around the labelled one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Aside {
    push: f32,
    near: bool,
    labelled: bool,
}

impl Aside {
    fn of(index: usize, inline: Option<usize>) -> Self {
        let Some(at) = inline else { return Self::default() };
        let rel = index as isize - at as isize;
        let push = match rel.unsigned_abs() {
            1 => 10.0,
            2 => 4.0,
            _ => 0.0,
        };
        Self { push: push * rel.signum() as f32, near: rel.unsigned_abs() == 1, labelled: rel == 0 }
    }
}

struct Slot {
    item: DockItem,
    /// Its place in the set; none once it is on its way out.
    index: Option<usize>,
    /// Left edge from the first slot's, and the way it rolls in or out, page px.
    x: Value,
    roll: Value,
    /// 0 gone → 1 here: its opacity.
    shown: Value,
    /// Its size as it comes and goes.
    grown: Value,
    /// 0 at rest, [`tok::BESIDE`] beside the hovered icon, 1 hovered.
    hover: Value,
    push: Value,
    near: Value,
    label: Value,
    /// Its mark: there at all, and stretched as the active app.
    running: Value,
    active: Value,
    /// Launched from here and without a window yet, since then.
    opening: Option<Instant>,
    waiting: Value,
}

impl Slot {
    fn new(item: DockItem, index: usize) -> Self {
        let on = |on: bool| Value::new(f32::from(u8::from(on)));
        Self {
            index: Some(index),
            x: Value::new(index as f32 * STEP),
            roll: Value::new(0.0),
            shown: Value::new(1.0),
            grown: Value::new(1.0),
            hover: Value::new(0.0),
            push: Value::new(0.0),
            near: Value::new(0.0),
            label: Value::new(0.0),
            running: on(item.running || item.active),
            active: on(item.active),
            opening: None,
            waiting: Value::new(0.0),
            item,
        }
    }

    fn values(&self) -> [&Value; 11] {
        [
            &self.x,
            &self.roll,
            &self.shown,
            &self.grown,
            &self.hover,
            &self.push,
            &self.near,
            &self.label,
            &self.running,
            &self.active,
            &self.waiting,
        ]
    }

    fn moving(&self, now: Instant) -> bool {
        self.values().iter().any(|v| v.running(now))
    }
}

/// The icons on screen, the ones on their way out included.
#[derive(Default)]
pub(super) struct Slots {
    section: Option<String>,
    slots: Vec<Slot>,
    /// Which way the next set comes from: 1 below (the next dot), -1 above.
    pub direction: f32,
}

impl Slots {
    /// Forgets everything: the next [`Self::sync`] shows the set at rest.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Follows the set `section` with its `items`.
    pub(super) fn sync(&mut self, section: &str, items: &[DockItem], m: &Motion, now: Instant) {
        let first = self.section.is_none();
        let switched = self.section.as_deref() != Some(section);
        let enter = Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
        let exit = Curve::new(Duration::ZERO, m.duration_faster(), m.exit);
        if switched {
            self.section = Some(section.to_string());
        }
        if first {
            self.slots = items.iter().cloned().enumerate().map(|(i, item)| Slot::new(item, i)).collect();
            return;
        }
        let mut known: Vec<Option<usize>> = Vec::with_capacity(items.len());
        for item in items {
            let found = (!switched)
                .then(|| {
                    self.slots
                        .iter()
                        .enumerate()
                        .position(|(i, s)| s.index.is_some() && s.item.id == item.id && !known.contains(&Some(i)))
                })
                .flatten();
            known.push(found);
        }
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if slot.index.is_none() || known.contains(&Some(i)) {
                continue;
            }
            slot.index = None;
            slot.opening = None;
            if switched {
                let gone = Curve::new(Duration::ZERO, m.duration_faster().mul_f32(tok::SWITCH_OUT), m.enter);
                slot.shown.go(0.0, gone, now);
                slot.roll.go(-self.direction * tok::ROLL_OUT, gone, now);
            } else {
                slot.shown.go(0.0, exit, now);
                slot.grown.go(tok::POP_FROM, exit, now);
            }
        }
        let mut fresh = Vec::new();
        for (index, (item, known)) in items.iter().zip(known).enumerate() {
            let Some(at) = known else {
                let mut slot = Slot::new(item.clone(), index);
                // In a set that rolls in, one after the other.
                let order = index.min(tok::STAGGERED - 1) as u32;
                let delay = if switched && !m.duration_fast().is_zero() {
                    m.duration_faster().mul_f32(tok::SWITCH_IN_AFTER) + tok::STAGGER * order
                } else {
                    Duration::ZERO
                };
                let enter = Curve::new(delay, m.duration_fast(), m.enter);
                slot.shown = Value::new(0.0);
                slot.shown.go(1.0, enter, now);
                if switched {
                    slot.roll = Value::new(self.direction * tok::ROLL_IN);
                    slot.roll.go(0.0, enter, now);
                } else {
                    slot.grown = Value::new(tok::POP_FROM);
                    slot.grown.go(1.0, enter, now);
                }
                fresh.push(slot);
                continue;
            };
            let slot = &mut self.slots[at];
            slot.index = Some(index);
            slot.x.go(index as f32 * STEP, enter, now);
            slot.item = item.clone();
        }
        self.slots.extend(fresh);
    }

    /// `hovered` is the slot under the pointer, `inline` the one that shows its name in the row.
    fn react(&mut self, hovered: Option<usize>, inline: Option<usize>, m: &Motion, now: Instant) {
        let quick = Curve::new(Duration::ZERO, m.duration_faster(), m.enter);
        let enter = Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
        let on = |on: bool| f32::from(u8::from(on));
        for slot in &mut self.slots {
            let aside = slot.index.map_or(Aside::default(), |i| Aside::of(i, inline));
            let hover = match (hovered, slot.index) {
                // The inline label has its own way of making room.
                _ if inline.is_some() => 0.0,
                (Some(at), Some(i)) if at == i => 1.0,
                (Some(at), Some(i)) if at.abs_diff(i) == 1 => tok::BESIDE,
                _ => 0.0,
            };
            let up = hover >= slot.hover.target();
            slot.hover.go(hover, hover_curve(up, m), now);
            slot.push.go(aside.push, quick, now);
            slot.near.go(on(aside.near), quick, now);
            slot.label.go(on(aside.labelled), quick, now);
            if slot.item.running || slot.opening.is_some_and(|at| now.duration_since(at) >= tok::OPENING_MAX) {
                slot.opening = None;
            }
            // The bar stays lit until the new window is active too, so it never shrinks in between.
            let hold = if slot.item.running { m.duration_normal() } else { Duration::ZERO };
            let over = if slot.opening.is_some() { enter } else { Curve::new(hold, m.duration_fast(), m.enter) };
            slot.waiting.go(on(slot.opening.is_some()), over, now);
            slot.running.go(on(slot.item.running || slot.item.active), enter, now);
            slot.active.go(on(slot.item.active), enter, now);
        }
        self.slots.retain(|s| s.index.is_some() || s.shown.running(now));
    }

    /// `index` was launched: its mark breathes until its window shows.
    pub(super) fn launched(&mut self, index: usize, now: Instant) {
        if let Some(slot) = self.slots.iter_mut().find(|s| s.index == Some(index)) {
            slot.opening = Some(now);
        }
    }

    /// Icons coming in or going out: they stay between the dividers meanwhile.
    fn passing(&self, now: Instant) -> bool {
        self.slots.iter().any(|s| s.index.is_none() || s.roll.running(now))
    }

    /// `breathes` says whether the motion settings let a mark breathe.
    fn running(&self, breathes: bool, now: Instant) -> bool {
        self.slots.iter().any(|s| s.moving(now) || (breathes && s.opening.is_some()))
    }
}

/// How bright the mark of an app being opened is, `elapsed` after its launch.
fn breath(elapsed: Duration) -> f32 {
    let turn = elapsed.as_secs_f32() / tok::BREATH.as_secs_f32();
    let low = 0.5 - 0.5 * (turn * TAU).cos();
    1.0 - (1.0 - tok::BREATH_LOW) * low
}

/// Where the row's icons go this frame, window px.
pub(super) struct Place {
    /// Left edge of the first slot.
    pub left: f32,
    /// The room between the dividers.
    pub from: f32,
    pub to: f32,
    pub height: f32,
}

impl Dock {
    /// The icons, and their hit areas in `hits`. The slots stay where they rest for the pointer
    /// while the icons move.
    pub(super) fn render_slots(
        &mut self,
        place: &Place,
        hits: &mut Vec<(Control, zuno_shell::gpui::Bounds<zuno_shell::gpui::Pixels>)>,
        theme: &Theme,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let tokens = theme.tokens();
        let (c, look, m) = (&tokens.colors, &tokens.dock, &tokens.motion);
        let (z, dpr) = (tokens.ui_scale, window.scale_factor());
        let u = |v: f32| v * z;
        let (section, items) = self.view.section().map_or(("", &[][..]), |s| (s.id.as_str(), &s.items[..]));
        self.slots.sync(section, items, m, now);
        let inline = self.inline_index();
        let hovered = self.pointer_on.or(self.hovered).and_then(|control| match control {
            Control::Item(i) => Some(i),
            _ => None,
        });
        self.slots.react(hovered, inline, m, now);
        let breathes = m.overshoots();
        if self.slots.running(breathes, now) {
            window.request_animation_frame();
        }
        let passing = self.slots.passing(now);
        let glow = {
            let device = |v: f32| (u(v) * dpr).round() as u32;
            self.images.glow(c.accent_glow, device(42.0), device(44.0))
        };
        let sy = place.height / 2.0 - u(layout::SLOT_H / 2.0);
        // While icons pass, a box between the dividers holds them.
        let origin = if passing { place.from } else { 0.0 };
        let mut icons = Vec::with_capacity(self.slots.slots.len());
        for (n, slot) in self.slots.slots.iter().enumerate() {
            let item = &slot.item;
            let control = slot.index.map(Control::Item);
            let sx = place.left + u(slot.x.at(now) + slot.push.at(now)) - origin;
            let roll = u(slot.roll.at(now));
            let hover = slot.hover.at(now);
            // What only the hovered icon gets: its neighbours just lean in.
            let hot = ((hover - tok::BESIDE) / (1.0 - tok::BESIDE)).clamp(0.0, 1.0);
            let (near, label) = (slot.near.at(now), slot.label.at(now));
            let dim = 1.0 - 0.25 * near;
            let pressed = control.map_or(1.0, |control| self.touch.scale(control, press::ICON, now));
            let k = (1.0 + tok::GROW * hover) * (1.0 - 0.12 * near) * pressed * slot.grown.at(now);
            let icon = u(24.0) * k;
            let (icx, icy) = (sx + u(19.0), sy + u(18.0 - 4.0 * label - tok::RISE * hover) + roll);
            let active = slot.active.at(now);
            let mut el = div()
                .id(("slot", n))
                .role(Role::Button)
                .aria_label(if item.running {
                    t_with(cx, "dock.item.running", &[("name", &item.name)])
                } else {
                    item.name.clone().into()
                })
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .opacity(slot.shown.at(now).clamp(0.0, 1.0));
            if hot > 0.0 {
                // Ambient glow behind the hovered icon.
                let (gw, gh) = (u(42.0) * (1.0 + 0.1 * hot), u(44.0) * (1.0 + 0.1 * hot));
                el = el.child(
                    img(glow.clone())
                        .absolute()
                        .left(px(icx - gw / 2.0))
                        .top(px(sy + u(20.0) + roll - gh / 2.0))
                        .w(px(gw))
                        .h(px(gh))
                        .opacity(0.36 * hot),
                );
            }
            if active > 0.0 {
                let grown = 0.9 + 0.1 * active;
                let (w, h) = (u(layout::SLOT_W) * grown, u(layout::SLOT_H) * grown);
                el = el.child(
                    div()
                        .absolute()
                        .left(px(icx - w / 2.0))
                        .top(px(sy + u(layout::SLOT_H / 2.0) + roll - h / 2.0))
                        .w(px(w))
                        .h(px(h))
                        .rounded(theme.radius_control())
                        .bg(hsla(c.subtle_hover))
                        .opacity(active),
                );
            }
            if let (Some(stem), "app") = (&item.icon, item.kind) {
                let device = (u(24.0) * dpr).round() as u32;
                for (raised, alpha) in [(false, 1.0 - hot), (true, hot)] {
                    if alpha <= 0.0 {
                        continue;
                    }
                    let shadows = if raised { look.icon_shadow_hover } else { look.icon_shadow };
                    let baked = self.images.icon_shadow(stem, tokens.scheme, device, raised, &shadows, z * dpr);
                    if let Some((image, margin)) = baked {
                        let side = (device + 2 * margin) as f32 / dpr * (icon / u(24.0));
                        el = el.child(
                            img(image)
                                .absolute()
                                .left(px(icx - side / 2.0))
                                .top(px(icy - side / 2.0))
                                .size(px(side))
                                .opacity(dim * alpha),
                        );
                    }
                }
            }
            el = el.child(
                div()
                    .absolute()
                    .left(px(icx - icon / 2.0))
                    .top(px(icy - icon / 2.0))
                    .size(px(icon))
                    .opacity(dim)
                    .child(AppIcon::new(item_kind(item.kind), item.icon.clone().map(Into::into)).size(24.0 * k)),
            );
            let waiting = slot.waiting.at(now);
            let mark = slot.running.at(now).max(waiting);
            if mark > 0.0 {
                let lit = active.max(waiting);
                let w = (tok::MARK + (tok::MARK_ACTIVE - tok::MARK) * lit) * mark;
                let breath = slot.opening.filter(|_| breathes).map_or(1.0, |at| breath(now.duration_since(at)));
                el = el.child(
                    div()
                        .absolute()
                        .left(px(icx - u(w / 2.0)))
                        .top(px(sy + u(33.0) + roll))
                        .w(px(u(w)))
                        .h(px(u(3.0)))
                        .rounded(px(u(2.0)))
                        .bg(mix(hsla(c.text_tertiary), hsla(c.accent), lit))
                        .opacity(mark * (1.0 - near.max(label)) * breath)
                        .when(lit > 0.5, |el| el.shadow(theme.shadows(&tokens.shadows.indicator))),
                );
            }
            if label > 0.001 {
                el = el.child(
                    div()
                        .absolute()
                        .left(px(icx - u(32.0)))
                        .w(px(u(64.0)))
                        .top(px(sy + u(27.0 + 3.0 * (1.0 - label))))
                        .flex()
                        .justify_center()
                        .opacity(label)
                        .child(
                            div()
                                .max_w(px(u(64.0)))
                                .truncate()
                                .text_size(px(u(10.0)))
                                .line_height(px(u(12.0)))
                                .font_weight(theme.semibold())
                                .text_color(hsla(c.text_primary))
                                .child(item.name.clone()),
                        ),
                );
            }
            icons.push(el.into_any_element());
            if let (Some(index), Some(control)) = (slot.index, control) {
                let x = place.left + u(index as f32 * STEP);
                hits.push((control, super::view::rect(x, sy, u(layout::SLOT_W), u(layout::SLOT_H))));
            }
        }
        if !passing {
            return icons;
        }
        vec![
            div()
                .absolute()
                .left(px(place.from))
                .top_0()
                .w(px((place.to - place.from).max(0.0)))
                .h(px(place.height))
                .overflow_hidden()
                .children(icons)
                .into_any_element(),
        ]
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

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    fn items(ids: &[&str]) -> Vec<DockItem> {
        let item = |id: &&str| DockItem {
            id: id.to_string(),
            name: id.to_string(),
            kind: "app",
            icon: None,
            running: false,
            active: false,
        };
        ids.iter().map(item).collect()
    }

    /// Id, left edge and opacity of every icon on screen.
    fn seen(slots: &Slots, now: Instant) -> Vec<(String, f32, f32)> {
        slots.slots.iter().map(|s| (s.item.id.clone(), s.x.at(now), s.shown.at(now))).collect()
    }

    fn step(slots: &mut Slots, section: &str, ids: &[&str], m: &Motion, now: Instant) {
        slots.sync(section, &items(ids), m, now);
        slots.react(None, None, m, now);
    }

    #[test]
    fn the_first_set_is_at_rest_and_a_change_inside_it_keeps_every_icon_its_own() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut slots = Slots::default();
        step(&mut slots, "s", &["a", "b", "c"], &m, t0);
        assert!(!slots.running(true, t0));
        step(&mut slots, "s", &["b", "c", "d"], &m, t0);
        // Nothing jumps: `b` and `c` start from their places, `a` is still there, `d` not yet.
        let start: Vec<_> = [("a", 0.0, 1.0), ("b", STEP, 1.0), ("c", 2.0 * STEP, 1.0), ("d", 2.0 * STEP, 0.0)]
            .map(|(id, x, a)| (id.to_string(), x, a))
            .into();
        assert_eq!(seen(&slots, t0), start);
        let end = t0 + MS(400);
        step(&mut slots, "s", &["b", "c", "d"], &m, end);
        let rest: Vec<_> =
            [("b", 0.0, 1.0), ("c", STEP, 1.0), ("d", 2.0 * STEP, 1.0)].map(|(id, x, a)| (id.to_string(), x, a)).into();
        assert_eq!(seen(&slots, end), rest);
        assert!(!slots.running(true, end));
    }

    #[test]
    fn another_set_rolls_in_one_icon_after_the_other_with_a_capped_wait() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut slots = Slots::default();
        step(&mut slots, "s", &["a"], &m, t0);
        slots.direction = 1.0;
        let next = ["a", "b", "c", "d", "e", "f", "g", "h"];
        step(&mut slots, "t", &next, &m, t0);
        assert_eq!(slots.slots.len(), 9, "the old `a` leaves while the new one comes in");
        assert!(slots.slots[0].index.is_none() && slots.passing(t0));
        let mid = t0 + MS(140);
        let shown: Vec<f32> = slots.slots[1..].iter().map(|s| s.shown.at(mid)).collect();
        assert!(shown[0] > shown[1] && shown[1] > shown[5]);
        assert_eq!(shown[5], shown[7], "the last ones come together");
        let last = t0 + m.duration_faster() + m.duration_fast() + tok::STAGGER * tok::STAGGERED as u32;
        step(&mut slots, "t", &next, &m, last);
        assert!(!slots.running(true, last) && !slots.passing(last));
        assert_eq!(slots.slots.len(), 8);
    }

    #[test]
    fn a_launched_app_breathes_until_its_window_shows_or_the_wait_is_over() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut slots = Slots::default();
        step(&mut slots, "s", &["a"], &m, t0);
        slots.launched(0, t0);
        step(&mut slots, "s", &["a"], &m, t0 + MS(1000));
        assert!(slots.running(true, t0 + MS(1000)));
        let over = t0 + tok::OPENING_MAX;
        step(&mut slots, "s", &["a"], &m, over);
        assert!(slots.slots[0].opening.is_none(), "nothing breathes for ever");
        assert!(!slots.running(true, over + MS(400)));

        slots.launched(0, over);
        let mut open = items(&["a"]);
        open[0].running = true;
        slots.sync("s", &open, &m, over + MS(100));
        slots.react(None, None, &m, over + MS(100));
        assert!(slots.slots[0].opening.is_none());
        assert_eq!((breath(Duration::ZERO), breath(tok::BREATH)), (1.0, 1.0));
    }

    #[test]
    fn the_neighbours_lean_towards_the_hovered_icon() {
        let m = motion(MotionPref::Full);
        let t0 = Instant::now();
        let mut slots = Slots::default();
        slots.sync("s", &items(&["a", "b", "c", "d"]), &m, t0);
        slots.react(Some(1), None, &m, t0);
        let rest = t0 + MS(400);
        let hover: Vec<f32> = slots.slots.iter().map(|s| s.hover.at(rest)).collect();
        assert_eq!(hover, [tok::BESIDE, 1.0, tok::BESIDE, 0.0]);
    }

    #[test]
    fn with_motion_off_a_switch_is_instant() {
        let m = motion(MotionPref::Off);
        let t0 = Instant::now();
        let mut slots = Slots::default();
        step(&mut slots, "s", &["a"], &m, t0);
        slots.direction = -1.0;
        step(&mut slots, "t", &["b", "c"], &m, t0);
        assert!(!slots.running(false, t0) && !slots.passing(t0));
        assert_eq!(seen(&slots, t0), [("b".to_string(), 0.0, 1.0), ("c".to_string(), STEP, 1.0)]);
    }
}
