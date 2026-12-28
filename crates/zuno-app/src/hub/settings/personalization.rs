//! Settings › Personalization: theme cards, saving and importing themes, accent, material,
//! transparency, shape, layout, icons and motion.

use zuno_core::{
    config::{Appearance, Corners, Density, DockShape, IconStyle, MotionPref, TileSize, UI_SCALES},
    dialog, personalize, platform,
    tokens::Rgba,
};
use zuno_shell::gpui::{
    self, AnyElement, App, Context, DispatchPhase, ElementId, Focusable as _, InteractiveElement as _, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Window, canvas, div, img,
};
use zuno_ui::{
    Theme,
    components::{
        Button, ContextMenu, Dialog, Dropdown, Glyph, InfoBar, MenuEntry, ScrollArea, SettingCard, Slider, Swatch,
        SwatchStyle, ThemeCard,
    },
    i18n::{t, t_with},
    style::{bounds_state, measured},
    theme::{TextSize, hsla},
};

use super::{
    Hub, Notice, ThemeDialog, ThemeMenu, ThemeOption, action, config_dropdown, config_toggle, edit, gap, group_title,
    materials, summary,
};
use crate::{
    hub::{home::on_hub, ui},
    state::Store,
};

const CORNERS: [(Corners, &str); 3] = [
    (Corners::Sharp, "settings.corners.sharp"),
    (Corners::Default, "settings.corners.default"),
    (Corners::Rounded, "settings.corners.rounded"),
];
const DOCK_SHAPES: [(DockShape, &str); 3] = [
    (DockShape::TightNotch, "settings.dockShape.tightNotch"),
    (DockShape::FloatingIsland, "settings.dockShape.floatingIsland"),
    (DockShape::FlushTab, "settings.dockShape.flushTab"),
];
const TILE_SIZES: [(TileSize, &str); 3] = [
    (TileSize::Small, "settings.tileSize.small"),
    (TileSize::Medium, "settings.tileSize.medium"),
    (TileSize::Large, "settings.tileSize.large"),
];
const DENSITIES: [(Density, &str); 2] =
    [(Density::Compact, "settings.density.compact"), (Density::Comfortable, "settings.density.comfortable")];
const MOTIONS: [(MotionPref, &str); 4] = [
    (MotionPref::System, "settings.motion.system"),
    (MotionPref::Full, "settings.motion.full"),
    (MotionPref::Reduced, "settings.motion.reduced"),
    (MotionPref::Off, "settings.motion.off"),
];

fn card(id: &'static str, glyph: &'static str, title: &str, description: &str, cx: &App) -> SettingCard {
    SettingCard::new(id, glyph, t(cx, title)).description(t(cx, description))
}

fn theme_name(option: &ThemeOption, cx: &App) -> SharedString {
    match &option.user {
        Some((name, _)) => name.clone().into(),
        None => t(cx, &format!("theme.{}", option.id)),
    }
}

fn hex(color: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

/// The accent on screen: the chosen one, or the theme's own.
fn accent(hub: &Hub, cx: &App) -> String {
    match &Store::of(cx).config.appearance.accent {
        Some(accent) => accent.to_uppercase(),
        None => hub.settings.data.theme_accent.map(hex).unwrap_or_default(),
    }
}

fn rgba(value: &str) -> Option<Rgba> {
    personalize::parse_rgb(value).map(|[r, g, b]| Rgba { r, g, b, a: 255 })
}

fn set_accent(value: Option<String>, cx: &mut App) {
    edit(cx, |c| c.appearance.accent = value);
}

impl Hub {
    /// Enter or leaving the hex field: a valid `#RRGGBB` becomes the accent; the field then shows
    /// the accent in use again.
    pub(super) fn commit_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.settings.hex.read(cx).value().trim().to_uppercase();
        let current = accent(self, cx);
        let value = format!("#{}", raw.strip_prefix('#').unwrap_or(&raw));
        let valid = value.len() == 7 && value[1..].bytes().all(|b| b.is_ascii_hexdigit());
        let next = if valid && value != current {
            set_accent(Some(value.clone()), cx);
            value
        } else {
            current
        };
        self.settings.hex.update(cx, |s, cx| s.set_value(next, window, cx));
        cx.notify();
    }

    fn open_theme_dialog(&mut self, dialog: ThemeDialog, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme_name.update(cx, |s, cx| s.set_value("", window, cx));
        self.settings.theme_dialog = Some(dialog);
        self.settings.theme_dialog_open = true;
        self.settings.look_at_materials(cx);
        cx.notify();
    }

    pub(super) fn close_theme_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme_dialog_open = false;
        self.focus_settings(window, cx);
    }

    fn close_theme_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.settings.theme_menu.as_mut().filter(|m| m.open) else { return };
        menu.open = false;
        if !self.settings.theme_dialog_open
            && let Some(focus) = menu.return_to.take()
        {
            window.focus(&focus, cx);
        }
        cx.notify();
    }
}

