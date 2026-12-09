//! Every `zuno-ui` component in a hub surface, with theme, language and motion switchers, to
//! compare against the Svelte UI.
//!
//! `cargo run -p zuno-ui --example gallery --release -- [--theme frost|graphite|midnight|adaptive-light|adaptive-dark]
//! [--lang en|es] [--motion full|reduced|off] [--quit-after S]`
//!
//! App tiles use the real catalog cache (`%LOCALAPPDATA%\Zuno`) when there is one.

use std::time::Duration;

use zuno_core::{
    catalog::CatalogCache,
    config::{Appearance, MotionPref},
    i18n::Language,
    icons::{self, IconSet},
    platform,
    theme::Theme as Palette,
    tokens::ResolvedTheme,
};
use zuno_shell::{Surface, SurfaceKind, SurfaceOptions, gpui::*, gpui_platform};
use zuno_ui::{
    Assets, I18n, InputState, Theme,
    components::{
        AppIcon, Button, ContextMenu, Dialog, Dropdown, Glyph, ItemKind, Label, MenuEntry, Popover, ScrollArea,
        SearchInput, Section, SettingCard, Tile, TileStatus, Toggle, Tooltip, WidgetCard,
    },
    i18n::{plural, t},
    theme::{TextSize, hsla},
};

/// (palette, label key, argument)
const THEMES: [(&str, &str, &str); 5] = [
    ("frost", "theme.frost", "frost"),
    ("graphite", "theme.graphite", "graphite"),
    ("midnight", "theme.midnight", "midnight"),
    // Adaptive is Frost while Windows is light and Graphite while it is dark.
    ("frost", "gallery.adaptiveLight", "adaptive-light"),
    ("graphite", "gallery.adaptiveDark", "adaptive-dark"),
];
const LANGUAGES: [(Language, &str, &str); 2] =
    [(Language::En, "settings.language.en", "en"), (Language::Es, "settings.language.es", "es")];
const MOTIONS: [(MotionPref, &str, &str); 3] = [
    (MotionPref::Full, "settings.motion.full", "full"),
    (MotionPref::Reduced, "settings.motion.reduced", "reduced"),
    (MotionPref::Off, "settings.motion.off", "off"),
];
const SECTIONS: usize = 7;

struct Args {
    theme: usize,
    language: usize,
    motion: usize,
    quit_after: Option<u64>,
}

fn args() -> Args {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| argv.iter().position(|a| a == flag).and_then(|i| argv.get(i + 1)).cloned();
    let pick = |flag: &str, names: &[&str]| value(flag).and_then(|v| names.iter().position(|n| *n == v)).unwrap_or(0);
    Args {
        theme: pick("--theme", &THEMES.map(|t| t.2)),
        language: pick("--lang", &LANGUAGES.map(|l| l.2)),
        motion: pick("--motion", &MOTIONS.map(|m| m.2)),
        quit_after: value("--quit-after").and_then(|v| v.parse().ok()),
    }
}

fn tokens(theme: usize, motion: usize) -> ResolvedTheme {
    let prefs = Appearance { motion: MOTIONS[motion].0, ..Appearance::default() };
    ResolvedTheme::resolve(&Palette::resolve(THEMES[theme].0), &prefs, true)
}

/// Up to `n` catalog apps that have a cached icon.
fn sample_apps(n: usize) -> Vec<(SharedString, Option<SharedString>)> {
    CatalogCache::default_dir()
        .map(|dir| CatalogCache::new(dir).load().apps)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|app| app.icon.map(|icon| (SharedString::from(app.name), Some(SharedString::from(icon)))))
        .take(n)
        .collect()
}

struct Gallery {
    surface: Surface,
    search: Entity<InputState>,
    theme: usize,
    language: usize,
    motion: usize,
    collapsed: [bool; SECTIONS],
    toggles: [bool; 3],
    choice: usize,
    menu_open: bool,
    menu_at: Point<Pixels>,
    flyout_open: bool,
    flyout_at: Point<Pixels>,
    dialog_open: bool,
    apps: Vec<(SharedString, Option<SharedString>)>,
}

