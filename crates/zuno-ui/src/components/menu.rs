//! Context menu (`ContextMenu.svelte`): opens at the pointer, kept inside the window, first entry
//! focused. Up/Down/Home/End move, Enter/Space run, Esc, Tab or a click outside close.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, Entity, Global, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Toggled, Window, anchored, deferred, div, prelude::FluentBuilder as _, px,
};

use super::{Glyph, Handler};
use crate::{
    actions::{Activate, Cancel, FocusNext, FocusPrev, OVERLAY, SelectFirst, SelectLast, SelectNext, SelectPrev},
    marker::{cascade_reset, marker},
    motion::{Transition, child_id},
    style::{PRESSED_OPACITY, focus_handle, just_opened, presence},
    theme::{TextSize, Theme, hsla},
};

#[derive(Clone, Copy)]
enum Leading {
    Glyph(&'static str),
    Check(bool),
}

pub struct MenuEntry {
    leading: Option<Leading>,
    pub label: SharedString,
    pub action: Handler,
    pub danger: bool,
    /// Draws a divider above this entry.
    pub separated: bool,
}

impl MenuEntry {
    pub fn new(label: impl Into<SharedString>, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { leading: None, label: label.into(), action: Rc::new(action), danger: false, separated: false }
    }

    pub fn glyph(mut self, name: &'static str) -> Self {
        self.leading = Some(Leading::Glyph(name));
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.leading = Some(Leading::Check(checked));
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn separated(mut self) -> Self {
        self.separated = true;
        self
    }
}

/// A press closes a menu on mouse down; the click that follows on the button that opened it
/// must not open it again. Longer than any click, shorter than a deliberate second press.
const REOPEN_GUARD: Duration = Duration::from_millis(400);

/// The menu last closed by a press outside it, and when.
#[derive(Default)]
struct Dismissed(Option<(ElementId, Instant)>);

impl Global for Dismissed {}

/// True (once) when menu `id` was just closed by a press outside it: the opener that took that
/// press toggles the menu closed instead of reopening it.
pub fn just_dismissed(id: &ElementId, cx: &mut App) -> bool {
    let Some((dismissed, at)) = cx.try_global::<Dismissed>().and_then(|d| d.0.clone()) else { return false };
    cx.set_global(Dismissed(None));
    dismissed == *id && at.elapsed() < REOPEN_GUARD
}

#[derive(IntoElement)]
pub struct ContextMenu {
    id: ElementId,
    open: bool,
    position: Point<Pixels>,
    entries: Vec<MenuEntry>,
    on_close: Handler,
}

impl ContextMenu {
    /// Keep rendering it while closed so it can play its exit; `position` is in window px.
    pub fn new(
        id: impl Into<ElementId>,
        open: bool,
        position: Point<Pixels>,
        entries: Vec<MenuEntry>,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self { id: id.into(), open, position, entries, on_close: Rc::new(on_close) }
    }
}

/// Moves a highlight over `len` rows, wrapping like the Svelte menus.
pub(crate) fn step(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let len = len as isize;
    Some(match current {
        None if delta >= 0 => 0,
        None => (len - 1) as usize,
        Some(i) => (i as isize + delta).rem_euclid(len) as usize,
    })
}

fn set(state: &Entity<Option<usize>>, value: Option<usize>, cx: &mut App) {
    state.update(cx, |s, cx| {
        if *s != value {
            *s = value;
            cx.notify();
        }
    });
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let highlight = window.use_keyed_state(child_id(&id, "highlight"), cx, |_, _| None::<usize>);
        let focus = focus_handle(&id, window, cx);
        let fresh = just_opened(&id, self.open, window, cx);
        if fresh {
            set(&highlight, Some(0), cx);
            let focus = focus.clone();
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
        let Some(t) = presence(&id, self.open, window, cx) else {
            return div().into_any_element();
        };
        let current = *highlight.read(cx);
        let len = self.entries.len();
        let entrance =
            self.open.then(|| cascade_reset(child_id(&id, "items"), Transition::hover(cx), fresh, window, cx));
        let theme = Theme::for_window(window, cx).clone();
        // The light behind the current entry; it glides to the next one.
        let mut lit = current.map(|i| {
            let wash = div().size_full().rounded(theme.radius_control()).bg(hsla(theme.tokens().colors.subtle_hover));
            marker(child_id(&id, "lit"), i as u64, wash, window, cx).appear(fresh)
        });
        let c = &theme.tokens().colors;
        let pressed_bg = hsla(c.subtle_pressed);
        let s = |v: f32| theme.px(v);
        let on_close = self.on_close.clone();
        let mut panel = div()
            .id(id.clone())
            .track_focus(&focus)
            .key_context(OVERLAY)
            .role(Role::Menu)
            .relative()
            .top(s(-8.0 * (1.0 - t)))
            .opacity((t * 1.6).min(1.0))
            .min_w(s(180.0))
            .max_w(s(280.0))
            .flex()
            .flex_col()
            .p(s(4.0))
            .rounded(theme.radius_window())
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(theme.popup_shadows(4.0, 14.0, c.shadow_popup))
            .font_family(theme.font_family())
            .text_size(theme.text_size(TextSize::Caption));

        let mut items: Vec<AnyElement> = Vec::with_capacity(len * 2);
        let actions: Vec<Handler> = self.entries.iter().map(|e| e.action.clone()).collect();
        for (i, entry) in self.entries.into_iter().enumerate() {
            if entry.separated {
                items.push(div().my(s(4.0)).h(px(1.)).bg(hsla(c.stroke)).into_any_element());
            }
            let come = entrance.map_or(1.0, |entrance| entrance.at(i));
            let lit = if current == Some(i) { lit.take() } else { None };
            let (close, action, hover_state) = (on_close.clone(), entry.action.clone(), highlight.clone());
            items.push(
                div()
                    .id(ElementId::NamedChild(std::sync::Arc::new(id.clone()), format!("item-{i}").into()))
                    .role(Role::MenuItem)
                    .aria_label(entry.label.clone())
                    .when(current == Some(i), |el| el.aria_active_descendant())
                    .relative()
                    .px(s(10.0))
                    .py(s(6.0))
                    // CSS `line-height: normal` for Segoe UI at the caption size.
                    .line_height(s(16.0))
                    .rounded(theme.radius_control())
                    .top(s(-6.0 * (1.0 - come)))
                    .opacity(come)
                    .children(lit)
                    .text_color(hsla(if entry.danger { c.danger } else { c.text_primary }))
                    .map(|row| {
                        let Some(leading) = entry.leading else {
                            return row.child(div().relative().truncate().child(entry.label));
                        };
                        let row = row.flex().items_center().gap(s(10.0));
                        let icon = div().flex_none().size(s(14.0)).flex().items_center().justify_center();
                        let row = match leading {
                            Leading::Glyph(name) => {
                                row.child(icon.child(Glyph::new(name).size(14.0).color(hsla(c.glyph))))
                            }
                            Leading::Check(on) => row
                                .role(Role::MenuItemCheckBox)
                                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                                .child(
                                    icon.when(on, |el| el.child(Glyph::new("check").size(14.0).color(hsla(c.accent)))),
                                ),
                        };
                        row.child(div().min_w_0().truncate().child(entry.label))
                    })
                    .when(self.open, |el| {
                        el.cursor_pointer()
                            .active(move |s| s.bg(pressed_bg).opacity(PRESSED_OPACITY))
                            .on_hover(move |hovered, _, cx| {
                                if *hovered {
                                    set(&hover_state, Some(i), cx);
                                }
                            })
                            .on_click(move |_, window, cx| {
                                close(window, cx);
                                action(window, cx);
                            })
                    })
                    .into_any_element(),
            );
        }
        panel = panel.children(items);
        if self.open {
            let close = |f: &Handler| {
                let f = f.clone();
                move |window: &mut Window, cx: &mut App| f(window, cx)
            };
            let (c1, c2, c3, c4) = (close(&on_close), close(&on_close), close(&on_close), close(&on_close));
            let mv = |delta: isize, to_end: Option<bool>| {
                let h = highlight.clone();
                move |cx: &mut App| {
                    let next = match to_end {
                        Some(false) => (len > 0).then_some(0),
                        Some(true) => len.checked_sub(1),
                        None => step(*h.read(cx), len, delta),
                    };
                    set(&h, next, cx);
                }
            };
            let (down, up, home, end) = (mv(1, None), mv(-1, None), mv(0, Some(false)), mv(0, Some(true)));
            let run = highlight.clone();
            let run_close = on_close.clone();
            panel = panel
                .occlude()
                .on_mouse_down_out({
                    let id = id.clone();
                    move |_, window, cx| {
                        cx.set_global(Dismissed(Some((id.clone(), Instant::now()))));
                        c1(window, cx)
                    }
                })
                .on_action(move |_: &Cancel, window, cx| c2(window, cx))
                .on_action(move |_: &FocusNext, window, cx| c3(window, cx))
                .on_action(move |_: &FocusPrev, window, cx| c4(window, cx))
                .on_action(move |_: &SelectNext, _, cx| down(cx))
                .on_action(move |_: &SelectPrev, _, cx| up(cx))
                .on_action(move |_: &SelectFirst, _, cx| home(cx))
                .on_action(move |_: &SelectLast, _, cx| end(cx))
                .on_action(move |_: &Activate, window, cx| {
                    if let Some(action) = run.read(cx).and_then(|i| actions.get(i).cloned()) {
                        run_close(window, cx);
                        action(window, cx);
                    }
                })
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
        }
        deferred(anchored().position(self.position).snap_to_window_with_margin(s(4.0)).child(panel))
            .with_priority(2)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn highlight_wraps_both_ways() {
        assert_eq!(step(None, 3, 1), Some(0));
        assert_eq!(step(None, 3, -1), Some(2));
        assert_eq!(step(Some(2), 3, 1), Some(0));
        assert_eq!(step(Some(0), 3, -1), Some(2));
        assert_eq!(step(Some(1), 3, 1), Some(2));
        assert_eq!(step(Some(0), 0, 1), None);
    }
}