fn themes(_hub: &Hub, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let header = card("settings-theme", "palette", "settings.theme", "settings.theme.desc", cx);

    let button = action("settings-theme-open", "settings.theme.open", cx, |hub, window, cx| {
        hub.open_theme_dialog(ThemeDialog::Gallery, window, cx);
    });
    vec![header.control(button).into_any_element()]
}

fn theme_cards(hub: &Hub, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let selected = Store::of(cx).config.appearance.theme.clone();
    let options = &hub.settings.data.themes;
    let mut cards: Vec<AnyElement> = Vec::new();
    for option in options {
        let name = theme_name(option, cx);
        let description = match &option.user {
            Some((_, base)) => {
                let base = t(cx, &format!("theme.{base}"));
                t_with(cx, "theme.user.desc", &[("base", &base)])
            }
            None => t(cx, &format!("theme.{}.desc", option.id)),
        };
        let id = option.id.clone();
        let mut card = ThemeCard::new(
            ElementId::from(SharedString::from(format!("theme:{id}"))),
            name.clone(),
            description,
            option.light.clone(),
            {
                let id = id.clone();
                move |_, cx| edit(cx, |c| c.appearance.theme = id.clone())
            },
        )
        .dark(option.dark.clone())
        .selected(option.id == selected);
        if option.user.is_some() {
            let view = cx.entity().downgrade();
            card = card.on_menu(move |at, window, cx| {
                let (id, name) = (id.clone(), name.to_string());
                let return_to = window.focused(cx);
                let _ = view.update(cx, |hub, cx| {
                    hub.settings.theme_menu = Some(ThemeMenu { open: true, at, id, name, return_to });
                    cx.notify();
                });
            });
        }
        cards.push(card.into_any_element());
    }
    cards
}

/// A gallery's cards in one or two columns.
fn gallery_grid(
    id: &'static str,
    label: SharedString,
    width: f32,
    cards: Vec<AnyElement>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    // Dialog adds 20 px of padding on either side.
    let mut grid = div()
        .id(id)
        .flex_none()
        .flex()
        .flex_col()
        .gap(theme.px(8.0))
        .mt(theme.px(4.0))
        .role(Role::RadioGroup)
        .aria_label(label);
    let two_columns = width >= 480.0;
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let cell = |card: Option<AnyElement>| div().flex_1().flex_basis(gpui::px(0.)).min_w_0().children(card);
        let first = cards.next();
        let second = if two_columns { cards.next() } else { None };
        let row = div().flex().gap(theme.px(8.0)).child(cell(first));
        grid = grid.child(if two_columns { row.child(cell(second)) } else { row });
    }
    grid
}

/// The dialog that offers `cards`: every theme, or every material.
fn gallery(
    [id, scroll, grid]: [&'static str; 3],
    title: SharedString,
    cards: Vec<AnyElement>,
    hub: &Hub,
    window: &Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let view = window.viewport_size();
    let height = (view.height - theme.px(150.0)).clamp(gpui::px(100.0), theme.px(480.0));
    let width = (f32::from(view.width) / theme.tokens().ui_scale - 32.0).clamp(240.0, 620.0);
    let grid = gallery_grid(grid, title.clone(), width, cards, &theme);
    let close = on_hub(cx, |hub, window, cx| hub.close_theme_dialog(window, cx));
    Dialog::new(id, hub.settings.theme_dialog_open, title, close)
        .width(width)
        .child(ScrollArea::new(scroll).h(height).child(grid))
        .into_any_element()
}

fn colors(hub: &Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let chosen = Store::of(cx).config.appearance.accent.as_ref().map(|a| a.to_uppercase());
    let shown = accent(hub, cx);
    let custom = chosen.as_ref().is_some_and(|a| !personalize::ACCENT_PRESETS.contains(&a.as_str()));

    // The field follows the accent unless it is being typed in.
    let field_state = hub.settings.hex.clone();
    if !field_state.read(cx).focus_handle(cx).is_focused(window) && field_state.read(cx).value() != shown.as_str() {
        let value = shown.clone();
        field_state.update(cx, |state, cx| state.set_value(value, window, cx));
    }

    let separator = || div().flex_none().w(gpui::px(1.)).h(s(18.0)).bg(hsla(c.stroke_strong));
    let mut swatches: Vec<AnyElement> = Vec::new();
    if let Some(theme_accent) = hub.settings.data.theme_accent {
        swatches.push(
            Swatch::new("accent-theme", SwatchStyle::ThemeDefault(theme_accent), t(cx, "settings.accent.theme"))
                .checked(chosen.is_none())
                .on_click(|_, cx| set_accent(None, cx))
                .into_any_element(),
        );
        swatches.push(separator().into_any_element());
    }
    for preset in personalize::ACCENT_PRESETS {
        let Some(color) = rgba(preset) else { continue };
        let name = t_with(cx, "settings.accent.preset", &[("color", &preset)]);
        swatches.push(
            Swatch::new(preset, SwatchStyle::Plain(color), name)
                .checked(chosen.as_deref() == Some(preset))
                .on_click(move |_, cx| set_accent(Some(preset.to_string()), cx))
                .into_any_element(),
        );
    }
    swatches.push(separator().into_any_element());
    swatches.push(
        Swatch::new("accent-custom", SwatchStyle::Custom, t(cx, "settings.accent.custom"))
            .checked(custom)
            .on_click(on_hub(cx, |hub, window, cx| {
                let initial = personalize::parse_rgb(&accent(hub, cx)).unwrap_or_default();
                hub.pick_accent(initial, window, cx);
            }))
            .into_any_element(),
    );
    let field =
        ui::field(&field_state, t(cx, "settings.accent.hex"), 28.0, window, cx).w(s(84.0)).font_family("Consolas");

    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card));
    let radius = theme.radius_control();
    let current = rgba(&shown).map(|color| {
        div().flex_none().size(s(20.0)).rounded(s(10.0)).bg(hsla(color)).shadow(vec![theme.ring(c.stroke_strong)])
    });
    let mut header = card("settings-accent", "pipette", "settings.accent", "settings.accent.desc", cx).attached();
    if let Some(current) = current {
        header = header.control(current);
    }
    div()
        .flex_none()
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .id("settings-swatches")
                .role(Role::RadioGroup)
                .aria_label(t(cx, "settings.accent"))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(s(8.0))
                .py(s(12.0))
                .pl(s(48.0))
                .pr(s(14.0))
                .rounded_bl(radius)
                .rounded_br(radius)
                .bg(hsla(c.card_subtle))
                .shadow(shadows)
                .children(swatches)
                .child(div().ml_auto().child(field)),
        )
        .into_any_element()
}

