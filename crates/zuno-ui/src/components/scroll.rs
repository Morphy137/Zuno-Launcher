//! A vertical scroll area with Zuno's thin scrollbar (8 px thumb in `strokeStrong`). It scrolls
//! without overscroll bounce, as `overscroll-behavior: none` does in the Svelte UI.

use zuno_shell::gpui::{
    self, AnyElement, App, DispatchPhase, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, RenderOnce, ScrollHandle,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, div, linear_color_stop, linear_gradient,
    point, px,
};

use crate::{
    motion::{Transition, animate, child_id},
    style::{bounds_state, measured, mix, pointer, track_pointer},
    theme::{Theme, hsla},
};

/// Shortest thumb, logical px.
const MIN_THUMB: f32 = 24.0;

#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    base: gpui::Div,
    children: Vec<AnyElement>,
    #[cfg(test)]
    handle_out: Option<std::rc::Rc<std::cell::RefCell<Option<ScrollHandle>>>>,
}

impl ScrollArea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            base: div(),
            children: Vec::new(),
            #[cfg(test)]
            handle_out: None,
        }
    }

    #[cfg(test)]
    fn capture_handle(mut self, out: std::rc::Rc<std::cell::RefCell<Option<ScrollHandle>>>) -> Self {
        self.handle_out = Some(out);
        self
    }
}