impl Gallery {
    fn apply_look(&self, cx: &mut App) {
        let tokens = tokens(self.theme, self.motion);
        platform::set_dark_frame(self.surface.raw_handle(), tokens.scheme.is_dark());
        Theme::set(tokens, cx);
    }

    fn section(&self, index: usize, title: SharedString, view: WeakEntity<Self>) -> Section {
        Section::new(("section", index), title, self.collapsed[index]).on_toggle(move |_, cx| {
            let _ = view.update(cx, |g, cx| {
                g.collapsed[index] = !g.collapsed[index];
                cx.notify();
            });
        })
    }

    fn open_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu_at = at;
        self.menu_open = true;
        cx.notify();
    }
}

/// `cx.listener` for the `Fn(&mut Window, &mut App)` callbacks of the components.
trait ListenerHandler<V> {
    fn listener_handler(
        &self,
        f: impl Fn(&mut V, &mut Context<V>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static;
}

impl<V: 'static> ListenerHandler<V> for Context<'_, V> {
    fn listener_handler(
        &self,
        f: impl Fn(&mut V, &mut Context<V>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let view = self.entity().downgrade();
        move |_, cx| {
            let _ = view.update(cx, |v, cx| f(v, cx));
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx).clone();
        let tok = theme.tokens();
        let c = &tok.colors;
        let s = |v: f32| theme.px(v);
        let text = |key: &str| t(cx, key);

        // Title bar: drag area plus the native min / max / close hit-test areas.
        let control = |id: &'static str, glyph: &'static str, area: WindowControlArea| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(|st| st.bg(hsla(c.subtle_hover)))
                .window_control_area(area)
                .child(Glyph::new(glyph).size(12.0).color(hsla(c.text_secondary)))
        };
        let titlebar = div()
            .h(px(34.))
            .w_full()
            .flex()
            .flex_none()
            .child(
                div()
                    .id("drag")
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(14.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(div().size(px(14.)).rounded(px(4.)).bg(theme.gradient(&tok.gradients.mark)))
                    .child(div().text_size(theme.text_size(TextSize::Caption)).child(text("gallery.title"))),
            )
            .child(control("min", "arrowDown", WindowControlArea::Min))
            .child(control("max", "fullScreen", WindowControlArea::Max))
            .child(control("close", "close", WindowControlArea::Close));

        let switchers = div()
            .flex()
            .flex_wrap()
            .gap(s(8.))
            .items_center()
            .child(
                Dropdown::new(
                    "theme",
                    THEMES.iter().map(|th| text(th.1)).collect(),
                    self.theme,
                    text("settings.theme"),
                )
                .on_change({
                    let view = cx.entity().downgrade();
                    move |i, _, cx| {
                        let _ = view.update(cx, |g, cx| {
                            g.theme = i;
                            g.apply_look(cx);
                        });
                    }
                }),
            )
            .child(
                Dropdown::new(
                    "language",
                    LANGUAGES.iter().map(|l| text(l.1)).collect(),
                    self.language,
                    text("settings.language"),
                )
                .on_change({
                    let view = cx.entity().downgrade();
                    move |i, _, cx| {
                        let _ = view.update(cx, |g, cx| {
                            g.language = i;
                            I18n::set_language(LANGUAGES[i].0, cx);
                        });
                    }
                }),
            )
            .child(
                Dropdown::new(
                    "motion",
                    MOTIONS.iter().map(|m| text(m.1)).collect(),
                    self.motion,
                    text("settings.motion"),
                )
                .on_change({
                    let view = cx.entity().downgrade();
                    move |i, _, cx| {
                        let _ = view.update(cx, |g, cx| {
                            g.motion = i;
                            g.apply_look(cx);
                        });
                    }
                }),
            )
            .child(div().flex_1().min_w(s(200.)).child(SearchInput::new(
                "search",
                &self.search,
                text("search.placeholder"),
            )));

        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s(8.))
            .child(Button::primary("b-primary", text("gallery.primary")).on_click(|_, _| {}))
            .child(Button::secondary("b-secondary", text("gallery.secondary")).on_click(|_, _| {}))
            .child(Button::subtle("b-subtle", text("gallery.subtle")).on_click(|_, _| {}))
            .child(Button::secondary("b-glyph", text("set.add")).glyph("plus").on_click(|_, _| {}))
            .child(
                div()
                    .id("tip-search")
                    .tooltip(Tooltip::text(text("search.placeholder")))
                    .child(Button::icon("b-icon", "search", text("search.placeholder")).on_click(|_, _| {})),
            )
            .child(
                div()
                    .id("tip-settings")
                    .tooltip(Tooltip::text(text("settings.title")))
                    .child(Button::icon("b-icon-on", "settings", text("settings.title")).on(true).on_click(|_, _| {})),
            )
            .child(Button::primary("b-primary-off", text("gallery.disabled")).disabled(true))
            .child(Button::secondary("b-secondary-off", text("gallery.disabled")).disabled(true))
            .child(Label::new(text("widgets.kind.media")));

        let menu_handler = |cx: &Context<Self>| {
            let view = cx.entity().downgrade();
            move |at: Point<Pixels>, _: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |g, cx| g.open_menu(at, cx));
            }
        };
        let mut tiles = div().flex().flex_wrap().gap(s(tok.layout.tile.gap));
        for (i, (name, icon)) in self.apps.iter().enumerate() {
            let status = match i {
                1 => Some(TileStatus::Done(text("gallery.primary"))),
                2 => Some(TileStatus::Failed(text("gallery.error"))),
                3 => Some(TileStatus::Busy(text("set.launch"))),
                _ => None,
            };
            tiles = tiles.child(
                Tile::item(("app", i), name.clone(), ItemKind::App, icon.clone())
                    .status(status)
                    .on_open(|_, _| {})
                    .on_context(menu_handler(cx)),
            );
        }
        let preview: Vec<_> = self.apps.iter().take(4).map(|(_, icon)| (ItemKind::App, icon.clone())).collect();
        tiles = tiles
            .child(
                Tile::item("folder", text("dialog.pick.folder"), ItemKind::Folder, None)
                    .on_open(|_, _| {})
                    .on_context(menu_handler(cx)),
            )
            .child(
                Tile::item("script", text("dialog.pick.script"), ItemKind::Script, None)
                    .on_open(|_, _| {})
                    .on_context(menu_handler(cx)),
            )
            .child(Tile::set("set", text("gallery.sampleSet"), preview).on_open(|_, _| {}).on_context(menu_handler(cx)))
            .child(Tile::item("missing", text("item.missing"), ItemKind::App, None).missing(true).on_open(|_, _| {}));

        let fields = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s(16.))
            .child(Toggle::new("toggle-a", self.toggles[0], text("settings.motion")).label().on_change({
                let view = cx.entity().downgrade();
                move |v, _, cx| {
                    let _ = view.update(cx, |g, cx| {
                        g.toggles[0] = v;
                        cx.notify();
                    });
                }
            }))
            .child(Toggle::new("toggle-b", self.toggles[1], text("settings.theme")).on_change({
                let view = cx.entity().downgrade();
                move |v, _, cx| {
                    let _ = view.update(cx, |g, cx| {
                        g.toggles[1] = v;
                        cx.notify();
                    });
                }
            }))
            .child(
                Dropdown::new(
                    "choice",
                    MOTIONS.iter().map(|m| text(m.1)).chain([text("settings.motion.system")]).collect(),
                    self.choice,
                    text("settings.motion"),
                )
                .on_change({
                    let view = cx.entity().downgrade();
                    move |i, _, cx| {
                        let _ = view.update(cx, |g, cx| {
                            g.choice = i;
                            cx.notify();
                        });
                    }
                }),
            )
            .child(
                Dropdown::new("choice-off", vec![text("settings.motion.system")], 0, text("settings.motion"))
                    .disabled(true),
            );