pub fn page(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let appearance = Store::of(cx).config.appearance.clone();
    let mut items = themes(hub, cx);

    items.push(group_title("settings.personalization.themes", cx));
    items.push(
        card("settings-theme-save", "save", "settings.theme.save", "settings.theme.save.desc", cx)
            .control(action("settings-theme-save-button", "settings.theme.save.button", cx, |hub, window, cx| {
                hub.open_theme_dialog(ThemeDialog::Save, window, cx)
            }))
            .into_any_element(),
    );
    items.push(
        card("settings-theme-import", "import", "settings.theme.import", "settings.theme.import.desc", cx)
            .control(action("settings-theme-import-button", "settings.theme.import.button", cx, |hub, window, cx| {
                hub.import_theme(window, cx)
            }))
            .into_any_element(),
    );
    if let Some(notice) = &hub.settings.theme_notice {
        items.push(gap(2.0, cx));
        items.push(InfoBar::new("settings-theme-notice", notice.text.clone()).error(notice.error).into_any_element());
    }

    items.extend(decoration(hub, window, cx));

    items.push(group_title("settings.personalization.colors", cx));
    items.push(colors(hub, window, cx));

    items.push(group_title("settings.personalization.material", cx));
    items.push(
        card("settings-material", "layers", "settings.material", "settings.material.desc", cx)
            .control(action("settings-material-open", "settings.material.open", cx, |hub, window, cx| {
                hub.open_theme_dialog(ThemeDialog::Materials, window, cx);
            }))
            .into_any_element(),
    );
    items.extend(materials::hint(cx));
    items.push(transparency(hub, appearance.transparency, cx));
    items.push(background_motion(&appearance, cx));

    items.push(group_title("settings.personalization.shape", cx));
    items.push(
        card("settings-corners", "corners", "settings.corners", "settings.corners.desc", cx)
            .control(config_dropdown(
                "settings-corners-list",
                "settings.corners",
                &CORNERS,
                appearance.corners,
                |c, v| c.appearance.corners = v,
                cx,
            ))
            .into_any_element(),
    );
    items.push(
        card("settings-dock-shape", "dock", "settings.dockShape", "settings.dockShape.desc", cx)
            .control(config_dropdown(
                "settings-dock-shape-list",
                "settings.dockShape",
                &DOCK_SHAPES,
                appearance.dock_shape,
                |c, v| c.appearance.dock_shape = v,
                cx,
            ))
            .into_any_element(),
    );

    items.push(group_title("settings.personalization.layout", cx));
    items.push(
        card("settings-tile-size", "tiles", "settings.tileSize", "settings.tileSize.desc", cx)
            .control(config_dropdown(
                "settings-tile-size-list",
                "settings.tileSize",
                &TILE_SIZES,
                appearance.tile_size,
                |c, v| c.appearance.tile_size = v,
                cx,
            ))
            .into_any_element(),
    );
    items.push(
        card("settings-labels", "text", "settings.labels", "settings.labels.desc", cx)
            .control(config_toggle("settings-labels-toggle", t(cx, "settings.labels"), appearance.labels, |c, v| {
                c.appearance.labels = v
            }))
            .into_any_element(),
    );
    items.push(
        card("settings-density", "density", "settings.density", "settings.density.desc", cx)
            .control(config_dropdown(
                "settings-density-list",
                "settings.density",
                &DENSITIES,
                appearance.density,
                |c, v| c.appearance.density = v,
                cx,
            ))
            .into_any_element(),
    );
    items.push(ui_scale(appearance.ui_scale, "window", cx));
    items.push(ui_scale(appearance.dock_scale, "dock", cx));
    items.push(ui_scale(appearance.widget_scale, "widget", cx));

    items.push(group_title("settings.personalization.icons", cx));
    for (style, key, description, id, button_id) in [
        (
            IconStyle::Phosphor,
            "settings.icons.phosphor",
            "settings.icons.phosphor.desc",
            "icons-phosphor",
            "icons-phosphor-button",
        ),
        (
            IconStyle::Tabler,
            "settings.icons.tabler",
            "settings.icons.tabler.desc",
            "icons-tabler",
            "icons-tabler-button",
        ),
    ] {
        let selected = appearance.icons == style;
        let theme = Theme::for_window(window, cx);
        let preview = div().flex().items_center().gap(theme.px(8.0)).children(
            ["search", "settings", "folder"].into_iter().map(|name| Glyph::new(name).style(style).size(20.0)),
        );
        let button = Button::secondary(
            button_id,
            t(cx, if selected { "settings.icons.selected" } else { "settings.icons.use" }),
        )
        .wide()
        .disabled(selected)
        .on_click(move |_, cx| edit(cx, |c| c.appearance.icons = style));
        items.push(
            SettingCard::new(id, "widgetsLine", t(cx, key))
                .description(t(cx, description))
                .control(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.px(12.0))
                        .child(preview)
                        .child(div().flex().flex_none().w(theme.px(80.0)).child(button)),
                )
                .into_any_element(),
        );
    }

    items.push(group_title("settings.personalization.motion", cx));
    items.push(
        card("settings-motion", "motion", "settings.motion", "settings.motion.desc", cx)
            .control(config_dropdown(
                "settings-motion-list",
                "settings.motion",
                &MOTIONS,
                appearance.motion,
                |c, v| c.appearance.motion = v,
                cx,
            ))
            .into_any_element(),
    );

    items.push(gap(10.0, cx));
    items.push(
        card(
            "settings-appearance-reset",
            "reset",
            "settings.personalization.reset",
            "settings.personalization.reset.desc",
            cx,
        )
        .control(
            action("settings-appearance-reset-button", "settings.personalization.reset.button", cx, |_, _, cx| {
                edit(cx, |c| c.appearance.reset_personalization());
            })
            .danger(),
        )
        .into_any_element(),
    );
    items
}

