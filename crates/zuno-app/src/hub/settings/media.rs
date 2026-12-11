//! Settings › Widgets › Music: which players the widget follows, how it looks and what the dock
//! well does. The header and the three panes are self-contained ([`page`]), so they can move
//! into a shared per-widget scaffold.

use zuno_core::{
    catalog::CatalogApp,
    config::Config,
    dock::media,
    tokens::{Rgba, Shadow},
    widgets::{
        MediaSettings, Widget,
        media::{AccentSource, ArtworkLook, CUSTOM_ACCENTS, DockButtons, Player, WellShows},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Dropdown, Glyph, ItemKind, Toggle},
    i18n::t,
    style::{bounds_state, focus_ring, measured},
    theme::hsla,
};

use super::{Hub, edit};
use crate::{
    hub::{
        home::on_hub,
        ui::{self, handler, interactive, window_pointer},
    },
    state::Store,
    widgets::kinds::media as music,
};

const ROW_H: f32 = 40.0;

/// A player row being dragged to a new priority.
#[derive(Default)]
pub struct PageState {
    drag: Option<(Player, usize)>,
}

fn change(cx: &mut App, f: impl FnOnce(&mut MediaSettings)) {
    edit(cx, |config: &mut Config| {
        for widget in &mut config.widgets {
            if let Widget::Media(settings) = widget {
                f(settings);
                return;
            }
        }
    });
}

fn card(theme: &Theme) -> zuno_shell::gpui::Div {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card));
    div()
        .flex()
        .flex_col()
        .gap(theme.px(12.0))
        .p(theme.px(14.0))
        .rounded(theme.px(10.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
}

fn title(theme: &Theme, text: SharedString) -> zuno_shell::gpui::Div {
    div().text_size(theme.px(13.0)).font_weight(zuno_shell::gpui::FontWeight::BOLD).child(text)
}

fn label(theme: &Theme, text: SharedString) -> zuno_shell::gpui::Div {
    div()
        .text_size(theme.px(10.0))
        .font_weight(theme.semibold())
        .text_color(hsla(theme.tokens().colors.text_secondary))
        .child(text)
}

fn rule(theme: &Theme) -> zuno_shell::gpui::Div {
    div().flex_none().h(theme.px(1.0)).bg(hsla(theme.tokens().colors.stroke))
}

/// A switch with its name on the left, filling the row.
fn switch_row(
    id: &'static str,
    key: &str,
    checked: bool,
    set: impl Fn(&mut MediaSettings, bool) + 'static,
    cx: &App,
) -> zuno_shell::gpui::Div {
    let theme = Theme::of(cx);
    let name = t(cx, key);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme.px(8.0))
        .min_h(theme.px(22.0))
        .text_size(theme.px(12.0))
        .child(div().min_w_0().child(name.clone()))
        .child(Toggle::new(id, checked, name).on_change(move |value, _, cx| change(cx, |s| set(s, value))))
}

fn follow_options(settings: &MediaSettings, cx: &App) -> (Vec<SharedString>, usize) {
    let any =
        t(cx, if settings.switch_to_last { "settings.music.follow.last" } else { "settings.music.follow.priority" });
    let mut options = vec![any];
    options.extend(Player::ALL.iter().map(|&p| music::player_name(p, cx)));
    let selected = settings.follow.and_then(|p| Player::ALL.iter().position(|x| *x == p)).map_or(0, |i| i + 1);
    (options, selected)
}

fn dropdown_field(theme: &Theme, text: SharedString, width: f32, dropdown: Dropdown) -> zuno_shell::gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.px(4.0))
        .child(label(theme, text))
        .child(div().min_w(theme.px(width)).flex().child(dropdown))
}

const WELL_SHOWS: [(WellShows, &str); 3] = [
    (WellShows::ArtworkControls, "settings.music.well.controls"),
    (WellShows::ArtworkTitle, "settings.music.well.title"),
    (WellShows::Artwork, "settings.music.well.artwork"),
];

