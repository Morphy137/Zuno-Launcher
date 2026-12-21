//! The hub title bar (`.titlebar` in `Main.svelte`): the Zuno mark and title on a drag area,
//! and the Windows 11 caption buttons. The buttons are native caption hit-test areas (Snap
//! layouts, double-click maximize), drawn like the Svelte ones: 1 px glyphs, subtle hover, and a
//! red close button with a white glyph.

use std::rc::Rc;

use zuno_shell::gpui::{
    self, AccessibleAction, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
    prelude::FluentBuilder as _, svg,
};

use super::Handler;
use crate::{
    actions::{Activate, CONTEXT},
    i18n::t,
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

const MINIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M1 5h8" stroke="#000" stroke-width="1" stroke-linecap="round"/></svg>"##;
const MAXIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="1.5" y="1.5" width="7" height="7" rx="0.8" fill="none" stroke="#000" stroke-width="1"/></svg>"##;
const RESTORE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="1.5" y="3" width="5.5" height="5.5" rx="0.8" fill="none" stroke="#000" stroke-width="1"/><path d="M3 3V1.8c0-.44.36-.8.8-.8H8.2c.44 0 .8.36.8.8v4.4c0 .44-.36.8-.8.8H7" fill="none" stroke="#000" stroke-width="1"/></svg>"##;
const CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M2 2l6 6M8 2L2 8" stroke="#000" stroke-width="1.1" stroke-linecap="round"/></svg>"##;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

#[derive(IntoElement)]
pub struct TitleBar {
    id: ElementId,
    title: SharedString,
    on_close: Handler,
    on_restore: Option<Handler>,
}

impl TitleBar {
    /// `on_close` runs for both the close button click and keyboard close; make both match the
    /// window's should-close handler.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self { id: id.into(), title: title.into(), on_close: Rc::new(on_close), on_restore: None }
    }

    /// Restores a maximized window when the maximize button is activated from the keyboard (GPUI can
    /// only maximize). A click is left to the native caption button, which toggles by itself.
    pub fn on_restore(mut self, on_restore: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_restore = Some(Rc::new(on_restore));
        self
    }
}

fn caption_button(
    id: ElementId,
    kind: Caption,
    maximized: bool,
    on_close: Handler,
    on_restore: Option<Handler>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let pointer_state = pointer(&id, window, cx);
    let p = *pointer_state.read(cx);
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let hover = animate(child_id(&id, "hover"), f32::from(u8::from(p.hovered)), Transition::hover(cx), window, cx);
    let (label, glyph, area) = match kind {
        Caption::Minimize => ("window.minimize", MINIMIZE, WindowControlArea::Min),
        Caption::Maximize if maximized => ("window.restore", RESTORE, WindowControlArea::Max),
        Caption::Maximize => ("window.maximize", MAXIMIZE, WindowControlArea::Max),
        Caption::Close => ("window.close", CLOSE, WindowControlArea::Close),
    };
    let label = t(cx, label);
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let (hover_bg, hover_ink) = match kind {
        Caption::Close => (hsla(c.danger), hsla(c.text_on_accent)),
        _ => (hsla(c.subtle_hover), hsla(c.text_primary)),
    };
    let pressed_bg = match kind {
        Caption::Close => hsla(c.danger).opacity(0.9),
        _ => hsla(c.subtle_pressed),
    };
    let bg = if p.pressed { pressed_bg } else { mix(hover_bg.opacity(0.0), hover_bg, hover) };
    let ink = mix(hsla(c.text_secondary), hover_ink, hover);
    let on_click_close = on_close.clone();
    // Keyboard and accessibility activation toggle here; a mouse click is the native button's.
    let toggle: Handler = Rc::new(move |window, cx| match &on_restore {
        Some(restore) if window.is_maximized() => restore(window, cx),
        _ => window.zoom_window(),
    });
    let a11y_toggle = toggle.clone();
    let el = div()
        .id(id.clone())
        .relative()
        .w(theme.px(44.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .window_control_area(area)
        .track_focus(&focus)
        .key_context(CONTEXT)
        .role(Role::Button)
        .aria_label(label)
        .child(svg().data(glyph).size(theme.px(10.0)).text_color(ink))
        .when(ring, |el| el.child(focus_ring(theme, gpui::px(0.), -2.0)))
        .on_click(move |_, window, cx| {
            match kind {
                Caption::Minimize => window.minimize_window(),
                // The native caption button maximizes and restores; handling the click here as
                // well would stop it, and `zoom_window` can only maximize.
                Caption::Maximize => return,
                Caption::Close => on_click_close(window, cx),
            }
            cx.stop_propagation();
        })
        .on_action(move |_: &Activate, window, cx| match kind {
            Caption::Minimize => window.minimize_window(),
            Caption::Maximize => toggle(window, cx),
            Caption::Close => on_close(window, cx),
        })
        // A screen reader's Click becomes a synthetic GPUI click, which the native caption
        // button never sees: handle it here (this also replaces the click fallback).
        .when(kind == Caption::Maximize, |el| {
            el.on_a11y_action(AccessibleAction::Click, move |_, window, cx| a11y_toggle(window, cx))
        });
    track_pointer(el, &pointer_state)
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let maximized = window.is_maximized();
        let buttons: Vec<_> = [(Caption::Minimize, "min"), (Caption::Maximize, "max"), (Caption::Close, "close")]
            .into_iter()
            .map(|(kind, name)| {
                caption_button(
                    child_id(&self.id, name),
                    kind,
                    maximized,
                    self.on_close.clone(),
                    self.on_restore.clone(),
                    window,
                    cx,
                )
                .into_any_element()
            })
            .collect();
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        div()
            .flex_none()
            .h(s(34.0))
            .w_full()
            .flex()
            .child(
                div()
                    .id(child_id(&self.id, "drag"))
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(s(8.0))
                    .pl(s(14.0))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .size(s(16.0))
                            .rounded(s(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme.gradient(&theme.tokens().gradients.mark))
                            .text_size(s(10.0))
                            .font_weight(theme.semibold())
                            .text_color(hsla(c.mark_glyph))
                            .child("Z"),
                    )
                    .child(
                        div()
                            .text_size(theme.text_size(TextSize::Caption))
                            .font_weight(theme.semibold())
                            .text_color(hsla(c.text_secondary))
                            .child(self.title),
                    ),
            )
            .children(buttons)
    }
}