#[derive(Clone, Copy, Debug)]
enum DecorationField {
    X,
    Y,
    Size,
    Opacity,
}

fn decoration_position(pointer: f32, origin: f32, grab: f32, travel: f32) -> u8 {
    (((pointer - origin - grab) / travel.max(1.0)) * 100.0).round().clamp(0.0, 100.0) as u8
}

#[test]
fn decoration_position_clamps_and_preserves_grab() {
    assert_eq!(decoration_position(75.0, 10.0, 15.0, 100.0), 50);
    assert_eq!(decoration_position(-100.0, 10.0, 15.0, 100.0), 0);
    assert_eq!(decoration_position(500.0, 10.0, 15.0, 100.0), 100);
}

fn decoration_from_slider(input: u8, min: u8, max: u8) -> u8 {
    min + ((u16::from(input.min(100)) * u16::from(max - min) + 50) / 100) as u8
}

#[cfg(test)]
#[test]
fn decoration_slider_conversion() {
    assert_eq!(decoration_from_slider(0, 10, 70), 10);
    assert_eq!(decoration_from_slider(100, 10, 70), 70);
    assert_eq!(decoration_from_slider(50, 5, 60), 33);
    assert_eq!(decoration_from_slider(100, 0, 100), 100);
}

fn decoration(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let selected = Store::of(cx).config.appearance.decoration.clone();
    let mut items = vec![group_title("settings.decoration.group", cx)];
    let mut controls = div().flex().items_center().gap(Theme::of(cx).px(8.0));
    controls = controls.child(action(
        "decoration-pick",
        if selected.is_some() { "settings.decoration.replace" } else { "settings.decoration.choose" },
        cx,
        |hub, window, cx| {
            let (title, label) = (t(cx, "settings.decoration.dialog"), t(cx, "settings.decoration.type"));
            hub.ask(
                move |owner| {
                    dialog::pick_image(owner, &title, &label).map(|path| {
                        let valid = if (zuno_core::config::Decoration { path: path.clone(), ..Default::default() })
                            .local_path()
                            .is_none()
                        {
                            false
                        } else if std::path::Path::new(&path).extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
                        {
                            std::fs::read(&path).ok().is_some_and(|data| {
                                gpui::SvgRenderer::new(std::sync::Arc::new(())).parse_svg(&data).is_ok()
                            })
                        } else {
                            image::ImageReader::open(&path)
                                .ok()
                                .and_then(|r| r.with_guessed_format().ok())
                                .and_then(|r| r.decode().ok())
                                .is_some()
                        };
                        (path, valid)
                    })
                },
                |hub, (path, valid), _, cx| {
                    if valid {
                        hub.decoration_art.invalidate(cx);
                        hub.settings.decoration_draft = None;
                        edit(cx, |c| {
                            let mut decoration = c.appearance.decoration.clone().unwrap_or_default();
                            decoration.path = path;
                            c.appearance.decoration = Some(decoration);
                        });
                        hub.settings.decoration_notice = None;
                        cx.notify();
                    } else {
                        hub.settings.decoration_notice =
                            Some(Notice { text: t(cx, "settings.decoration.error"), error: true });
                        cx.notify();
                    }
                },
                window,
                cx,
            );
        },
    ));
    if selected.is_some() {
        controls = controls.child(action("decoration-remove", "settings.decoration.remove", cx, |hub, _, cx| {
            hub.settings.decoration_draft = None;
            hub.settings.decoration_notice = None;
            edit(cx, |c| c.appearance.decoration = None);
        }));
    }
    let description = selected
        .as_ref()
        .and_then(|d| std::path::Path::new(&d.path).file_name())
        .map(|n| n.to_string_lossy().into_owned());
    let header = SettingCard::new("settings-decoration", "imageEditLine", t(cx, "settings.decoration"))
        .description(description.map(SharedString::from).unwrap_or_else(|| t(cx, "settings.decoration.desc")));
    items.push(header.control(controls).into_any_element());
    if let Some(notice) = &hub.settings.decoration_notice {
        items.push(InfoBar::new("decoration-notice", notice.text.clone()).error(notice.error).into_any_element());
    }
    if let Some(saved) = selected {
        let current = hub.settings.decoration_draft.as_ref().unwrap_or(&saved);
        let theme = Theme::of(cx).clone();
        if let Some(source) = hub.decoration_art.preview(current, theme.px(180.0), window, cx) {
            let viewport = window.viewport_size();
            let width = theme.px(240.0);
            let height = width * (f32::from(viewport.height) / f32::from(viewport.width));
            let scale = width / viewport.width;
            let actual_safe = hub.decoration_safe_area(window, cx);
            let safe = gpui::Bounds::new(
                actual_safe.origin * scale,
                gpui::size(actual_safe.size.width * scale, actual_safe.size.height * scale),
            );
            let reference = hub.decoration_reference(window, actual_safe, cx);
            let reference = gpui::size(reference.width * scale, reference.height * scale);
            let rect = crate::hub::decoration::bounds(reference, safe, current);
            let side = rect.size.width;
            let left = rect.origin.x;
            let top = rect.origin.y;
            let bounds = bounds_state(&"decoration-preview".into(), window, cx);
            let dragging = window.use_keyed_state("decoration-preview-drag", cx, |window, cx| {
                cx.observe_window_activation(window, |drag: &mut Option<(f32, f32, u8, u8)>, window, cx| {
                    if !window.is_window_active() && drag.is_some() {
                        cx.notify();
                    }
                })
                .detach();
                None::<(f32, f32, u8, u8)>
            });
            if !window.is_window_active()
                && let Some((_, _, x, y)) = dragging.update(cx, |d, _| d.take())
            {
                let view = cx.entity().downgrade();
                window.defer(cx, move |_, cx| {
                    let _ = view.update(cx, |hub, cx| {
                        hub.settings.decoration_draft = None;
                        edit(cx, |c| {
                            if let Some(d) = c.appearance.decoration.as_mut() {
                                d.x = x;
                                d.y = y;
                            }
                        });
                        cx.notify();
                    });
                });
            }
            let down_bounds = bounds.clone();
            let down_drag = dragging.clone();
            let view = cx.entity().downgrade();
            let colors = &theme.tokens().colors;
            let mut preview = div()
                .id("decoration-preview")
                .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                    let Some(bounds) = *down_bounds.read(cx) else { return };
                    let px = f32::from(event.position.x - bounds.origin.x);
                    let py = f32::from(event.position.y - bounds.origin.y);
                    let (left, top, side) = (f32::from(left), f32::from(top), f32::from(side));
                    let inside = px >= left && px <= left + side && py >= top && py <= top + side;
                    let (gx, gy) = if inside { (px - left, py - top) } else { (side / 2.0, side / 2.0) };
                    let x = decoration_position(px, f32::from(safe.origin.x), gx, f32::from(safe.size.width) - side);
                    let y = decoration_position(py, f32::from(safe.origin.y), gy, f32::from(safe.size.height) - side);
                    down_drag.update(cx, |d, cx| {
                        *d = Some((gx, gy, x, y));
                        cx.notify();
                    });
                    let _ = view.update(cx, |hub, cx| {
                        let mut draft = hub
                            .settings
                            .decoration_draft
                            .clone()
                            .or_else(|| Store::of(cx).config.appearance.decoration.clone());
                        if let Some(d) = draft.as_mut() {
                            d.x = x;
                            d.y = y;
                        }
                        hub.settings.decoration_draft = draft;
                        cx.notify();
                    });
                    cx.stop_propagation();
                })
                .relative()
                .w(width)
                .h(height)
                .overflow_hidden()
                .rounded(theme.radius_control())
                .bg(hsla(colors.card_solid))
                .shadow(vec![theme.ring(colors.card_stroke)])
                .child(div().absolute().left_0().top_0().w(width).h(safe.origin.y).bg(hsla(colors.subtle_hover)))
                .child(
                    div()
                        .absolute()
                        .left(safe.size.width)
                        .top_0()
                        .w(width - safe.size.width)
                        .h(height)
                        .bg(hsla(colors.subtle_hover)),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(safe.origin.y + safe.size.height)
                        .w(safe.size.width)
                        .h(height - safe.origin.y - safe.size.height)
                        .bg(hsla(colors.subtle_hover)),
                )
                .child(
                    img(source)
                        .absolute()
                        .left(left)
                        .top(top)
                        .size(side)
                        .object_fit(gpui::ObjectFit::Contain)
                        .opacity(f32::from(current.opacity) / 100.0),
                );
            {
                let drag = dragging.clone();
                let move_bounds = bounds.clone();
                let view = cx.entity().downgrade();
                let commit_view = view.clone();
                preview = preview.child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, _| {
                            let drag_move = drag.clone();
                            let bounds = move_bounds.clone();
                            let up_bounds = move_bounds.clone();
                            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                                if phase != DispatchPhase::Bubble {
                                    return;
                                }
                                let (Some(b), Some((gx, gy, old_x, old_y))) = (*bounds.read(cx), *drag_move.read(cx))
                                else {
                                    return;
                                };
                                let x = decoration_position(
                                    f32::from(e.position.x),
                                    f32::from(b.origin.x + safe.origin.x),
                                    gx,
                                    f32::from(safe.size.width - side),
                                );
                                let y = decoration_position(
                                    f32::from(e.position.y),
                                    f32::from(b.origin.y + safe.origin.y),
                                    gy,
                                    f32::from(safe.size.height - side),
                                );
                                if (x, y) == (old_x, old_y) {
                                    return;
                                }
                                drag_move.update(cx, |d, cx| {
                                    *d = Some((gx, gy, x, y));
                                    cx.notify();
                                });
                                let _ = view.update(cx, |hub, cx| {
                                    if let Some(d) = hub.settings.decoration_draft.as_mut() {
                                        d.x = x;
                                        d.y = y;
                                    }
                                    cx.notify();
                                });
                            });
                            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                                    return;
                                }
                                if drag.read(cx).is_none() {
                                    return;
                                }
                                if let Some((gx, gy, last_x, last_y)) = drag.update(cx, |d, cx| {
                                    cx.notify();
                                    d.take()
                                }) {
                                    let (x, y) = if let Some(b) = *up_bounds.read(cx) {
                                        (
                                            decoration_position(
                                                f32::from(e.position.x),
                                                f32::from(b.origin.x + safe.origin.x),
                                                gx,
                                                f32::from(safe.size.width - side),
                                            ),
                                            decoration_position(
                                                f32::from(e.position.y),
                                                f32::from(b.origin.y + safe.origin.y),
                                                gy,
                                                f32::from(safe.size.height - side),
                                            ),
                                        )
                                    } else {
                                        (last_x, last_y)
                                    };
                                    let _ = commit_view.update(cx, |hub, cx| {
                                        hub.settings.decoration_draft = None;
                                        edit(cx, |c| {
                                            if let Some(d) = c.appearance.decoration.as_mut() {
                                                d.x = x;
                                                d.y = y;
                                            }
                                        });
                                        cx.notify();
                                    });
                                }
                            });
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            }
            items.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(theme.px(6.0))
                    .py(theme.px(8.0))
                    .child(measured(preview, &bounds))
                    .child(
                        div()
                            .text_size(theme.text_size(TextSize::Caption))
                            .text_color(hsla(colors.text_secondary))
                            .child(t(cx, "settings.decoration.previewHint")),
                    )
                    .into_any_element(),
            );
        }
        for (field, title, min, max) in [
            (DecorationField::X, "settings.decoration.x", 0, 100),
            (DecorationField::Y, "settings.decoration.y", 0, 100),
            (DecorationField::Size, "settings.decoration.size", 10, 70),
            (DecorationField::Opacity, "settings.decoration.opacity", 5, 60),
        ] {
            let current = hub.settings.decoration_draft.as_ref().unwrap_or(&saved);
            let value = match field {
                DecorationField::X => current.x,
                DecorationField::Y => current.y,
                DecorationField::Size => current.size,
                DecorationField::Opacity => current.opacity,
            };
            let scaled = ((u16::from(value.saturating_sub(min)) * 100) / u16::from(max - min)) as u8;
            let update = move |decoration: &mut zuno_core::config::Decoration, input: u8| {
                let value = decoration_from_slider(input, min, max);
                match field {
                    DecorationField::X => decoration.x = value,
                    DecorationField::Y => decoration.y = value,
                    DecorationField::Size => decoration.size = value,
                    DecorationField::Opacity => decoration.opacity = value,
                }
            };
            let draft_view = cx.entity().downgrade();
            let commit_view = draft_view.clone();
            let slider = Slider::new(format!("decoration-slider-{field:?}"), scaled, t(cx, title))
                .on_input(move |value, _, cx| {
                    let _ = draft_view.update(cx, |hub, cx| {
                        let mut draft = hub
                            .settings
                            .decoration_draft
                            .clone()
                            .or_else(|| Store::of(cx).config.appearance.decoration.clone());
                        if let Some(d) = draft.as_mut() {
                            update(d, value);
                        }
                        hub.settings.decoration_draft = draft;
                        cx.notify();
                    });
                })
                .on_commit(move |value, _, cx| {
                    let _ = commit_view.update(cx, |hub, cx| {
                        hub.settings.decoration_draft = None;
                        edit(cx, |c| {
                            if let Some(d) = c.appearance.decoration.as_mut() {
                                update(d, value);
                            }
                        });
                        cx.notify();
                    });
                });
            let text = t_with(cx, "settings.transparency.value", &[("percent", &value)]);
            let control = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(Theme::of(cx).px(14.0))
                .child(summary(text, cx))
                .child(slider);
            items.push(
                SettingCard::new(
                    match field {
                        DecorationField::X => "decoration-x",
                        DecorationField::Y => "decoration-y",
                        DecorationField::Size => "decoration-size",
                        DecorationField::Opacity => "decoration-opacity",
                    },
                    "palette",
                    t(cx, title),
                )
                .control(control)
                .into_any_element(),
            );
        }
    }
    items
}

