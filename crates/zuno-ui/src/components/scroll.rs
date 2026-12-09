//! A vertical scroll area with Zuno's thin scrollbar (8 px thumb in `strokeStrong`). It scrolls
//! without overscroll bounce, as `overscroll-behavior: none` does in the Svelte UI.

use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    ScrollHandle, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, div, px,
};

use crate::{
    motion::child_id,
    style::{pointer, track_pointer},
    theme::{Theme, hsla},
};

/// Shortest thumb, logical px.
const MIN_THUMB: f32 = 24.0;

#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    base: gpui::Div,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), base: div(), children: Vec::new() }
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

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle =
            window.use_keyed_state(child_id(&self.id, "scroll"), cx, |_, _| ScrollHandle::new()).read(cx).clone();
        let bar_id = child_id(&self.id, "bar");
        let bar_pointer = pointer(&bar_id, window, cx);
        let hovered = bar_pointer.read(cx).hovered;
        let theme = Theme::of(cx);
        let c = &theme.tokens().colors;
        let view = f32::from(handle.bounds().size.height);
        let max = f32::from(handle.max_offset().y);
        let offset = -f32::from(handle.offset().y);
        let bar = thumb(view, max, offset, f32::from(theme.px(MIN_THUMB))).map(|(top, height)| {
            let color = hsla(if hovered { c.text_tertiary } else { c.stroke_strong });
            track_pointer(
                div()
                    .id(bar_id.clone())
                    .absolute()
                    .right_0()
                    .top(px(top))
                    .w(theme.px(8.0))
                    .h(px(height))
                    .rounded(theme.px(4.0))
                    .bg(color),
                &bar_pointer,
            )
        });
        self.base
            .relative()
            .overflow_hidden()
            .child(
                div().id(self.id.clone()).size_full().overflow_y_scroll().track_scroll(&handle).children(self.children),
            )
            .children(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::thumb;

    #[test]
    fn thumb_tracks_the_offset() {
        assert_eq!(thumb(100.0, 0.0, 0.0, 24.0), None);
        let (top, h) = thumb(100.0, 100.0, 0.0, 24.0).unwrap();
        assert_eq!((top, h), (0.0, 50.0));
        assert_eq!(thumb(100.0, 100.0, 100.0, 24.0).unwrap().0, 50.0);
        assert_eq!(thumb(100.0, 10_000.0, 0.0, 24.0).unwrap().1, 24.0);
        assert_eq!(thumb(100.0, 100.0, 500.0, 24.0).unwrap().0, 50.0);
    }
}