        let cards = div()
            .flex()
            .flex_col()
            .gap(s(4.))
            .max_w(s(640.))
            .child(
                SettingCard::new("card-toggle", "motion", text("settings.motion"))
                    .description(text("settings.motion.desc"))
                    .control(
                        Toggle::new("card-toggle-switch", self.toggles[2], text("settings.motion")).label().on_change(
                            {
                                let view = cx.entity().downgrade();
                                move |v, _, cx| {
                                    let _ = view.update(cx, |g, cx| {
                                        g.toggles[2] = v;
                                        cx.notify();
                                    });
                                }
                            },
                        ),
                    ),
            )
            .child(
                SettingCard::new("card-dropdown", "palette", text("settings.theme"))
                    .description(text("settings.theme.desc"))
                    .control(Dropdown::new(
                        "card-theme",
                        THEMES.iter().map(|th| text(th.1)).collect(),
                        self.theme,
                        text("settings.theme"),
                    )),
            )
            .child(
                SettingCard::new("card-drill", "dock", text("widgets.title"))
                    .description(plural(cx, "set.items", 3, &[]))
                    .control(Glyph::new("chevronRight").size(12.0).color(hsla(c.text_secondary)))
                    .on_click(|_, _| {}),
            )
            .child(
                SettingCard::new("card-error", "keyboard", text("settings.language"))
                    .description(text("gallery.error"))
                    .error(true),
            );