fn transparency(hub: &Hub, saved: Option<u8>, cx: &mut Context<Hub>) -> AnyElement {
    let draft = hub.settings.transparency_draft;
    let solid = hub.settings.data.solid_window;
    let value = draft.or(saved).unwrap_or(50);
    let text = if saved.is_none() && draft.is_none() {
        t(cx, "settings.transparency.default")
    } else {
        t_with(cx, "settings.transparency.value", &[("percent", &value)])
    };
    let view = cx.entity().downgrade();
    let committed = view.clone();
    let slider = Slider::new("settings-transparency-slider", value, t(cx, "settings.transparency"))
        .disabled(solid)
        .on_input(move |value, window, cx| {
            let _ = view.update(cx, |hub, cx| {
                hub.settings.transparency_draft = Some(value);
                hub.try_transparency(value, window, cx);
            });
        })
        .on_commit(move |value, _, cx| {
            let _ = committed.update(cx, |hub, cx| {
                hub.settings.transparency_draft = None;
                edit(cx, |c| c.appearance.transparency = Some(value));
                cx.notify();
            });
        });
    let gap_px = Theme::of(cx).px(14.0);
    card(
        "settings-transparency",
        "eye",
        "settings.transparency",
        if solid { "settings.transparency.solid" } else { "settings.transparency.desc" },
        cx,
    )
    .control(div().flex_none().flex().items_center().gap(gap_px).child(summary(text, cx)).child(slider))
    .into_any_element()
}