/// The options beside the title: followed player, the well's content and hiding.
fn options(settings: &MediaSettings, cx: &App) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let (follow, selected) = follow_options(settings, cx);
    let follow = Dropdown::new("music-follow", follow, selected, t(cx, "settings.music.follow"))
        .on_change(|i, _, cx| change(cx, |s| s.follow = i.checked_sub(1).and_then(|i| Player::ALL.get(i).copied())));
    let shows = WELL_SHOWS.iter().position(|(v, _)| *v == settings.dock_shows).unwrap_or(0);
    let shows = Dropdown::new(
        "music-well",
        WELL_SHOWS.iter().map(|(_, key)| t(cx, key)).collect(),
        shows,
        t(cx, "settings.music.well"),
    )
    .on_change(|i, _, cx| {
        if let Some((value, _)) = WELL_SHOWS.get(i) {
            change(cx, |s| s.dock_shows = *value);
        }
    });
    let hide = t(cx, "settings.music.hideIdle");
    card(&theme)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(theme.px(16.0))
        .py(theme.px(10.0))
        .child(dropdown_field(&theme, t(cx, "settings.music.follow"), 190.0, follow))
        .child(dropdown_field(&theme, t(cx, "settings.music.well"), 160.0, shows))
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme.px(8.0))
                .text_size(theme.px(11.0))
                .child(
                    Toggle::new("music-hide", settings.hide_when_idle, hide.clone())
                        .on_change(|value, _, cx| change(cx, |s| s.hide_when_idle = value)),
                )
                .child(hide),
        )
        .into_any_element()
}

/// The catalog app of a player, if installed.
fn installed(player: Player, apps: &[CatalogApp]) -> Option<&CatalogApp> {
    let named = |name: &str| apps.iter().find(|a| a.name.eq_ignore_ascii_case(name));
    match player {
        Player::Spotify => named("Spotify"),
        Player::YoutubeMusic => named("YouTube Music"),
        Player::AppleMusic => named("Apple Music"),
        Player::Browser => named("Google Chrome").or_else(|| named("Microsoft Edge")).or_else(|| named("Firefox")),
        Player::Other => None,
    }
}

fn player_row(
    hub: &mut Hub,
    player: Player,
    index: usize,
    session: Option<bool>,
    settings: &MediaSettings,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let app = installed(player, &Store::of(cx).apps);
    let icon = app.and_then(|a| a.icon.clone());
    let missing = app.is_none() && session.is_none() && !matches!(player, Player::Browser | Player::Other);
    let status = match session {
        Some(true) => "settings.music.player.playing",
        Some(false) => "settings.music.player.paused",
        None if player == Player::Browser => "settings.music.player.anyTab",
        None if missing => "settings.music.player.missing",
        None => "settings.music.player.installed",
    };
    let name = music::player_name(player, cx);
    let tile = div()
        .flex_none()
        .size(s(28.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(s(6.0))
        .bg(hsla(c.card_solid))
        .shadow(vec![theme.ring(c.card_stroke)])
        .child(match icon {
            Some(icon) => AppIcon::new(ItemKind::App, Some(icon.into())).size(17.0).into_any_element(),
            None => {
                let color = player.color().map_or(c.glyph, |[r, g, b]| Rgba { r, g, b, a: 255 });
                Glyph::new("music").size(17.0).color(hsla(color)).into_any_element()
            }
        });
    let id: ElementId = SharedString::from(format!("music-player:{index}")).into();
    let (row, i) = interactive(id.clone(), name.clone(), Some(handler(|_, _| {})), window, cx);
    let view = cx.entity().downgrade();
    let dragged = hub.settings.music.drag.is_some_and(|(p, _)| p == player);
    let included = settings.includes(player);
    let toggle = Toggle::new(SharedString::from(format!("music-include:{index}")), included, name.clone())
        .on_change(move |value, _, cx| change(cx, |s| s.set_included(player, value)));
    let row =
        row.role(Role::ListItem)
            .h(s(ROW_H))
            .flex()
            .items_center()
            .gap(s(10.0))
            .px(s(6.0))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(if dragged { 1.0 } else { 0.6 * i.hover }))
            .child(
                div()
                    .flex_none()
                    .cursor_grab()
                    .child(Glyph::new("dragHandle").size(12.0).color(hsla(c.text_tertiary)))
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, _, cx| {
                        let _ = view.update(cx, |hub, cx| {
                            hub.settings.music.drag = Some((player, index));
                            cx.notify();
                        });
                    }),
            )
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        ui::ellipsis(name)
                            .text_size(s(12.0))
                            .font_weight(theme.semibold())
                            .text_color(hsla(if missing { c.text_tertiary } else { c.text_primary })),
                    )
                    .child(ui::ellipsis(t(cx, status)).text_size(s(10.0)).text_color(hsla(c.text_tertiary))),
            )
            .child(toggle)
            // Alt+Up / Alt+Down is the keyboard way to reorder.
            .on_key_down(move |e: &KeyDownEvent, _, cx| {
                let to = match e.keystroke.key.as_str() {
                    "up" => index.checked_sub(1),
                    "down" => Some(index + 1),
                    _ => None,
                };
                if let Some(to) = to.filter(|_| e.keystroke.modifiers.alt) {
                    cx.stop_propagation();
                    change(cx, |s| {
                        s.move_player(player, to);
                    });
                }
            })
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
    ui::measure(&id, row, window, cx).into_any_element()
}