        let flyout_view = cx.entity().downgrade();
        let dialog_view = cx.entity().downgrade();
        let overlays = div()
            .flex()
            .gap(s(8.))
            .child(Button::secondary("open-menu", text("gallery.openMenu")).on_click({
                let view = cx.entity().downgrade();
                move |window, cx| {
                    let at = window.mouse_position();
                    let _ = view.update(cx, |g, cx| g.open_menu(at, cx));
                }
            }))
            .child(Button::secondary("open-flyout", text("gallery.openFlyout")).on_click(move |window, cx| {
                let at = window.mouse_position();
                let _ = flyout_view.update(cx, |g, cx| {
                    g.flyout_at = at;
                    g.flyout_open = true;
                    cx.notify();
                });
            }))
            .child(Button::primary("open-dialog", text("gallery.openDialog")).on_click(move |_, cx| {
                let _ = dialog_view.update(cx, |g, cx| {
                    g.dialog_open = true;
                    cx.notify();
                });
            }));

        let widgets = div()
            .flex()
            .gap(s(12.))
            .child(
                div().w(s(260.)).child(
                    WidgetCard::new("widget-media", text("widgets.kind.media"))
                        .on_menu(menu_handler(cx))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(s(10.))
                                .child(Glyph::new("music").size(20.0).on(true))
                                .child(
                                    div()
                                        .text_size(theme.text_size(TextSize::Control))
                                        .child(text("widgets.media.idle")),
                                ),
                        )
                        .child(
                            div()
                                .text_size(theme.text_size(TextSize::Caption))
                                .text_color(hsla(c.text_secondary))
                                .child(text("gallery.widgetNote")),
                        ),
                ),
            )
            .child(
                div().w(s(260.)).child(
                    WidgetCard::new("widget-sets", text("widgets.kind.runningSets"))
                        .on_menu(menu_handler(cx))
                        .child(
                            div().text_size(theme.text_size(TextSize::Control)).child(text("widgets.kind.runningSets")),
                        )
                        .child(
                            div().flex().gap(s(6.)).children(
                                self.apps
                                    .iter()
                                    .take(5)
                                    .map(|(_, icon)| AppIcon::new(ItemKind::App, icon.clone()).size(20.0)),
                            ),
                        ),
                ),
            );

        let glyphs =
            div().flex().flex_wrap().gap(s(10.)).children(icons::names(IconSet::Solar).enumerate().map(|(i, name)| {
                div()
                    .id(("glyph", i))
                    .tooltip(Tooltip::text(name))
                    .child(Glyph::new(name).size(20.0).on(i % 5 == 0).color(hsla(c.glyph)))
            }));

        let titles = [
            "gallery.buttons",
            "gallery.tiles",
            "gallery.fields",
            "gallery.cards",
            "gallery.overlays",
            "gallery.widgets",
            "gallery.glyphs",
        ];
        let bodies: [AnyElement; SECTIONS] = [
            buttons.into_any_element(),
            tiles.into_any_element(),
            fields.into_any_element(),
            cards.into_any_element(),
            overlays.into_any_element(),
            widgets.into_any_element(),
            glyphs.into_any_element(),
        ];
        let this = cx.entity().downgrade();
        let mut content = div().flex().flex_col().gap(s(18.)).px(s(24.)).pt(s(4.)).pb(s(24.));
        for (i, body) in bodies.into_iter().enumerate() {
            let mut section = self.section(i, text(titles[i]), this.clone());
            if i == 1 {
                section = section.hint(plural(cx, "section.items", self.apps.len() as u64 + 4, &[]));
            }
            content = content.child(section.child(body));
        }

        let close_menu = cx.listener_handler(|g, cx| {
            g.menu_open = false;
            cx.notify();
        });
        let entries = vec![
            MenuEntry::new(text("menu.open"), |_, _| {}),
            MenuEntry::new(text("menu.pin"), |_, _| {}),
            MenuEntry::new(t(cx, "menu.addToNewSet"), |_, _| {}),
            MenuEntry::new(text("menu.deleteSet"), |_, _| {}).danger().separated(),
        ];
        let flyout = Popover::new(
            "flyout",
            self.flyout_open,
            text("gallery.flyout"),
            self.flyout_at,
            Anchor::BottomLeft,
            cx.listener_handler(|g, cx| {
                g.flyout_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .text_size(theme.text_size(TextSize::Body))
                .font_weight(theme.semibold())
                .child(text("gallery.flyout")),
        )
        .child(Toggle::new("flyout-toggle", self.toggles[0], text("settings.motion")).label().on_change({
            let view = cx.entity().downgrade();
            move |v, _, cx| {
                let _ = view.update(cx, |g, cx| {
                    g.toggles[0] = v;
                    cx.notify();
                });
            }
        }))
        .child(Button::secondary("flyout-ok", text("gallery.secondary")).on_click(cx.listener_handler(|g, cx| {
            g.flyout_open = false;
            cx.notify();
        })));
        let close_dialog = || {
            cx.listener_handler(|g: &mut Gallery, cx| {
                g.dialog_open = false;
                cx.notify();
            })
        };
        let dialog = Dialog::new("dialog", self.dialog_open, text("gallery.dialog.title"), close_dialog())
            .description(text("gallery.dialog.desc"))
            .actions([
                Button::secondary("dialog-cancel", text("gallery.secondary"))
                    .wide()
                    .on_click(close_dialog())
                    .into_any_element(),
                Button::primary("dialog-ok", text("menu.deleteSet")).wide().on_click(close_dialog()).into_any_element(),
            ]);

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .font_family(theme.font_family())
            .text_size(theme.text_size(TextSize::Body))
            .text_color(hsla(c.text_primary))
            .bg(theme.gradient(&tok.gradients.window_backdrop))
            .child(titlebar)
            .child(div().px(s(24.)).pt(s(8.)).pb(s(16.)).child(switchers))
            .child(ScrollArea::new("content").flex_1().min_h_0().child(content))
            .child(ContextMenu::new("menu", self.menu_open, self.menu_at, entries, close_menu))
            .child(flyout)
            .child(dialog)
    }
}

