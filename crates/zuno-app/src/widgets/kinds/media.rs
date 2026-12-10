//! Media: the Windows media session (SMTC) with artwork and transport controls.

use std::sync::Arc;

use zuno_core::{
    dock::media::{self, MediaCommand, MediaInfo},
    widgets::WidgetSize,
};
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
    cached: Option<(u32, u32, Arc<RenderImage>)>,
}

impl Artwork {
    /// The artwork of `media` as a `size` logical px square; `None` without one.
    pub fn get(&mut self, media: Option<&MediaInfo>, size: f32, cx: &App) -> Option<Arc<RenderImage>> {
        let generation = media.map_or(0, |m| m.art);
        if generation == 0 {
            return None;
        }
        let device = (size * Theme::of(cx).tokens().ui_scale * 2.0).round().max(1.0) as u32;
        if let Some((g, d, image)) = &self.cached
            && *g == generation
            && *d == device
        {
            return Some(image.clone());
        }
        let art = media::artwork()?;
        let image = image::load_from_memory(&art.bytes).ok()?.into_rgba8();
        let mut cover = crate::dock::cover(&image, device);
        for p in cover.pixels_mut() {
            p.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new([image::Frame::new(cover)]));
        self.cached = Some((generation, device, image.clone()));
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

struct MediaMetrics {
    art: f32,
    art_radius: f32,
    fallback_icon: f32,
    fallback_glyph: f32,
    idle_box: f32,
    idle_glyph: f32,
    row_gap: f32,
    text_gap: f32,
    menu_clear: f32,
    title_px: Option<f32>,
    title_token: TextSize,
    artist_token: TextSize,
    artist_px: Option<f32>,
    btn_side: f32,
    btn_main: f32,
    glyph_side: f32,
    glyph_main: f32,
    controls_gap: f32,
}

impl MediaMetrics {
    fn of(size: WidgetSize) -> Self {
        match size {
            WidgetSize::Small => Self {
                art: 36.0,
                art_radius: 5.0,
                fallback_icon: 24.0,
                fallback_glyph: 16.0,
                idle_box: 24.0,
                idle_glyph: 14.0,
                row_gap: 8.0,
                text_gap: 1.0,
                menu_clear: 22.0,
                title_px: None,
                title_token: TextSize::Small,
                artist_token: TextSize::Small,
                artist_px: Some(10.0),
                btn_side: 26.0,
                btn_main: 30.0,
                glyph_side: 13.0,
                glyph_main: 14.0,
                controls_gap: 10.0,
            },
            WidgetSize::Medium => Self {
                art: 44.0,
                art_radius: 6.0,
                fallback_icon: 28.0,
                fallback_glyph: 20.0,
                idle_box: 28.0,
                idle_glyph: 16.0,
                row_gap: 10.0,
                text_gap: 2.0,
                menu_clear: 24.0,
                title_px: None,
                title_token: TextSize::Caption,
                artist_token: TextSize::Small,
                artist_px: None,
                btn_side: 28.0,
                btn_main: 34.0,
                glyph_side: 15.0,
                glyph_main: 16.0,
                controls_gap: 12.0,
            },
            WidgetSize::Large => Self {
                art: 64.0,
                art_radius: 8.0,
                fallback_icon: 40.0,
                fallback_glyph: 28.0,
                idle_box: 36.0,
                idle_glyph: 20.0,
                row_gap: 14.0,
                text_gap: 3.0,
                menu_clear: 28.0,
                title_px: Some(16.0),
                title_token: TextSize::Body,
                artist_token: TextSize::Control,
                artist_px: None,
                btn_side: 34.0,
                btn_main: 40.0,
                glyph_side: 18.0,
                glyph_main: 20.0,
                controls_gap: 16.0,
            },
        }
    }
}

pub fn body(
    media: Option<&MediaInfo>,
    size: WidgetSize,
    art: &mut Artwork,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let m = MediaMetrics::of(size);
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let art_box = |box_size: f32, radius: f32| {
        div()
            .flex_none()
            .size(s(box_size))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(s(radius))
            .bg(hsla(c.card_subtle))
            .shadow(vec![theme.ring(c.stroke)])
    };
    let Some(media) = media.cloned() else {
        let idle_text = if size == WidgetSize::Large {
            theme.text_size(TextSize::Control)
        } else {
            theme.text_size(TextSize::Small)
        };
        return vec![
            div()
                .flex()
                .items_center()
                .gap(s(m.row_gap))
                .pr(s(m.menu_clear))
                .child(art_box(m.idle_box, 4.0).child(Glyph::new("music").size(m.idle_glyph).color(hsla(c.glyph))))
                .child(
                    ui::ellipsis(t(cx, "widgets.media.idle")).text_size(idle_text).text_color(hsla(c.text_secondary)),
                )
                .into_any_element(),
        ];
    };
    let source_icon = {
        let store = crate::state::Store::of(cx);
        zuno_core::window::identity::app_for_source(&store.apps, &media.source).and_then(|a| a.icon.clone())
    };
    let art: AnyElement = match art.get(Some(&media), m.art, cx) {
        Some(image) => img(image).size_full().object_fit(ObjectFit::Cover).into_any_element(),
        None => match source_icon {
            Some(icon) => AppIcon::new(ItemKind::App, Some(icon.into())).size(m.fallback_icon).into_any_element(),
            None => Glyph::new("music").size(m.fallback_glyph).color(hsla(c.glyph)).into_any_element(),
        },
    };
    let artist =
        if media.artist.is_empty() { t(cx, "widgets.media.unknownArtist") } else { media.artist.clone().into() };
    let title_size = m.title_px.map(&s).unwrap_or_else(|| theme.text_size(m.title_token));
    let artist_size = m.artist_px.map(&s).unwrap_or_else(|| theme.text_size(m.artist_token));
    let now = div()
        .flex()
        .items_center()
        .gap(s(m.row_gap))
        .min_w_0()
        .pr(s(m.menu_clear))
        .child(art_box(m.art, m.art_radius).child(art))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(s(m.text_gap))
                .child(ui::ellipsis(media.title.clone()).text_size(title_size).font_weight(theme.semibold()))
                .child(ui::ellipsis(artist).text_size(artist_size).text_color(hsla(c.text_secondary))),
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
        let btn_size = if main { m.btn_main } else { m.btn_side };
        let glyph_size = if main { m.glyph_main } else { m.glyph_side };
        let scale = if i.pressed { 0.88 } else { 1.0 + 0.08 * i.hover };
        let el = el
            .flex_none()
            .size(theme.px(btn_size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|el| {
                if main {
                    el.bg(theme.gradient(&theme.tokens().gradients.accent))
                        .shadow(vec![theme.shadow(&zuno_core::tokens::Shadow::new(0.0, 0.0, 8.0, c.accent_glow))])
                } else {
                    el.bg(hsla(c.subtle_hover).opacity(i.hover))
                }
            })
            .child(Glyph::new(glyph).size(glyph_size * scale).color(hsla(if main {
                c.text_on_accent
            } else if enabled {
                c.glyph
            } else {
                c.text_tertiary
            })))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.px(btn_size / 2.0), 1.0)));
        ui::measure(&id, el, window, cx)
    };
    let controls = div()
        .flex()
        .justify_center()
        .items_center()
        .gap(s(m.controls_gap))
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