fn drag_move(hub: &mut Hub, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Hub>) {
    let Some((player, index)) = hub.settings.music.drag else { return };
    if event.pressed_button != Some(MouseButton::Left) {
        return;
    }
    let Some(list) = *bounds_state(&"music-players".into(), window, cx).read(cx) else { return };
    let row = f32::from(Theme::of(cx).px(ROW_H));
    let to = (f32::from(event.position.y - list.origin.y) / row).floor().max(0.0) as usize;
    if to != index && to < Player::ALL.len() {
        hub.settings.music.drag = Some((player, to));
        change(cx, |s| {
            s.move_player(player, to);
        });
    }
}

fn drag_end(hub: &mut Hub, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Hub>) {
    hub.settings.music.drag = None;
    cx.notify();
}

fn players(hub: &mut Hub, settings: &MediaSettings, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let sessions = media::players();
    let session = |p: Player| sessions.iter().find(|(x, _)| *x == p).map(|(_, playing)| *playing);
    let mut rows = Vec::new();
    for (index, player) in settings.order().into_iter().enumerate() {
        // "Other apps" only shows while one of them has a session, or when it is turned off.
        if player == Player::Other && session(player).is_none() && settings.includes(player) {
            continue;
        }
        rows.push(player_row(hub, player, index, session(player), settings, window, cx));
    }
    let bounds = bounds_state(&"music-players".into(), window, cx);
    let dragging = hub.settings.music.drag.is_some();
    card(&theme)
        .child(
            div().flex().items_center().justify_between().child(title(&theme, t(cx, "settings.music.players"))).child(
                div()
                    .text_size(theme.px(10.0))
                    .text_color(hsla(c.text_tertiary))
                    .child(t(cx, "settings.music.players.drag")),
            ),
        )
        .child(measured(div().id("music-player-list").role(Role::List).flex().flex_col().children(rows), &bounds))
        .child(rule(&theme))
        .child(switch_row(
            "music-switch-last",
            "settings.music.switchLast",
            settings.switch_to_last,
            |s, v| s.switch_to_last = v,
            cx,
        ))
        .when(dragging, |el| el.child(window_pointer(cx.entity().downgrade(), drag_move, Some(drag_end))))
        .into_any_element()
}

const LOOKS: [(ArtworkLook, &str); 4] = [
    (ArtworkLook::Match, "settings.music.look.match"),
    (ArtworkLook::Round, "settings.music.look.round"),
    (ArtworkLook::Square, "settings.music.look.square"),
    (ArtworkLook::Vinyl, "settings.music.look.vinyl"),
];

const ACCENTS: [(AccentSource, &str); 3] = [
    (AccentSource::Artwork, "settings.music.accent.artwork"),
    (AccentSource::Player, "settings.music.accent.player"),
    (AccentSource::Custom, "settings.music.accent.custom"),
];