/// The slow motion of the background; it needs full animations and says so.
fn background_motion(appearance: &Appearance, cx: &mut Context<Hub>) -> AnyElement {
    let on = Appearance { background_motion: true, ..appearance.clone() };
    let held = !personalize::background_moves(&on, platform::animations_enabled());
    card(
        "settings-background-motion",
        "motion",
        "settings.backgroundMotion",
        if held { "settings.backgroundMotion.held" } else { "settings.backgroundMotion.desc" },
        cx,
    )
    .control(config_toggle(
        "settings-background-motion-toggle",
        t(cx, "settings.backgroundMotion"),
        appearance.background_motion,
        |c, v| c.appearance.background_motion = v,
    ))
    .into_any_element()
}

fn ui_scale(current: u32, surface: &'static str, cx: &mut Context<Hub>) -> AnyElement {
    let current = if UI_SCALES.contains(&current) { current } else { 100 };
    let labels: Vec<SharedString> = UI_SCALES
        .iter()
        .map(|percent| {
            let key = if *percent == 100 { "settings.uiScale.default" } else { "settings.uiScale.option" };
            t_with(cx, key, &[("percent", percent)])
        })
        .collect();
    let selected = UI_SCALES.iter().position(|p| *p == current).unwrap_or(0);
    let (id, list, title, desc) = match surface {
        "dock" => ("settings-dock-scale", "settings-dock-scale-list", "settings.dockScale", "settings.dockScale.desc"),
        "widget" => {
            ("settings-widget-scale", "settings-widget-scale-list", "settings.widgetScale", "settings.widgetScale.desc")
        }
        _ => ("settings-ui-scale", "settings-ui-scale-list", "settings.uiScale", "settings.uiScale.desc"),
    };
    let dropdown = Dropdown::new(list, labels, selected, t(cx, title)).on_change(move |index, _, cx| {
        if let Some(percent) = UI_SCALES.get(index).copied() {
            edit(cx, |c| match surface {
                "dock" => c.appearance.dock_scale = percent,
                "widget" => c.appearance.widget_scale = percent,
                _ => c.appearance.ui_scale = percent,
            });
        }
    });
    card(id, "textSize", title, desc, cx).control(dropdown).into_any_element()
}

