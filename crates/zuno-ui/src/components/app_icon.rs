//! An item's icon (`AppIcon.svelte`): the cached catalog icon of an app, or the glyph of its kind.

use zuno_shell::gpui::{
    self, App, IntoElement, ObjectFit, ParentElement as _, RenderOnce, SharedString, Styled as _, StyledImage as _,
    Window, div, img, prelude::FluentBuilder as _,
};

use crate::{
    assets::catalog_path,
    components::Glyph,
    theme::{Theme, hsla},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    App,
    Folder,
    Script,
}

impl ItemKind {
    fn glyph(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Folder => "folder",
            Self::Script => "script",
        }
    }
}

#[derive(IntoElement)]
pub struct AppIcon {
    kind: ItemKind,
    /// Stem of the cached icon files (`<stem>-<size>[-light].png`).
    icon: Option<SharedString>,
    size: f32,
    circular: bool,
}

impl AppIcon {
    pub fn new(kind: ItemKind, icon: Option<SharedString>) -> Self {
        Self { kind, icon, size: 32.0, circular: false }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn circular(mut self, circular: bool) -> Self {
        self.circular = circular;
        self
    }
}

impl RenderOnce for AppIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::for_window(window, cx);
        let px = theme.px(self.size);
        match (self.kind, self.icon) {
            (ItemKind::App, Some(stem)) => {
                // The 64 px file when the icon is drawn over 32 physical px (2x and up).
                let physical = f32::from(px) * window.scale_factor();
                let file = theme.tokens().scheme.app_icon_file(&stem, if physical > 32.5 { 64 } else { 32 });
                div().flex_none().size(px).when(self.circular, |el| el.rounded_full().overflow_hidden()).child(
                    img(catalog_path(&file))
                        .size(px)
                        .object_fit(ObjectFit::Contain)
                        .when(self.circular, |el| el.rounded_full()),
                )
            }
            (kind, _) => {
                let c = &theme.tokens().colors;
                let color = match kind {
                    ItemKind::Folder => c.icon_folder,
                    ItemKind::Script => c.icon_script,
                    ItemKind::App => c.text_secondary,
                };
                div()
                    .flex_none()
                    .size(px)
                    .when(self.circular, |el| el.rounded_full())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Glyph::new(kind.glyph()).size((self.size * 0.85).round()).color(hsla(color)))
            }
        }
    }
}