fn solid(value: u32) -> Rgba {
    Rgba { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8, a: 255 }
}

/// The little drawing of an artwork look.
fn sample(look: ArtworkLook, theme: &Theme) -> zuno_shell::gpui::Div {
    use zuno_shell::gpui::{linear_color_stop, linear_gradient};
    let s = |v: f32| theme.px(v);
    let blend = |a: u32, b: u32| {
        linear_gradient(180., linear_color_stop(hsla(solid(a)), 0.0), linear_color_stop(hsla(solid(b)), 1.0))
    };
    let frame = div().size(s(52.0)).flex().items_center().justify_center();
    match look {
        ArtworkLook::Match => frame
            .gap(s(4.0))
            .child(div().size(s(22.0)).rounded_full().bg(hsla(solid(0x1DB954))))
            .child(div().size(s(22.0)).rounded(s(4.0)).bg(hsla(solid(0xFF0000)))),
        ArtworkLook::Round => frame.child(div().size(s(40.0)).rounded_full().bg(blend(0xF59E0B, 0xDB2777))),
        ArtworkLook::Square => frame.child(div().size(s(40.0)).rounded(s(6.0)).bg(blend(0x60A5FA, 0x7C3AED))),
        ArtworkLook::Vinyl => frame.child(
            div()
                .size(s(42.0))
                .rounded_full()
                .bg(hsla(solid(0x141922)))
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(s(14.0)).rounded_full().bg(hsla(solid(0xF59E0B)))),
        ),
    }
}

