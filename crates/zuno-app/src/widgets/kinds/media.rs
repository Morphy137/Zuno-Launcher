//! Media: the Windows media session (SMTC) with artwork and transport controls.

use std::sync::Arc;

use zuno_core::dock::media::{self, MediaCommand, MediaInfo};
use zuno_shell::gpui::{
    AnyElement, App, ElementId, IntoElement, ObjectFit, ParentElement as _, RenderImage, SharedString, Styled as _,
    StyledImage as _, Window, div, img, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::t,
    style::focus_ring,
    theme::{TextSize, hsla},
};

use super::super::Spec;
use crate::hub::ui::{self, handler, interactive};

pub const SPEC: Spec = Spec { key: "media", label: "widgets.kind.media", glyph: "music" };

/// The current session's artwork, decoded once per track (per media-properties change).
#[derive(Default)]
pub struct Artwork {
    cached: Option<(u32, Arc<RenderImage>)>,
}

impl Artwork {
    /// The artwork of `media` as a `size` logical px square; `None` without one.
    pub fn get(&mut self, media: Option<&MediaInfo>, size: f32, cx: &App) -> Option<Arc<RenderImage>> {
        let generation = media.map_or(0, |m| m.art);
        if generation == 0 {
            return None;
        }
        if let Some((g, image)) = &self.cached
            && *g == generation
        {
            return Some(image.clone());
        }
        let device = (size * Theme::of(cx).tokens().ui_scale * 2.0).round() as u32;
        let art = media::artwork()?;
        let image = image::load_from_memory(&art.bytes).ok()?.into_rgba8();
        let mut cover = crate::dock::cover(&image, device.max(1));
        for p in cover.pixels_mut() {
            p.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new([image::Frame::new(cover)]));
        self.cached = Some((generation, image.clone()));
        Some(image)
    }

    /// Drops the decoded image (the surface is hidden).
    pub fn clear(&mut self) {
        self.cached = None;
    }
}

fn command(command: MediaCommand) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, _| {
        std::thread::spawn(move || media::command(command));
    }
}

pub fn body(media: Option<&MediaInfo>, art: &mut Artwork, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let art_box = |size: f32, radius: f32| {
        div()
            .flex_none()
            .size(s(size))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(s(radius))
            .bg(hsla(c.card_subtle))
            .shadow(vec![theme.ring(c.stroke)])
    };
    let Some(media) = media.cloned() else {
        return vec![
            div()
                .flex()
                .items_center()
                .gap(s(10.0))
                .pr(s(24.0))
                .child(art_box(28.0, 4.0).child(Glyph::new("music").size(16.0).color(hsla(c.glyph))))
                .child(
                    ui::ellipsis(t(cx, "widgets.media.idle"))
                        .text_size(theme.text_size(TextSize::Small))
                        .text_color(hsla(c.text_secondary)),
                )
                .into_any_element(),
        ];
    };
    let source_icon = {
        let store = crate::state::Store::of(cx);
        zuno_core::window::identity::app_for_source(&store.apps, &media.source).and_then(|a| a.icon.clone())
    };
    let art: AnyElement = match art.get(Some(&media), 44.0, cx) {
        Some(image) => img(image).size_full().object_fit(ObjectFit::Cover).into_any_element(),
        None => match source_icon {
            Some(icon) => AppIcon::new(ItemKind::App, Some(icon.into())).size(28.0).into_any_element(),
            None => Glyph::new("music").size(20.0).color(hsla(c.glyph)).into_any_element(),
        },
    };
    let artist =
        if media.artist.is_empty() { t(cx, "widgets.media.unknownArtist") } else { media.artist.clone().into() };
    let now =
        div().flex().items_center().gap(s(10.0)).min_w_0().pr(s(24.0)).child(art_box(44.0, 6.0).child(art)).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(s(2.0))
                .child(
                    ui::ellipsis(media.title.clone())
                        .text_size(theme.text_size(TextSize::Caption))
                        .font_weight(theme.semibold()),
                )
                .child(
                    ui::ellipsis(artist).text_size(theme.text_size(TextSize::Small)).text_color(hsla(c.text_secondary)),
                ),
        );
    let control = |id: &'static str,
                   glyph: &'static str,
                   label: SharedString,
                   enabled: bool,
                   main: bool,
                   run: Option<MediaCommand>,
                   window: &mut Window,
                   cx: &mut App| {
        let id: ElementId = id.into();
        let handler = run.filter(|_| enabled).map(|cmd| handler(command(cmd)));
        let (el, i) = interactive(id.clone(), label, handler, window, cx);
        let theme = Theme::of(cx);
        let c = &theme.tokens().colors;
        let size = if main { 34.0 } else { 30.0 };
        let scale = if i.pressed { 0.88 } else { 1.0 + 0.08 * i.hover };
        let el = el
            .flex_none()
            .size(theme.px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|el| {
                if main {
                    el.bg(theme.gradient(&theme.tokens().gradients.accent))
                        .shadow(vec![theme.shadow(&zuno_core::tokens::Shadow::new(0.0, 0.0, 8.0, c.accent_glow))])
                } else {
                    el.bg(hsla(c.subtle_hover).opacity(i.hover * hsla(c.subtle_hover).a))
                }
            })
            .child(Glyph::new(glyph).size(16.0 * scale).color(hsla(if main {
                c.text_on_accent
            } else if enabled {
                c.glyph
            } else {
                c.text_tertiary
            })))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.px(size / 2.0), 1.0)));
        ui::measure(&id, el, window, cx)
    };
    let controls = div()
        .flex()
        .justify_center()
        .items_center()
        .gap(s(12.0))
        .child(control(
            "media-prev",
            "previous",
            t(cx, "dock.media.previous"),
            media.can_previous,
            false,
            Some(MediaCommand::Previous),
            window,
            cx,
        ))
        .child(control(
            "media-play",
            if media.playing { "pause" } else { "playFilled" },
            t(cx, if media.playing { "dock.media.pause" } else { "dock.media.play" }),
            true,
            true,
            Some(MediaCommand::TogglePlayPause),
            window,
            cx,
        ))
        .child(control(
            "media-next",
            "next",
            t(cx, "dock.media.next"),
            media.can_next,
            false,
            Some(MediaCommand::Next),
            window,
            cx,
        ));
    vec![now.into_any_element(), controls.into_any_element()]
}