fn main() {
    zuno_shell::init_process();
    let args = args();
    gpui_platform::application().with_assets(Assets::with_default_catalog()).run(move |cx: &mut App| {
        zuno_ui::init(tokens(args.theme, args.motion), LANGUAGES[args.language].0, cx);
        let title = t(cx, "gallery.title");
        let options = SurfaceOptions::new(SurfaceKind::Hub, Bounds::centered(None, size(px(1120.), px(780.)), cx))
            .title(title)
            .min_size(size(px(640.), px(480.)));
        let open = Surface::open(cx, options, move |surface, window, cx| {
            window.on_window_should_close(cx, |_, cx| {
                cx.quit();
                true
            });
            let gallery = Gallery {
                surface,
                search: SearchInput::state(window, cx),
                theme: args.theme,
                language: args.language,
                motion: args.motion,
                collapsed: [false; SECTIONS],
                toggles: [true, false, true],
                choice: 0,
                menu_open: false,
                menu_at: point(px(0.), px(0.)),
                flyout_open: false,
                flyout_at: point(px(0.), px(0.)),
                dialog_open: false,
                apps: sample_apps(8),
            };
            gallery.apply_look(cx);
            gallery
        });
        cx.spawn(async move |cx| {
            let _ = open.await.expect("gallery window");
            if let Some(seconds) = args.quit_after {
                cx.background_executor().timer(Duration::from_secs(seconds)).await;
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
