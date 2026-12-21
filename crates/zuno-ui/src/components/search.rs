//! The hub search field (`.search` in `Main.svelte`) on `gpui-component`'s text input engine:
//! caret, selection, clipboard, undo and IME come from it; the look comes from the theme.
//! Neutral while unfocused; focused it brightens with a subtle accent border, bottom bar and soft
//! blurred glow, and blurs on an outside click.

use std::rc::Rc;

use gpui_base::input::{Input, InputAccessibility, InputEditorStyle, InputState};
use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, App, AppContext as _, BoxShadow, ElementId, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{Glyph, Handler};
use crate::{
    motion::{Transition, animate, child_id},
    style::mix,
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct SearchInput {
    id: ElementId,
    state: Entity<InputState>,
    placeholder: SharedString,
    on_blur: Option<Handler>,
}

impl SearchInput {
    /// A single-line input state for [`SearchInput::new`]; keep it in the owning view.
    pub fn state(window: &mut Window, cx: &mut App) -> Entity<InputState> {
        cx.new(|cx| InputState::new(window, cx))
    }

    /// `placeholder` is also the accessible name.
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>, placeholder: impl Into<SharedString>) -> Self {
        Self { id: id.into(), state: state.clone(), placeholder: placeholder.into(), on_blur: None }
    }

    /// Runs when a click lands outside the search field while it is focused. Without one, the
    /// field blurs via `window.blur(cx)`.
    pub fn on_blur(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_blur = Some(Rc::new(handler));
        self
    }
}

/// Shadow stack for [`SearchInput`]: neutral stroke ring + field depth at `t == 0`, blending in
/// a subtle accent ring, bottom accent line and soft blurred outer glow as `t -> 1`.
fn search_shadows(theme: &Theme, t: f32) -> Vec<BoxShadow> {
    let t = t.clamp(0.0, 1.0);
    let c = &theme.tokens().colors;
    let accent = hsla(c.accent);
    let mut ring = theme.ring(c.stroke);
    if t > 0.001 {
        ring.color = mix(hsla(c.stroke), accent.opacity(0.45), t);
    }
    let mut shadows = vec![ring];
    if t > 0.001 {
        let mut bottom = theme.shadow(&Shadow::inset(0.0, -1.5, 0.0, c.accent));
        bottom.color = accent.opacity(0.85 * t);
        shadows.push(bottom);
    }
    shadows.extend(theme.shadows(&theme.tokens().shadows.field));
    if t > 0.001 {
        let mut glow = theme.shadow(&Shadow::new(0.0, 1.0, 8.0, c.accent_glow));
        glow.color = glow.color.opacity(t * 0.45);
        shadows.push(glow);
    }
    shadows
}

impl RenderOnce for SearchInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus_handle = self.state.read(cx).focus_handle(cx);
        let focused = focus_handle.contains_focused(window, cx);
        let shown_placeholder =
            window.use_keyed_state(child_id(&self.id, "placeholder"), cx, |_, _| SharedString::default());
        let placeholder_changed = *shown_placeholder.read(cx) != self.placeholder;
        if placeholder_changed {
            shown_placeholder.update(cx, |p, _| *p = self.placeholder.clone());
        }
        let t = animate(child_id(&self.id, "focus"), f32::from(u8::from(focused)), Transition::enter(cx), window, cx);
        let theme = Theme::for_window(window, cx).clone();
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);

        let style = InputEditorStyle {
            foreground: hsla(c.text_primary),
            muted_foreground: hsla(c.text_tertiary),
            background: gpui::transparent_black(),
            border: gpui::transparent_black(),
            selection: hsla(c.accent).opacity(0.35),
            caret: hsla(c.text_primary),
            ..InputEditorStyle::default()
        };
        let placeholder = self.placeholder.clone();
        self.state.update(cx, |state, cx| {
            state.set_editor_style(style);
            state.set_accessibility(
                InputAccessibility::new(Some(Role::SearchInput))
                    .with_label(Some(placeholder.clone()))
                    .with_placeholder(Some(placeholder.clone())),
            );
            if placeholder_changed {
                state.set_placeholder(placeholder, window, cx);
            }
        });

        let shadows = search_shadows(&theme, t);
        let on_blur = self.on_blur;

        div()
            .id(self.id)
            .flex_1()
            .h(s(34.0))
            .flex()
            .items_center()
            .gap(s(10.0))
            .px(s(12.0))
            .rounded(theme.radius_control())
            .bg(mix(hsla(c.control), hsla(c.field_focus), t))
            .shadow(shadows)
            .text_color(hsla(c.text_secondary))
            .when(focused, |el| {
                el.on_mouse_down_out(move |_, window, cx| {
                    if !focus_handle.contains_focused(window, cx) {
                        return;
                    }
                    if let Some(on_blur) = &on_blur {
                        on_blur(window, cx);
                    } else {
                        window.blur(cx);
                    }
                })
            })
            .child(Glyph::new("search").size(16.0).color(mix(hsla(c.text_tertiary), hsla(c.accent_glyph), t)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme.text_size(TextSize::Control))
                    .text_color(hsla(c.text_primary))
                    .child(Input::new(&self.state)),
            )
    }
}

#[cfg(test)]
mod tests {
    use zuno_core::{config::Appearance, theme::Theme as Palette, tokens::ResolvedTheme};
    use zuno_shell::gpui::px;

    use super::*;

    fn theme(id: &str) -> Theme {
        Theme::new(ResolvedTheme::resolve(&Palette::resolve(id), &Appearance::default(), true), &[])
    }

    #[test]
    fn unfocused_search_has_no_bottom_bar_or_glow() {
        let theme = theme("frost");
        let field_count = theme.tokens().shadows.field.layers().len();
        let shadows = search_shadows(&theme, 0.0);
        assert_eq!(shadows.len(), 1 + field_count);
        assert_eq!(shadows[0].color, hsla(theme.tokens().colors.stroke));
        assert!(shadows[0].inset);
    }

    #[test]
    fn focused_search_uses_soft_blurred_glow_with_zero_spread() {
        let theme = theme("midnight");
        let field_count = theme.tokens().shadows.field.layers().len();
        let shadows = search_shadows(&theme, 1.0);
        assert_eq!(shadows.len(), 3 + field_count);
        let bottom = &shadows[1];
        assert!(bottom.inset);
        assert_eq!(bottom.offset.y, px(-1.5));
        let glow = shadows.last().expect("outer glow");
        assert!(!glow.inset);
        assert_eq!(glow.spread_radius, px(0.0));
        assert!(f32::from(glow.blur_radius) > 0.0);
        assert!(glow.color.a < hsla(theme.tokens().colors.accent_glow).a);
    }
}