impl Styled for ScrollArea {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl gpui::ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// Thumb `(top, height)` for a viewport of `view` px over `max` px of overflow scrolled `offset`.
pub fn thumb(view: f32, max: f32, offset: f32, min: f32) -> Option<(f32, f32)> {
    if max <= 0.5 || view <= 0.0 {
        return None;
    }
    let height = (view * view / (view + max)).max(min).min(view);
    let top = (view - height) * (offset / max).clamp(0.0, 1.0);
    Some((top, height))
}

/// Scroll offset (`0..=max`) corresponding to `thumb_top` inside a `view`-px track.
pub fn offset_for_thumb_top(thumb_top: f32, view: f32, thumb_h: f32, max: f32) -> f32 {
    let travel = view - thumb_h;
    if max <= 0.5 || travel <= 0.0 {
        return 0.0;
    }
    (thumb_top / travel).clamp(0.0, 1.0) * max
}

/// The soft end of a list that scrolls inside a desktop card: its last `height` px melt into the
/// card. `at` is where it ends on the card (0 top, 1 bottom), whose color changes on the way down.
/// Put it over the [`ScrollArea`], at the bottom of a relative box.
pub fn soft_end(theme: &Theme, height: f32, at: f32) -> gpui::Div {
    let colors = &theme.tokens().colors;
    // The card is a tint over its solid base in dark themes: fade to what the two make together.
    let card = &theme.tokens().gradients.card;
    let tint = hsla(card.bottom().mix(at, card.top()));
    let over = |base: Hsla, color: Hsla| mix(base, Hsla { a: 1.0, ..color }, color.a);
    // Its shadow also darkens it from behind the tint.
    let shadows = theme.tokens().shadows.card_raised.0.iter().filter(|s| !s.inset);
    let end = over(shadows.fold(hsla(colors.card_solid), |base, s| over(base, hsla(s.color))), tint);
    div().absolute().left_0().right_0().bottom_0().h(theme.px(height)).bg(linear_gradient(
        180.,
        linear_color_stop(end.opacity(0.0), 0.0),
        linear_color_stop(end, 0.9),
    ))
}

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle =
            window.use_keyed_state(child_id(&self.id, "scroll"), cx, |_, _| ScrollHandle::new()).read(cx).clone();
        #[cfg(test)]
        if let Some(out) = &self.handle_out {
            *out.borrow_mut() = Some(handle.clone());
        }
        let metrics = window.use_keyed_state(child_id(&self.id, "metrics"), cx, |_, _| (0.0f32, 0.0f32));
        let track_id = child_id(&self.id, "track");
        let bar_id = child_id(&self.id, "bar");
        let track_bounds = bounds_state(&track_id, window, cx);
        let bar_pointer = pointer(&bar_id, window, cx);
        let dragging = window.use_keyed_state(child_id(&self.id, "drag"), cx, |_, _| None::<f32>);
        let hovered = bar_pointer.read(cx).hovered;
        let drag_grab = *dragging.read(cx);
        let thumb_hover = animate(
            child_id(&bar_id, "hover"),
            f32::from(u8::from(hovered || drag_grab.is_some())),
            Transition::hover(cx),
            window,
            cx,
        );
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let view = f32::from(handle.bounds().size.height);
        let max = f32::from(handle.max_offset().y);
        let offset = -f32::from(handle.offset().y);
        let min_thumb = f32::from(theme.px(MIN_THUMB));
        let bar = thumb(view, max, offset, min_thumb).map(|(top, height)| {
            let color = if drag_grab.is_some() {
                hsla(c.text_secondary)
            } else {
                // Blend a quarter of text_tertiary into stroke_strong so dark and light thumbs stay legible at rest.
                let rest = mix(hsla(c.stroke_strong), hsla(c.text_tertiary), 0.25);
                mix(rest, hsla(c.text_tertiary), thumb_hover)
            };
            let (thumb_track, thumb_drag, thumb_handle) = (track_bounds.clone(), dragging.clone(), handle.clone());
            let thumb_el = track_pointer(
                div()
                    .id(bar_id.clone())
                    .absolute()
                    .right_0()
                    .top(px(top))
                    .w(theme.px(8.0))
                    .h(px(height))
                    .rounded(theme.px(4.0))
                    .bg(color)
                    .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
                        let track_top = thumb_track.read(cx).unwrap_or_else(|| thumb_handle.bounds()).top();
                        let grab_offset_y = f32::from(e.position.y) - f32::from(track_top) - top;
                        thumb_drag.update(cx, |d, cx| {
                            *d = Some(grab_offset_y);
                            cx.notify();
                        });
                        cx.stop_propagation();
                    }),
                &bar_pointer,
            );
            let (click_bounds, click_drag, click_handle) = (track_bounds.clone(), dragging.clone(), handle.clone());
            let track = div()
                .id(track_id)
                .w(theme.px(12.0))
                .h_full()
                .relative()
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                    let rect = click_bounds.read(cx).unwrap_or_else(|| click_handle.bounds());
                    let pointer_y = f32::from(e.position.y) - f32::from(rect.top());
                    let track_view = f32::from(rect.size.height).max(view);
                    let grab = if pointer_y >= top && pointer_y <= top + height {
                        pointer_y - top
                    } else {
                        let new_offset = offset_for_thumb_top(pointer_y - height / 2.0, track_view, height, max);
                        click_handle.set_offset(point(px(0.), px(-new_offset)));
                        height / 2.0
                    };
                    click_drag.update(cx, |d, cx| {
                        *d = Some(grab);
                        cx.notify();
                    });
                    cx.stop_propagation();
                    window.refresh();
                })
                .child(thumb_el);
            measured(track, &track_bounds).absolute().top_0().bottom_0().right_0()
        });
        let mut root = self
            .base
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_children_prepainted({
                let handle = handle.clone();
                let metrics = metrics.clone();
                move |_, _, cx| {
                    let next_view = f32::from(handle.bounds().size.height);
                    let next_max = f32::from(handle.max_offset().y);
                    let prev = *metrics.read(cx);
                    if (next_view - prev.0).abs() > 0.5 || (next_max - prev.1).abs() > 0.5 {
                        metrics.update(cx, |m, cx| {
                            *m = (next_view, next_max);
                            cx.notify();
                        });
                    }
                }
            })
            .child(
                div()
                    .id(self.id.clone())
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .child(div().w_full().flex_none().flex().flex_col().children(self.children)),
            )
            .children(bar);
        if drag_grab.is_some() {
            let (drag_bounds, drag_state, drag_handle) = (track_bounds, dragging, handle);
            root = root.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let (tb, d, h) = (drag_bounds.clone(), drag_state.clone(), drag_handle.clone());
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let Some(grab) = *d.read(cx) else { return };
                            if e.pressed_button != Some(MouseButton::Left) {
                                d.update(cx, |state, cx| {
                                    *state = None;
                                    cx.notify();
                                });
                                window.refresh();
                                return;
                            }
                            let rect = tb.read(cx).unwrap_or_else(|| h.bounds());
                            let view = f32::from(rect.size.height);
                            let max = f32::from(h.max_offset().y);
                            let Some((_, thumb_h)) = thumb(view, max, -f32::from(h.offset().y), min_thumb) else {
                                return;
                            };
                            let thumb_top = f32::from(e.position.y) - f32::from(rect.top()) - grab;
                            let new_offset = offset_for_thumb_top(thumb_top, view, thumb_h, max);
                            let target = point(px(0.), px(-new_offset));
                            if h.offset() != target {
                                h.set_offset(target);
                                d.update(cx, |_, cx| cx.notify());
                                window.refresh();
                            }
                        });
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                                return;
                            }
                            drag_state.update(cx, |d, cx| {
                                *d = None;
                                cx.notify();
                            });
                            window.refresh();
                        });
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use zuno_core::{config::Appearance, theme::Theme as Palette, tokens::ResolvedTheme};
    use zuno_shell::gpui::{
        AnyWindowHandle, AppContext as _, Bounds, Context, ElementId, IntoElement, Modifiers, MouseButton,
        ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent, ScrollHandle, Styled as _, TestAppContext,
        VisualTestContext, Window, div, point, px, size,
    };

    use super::{ScrollArea, offset_for_thumb_top, thumb};
    use crate::{
        motion::child_id,
        style::{bounds_state, measured},
        theme::Theme,
    };

    #[test]
    fn thumb_tracks_the_offset() {
        assert_eq!(thumb(100.0, 0.0, 0.0, 24.0), None);
        let (top, h) = thumb(100.0, 100.0, 0.0, 24.0).unwrap();
        assert_eq!((top, h), (0.0, 50.0));
        assert_eq!(thumb(100.0, 100.0, 100.0, 24.0).unwrap().0, 50.0);
        assert_eq!(thumb(100.0, 10_000.0, 0.0, 24.0).unwrap().1, 24.0);
        assert_eq!(thumb(100.0, 100.0, 500.0, 24.0).unwrap().0, 50.0);
    }

    #[test]
    fn offset_for_thumb_top_maps_and_clamps() {
        assert_eq!(offset_for_thumb_top(0.0, 100.0, 50.0, 0.0), 0.0);
        assert_eq!(offset_for_thumb_top(0.0, 100.0, 100.0, 100.0), 0.0);
        assert_eq!(offset_for_thumb_top(-10.0, 100.0, 50.0, 200.0), 0.0);
        assert_eq!(offset_for_thumb_top(25.0, 100.0, 50.0, 200.0), 100.0);
        assert_eq!(offset_for_thumb_top(50.0, 100.0, 50.0, 200.0), 200.0);
        assert_eq!(offset_for_thumb_top(90.0, 100.0, 50.0, 200.0), 200.0);
    }

    fn install_theme(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Theme::new(
                ResolvedTheme::resolve(&Palette::resolve("frost"), &Appearance::default(), true),
                &[],
            ));
        });
    }

    fn tall_content(count: usize, height: f32) -> zuno_shell::gpui::Div {
        // Matches settings/mod.rs & home.rs: a flex column without .flex_none() or .h_full().
        div().flex().flex_col().gap(px(4.0)).children((0..count).map(|_| div().flex_none().w_full().h(px(height))))
    }

    #[gpui::test]
    fn flex_col_child_scroll_area_scrolls_on_wheel(cx: &mut TestAppContext) {
        install_theme(cx);
        let handle_slot: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
        let content_bounds_slot: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
        struct View {
            handle_slot: Rc<RefCell<Option<ScrollHandle>>>,
            content_bounds_slot: Rc<RefCell<Option<Bounds<Pixels>>>>,
        }
        impl Render for View {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let b = bounds_state(&"s1-content".into(), window, cx);
                *self.content_bounds_slot.borrow_mut() = *b.read(cx);
                let content = measured(
                    div().flex().flex_col().gap(px(4.0)).children((0..20).map(|_| div().w(px(120.0)).h(px(60.0)))),
                    &b,
                );
                div().size_full().flex().flex_col().child(div().flex_none().h(px(60.0))).child(
                    ScrollArea::new("s1").flex_1().min_h_0().capture_handle(self.handle_slot.clone()).child(content),
                )
            }
        }

        let vcx = cx.add_empty_window();
        let view = vcx.update(|_, cx| {
            cx.new(|_| View { handle_slot: handle_slot.clone(), content_bounds_slot: content_bounds_slot.clone() })
        });
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());

        let handle = handle_slot.borrow().clone().unwrap();
        let bounds = handle.bounds();
        let max_before = handle.max_offset();
        let offset_before = handle.offset();
        let content_bounds = content_bounds_slot.borrow().unwrap();
        assert_eq!(bounds.size, size(px(600.0), px(340.0)));
        assert_eq!(content_bounds.size.width, px(600.0));
        assert!(max_before.y > px(0.0), "expected positive max_offset.y, got {max_before:?}");

        vcx.simulate_event(ScrollEvent {
            position: point(px(300.0), px(200.0)),
            delta: ScrollDelta::Lines(point(0.0, -3.0)),
            ..Default::default()
        });
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());

        let offset_after = handle.offset();
        assert!(
            offset_after.y < offset_before.y,
            "expected wheel scroll to decrease offset.y: before={offset_before:?}, after={offset_after:?}"
        );
    }

    #[gpui::test]
    fn absolute_size_full_scroll_area_scrolls_on_wheel(cx: &mut TestAppContext) {
        install_theme(cx);
        let handle_slot: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
        struct View {
            handle_slot: Rc<RefCell<Option<ScrollHandle>>>,
        }
        impl Render for View {
            fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
                div().relative().size_full().child(
                    div().absolute().top_0().bottom_0().w_full().child(
                        ScrollArea::new("s2")
                            .size_full()
                            .capture_handle(self.handle_slot.clone())
                            .child(tall_content(20, 60.0)),
                    ),
                )
            }
        }

        let vcx = cx.add_empty_window();
        let view = vcx.update(|_, cx| cx.new(|_| View { handle_slot: handle_slot.clone() }));
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());

        let handle = handle_slot.borrow().clone().unwrap();
        let max_before = handle.max_offset();
        let offset_before = handle.offset();
        assert_eq!(handle.bounds().size, size(px(600.0), px(400.0)));
        assert!(max_before.y > px(0.0), "expected positive max_offset.y, got {max_before:?}");

        vcx.simulate_event(ScrollEvent {
            position: point(px(300.0), px(200.0)),
            delta: ScrollDelta::Lines(point(0.0, -3.0)),
            ..Default::default()
        });
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());

        let offset_after = handle.offset();
        assert!(
            offset_after.y < offset_before.y,
            "expected wheel scroll to decrease offset.y: before={offset_before:?}, after={offset_after:?}"
        );
    }

    #[gpui::test]
    fn fixed_height_scroll_area_scrolls_on_wheel(cx: &mut TestAppContext) {
        install_theme(cx);
        let handle_slot: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
        struct View {
            handle_slot: Rc<RefCell<Option<ScrollHandle>>>,
        }
        impl Render for View {
            fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
                div().w(px(500.0)).h(px(164.0)).overflow_hidden().child(
                    ScrollArea::new("s3")
                        .h(px(164.0))
                        .capture_handle(self.handle_slot.clone())
                        .child(tall_content(10, 40.0)),
                )
            }
        }

        let vcx = cx.add_empty_window();
        let view = vcx.update(|_, cx| cx.new(|_| View { handle_slot: handle_slot.clone() }));
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());

        let handle = handle_slot.borrow().clone().unwrap();
        assert_eq!(handle.bounds().size, size(px(500.0), px(164.0)));
        assert!(handle.max_offset().y > px(0.0));

        vcx.simulate_event(ScrollEvent {
            position: point(px(200.0), px(80.0)),
            delta: ScrollDelta::Lines(point(0.0, -2.0)),
            ..Default::default()
        });
        vcx.draw(point(px(0.), px(0.)), size(px(600.0), px(400.0)), |_, _| view.clone().into_any_element());
        assert!(handle.offset().y < px(0.0));
    }

    #[gpui::test]
    fn scrollbar_thumb_drags_track_clicks_and_allows_wheel_over_track(cx: &mut TestAppContext) {
        install_theme(cx);
        let handle_slot: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
        let track_slot: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
        struct View {
            handle_slot: Rc<RefCell<Option<ScrollHandle>>>,
            track_slot: Rc<RefCell<Option<Bounds<Pixels>>>>,
        }
        impl Render for View {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let id: ElementId = "drag-scroll".into();
                let tb = bounds_state(&child_id(&id, "track"), window, cx);
                *self.track_slot.borrow_mut() = *tb.read(cx);
                div().size_full().child(
                    ScrollArea::new(id)
                        .size_full()
                        .capture_handle(self.handle_slot.clone())
                        .child(tall_content(20, 60.0)),
                )
            }
        }

        let window = cx.add_window(|_, _| View { handle_slot: handle_slot.clone(), track_slot: track_slot.clone() });
        let handle_win: AnyWindowHandle = window.into();
        let mut vcx = VisualTestContext::from_window(handle_win, cx);
        vcx.simulate_resize(size(px(400.0), px(300.0)));
        vcx.run_until_parked();
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        vcx.run_until_parked();

        let handle = handle_slot.borrow().clone().unwrap();
        let bounds = handle.bounds();
        let max_y = f32::from(handle.max_offset().y);
        assert!(max_y > 0.0, "expected overflow, got {max_y}");
        let view_h = f32::from(bounds.size.height);
        let (_, thumb_h) = thumb(view_h, max_y, 0.0, 24.0).unwrap();

        // Thumb must appear right after initial layout so dragging works without scrolling first.
        let track_x = bounds.right() - px(4.0);
        let start_y = bounds.top() + px(thumb_h / 2.0);
        vcx.simulate_mouse_down(point(track_x, start_y), MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(point(track_x, start_y + px(80.0)), MouseButton::Left, Modifiers::none());
        let dragged = -f32::from(handle.offset().y);
        assert!(dragged > 0.0, "expected dragging thumb immediately after initial layout to scroll, got {dragged}");

        // Releasing stops the drag; further movement must not change offset.
        vcx.simulate_mouse_up(point(track_x, start_y + px(80.0)), MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(point(track_x, bounds.top() + px(2.0)), None, Modifiers::none());
        assert_eq!(-f32::from(handle.offset().y), dragged);

        // Wheel over the right-edge scrollbar track must still scroll.
        vcx.simulate_event(ScrollEvent {
            position: point(track_x, bounds.top() + px(10.0)),
            delta: ScrollDelta::Lines(point(0.0, -2.0)),
            ..Default::default()
        });
        vcx.run_until_parked();
        let after_wheel = -f32::from(handle.offset().y);
        assert!(after_wheel > dragged, "expected wheel over track to scroll further: {after_wheel} <= {dragged}");

        // Clicking the track below the thumb jumps near the bottom.
        vcx.update(|_, _| handle.set_offset(point(px(0.), px(0.))));
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        vcx.run_until_parked();
        vcx.simulate_mouse_down(point(track_x, bounds.bottom() - px(10.0)), MouseButton::Left, Modifiers::none());
        let jumped = -f32::from(handle.offset().y);
        assert!(jumped > max_y * 0.5, "expected track click near bottom to jump past halfway, got {jumped}/{max_y}");
        // If left button was released outside the window, a move with pressed_button=None ends drag.
        vcx.simulate_mouse_move(point(track_x, bounds.top() + px(2.0)), None, Modifiers::none());
        assert_eq!(-f32::from(handle.offset().y), jumped);
        vcx.simulate_mouse_up(point(track_x, bounds.bottom() - px(10.0)), MouseButton::Left, Modifiers::none());
    }

    #[gpui::test]
    fn block_mouse_except_scroll_overlay_allows_wheel_scroll(cx: &mut TestAppContext) {
        use zuno_shell::gpui::InteractiveElement as _;

        install_theme(cx);
        let handle_slot: Rc<RefCell<Option<ScrollHandle>>> = Rc::new(RefCell::new(None));
        let clicked = Rc::new(RefCell::new(false));
        struct View {
            handle_slot: Rc<RefCell<Option<ScrollHandle>>>,
            clicked: Rc<RefCell<bool>>,
        }
        impl Render for View {
            fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
                let clicked = self.clicked.clone();
                div()
                    .relative()
                    .size_full()
                    .child(
                        ScrollArea::new("gated").size_full().capture_handle(self.handle_slot.clone()).child(
                            div()
                                .id("under-button")
                                .on_mouse_down(MouseButton::Left, move |_, _, _| *clicked.borrow_mut() = true)
                                .child(tall_content(20, 60.0)),
                        ),
                    )
                    .child(div().id("gate").absolute().inset_0().block_mouse_except_scroll())
            }
        }

        let vcx = cx.add_empty_window();
        let view = vcx.update(|_, cx| cx.new(|_| View { handle_slot: handle_slot.clone(), clicked: clicked.clone() }));
        vcx.draw(point(px(0.), px(0.)), size(px(500.0), px(300.0)), |_, _| view.clone().into_any_element());

        let handle = handle_slot.borrow().clone().unwrap();
        vcx.simulate_event(ScrollEvent {
            position: point(px(250.0), px(150.0)),
            delta: ScrollDelta::Lines(point(0.0, -3.0)),
            ..Default::default()
        });
        assert!(handle.offset().y < px(0.0), "expected wheel to scroll behind block_mouse_except_scroll overlay");

        vcx.simulate_mouse_down(point(px(250.0), px(150.0)), MouseButton::Left, Modifiers::none());
        assert!(!*clicked.borrow(), "expected mouse down behind block_mouse_except_scroll overlay to be blocked");
    }
}