pub fn overlays(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let mut overlays = Vec::new();
    let close = || |hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>| hub.close_theme_dialog(window, cx);
    match hub.settings.theme_dialog.clone() {
        Some(ThemeDialog::Gallery) => {
            let cards = theme_cards(hub, cx);
            let ids = ["settings-theme-gallery", "settings-theme-gallery-scroll", "settings-themes"];
            overlays.push(gallery(ids, t(cx, "settings.theme"), cards, hub, window, cx));
        }
        Some(ThemeDialog::Materials) => {
            let cards = materials::cards(hub, window, cx);
            let ids = ["settings-material-gallery", "settings-material-gallery-scroll", "settings-materials"];
            overlays.push(gallery(ids, t(cx, "settings.material"), cards, hub, window, cx));
        }
        Some(ThemeDialog::Save) => {
            let empty = hub.settings.theme_name.read(cx).value().trim().is_empty();
            let field =
                ui::field(&hub.settings.theme_name, t(cx, "settings.theme.saveDialog.placeholder"), 32.0, window, cx)
                    .mt(Theme::of(cx).px(14.0));
            overlays.push(
                Dialog::new(
                    "settings-theme-save-dialog",
                    hub.settings.theme_dialog_open,
                    t(cx, "settings.theme.saveDialog.title"),
                    on_hub(cx, close()),
                )
                .description(t(cx, "settings.theme.saveDialog.body"))
                .child(field)
                .actions([
                    Button::secondary("settings-theme-save-cancel", t(cx, "settings.theme.saveDialog.cancel"))
                        .wide()
                        .on_click(on_hub(cx, close()))
                        .into_any_element(),
                    Button::primary("settings-theme-save-confirm", t(cx, "settings.theme.saveDialog.save"))
                        .wide()
                        .disabled(empty)
                        .on_click(on_hub(cx, |hub, window, cx| hub.save_theme(window, cx)))
                        .into_any_element(),
                ])
                .into_any_element(),
            );
        }
        Some(ThemeDialog::Delete { id, name }) => {
            overlays.push(
                Dialog::new(
                    "settings-theme-delete-dialog",
                    hub.settings.theme_dialog_open,
                    t_with(cx, "settings.theme.deleteDialog.title", &[("name", &name)]),
                    on_hub(cx, close()),
                )
                .description(t(cx, "settings.theme.deleteDialog.body"))
                .actions([
                    Button::secondary("settings-theme-delete-cancel", t(cx, "settings.reset.cancel"))
                        .wide()
                        .on_click(on_hub(cx, close()))
                        .into_any_element(),
                    Button::destructive("settings-theme-delete-confirm", t(cx, "settings.theme.deleteDialog.confirm"))
                        .wide()
                        .on_click(on_hub(cx, move |hub, window, cx| hub.delete_theme(&id, window, cx)))
                        .into_any_element(),
                ])
                .into_any_element(),
            );
        }
        None => {}
    }
    if let Some(menu) = &hub.settings.theme_menu {
        let (duplicate, export, delete) = (menu.id.clone(), menu.id.clone(), menu.id.clone());
        let name = menu.name.clone();
        let entries = vec![
            MenuEntry::new(
                t(cx, "settings.theme.duplicate"),
                on_hub(cx, move |hub, _, cx| hub.duplicate_theme(&duplicate, cx)),
            ),
            MenuEntry::new(
                t(cx, "settings.theme.export"),
                on_hub(cx, move |hub, window, cx| hub.export_theme(&export, window, cx)),
            ),
            MenuEntry::new(
                t(cx, "settings.theme.delete"),
                on_hub(cx, move |hub, window, cx| {
                    let dialog = ThemeDialog::Delete { id: delete.clone(), name: name.clone() };
                    hub.open_theme_dialog(dialog, window, cx);
                }),
            )
            .danger()
            .separated(),
        ];
        let close = on_hub(cx, |hub, window, cx| hub.close_theme_menu(window, cx));
        overlays.push(ContextMenu::new("settings-theme-menu", menu.open, menu.at, entries, close).into_any_element());
    }
    overlays
}
