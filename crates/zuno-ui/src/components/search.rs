//! The hub search field (`.search` in `Main.svelte`) on `gpui-component`'s text input engine:
//! caret, selection, clipboard, undo and IME come from it; the look comes from the theme.
//! Focused it brightens, takes an accent edge with a heavier bottom line and a soft glow.

use gpui_base::input::{Input, InputAccessibility, InputEditorStyle, InputState};
use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, App, AppContext as _, ElementId, Entity, Focusable as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, Styled as _, Window, div,
};

use super::Glyph;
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
}

impl SearchInput {
    /// A single-line input state for [`SearchInput::new`]; keep it in the owning view.
    pub fn state(window: &mut Window, cx: &mut App) -> Entity<InputState> {
        cx.new(|cx| InputState::new(window, cx))
    }

    /// `placeholder` is also the accessible name.
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>, placeholder: impl Into<SharedString>) -> Self {
        Self { id: id.into(), state: state.clone(), placeholder: placeholder.into() }
    }
}

impl RenderOnce for SearchInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.state.read(cx).focus_handle(cx).contains_focused(window, cx);
        let shown_placeholder =
            window.use_keyed_state(child_id(&self.id, "placeholder"), cx, |_, _| SharedString::default());
        let placeholder_changed = *shown_placeholder.read(cx) != self.placeholder;
        if placeholder_changed {
            shown_placeholder.update(cx, |p, _| *p = self.placeholder.clone());
        }
        let t = animate(child_id(&self.id, "focus"), f32::from(u8::from(focused)), Transition::enter(cx), window, cx);
        let theme = Theme::of(cx).clone();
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

        // Rest: strong stroke ring + field shadow. Focus: accent ring, 2 px accent bottom line and
        // a 3 px accent glow, all faded in by `t`.
        let accent = hsla(c.accent);
        let mut shadows = vec![theme.shadow(&Shadow { spread: 1.0, ..Shadow::inset(0.0, 0.0, 0.0, c.stroke_strong) })];
        shadows[0].color = mix(hsla(c.stroke_strong), accent, t);
        let mut bottom = theme.shadow(&Shadow::inset(0.0, -2.0, 0.0, c.accent));
        bottom.color = accent.opacity(t);
        shadows.push(bottom);
        shadows.extend(theme.shadows(&theme.tokens().shadows.field));
        let mut glow = theme.shadow(&Shadow { spread: 3.0, ..Shadow::new(0.0, 0.0, 0.0, c.accent_glow) });
        glow.spread_radius *= t;
        shadows.push(glow);

        div()
            .flex_1()
            .h(s(34.0))
            .flex()
            .items_center()
            .gap(s(10.0))
            .px(s(12.0))
            .rounded(theme.radius_control())
            .bg(mix(hsla(c.card_solid), hsla(c.field_focus), t))
            .shadow(shadows)
            .text_color(hsla(c.text_secondary))
            .child(
                Glyph::new("search")
                    .size(16.0)
                    .on(focused)
                    .color(hsla(c.text_secondary))
                    .animated(child_id(&self.id, "glyph")),
            )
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