fn look_tiles(settings: &MediaSettings, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut tiles = Vec::new();
    for (index, (look, key)) in LOOKS.into_iter().enumerate() {
        let selected = settings.look == look;
        let id: ElementId = SharedString::from(format!("music-look:{index}")).into();
        let name = t(cx, key);
        let (el, i) = interactive(
            id.clone(),
            name.clone(),
            Some(handler(on_hub(cx, move |_, _, cx| change(cx, |s| s.look = look)))),
            window,
            cx,
        );
        let el = el
            .role(Role::RadioButton)
            .aria_selected(selected)
            .flex_1()
            .min_w_0()
            .h(s(91.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(s(8.0))
            .rounded(s(8.0))
            .bg(if selected { hsla(c.accent).opacity(0.08) } else { hsla(c.card_solid).opacity(0.6 + 0.4 * i.hover) })
            .shadow(vec![theme.ring(if selected { c.accent } else { c.card_stroke })])
            .child(sample(look, &theme))
            .child(
                ui::ellipsis(name)
                    .max_w_full()
                    .text_size(s(10.0))
                    .text_color(hsla(if selected { c.accent } else { c.text_secondary }))
                    .when(selected, |el| el.font_weight(theme.semibold())),
            )
            .when(i.ring, |el| el.child(focus_ring(&theme, s(8.0), 1.0)));
        tiles.push(ui::measure(&id, el, window, cx).flex_1().min_w_0().flex());
    }
    div().id("music-looks").role(Role::RadioGroup).flex().gap(s(8.0)).children(tiles).into_any_element()
}

fn accent_segments(settings: &MediaSettings, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut segments = Vec::new();
    for (index, (source, key)) in ACCENTS.into_iter().enumerate() {
        let selected = settings.accent == source;
        let id: ElementId = SharedString::from(format!("music-accent:{index}")).into();
        let name = t(cx, key);
        let (el, i) = interactive(
            id.clone(),
            name.clone(),
            Some(handler(on_hub(cx, move |_, _, cx| change(cx, |s| s.accent = source)))),
            window,
            cx,
        );
        let el = el
            .role(Role::RadioButton)
            .aria_selected(selected)
            .flex_1()
            .min_w_0()
            .h(s(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(s(5.0))
            .text_size(s(11.0))
            .map(|el| {
                if selected {
                    el.font_weight(theme.semibold())
                        .bg(hsla(c.card_solid))
                        .shadow(vec![theme.shadow(&Shadow::new(0.0, 1.0, 3.0, c.shadow))])
                } else {
                    el.text_color(hsla(c.text_secondary)).bg(hsla(c.subtle_hover).opacity(i.hover))
                }
            })
            .child(ui::ellipsis(name))
            .when(i.ring, |el| el.child(focus_ring(&theme, s(5.0), 1.0)));
        segments.push(ui::measure(&id, el, window, cx).flex_1().min_w_0().flex());
    }
    div()
        .id("music-accents")
        .role(Role::RadioGroup)
        .flex()
        .p(s(2.0))
        .rounded(s(6.0))
        .bg(hsla(c.track))
        .children(segments)
        .into_any_element()
}

fn swatches(settings: &MediaSettings, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut dots = Vec::new();
    for (index, [r, g, b]) in CUSTOM_ACCENTS.into_iter().enumerate() {
        let selected = usize::from(settings.custom_accent) == index;
        let id: ElementId = SharedString::from(format!("music-swatch:{index}")).into();
        let name = t(cx, "settings.music.accent.custom");
        let color = Rgba { r, g, b, a: 255 };
        let (el, i) = interactive(
            id.clone(),
            format!("{name} {}", index + 1),
            Some(handler(on_hub(cx, move |_, _, cx| {
                change(cx, |s| {
                    s.custom_accent = index as u8;
                    s.accent = AccentSource::Custom;
                })
            }))),
            window,
            cx,
        );
        let el = el
            .role(Role::RadioButton)
            .aria_selected(selected)
            .flex_none()
            .size(s(20.0))
            .rounded_full()
            .border_2()
            .border_color(hsla(if selected { c.text_primary } else { c.card_solid }))
            .bg(hsla(color))
            .opacity(1.0 - 0.15 * i.hover)
            .when(i.ring, |el| el.child(focus_ring(&theme, s(10.0), 1.0)));
        dots.push(ui::measure(&id, el, window, cx));
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(s(8.0))
        .children(dots)
        .child(div().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(t(cx, "settings.music.accent.hint")))
        .into_any_element()
}

fn look(settings: &MediaSettings, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let group = |text: SharedString, content: AnyElement| {
        div().flex().flex_col().gap(theme.px(5.0)).child(label(&theme, text)).child(content)
    };
    let tiles = look_tiles(settings, window, cx);
    let segments = accent_segments(settings, window, cx);
    let dots = swatches(settings, window, cx);
    card(&theme)
        .child(title(&theme, t(cx, "settings.music.look")))
        .child(group(t(cx, "settings.music.artwork"), tiles))
        .child(group(t(cx, "settings.music.accent"), segments))
        .child(dots)
        .child(rule(&theme))
        .child(switch_row("music-spin", "settings.music.spin", settings.spin, |s, v| s.spin = v, cx))
        .child(switch_row("music-progress", "settings.music.progress", settings.progress, |s, v| s.progress = v, cx))
        .child(switch_row("music-times", "settings.music.times", settings.times, |s, v| s.times = v, cx))
        .into_any_element()
}

type Button = (&'static str, fn(&DockButtons) -> bool, fn(&mut DockButtons, bool));

const BUTTONS: [Button; 5] = [
    ("dock.media.previous", |b| b.previous, |b, v| b.previous = v),
    ("settings.music.button.playPause", |b| b.play_pause, |b, v| b.play_pause = v),
    ("dock.media.next", |b| b.next, |b, v| b.next = v),
    ("widgets.media.shuffle", |b| b.shuffle, |b, v| b.shuffle = v),
    ("widgets.media.repeat", |b| b.repeat, |b, v| b.repeat = v),
];

fn controls(settings: &MediaSettings, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut checks = Vec::new();
    for (index, (key, get, set)) in BUTTONS.into_iter().enumerate() {
        let checked = get(&settings.buttons);
        let id: ElementId = SharedString::from(format!("music-button:{index}")).into();
        let name = t(cx, key);
        let (el, i) = interactive(
            id.clone(),
            name.clone(),
            Some(handler(on_hub(cx, move |_, _, cx| change(cx, |s| set(&mut s.buttons, !checked))))),
            window,
            cx,
        );
        let tick = div().flex_none().size(s(16.0)).flex().items_center().justify_center().rounded(s(4.0)).map(|el| {
            if checked {
                el.bg(hsla(c.accent)).child(Glyph::new("check").size(12.0).color(hsla(c.text_on_accent)))
            } else {
                el.bg(hsla(c.card_solid)).shadow(vec![theme.ring(c.stroke_strong)])
            }
        });
        let el = el
            .role(Role::CheckBox)
            .aria_toggled(if checked { zuno_shell::gpui::Toggled::True } else { zuno_shell::gpui::Toggled::False })
            .h(s(18.0))
            .flex()
            .items_center()
            .gap(s(8.0))
            .rounded(s(4.0))
            .text_size(s(11.0))
            .opacity(1.0 - 0.15 * i.hover)
            .child(tick)
            .child(name)
            .when(i.ring, |el| el.child(focus_ring(&theme, s(4.0), 1.0)));
        checks.push(ui::measure(&id, el, window, cx));
    }
    card(&theme)
        .child(title(&theme, t(cx, "settings.music.buttons")))
        .children(checks)
        .child(rule(&theme))
        .child(switch_row(
            "music-scroll-volume",
            "settings.music.scrollVolume",
            settings.scroll_volume,
            |s, v| s.scroll_volume = v,
            cx,
        ))
        .child(switch_row(
            "music-click-opens",
            "settings.music.clickOpens",
            settings.click_opens,
            |s, v| s.click_opens = v,
            cx,
        ))
        .into_any_element()
}

/// The whole page: breadcrumb and title, the options card and the three panes. `back` returns
/// to the widget list.
pub fn page(
    hub: &mut Hub,
    back: fn(&mut Hub, &mut Window, &mut Context<Hub>),
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let settings = music::settings(cx);
    let id: ElementId = "music-crumb".into();
    let (crumb, i) =
        interactive(id.clone(), t(cx, "settings.widgets.back"), Some(handler(on_hub(cx, back))), window, cx);
    let crumb = crumb
        .rounded(s(3.0))
        .text_color(hsla(if i.hover > 0.5 { c.text_primary } else { c.text_tertiary }))
        .child(t(cx, "settings.nav.widgets"))
        .when(i.ring, |el| el.child(focus_ring(&theme, s(3.0), 1.0)));
    let heading = div()
        .flex()
        .flex_col()
        .gap(s(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(6.0))
                .text_size(s(11.0))
                .child(ui::measure(&id, crumb, window, cx))
                .child(Glyph::new("chevronRight").size(10.0).color(hsla(c.text_tertiary)))
                .child(
                    div()
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_secondary))
                        .child(t(cx, "widgets.kind.media")),
                ),
        )
        .child(
            div()
                .text_size(s(20.0))
                .line_height(s(27.0))
                .font_weight(zuno_shell::gpui::FontWeight::BOLD)
                .child(t(cx, "widgets.kind.media")),
        )
        .child(div().text_size(s(11.0)).text_color(hsla(c.text_secondary)).child(t(cx, "settings.music.desc")));
    let options = options(&settings, cx);
    let players = players(hub, &settings, window, cx);
    let look = look(&settings, window, cx);
    let controls = controls(&settings, window, cx);
    // The design's three columns; a narrower window wraps them.
    let column = |basis: f32, grow: bool, content: AnyElement| {
        div()
            .flex()
            .flex_col()
            .flex_basis(s(basis))
            .min_w(s(basis.min(280.0)))
            .when(grow, |el| el.flex_grow(1.0))
            .child(content)
    };
    div()
        .flex()
        .flex_col()
        .gap(s(16.0))
        .child(div().flex().flex_wrap().items_center().justify_between().gap(s(10.0)).child(heading).child(options))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(s(16.0))
                .child(column(340.0, false, players))
                .child(column(330.0, true, look))
                .child(column(280.0, false, controls)),
        )
        .into_any_element()
}
