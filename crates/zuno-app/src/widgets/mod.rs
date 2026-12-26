//! Widgets wherever they show: the registry of widget kinds and their bodies, drawn the same in
//! the hub's panel and in a desktop widget window (phase 6). A new widget kind is one module in
//! `kinds/` (its [`Spec`] and body) plus its arm in [`spec`] and [`body`].

mod afloat;
mod desktop;
pub mod exchange;
pub mod kinds;
pub mod live;
mod window;

use std::rc::Rc;

use zuno_core::{
    dock::media::MediaInfo,
    hub::WidgetView,
    widgets::{WidgetKind, WidgetSize},
};
use zuno_shell::gpui::{AnyElement, App, Pixels, Point, Window};
use zuno_ui::components::WidgetCard;

pub use self::{desktop::Desktop, kinds::media::Artwork};

/// Where a body is drawn, with the handle of that window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Panel(isize),
    Desktop(isize),
}

impl Host {
    /// Names the surface ("panel", "desktop"), to key per-surface state.
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    pub fn key(self) -> &'static str {
        match self {
            Host::Panel(_) => "panel",
            Host::Desktop(_) => "desktop",
        }
    }
}

/// What every place needs to know about a kind.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// Stable key (element ids, drag keys).
    pub key: &'static str,
    /// i18n key of its name; `<label>.desc` describes it in the add-widget picker.
    pub label: &'static str,
    /// Glyph of the add-widget picker.
    pub glyph: &'static str,
}

/// Defined here so it exists when the kind's feature is off (the kind is then never listed).
pub const GAME_REMINDERS: Spec = Spec { key: "gameReminders", label: "widgets.gameReminders", glyph: "boltLine" };

pub fn spec(kind: WidgetKind) -> Spec {
    match kind {
        WidgetKind::Media => kinds::media::SPEC,
        WidgetKind::RunningSets => kinds::running_sets::SPEC,
        WidgetKind::Subscriptions => kinds::subscriptions::SPEC,
        WidgetKind::AgentUsage => kinds::agent_usage::SPEC,
        WidgetKind::OpenApps => kinds::open_apps::SPEC,
        #[cfg(feature = "focus")]
        WidgetKind::Focus => kinds::focus::SPEC,
        #[cfg(not(feature = "focus"))]
        WidgetKind::Focus => Spec { key: "focus", label: "widgets.kind.focus", glyph: "focusCup" },
        WidgetKind::GameReminders => GAME_REMINDERS,
        WidgetKind::ZunoActions => kinds::zuno_actions::SPEC,
        WidgetKind::Agents => kinds::agents::SPEC,
        WidgetKind::Discord => kinds::discord::SPEC,
        WidgetKind::Github => kinds::github::SPEC,
    }
}

/// Whether this build includes the kind (each has its own Cargo feature). A placed widget of a
/// kind left out stays in the config, hidden.
pub fn available(kind: WidgetKind) -> bool {
    match kind {
        WidgetKind::Media => cfg!(feature = "media"),
        WidgetKind::AgentUsage => cfg!(feature = "agent-usage"),
        WidgetKind::OpenApps => cfg!(feature = "open-apps"),
        WidgetKind::Focus => cfg!(feature = "focus"),
        WidgetKind::GameReminders => cfg!(feature = "game-reminders"),
        WidgetKind::ZunoActions => cfg!(feature = "zuno-actions"),
        WidgetKind::Agents => cfg!(feature = "agents"),
        WidgetKind::Discord => cfg!(feature = "discord"),
        WidgetKind::Github => cfg!(feature = "github"),
        WidgetKind::RunningSets | WidgetKind::Subscriptions => true,
    }
}

/// Where a card shows.
#[derive(Clone, Copy, Debug)]
pub enum CardPlace {
    /// The hub panel, at the fixed height of the size ([`WidgetSize::panel_height`]).
    Panel(WidgetSize),
    Desktop(WidgetSize),
}

/// The whole card of a kind that has its own look instead of [`zuno_ui::components::WidgetCard`].
/// `on_menu` opens the widget menu (right click), optionally with a child-specific top entry.
pub fn own_card(
    view: &WidgetView,
    place: CardPlace,
    on_menu: TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let plain = |menu: TargetMenuAction| -> MenuAction { Rc::new(move |at, window, cx| menu(at, None, window, cx)) };
    match view {
        #[cfg(feature = "agent-usage")]
        WidgetView::AgentUsage { settings } => Some(match place {
            CardPlace::Panel(size) => kinds::agent_usage::panel_card(size, plain(on_menu), window, cx),
            CardPlace::Desktop(size) => kinds::agent_usage::desktop_card(settings, size, plain(on_menu), window, cx),
        }),
        #[cfg(feature = "focus")]
        WidgetView::Focus => Some(kinds::focus::own_card(place, plain(on_menu), window, cx)),
        #[cfg(feature = "agents")]
        WidgetView::Agents { settings } => Some(match place {
            CardPlace::Panel(size) => kinds::agents::panel_card(size, plain(on_menu), window, cx),
            CardPlace::Desktop(size) => kinds::agents::desktop_card(settings, size, plain(on_menu), window, cx),
        }),
        WidgetView::Subscriptions { data } => Some(match place {
            CardPlace::Panel(size) => kinds::subscriptions::panel::panel_card(data, size, plain(on_menu), window, cx),
            CardPlace::Desktop(size) => {
                kinds::subscriptions::card::desktop_card(data, size, plain(on_menu), window, cx)
            }
        }),
        #[cfg(feature = "discord")]
        WidgetView::Discord { .. } => Some(kinds::discord::own_card(place, plain(on_menu), window, cx)),
        #[cfg(feature = "github")]
        WidgetView::Github { settings } => Some(match place {
            CardPlace::Panel(size) => kinds::github::panel_card(size, plain(on_menu), window, cx),
            CardPlace::Desktop(size) => kinds::github::desktop_card(settings, size, plain(on_menu), window, cx),
        }),
        // The panel draws its own, with the hub's drag-aware press (`hub::panel`).
        WidgetView::ZunoActions(view) => match place {
            CardPlace::Panel(_) => None,
            CardPlace::Desktop(size) => Some(kinds::zuno_actions::card(
                "desktop-actions",
                view,
                size,
                true,
                kinds::zuno_actions::press(),
                on_menu,
                window,
                cx,
            )),
        },
        _ => {
            let _ = (place, on_menu, plain, window, cx);
            None
        }
    }
}

/// i18n key of the menu entry that picks `size`.
pub fn size_label(size: WidgetSize) -> &'static str {
    match size {
        WidgetSize::Small => "widgets.desktop.size.small",
        WidgetSize::Medium => "widgets.desktop.size.medium",
        WidgetSize::Large => "widgets.desktop.size.large",
    }
}

/// Kind-specific setup of a shared [`WidgetCard`]: its radius; Music lays out its own padding.
pub fn dress(card: WidgetCard, kind: WidgetKind, radius: f32) -> WidgetCard {
    let card = card.radius(radius);
    if kind == WidgetKind::Media { card.bare() } else { card }
}

/// What shows behind the content of a desktop card of `kind` while it changes size.
pub fn backdrop(kind: WidgetKind, theme: &zuno_ui::Theme, cx: &App) -> zuno_core::tokens::Rgba {
    #[cfg(feature = "focus")]
    if kind == WidgetKind::Focus {
        return kinds::focus::scene::palette(kinds::focus::snapshot(cx).scene).base;
    }
    let _ = (kind, cx);
    theme.tokens().colors.card_solid
}

/// Corner radius of a desktop card of `kind` that draws its own card ([`own_card`]).
pub fn own_radius(kind: WidgetKind, size: WidgetSize) -> f32 {
    match kind {
        #[cfg(feature = "focus")]
        WidgetKind::Focus => kinds::focus::card::radius(kinds::focus::Place::Widget(size)),
        WidgetKind::ZunoActions => kinds::zuno_actions::radius(size),
        WidgetKind::Discord if size != WidgetSize::Small => 14.0,
        _ if size == WidgetSize::Small => 8.0,
        _ => 14.0,
    }
}

/// A child-specific action placed at the top of a widget's context menu (before a separator).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuTarget {
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    GameReminder { game: String, reminder: String },
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    ActionKey(String),
    /// A set, to open all its apps.
    Set(String),
}

impl MenuTarget {
    pub fn label_key(&self) -> &'static str {
        match self {
            Self::GameReminder { .. } => "widgets.gameReminders.menu.editReminder",
            Self::ActionKey(_) => "widgets.zunoActions.menu.editKey",
            Self::Set(_) => "widgets.running.openAll",
        }
    }

    pub fn open(self, cx: &App) {
        use crate::app::{HubRequest, Input, Inputs};
        match self {
            Self::GameReminder { game, reminder } => {
                cx.global::<Inputs>().send(Input::Hub(HubRequest::GameReminders(Some((game, reminder)))));
            }
            Self::Set(id) => cx.global::<Inputs>().send(Input::Hub(HubRequest::LaunchSet(id))),
            Self::ActionKey(id) => {
                cx.global::<Inputs>()
                    .send(Input::ZunoActions(zuno_core::widgets::zuno_actions::Command::Edit(Some(id))));
            }
        }
    }
}

pub type MenuAction = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;
pub type TargetMenuAction = Rc<dyn Fn(Point<Pixels>, Option<MenuTarget>, &mut Window, &mut App)>;
type SetAction = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// What a body's controls do, given by the place that shows it (the hub acts in place, a desktop
/// widget asks the hub).
#[derive(Clone)]
pub struct Actions {
    /// Opens a set (a Running sets row).
    pub open_set: SetAction,
    /// Whether a click counts: false for the one that ends a drag of the card.
    pub clicked: Rc<dyn Fn(&mut App) -> bool>,
}

/// The live data bodies read besides their view.
pub struct Live<'a> {
    pub media: Option<&'a MediaInfo>,
    pub art: &'a mut Artwork,
    pub host: Host,
    pub actions: &'a Actions,
    pub on_menu: &'a TargetMenuAction,
    /// Width of a desktop card now, logical px before the widget scale (it moves while resizing).
    pub width: f32,
}

/// The inside of a widget card.
pub fn body(view: &WidgetView, size: WidgetSize, live: Live, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    match view {
        WidgetView::Media => kinds::media::body(live.media, live.host, size, live.width, live.art, window, cx),
        WidgetView::RunningSets { sets } => kinds::running_sets::body(sets, size, live, window, cx),
        // Draw their own card ([`own_card`]).
        WidgetView::AgentUsage { .. }
        | WidgetView::Focus
        | WidgetView::ZunoActions(_)
        | WidgetView::Agents { .. }
        | WidgetView::Subscriptions { .. }
        | WidgetView::Discord { .. } => Vec::new(),
        WidgetView::Github { .. } => Vec::new(),
        WidgetView::OpenApps => kinds::open_apps::body(size, live.host, live.actions, window, cx),
        #[cfg(feature = "game-reminders")]
        WidgetView::GameReminders { data } => {
            kinds::game_reminders::body(data, size, live.host, live.on_menu, window, cx)
        }
        #[cfg(not(feature = "game-reminders"))]
        WidgetView::GameReminders { .. } => Vec::new(),
    }
}
