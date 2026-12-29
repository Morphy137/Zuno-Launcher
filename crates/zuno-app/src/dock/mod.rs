//! The dock (ported from the former Tauri dock). One full-width, region-clipped Dock
//! surface on the top edge of the primary monitor draws the D2 slab and its content; the
//! collapsed state is `zuno-core`'s native layered micro notch (also the hover hot zone and the
//! host of the dock's one-shot timers) and the soft outer shadow is `zuno-core`'s click-through
//! layered window, exactly as in the Tauri dock.
//!
//! States: hidden (notch) → expanded. A dwell on the notch, a click on it or the hotkey grows the
//! notch into the dock; leaving it collapses in two beats. Nothing polls: the notch reports
//! hover, WinEvents report window changes, the media session reports track changes, and frames
//! are requested only while something animates.

#[cfg(feature = "agents")]
mod agents;
mod bake;
mod card;
#[cfg_attr(not(feature = "discord"), path = "discord_off.rs")]
mod discord;
mod drag;
mod feedback;
mod flyout;
#[cfg(feature = "focus")]
mod focus;
#[cfg(feature = "game-reminders")]
mod games;
mod github;
mod images;
mod layout;
#[cfg_attr(not(feature = "media"), path = "media_off.rs")]
mod media;
mod menu;
pub(crate) mod motion;
#[cfg_attr(not(feature = "open-apps"), path = "open_apps_off.rs")]
mod open_apps;
mod running;
mod shape;
mod slots;
mod strip;
mod subs;
mod tip;
mod tokens;
mod touch;
mod view;
mod wheel;
#[cfg_attr(not(feature = "zuno-actions"), path = "zuno_actions_off.rs")]
mod zuno_actions;

use std::time::{Duration, Instant};

use zuno_core::{
    catalog::lookup::Lookup,
    config::{HiddenStyle, PreviewMode},
    dock::{
        layered::LayeredWindow,
        media::MediaInfo,
        notch::{Notch, NotchEvent},
        view::{self as model, DockView, Inputs as ViewInputs},
        winevents::{self, Watcher, WinEvent},
    },
    geometry::{self, Bitmap, DOCK_HEIGHT, DOCK_WINDOW_HEIGHT, MICRO, NotchSpec, Rect, phys},
    placement,
    platform::{self, Monitor},
    tokens::{ResolvedTheme, Rgba},
    widgets::{self, WidgetKind},
    window::{desktop, identity::AppIdentity, tracker::Tracker},
};
use zuno_shell::{
    Region, Shape, Surface, SurfaceKind, SurfaceOptions,
    gpui::{
        App, BorrowAppContext as _, Bounds, Context, Global, Pixels, Point, ScrollDelta, ScrollEvent, Task, TouchPhase,
        Window, WindowHandle, px, size,
    },
};
use zuno_ui::{Theme, i18n::t};

use self::{
    images::Images,
    layout::Row,
    motion::{Morph, MotionExt as _},
    shape::Outline,
    tip::TipState,
};
use crate::{
    app::{HubRequest, Input, Inputs},
    behind::Behind,
    perf,
    state::{Changes, Store},
    widgets::live,
};

/// The dock's own theme: Adaptive follows the system (taskbar) mode here and the app mode in
/// windows, so the dock always matches the taskbar it grows out of.
pub struct DockTheme(pub Theme);

impl Global for DockTheme {}

impl DockTheme {
    pub fn of(cx: &App) -> &Theme {
        &cx.global::<Self>().0
    }

    pub fn set(tokens: ResolvedTheme, cx: &mut App) {
        let theme = Theme::new(tokens, &cx.text_system().all_font_names());
        cx.set_global(Self(theme));
    }

    /// Swaps the tokens while an option is tried; the caller redraws the dock.
    pub fn set_frame(tokens: ResolvedTheme, cx: &mut App) {
        let theme = Self::of(cx).with_tokens(tokens);
        cx.set_global(Self(theme));
    }
}

/// Resting on the notch this long reveals the dock: a pointer that only crosses the top edge
/// does not open it.
const DWELL_MS: u32 = 60;
/// Pointer left the dock: collapse after this delay unless it came back.
const LEAVE_DELAY_MS: u32 = 400;
/// The visible marker fades to 85 % after this long collapsed.
const IDLE_FADE_MS: u32 = 3000;
const IDLE_OPACITY: f64 = 0.85;
/// Shadow fade-in / fade-out: 8 steps of ~16 ms.
const SHADOW_FADE_STEP_MS: u32 = 16;
const SHADOW_FADE_STEPS: u8 = 8;
/// Coalesces bursts of window events into one rescan.
const RESCAN_DELAY_MS: u32 = 60;
/// Room the window keeps on both sides of the dock and below it for the tooltips and previews
/// under its wells, page px (an overlay that needs more grows the window).
const SIDE_ROOM: f32 = 190.0;
const TIP_ROOM: f32 = 48.0;
/// The region (hit-testing only) is grown by this much so it never cuts the anti-aliased edge.
const REGION_MARGIN: f32 = 2.0;
/// Pointer slack around the drawn shape before it counts as having left.
const POINTER_SLACK: f64 = 4.0;
/// Logical px scrolled per wheel line when the dock overflows horizontally (3 lines ≈ 84 px).
const SCROLL_PX_PER_LINE: f32 = 28.0;

const TIMER_LEAVE: usize = 1;
const TIMER_IDLE_FADE: usize = 2;
const TIMER_NOTCH_ENTER: usize = 26;
const TIMER_SHADOW_FADE: usize = 3;
const TIMER_EXIT: usize = 4;
const TIMER_RESCAN: usize = 5;
const TIMER_DWELL: usize = 7;
const TIMER_SETTLE: usize = 8;
pub(crate) const TIMER_TIP: usize = 9;
pub(crate) const TIMER_GRACE: usize = 10;
pub(crate) const TIMER_CARD: usize = 11;
const TIMER_SWITCH: usize = 12;
/// Unified cold hover-intent timer shared by all 11 preview-enabled widget wells.
const TIMER_PREVIEW_INTENT: usize = 18;
/// Leave grace of the Discord and Agent usage previews.
const TIMER_DISCORD: usize = 23;
const TIMER_USAGE: usize = 24;
/// A show that never got its first frames on screen starts anyway after `SHOW_WAIT_MS`.
const TIMER_SHOW: usize = 25;
const SHOW_WAIT_MS: u32 = 100;
/// The wait for a launched app's window is over.
const TIMER_OPENING: usize = 27;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hidden,
    Expanded,
}

/// A control of the dock row: what the pointer is on, what a label describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(not(all(feature = "media", feature = "focus")), allow(dead_code))]
pub enum Control {
    Open,
    Dot(usize),
    /// App slot by index in the active section.
    Item(usize),
    Add,
    Renewal,
    Running,
    /// The Agent usage well.
    #[cfg_attr(not(feature = "agent-usage"), allow(dead_code))]
    Usage,
    /// The Discord well.
    #[cfg_attr(not(feature = "discord"), allow(dead_code))]
    Discord,
    Github,
    /// The re-run button inside the GitHub well.
    GithubRerun,
    /// The Game reminders well and the complete button inside it.
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    Games,
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    GamesDone,
    /// Full-well fallback hit for the Music well (idle or outside clickable controls).
    Media,
    Track,
    Previous,
    PlayPause,
    Next,
    Shuffle,
    Repeat,
    /// The Open apps well.
    OpenApps,
    /// An app of its stack, heaviest first.
    #[cfg_attr(not(feature = "open-apps"), allow(dead_code))]
    OpenAppsIcon(usize),
    /// The Focus well and its buttons.
    Focus,
    FocusToggle,
    FocusStop,
    /// Full-well fallback hit for the Zuno actions well (padding around keys).
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    Actions,
    /// Key of the Zuno actions well by position.
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    Action(usize),
    /// The Agents well and its Allow / Deny buttons.
    #[cfg_attr(not(feature = "agents"), allow(dead_code))]
    Agents,
    #[cfg_attr(not(feature = "agents"), allow(dead_code))]
    AgentsAllow(u64),
    #[cfg_attr(not(feature = "agents"), allow(dead_code))]
    AgentsDeny(u64),
}

impl Control {
    /// Whether this control belongs to the pinned left cluster (never scrolled horizontally).
    pub(super) fn is_pinned(self) -> bool {
        matches!(self, Self::Open | Self::Dot(_))
    }

    pub(super) fn is_media(self) -> bool {
        matches!(
            self,
            Self::Media | Self::Track | Self::Previous | Self::PlayPause | Self::Next | Self::Shuffle | Self::Repeat
        )
    }
}

/// While the dock grows or shrinks no control reacts to the pointer; afterwards it stays off
/// until the pointer really moves, so an item that slid under a still cursor does not light up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Gate {
    #[default]
    Open,
    Closed,
    /// Animations ended: the first move records the position, a later one elsewhere opens it.
    Armed(Option<Point<Pixels>>),
}

pub struct Dock {
    surface: Surface,
    /// What the slab is made of.
    behind: Behind,
    hwnd: isize,
    notch: Notch,
    shadow: LayeredWindow,
    /// Primary monitor, `scale` = DPI scale × interface size: the size of one page pixel, like
    /// the Tauri dock's page.
    monitor: Monitor,
    /// Body height in page px: the real taskbar height.
    body_height: f32,
    mode: Mode,
    /// Collapse animation running; the shape still shows.
    leaving: bool,
    /// A show waiting for its first frame (`false`), and for that frame to be on screen (`true`).
    show: Option<bool>,
    /// Revealed by the hotkey: stays until the pointer enters and leaves, or focus moves.
    sticky: bool,
    /// A fullscreen app covers the monitor.
    suppressed: bool,
    view: DockView,
    tracker: Tracker,
    media: Option<MediaInfo>,
    music: media::State,
    morph: Morph,
    /// Content opacity: fades in after the surface started growing, leaves first.
    content: motion::Value,
    /// Surface opacity: drops only at the very end of a collapse.
    surface_alpha: motion::Value,
    /// Where the dividers and wells are on their way to, and the app icons.
    strip: strip::Strip,
    slots: slots::Slots,
    /// What a well that just went away showed: it fades out with it.
    parting: DockView,
    /// The shape is at rest: the shadow may show under it.
    settled: bool,
    /// A wider previous shape kept clickable while a narrower section animates in.
    union_width: Option<f32>,
    /// Wheel and pan input turned into section steps.
    wheel: wheel::WheelSteps,
    /// Horizontal scroll position of the `[Apps + Wells]` strip when the dock overflows the monitor.
    scroll_x: motion::Value,
    /// Last rendered `scroll_x`, used to re-evaluate hover when content scrolls under a still cursor.
    last_scroll_x: f32,
    gate: Gate,
    tip: TipState,
    hanging: Option<tip::Hanging>,
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    actions: zuno_actions::Preview,
    /// The control under the pointer now.
    pointer_on: Option<Control>,
    /// The control a label belongs to; outlives `pointer_on` for a short grace.
    hovered: Option<Control>,
    pressed: Option<Control>,
    /// Hover and press of every control, eased.
    touch: touch::Touch,
    images: Images,
    #[cfg(feature = "game-reminders")]
    games: games::State,
    #[cfg(feature = "agents")]
    agents: agents::State,
    #[cfg(feature = "agents")]
    agent_alert: Option<agents::Alert>,
    subs: subs::State,
    github: github::State,
    #[cfg_attr(not(feature = "discord"), allow(dead_code))]
    discord: flyout::Hold,
    #[cfg_attr(not(feature = "agent-usage"), allow(dead_code))]
    usage: flyout::Hold,
    /// The previews under the wells on screen, with their open, glide and close motion.
    flyouts: flyout::Flyouts,
    /// Preview well awaiting `TIMER_PREVIEW_INTENT` before opening from a cold hover.
    pending_preview: Option<flyout::Kind>,
    /// Last applied `dock.preview_mode`, used to cancel pending intent timers on live config edits.
    last_preview_mode: PreviewMode,
    /// Context menu opened by right-clicking a dock widget well.
    well_menu: Option<menu::WellMenu>,
    drawn_menu: menu::Drawn,
    /// Active or armed drag-to-reorder of a dock widget well.
    well_drag: Option<drag::WellDrag>,
    card: Option<card::Card>,
    /// The card that just closed, while it fades out.
    closing_card: Option<card::Card>,
    #[cfg_attr(not(feature = "open-apps"), allow(dead_code))]
    apps_preview: open_apps::Preview,
    /// The Focus preview card, since it opened.
    focus_preview: Option<Instant>,
    /// The pointer is over the window (GPUI reports leaving only as a window hover change).
    window_hovered: bool,
    /// Hit areas of the controls, logical px, from the last render.
    hits: Vec<(Control, Bounds<Pixels>)>,
    /// The dock body, where the wheel switches sections.
    body: Option<Bounds<Pixels>>,
    region: Option<Region>,
    /// The window's client area, physical screen px, as last placed: the dock with room for the
    /// overlays under it, not the whole top of the monitor.
    band: Option<Rect>,
    /// Left edge of the client area on the canvas the dock lays out on (the primary monitor),
    /// window px. Everything is laid out on the canvas and drawn shifted by it.
    offset: f32,
    /// Page-px shape the region was built from: `(left, spec, extra)`.
    applied: Option<(f64, NotchSpec, Option<Rect>)>,
    shadow_shown: Option<(f64, NotchSpec, bool)>,
    shadow_cache: Option<([u64; 8], Bitmap)>,
    shadow_alpha: u8,
    shadow_target: u8,
    notch_key: Option<(u64, u64, HiddenStyle, [u8; 12])>,
    /// What the window placement and the caches built from it were last made for.
    layout_key: Option<(Rect, u64, u32)>,
    notch_bitmaps: Option<(Bitmap, Bitmap)>,
    notch_idle: bool,
    notch_enter: Option<(Instant, Duration)>,
    /// Cursor position when the notch reappeared: Windows sends a synthetic mouse move to a
    /// window that appears under a still cursor, which must not reveal the dock again.
    parked_cursor: Option<(i32, i32)>,
    dwelling: bool,
    /// Hotkey or reveal time, for the "hotkey → first dock frame" mark.
    pending_frame_mark: Option<Instant>,
    first_paint_logged: bool,
}

/// Opens the dock window (shown, with an empty region) on the primary display.
pub fn open(cx: &mut App) -> Task<anyhow::Result<WindowHandle<Dock>>> {
    let Some(display) = cx.primary_display() else {
        return Task::ready(Err(anyhow::anyhow!("no primary display")));
    };
    let db = display.bounds();
    let zoom = DockTheme::of(cx).tokens().ui_scale;
    // The first render fits the window to the dock (`Dock::fit_window`).
    let bounds = Bounds::new(db.origin, size(db.size.width, px(DOCK_WINDOW_HEIGHT as f32 * zoom)));
    let options = SurfaceOptions::new(SurfaceKind::Dock, bounds).on_display(display.id());
    Surface::open(cx, options, Dock::new)
}

fn bytes(c: Rgba) -> [u8; 4] {
    [c.r, c.g, c.b, c.a]
}

impl Dock {
    fn new(surface: Surface, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inputs = cx.global::<Inputs>().clone();
        let notch_inputs = inputs.clone();
        let notch = Notch::create(move |event| notch_inputs.send(Input::Notch(event))).expect("dock notch window");
        let shadow = LayeredWindow::create(windows::core::w!("ZunoDockShadow"), true, None).expect("dock shadow");
        winevents::install(move |event| inputs.send(Input::Win(event)));
        let hwnd = surface.raw_handle();
        let mut dock = Self {
            behind: Behind::new(surface.clone()),
            surface,
            hwnd,
            notch,
            shadow,
            monitor: platform::primary_monitor(),
            body_height: DOCK_HEIGHT as f32,
            mode: Mode::Hidden,
            leaving: false,
            show: None,
            sticky: false,
            suppressed: false,
            view: empty_view(),
            tracker: Tracker::default(),
            media: None,
            music: media::State::default(),
            morph: Morph::default(),
            content: motion::Value::new(0.0),
            surface_alpha: motion::Value::new(0.0),
            strip: Default::default(),
            slots: Default::default(),
            parting: empty_view(),
            settled: false,
            union_width: None,
            wheel: wheel::WheelSteps::default(),
            scroll_x: motion::Value::fixed(0.0),
            last_scroll_x: 0.0,
            gate: Gate::Open,
            tip: TipState::default(),
            hanging: None,
            actions: Default::default(),
            pointer_on: None,
            hovered: None,
            pressed: None,
            touch: Default::default(),
            images: Images::default(),
            #[cfg(feature = "game-reminders")]
            games: Default::default(),
            #[cfg(feature = "agents")]
            agents: Default::default(),
            #[cfg(feature = "agents")]
            agent_alert: None,
            subs: Default::default(),
            github: Default::default(),
            discord: Default::default(),
            usage: Default::default(),
            flyouts: Default::default(),
            pending_preview: None,
            last_preview_mode: Store::of(cx).config.dock.preview_mode,
            well_menu: None,
            drawn_menu: Default::default(),
            well_drag: None,
            card: None,
            closing_card: None,
            apps_preview: Default::default(),
            focus_preview: None,
            window_hovered: false,
            hits: Vec::new(),
            body: None,
            region: None,
            band: None,
            offset: 0.0,
            applied: None,
            shadow_shown: None,
            shadow_cache: None,
            shadow_alpha: 0,
            shadow_target: 0,
            notch_key: None,
            layout_key: None,
            notch_bitmaps: None,
            notch_idle: false,
            notch_enter: None,
            parked_cursor: None,
            dwelling: false,
            pending_frame_mark: None,
            first_paint_logged: false,
        };
        dock.rebuild_view(true, cx);
        dock.layout(window, cx);
        for kind in WidgetKind::ALL {
            live::observe(kind, |dock: &Self| dock.mode != Mode::Hidden || dock.leaving, cx);
        }
        #[cfg(feature = "agents")]
        live::follow_in(WidgetKind::Agents, window, Self::agent_alert, cx);
        dock
    }

    /// Shows the resting state once the window exists: the notch, or the dock when auto-hide is off.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.auto_hide(cx) {
            self.show_notch(cx);
        } else {
            self.reveal(true, window, cx);
        }
        perf::log("dock started (notch on screen)");
    }

    // ---- Settings -------------------------------------------------------------------------------

    fn theme<'a>(&self, cx: &'a App) -> &'a Theme {
        DockTheme::of(cx)
    }

    fn zoom(&self, cx: &App) -> f32 {
        self.theme(cx).tokens().ui_scale
    }

    fn animations(&self, cx: &App) -> bool {
        self.theme(cx).tokens().motion.enabled
    }

    fn auto_hide(&self, cx: &App) -> bool {
        Store::of(cx).config.dock.auto_hide
    }

    fn edge_reveal(&self, cx: &App) -> bool {
        Store::of(cx).config.dock.edge_reveal
    }

    fn preview_mode(&self, cx: &App) -> PreviewMode {
        Store::of(cx).config.dock.preview_mode
    }

    // ---- Unified preview intent & click-only toggling -------------------------------------------

    fn can_open_flyout(&self, kind: flyout::Kind) -> bool {
        match kind {
            flyout::Kind::Media => cfg!(feature = "media") && self.media.is_some(),
            flyout::Kind::Focus => cfg!(feature = "focus") && self.view.focus.is_some(),
            flyout::Kind::OpenApps => cfg!(feature = "open-apps"),
            flyout::Kind::Discord => cfg!(feature = "discord"),
            flyout::Kind::Usage => cfg!(feature = "agent-usage"),
            flyout::Kind::Actions => cfg!(feature = "zuno-actions") && self.view.actions.is_some(),
            flyout::Kind::Games => cfg!(feature = "game-reminders") && self.view.games.is_some(),
            flyout::Kind::Agents => cfg!(feature = "agents"),
            flyout::Kind::Subs => self.view.subscriptions.is_some(),
            flyout::Kind::Github => cfg!(feature = "github"),
        }
    }

    /// Preview toggled by clicking `control` in [`PreviewMode::Click`], or `None` for interactive
    /// sub-controls, non-preview controls, or wells that currently cannot open a preview.
    fn preview_toggle_kind(&self, control: Control) -> Option<flyout::Kind> {
        toggle_kind_of(control).filter(|&kind| self.can_open_flyout(kind))
    }

    fn cancel_preview_intent(&mut self) {
        if self.pending_preview.take().is_some() {
            self.notch.kill_timer(TIMER_PREVIEW_INTENT);
        }
    }

    fn cancel_leave_grace(&mut self, kind: flyout::Kind) {
        match kind {
            flyout::Kind::OpenApps => self.notch.kill_timer(open_apps::TIMER_PREVIEW),
            flyout::Kind::Focus | flyout::Kind::Media => self.notch.kill_timer(TIMER_GRACE),
            flyout::Kind::Discord => self.notch.kill_timer(TIMER_DISCORD),
            flyout::Kind::Usage => self.notch.kill_timer(TIMER_USAGE),
            flyout::Kind::Actions => self.actions_cancel_timer(),
            #[cfg(feature = "game-reminders")]
            flyout::Kind::Games => self.notch.kill_timer(games::TIMER_GAMES),
            #[cfg(not(feature = "game-reminders"))]
            flyout::Kind::Games => {}
            #[cfg(feature = "agents")]
            flyout::Kind::Agents => self.notch.kill_timer(agents::TIMER_AGENTS),
            #[cfg(not(feature = "agents"))]
            flyout::Kind::Agents => {}
            flyout::Kind::Subs => self.notch.kill_timer(subs::TIMER_SUBS),
            flyout::Kind::Github => self.notch.kill_timer(github::TIMER_GITHUB),
        }
    }

    fn close_focus_preview(&mut self) {
        self.focus_preview = None;
    }

    fn close_other_previews(&mut self, keep: Option<flyout::Kind>, cx: &mut Context<Self>) {
        if keep != Some(flyout::Kind::OpenApps) {
            self.close_apps_preview(cx);
        }
        if keep != Some(flyout::Kind::Focus) {
            self.close_focus_preview();
        }
        if keep != Some(flyout::Kind::Media) {
            self.close_preview();
        }
        if keep != Some(flyout::Kind::Discord) {
            self.discord.close(&self.notch, TIMER_DISCORD);
        }
        if keep != Some(flyout::Kind::Usage) {
            self.usage.close(&self.notch, TIMER_USAGE);
        }
        if keep != Some(flyout::Kind::Actions) {
            self.actions_close(cx);
        }
        #[cfg(feature = "game-reminders")]
        if keep != Some(flyout::Kind::Games) {
            self.close_games(cx);
        }
        #[cfg(feature = "agents")]
        if keep != Some(flyout::Kind::Agents) {
            self.close_agents(cx);
        }
        if keep != Some(flyout::Kind::Subs) {
            self.close_subs(cx);
        }
        if keep != Some(flyout::Kind::Github) {
            self.close_github(cx);
        }
    }

    fn close_all_previews(&mut self, cx: &mut Context<Self>) {
        self.cancel_preview_intent();
        self.close_other_previews(None, cx);
        cx.notify();
    }

    fn open_flyout_kind(&mut self, kind: flyout::Kind, cx: &mut Context<Self>) {
        if self.mode != Mode::Expanded || !self.can_open_flyout(kind) {
            return;
        }
        self.cancel_preview_intent();
        self.dismiss_tooltip();
        self.close_card(cx);
        self.close_other_previews(Some(kind), cx);
        match kind {
            flyout::Kind::OpenApps => self.open_apps_preview(cx),
            #[cfg(feature = "focus")]
            flyout::Kind::Focus => {
                self.notch.kill_timer(TIMER_GRACE);
                self.focus_preview = Some(Instant::now());
            }
            #[cfg(not(feature = "focus"))]
            flyout::Kind::Focus => {}
            flyout::Kind::Media => self.open_preview(cx),
            flyout::Kind::Discord => {
                self.discord.open(&self.notch, TIMER_DISCORD);
            }
            flyout::Kind::Usage => {
                self.usage.open(&self.notch, TIMER_USAGE);
            }
            flyout::Kind::Actions => self.actions_open_now(cx),
            #[cfg(feature = "game-reminders")]
            flyout::Kind::Games => self.open_games(cx),
            #[cfg(not(feature = "game-reminders"))]
            flyout::Kind::Games => {}
            #[cfg(feature = "agents")]
            flyout::Kind::Agents => self.open_agents(cx),
            #[cfg(not(feature = "agents"))]
            flyout::Kind::Agents => {}
            flyout::Kind::Subs => self.open_subs(cx),
            flyout::Kind::Github => self.open_github(cx),
        }
        cx.notify();
    }

    fn leave_flyout_kind(&mut self, kind: flyout::Kind, cx: &mut Context<Self>) {
        if self.preview_mode(cx) == PreviewMode::Click {
            return;
        }
        match kind {
            flyout::Kind::OpenApps => self.leave_apps_preview(cx),
            flyout::Kind::Focus => {
                if self.focus_preview.is_some() {
                    self.start_grace(tokens::LEAVE_GRACE_MS);
                }
            }
            flyout::Kind::Media => {
                if self.preview_open() {
                    self.start_grace(tokens::LEAVE_GRACE_MS);
                }
            }
            flyout::Kind::Discord => self.discord.leave(&self.notch, TIMER_DISCORD),
            flyout::Kind::Usage => self.usage.leave(&self.notch, TIMER_USAGE),
            flyout::Kind::Actions => self.actions_leave(cx),
            #[cfg(feature = "game-reminders")]
            flyout::Kind::Games => self.leave_games(),
            #[cfg(not(feature = "game-reminders"))]
            flyout::Kind::Games => {}
            #[cfg(feature = "agents")]
            flyout::Kind::Agents => self.leave_agents(),
            #[cfg(not(feature = "agents"))]
            flyout::Kind::Agents => {}
            flyout::Kind::Subs => self.leave_subs(),
            flyout::Kind::Github => self.leave_github(),
        }
    }

    /// Requests a preview on hover according to `dock.previewMode`: waits a short switch delay
    /// (`Fast` 80 ms / `Normal` 150 ms) when warm (another preview is already open), or the cold
    /// delay (`Fast` 120 ms / `Normal` 400 ms) when cold, and is ignored in `Click` mode.
    fn request_preview(&mut self, kind: flyout::Kind, cx: &mut Context<Self>) {
        let current = self.wanted_flyout();
        let warm = self.flyouts.visible() || current.is_some();
        match hover_preview_action(self.preview_mode(cx), kind, self.can_open_flyout(kind), current, warm) {
            HoverAction::Ignore => {}
            HoverAction::KeepOpen => {
                self.cancel_preview_intent();
                self.cancel_leave_grace(kind);
            }
            HoverAction::Delay(delay) => {
                if self.pending_preview != Some(kind) {
                    self.pending_preview = Some(kind);
                    self.notch.set_timer(TIMER_PREVIEW_INTENT, delay);
                }
            }
        }
    }

    fn preview_intent_elapsed(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_PREVIEW_INTENT);
        let Some(kind) = self.pending_preview.take() else { return };
        if self.mode == Mode::Expanded
            && self.gate == Gate::Open
            && !self.well_drag_active()
            && self.preview_mode(cx) != PreviewMode::Click
            && self.pointer_on.and_then(flyout::Kind::of) == Some(kind)
        {
            self.open_flyout_kind(kind, cx);
        }
    }

    fn toggle_preview(&mut self, kind: flyout::Kind, cx: &mut Context<Self>) {
        let target = self.can_open_flyout(kind).then_some(kind);
        match click_toggle_action(target, self.wanted_flyout()) {
            ClickPreviewAction::Close => self.close_all_previews(cx),
            ClickPreviewAction::Open(next) => self.open_flyout_kind(next, cx),
        }
    }

    // ---- Geometry -------------------------------------------------------------------------------

    /// Places the window on the primary monitor (height follows the interface size and the card
    /// option), reads the taskbar height and repaints the notch for the DPI.
    fn layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let screen = platform::primary_monitor();
        let zoom = f64::from(self.zoom(cx));
        self.monitor = Monitor { scale: screen.scale * zoom, ..screen };
        self.body_height = geometry::dock_height(platform::taskbar_thickness(), screen.scale) as f32;
        // The next render fits the window to the dock on this monitor, at this size.
        self.band = None;
        // Config edits come through here too: the caches only follow what shapes them.
        let key = (screen.rect, self.monitor.scale.to_bits(), self.body_height.to_bits());
        if self.layout_key.replace(key) == Some(key) {
            cx.notify();
            return;
        }
        self.notch_key = None;
        self.shadow_cache = None;
        self.shadow_shown = None;
        self.region = None;
        self.images.clear_scaled();
        self.paint_notch(window, cx);
        cx.notify();
    }

    /// Width of the canvas the dock lays out on (the primary monitor), window px.
    pub(super) fn screen_width(&self, window: &Window) -> f32 {
        self.monitor.rect.width() as f32 / window.scale_factor()
    }

    /// `at` (window px, as GPUI reports the pointer) on the canvas.
    pub(super) fn on_screen(&self, at: Point<Pixels>) -> Point<Pixels> {
        Point { x: at.x + px(self.offset), y: at.y }
    }

    /// The layer the dock draws on: the canvas, placed so that its part under the window shows.
    pub(super) fn on_window(&self, window: &Window) -> zuno_shell::gpui::Div {
        use zuno_shell::gpui::{Styled as _, div};
        div().absolute().left(px(-self.offset)).top_0().w(px(self.screen_width(window))).h_full()
    }

    /// Reads where the window is on the canvas; called before laying anything out.
    pub(super) fn sync_offset(&mut self, window: &Window) {
        if let Some(client) = self.client_rect() {
            self.offset = (client.left - self.monitor.rect.left) as f32 / window.scale_factor();
        }
    }

    /// Whether the window has taken the size it was last asked for (GPUI learns a new size from
    /// `WM_SIZE`, and draws at it from then on).
    pub(super) fn window_fits(&self, window: &Window) -> bool {
        let Some(band) = self.band else { return true };
        let (size, dpr) = (window.viewport_size(), window.scale_factor());
        let device = |v: Pixels| (f32::from(v) * dpr).round() as i32;
        (device(size.width) - band.width()).abs() <= 1 && (device(size.height) - band.height()).abs() <= 1
    }

    /// The client area in physical screen px.
    pub(super) fn client_rect(&self) -> Option<Rect> {
        use windows::Win32::{
            Foundation::{HWND, POINT, RECT},
            Graphics::Gdi::ClientToScreen,
            UI::WindowsAndMessaging::GetClientRect,
        };
        let hwnd = HWND(self.hwnd as *mut _);
        let (mut origin, mut size) = (POINT::default(), RECT::default());
        unsafe {
            ClientToScreen(hwnd, &mut origin).ok().ok()?;
            GetClientRect(hwnd, &mut size).ok()?;
        }
        Some(Rect { left: origin.x, top: origin.y, right: origin.x + size.right, bottom: origin.y + size.bottom })
    }

    /// Content of the expanded row, using the live provisional order while dragging a well.
    pub(super) fn row_content(&self, cx: &App) -> layout::Content {
        let mut content = view::content(&self.view, cx);
        if let Some(drag) = self.active_well_drag() {
            content.well_order = drag.order.clone();
        }
        content
    }

    /// The expanded row for the current view.
    fn row(&self, cx: &App) -> Row {
        layout::row(&self.row_content(cx))
    }

    /// The expanded outline in logical px, centred on whole device pixels and capped to the monitor
    /// width minus `SCREEN_MARGIN` on both sides.
    fn full_outline(&self, row: &Row, window: &Window, cx: &App) -> Outline {
        let z = self.zoom(cx);
        let dpr = window.scale_factor();
        let look = &self.theme(cx).tokens().dock;
        clamped_outline(row, self.screen_width(window), self.body_height, look, z, dpr)
    }

    /// Horizontal overflow of `row` beyond `full`'s body width in window logical px (`0.0` when it fits).
    pub(super) fn max_scroll(&self, row: &Row, full: &Outline, z: f32) -> f32 {
        max_scroll_for(row, full, z)
    }

    /// Keeps `scroll_x` (live value and target) within `0.0..=max_scroll`, snapping to `0.0` when
    /// the dock fits without scrolling.
    pub(super) fn clamp_scroll(&mut self, max_scroll: f32, now: Instant) {
        let before = self.scroll_x.at(now);
        clamp_scroll_value(&mut self.scroll_x, max_scroll, now);
        // The row lost its overflow: the parts slide from where they were seen.
        let moved = self.scroll_x.at(now) - before;
        if moved.abs() > 0.5 {
            self.strip.shift(moved, now);
        }
    }

    fn notch_outline(&self, window: &Window, cx: &App) -> Outline {
        let z = self.zoom(cx);
        let width = MICRO.width as f32 * z;
        let left = layout::centred_left(self.screen_width(window), width, window.scale_factor());
        let detached = self.theme(cx).tokens().dock.top_corner > 0.0;
        let corner = MICRO.corner as f32 * z;
        Outline {
            left,
            width,
            height: MICRO.height as f32 * z,
            shoulder: if detached { 0.0 } else { MICRO.shoulder as f32 * z },
            corner,
            top: 0.0,
            top_corner: if detached { corner } else { 0.0 },
        }
    }

    // ---- Notch ----------------------------------------------------------------------------------

    fn paint_notch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.row(cx);
        let z = f64::from(self.zoom(cx));
        // The band (hot zone) is as wide as the dock it reveals; page px like the Tauri dock.
        let band = f64::from(self.full_outline(&row, window, cx).width) / z;
        let style = Store::of(cx).config.dock.hidden_style;
        let c = &self.theme(cx).tokens().colors;
        let mut colors = [bytes(c.surface_notch), bytes(c.shadow_notch), bytes(c.notch_hairline)];
        if let Some([r, g, b]) =
            Store::of(cx).config.dock.hidden_color.as_deref().and_then(zuno_core::personalize::parse_rgb)
        {
            colors[0] = [r, g, b, 255];
            colors[2] = [r, g, b, 255];
        }
        colors[0][3] = colors[0][3].max(220);
        colors[2][3] = colors[2][3].max(220);
        let flat: [u8; 12] = std::array::from_fn(|i| colors[i / 4][i % 4]);
        let key = (band.to_bits(), self.monitor.scale.to_bits(), style, flat);
        if self.notch_key == Some(key) {
            return;
        }
        self.notch_key = Some(key);
        let scale = self.monitor.scale;
        let bmp = match style {
            HiddenStyle::MicroNotch => {
                let shadow = geometry::Shadow { offset_y: 1.0, blur: 3.0, color: colors[1] };
                geometry::micro_notch_bitmap(scale, band, colors[0], &shadow)
            }
            HiddenStyle::Hairline => geometry::hairline_bitmap(scale, band, colors[2]),
            HiddenStyle::Orb => geometry::bubble_bitmap(scale, band, colors[2]),
            HiddenStyle::Beacon => geometry::marker_bitmap(scale, band, colors[2], 58.0, 8.0, 2.0),
            HiddenStyle::Invisible => geometry::edge_band_bitmap(scale, band),
        };
        let idle = geometry::faded(&bmp, IDLE_OPACITY);
        self.notch_bitmaps = Some((bmp, idle));
        self.present_notch();
    }

    /// Puts the full or the idle notch bitmap on screen. The idle fade is a repaint, not a window
    /// alpha: a window alpha would drop the invisible edge band to alpha 0 and make it
    /// click-through.
    fn present_notch(&self) {
        let Some((full, idle)) = &self.notch_bitmaps else { return };
        let bmp = if self.notch_idle { idle } else { full };
        let entering = self.notch_enter.map(|(start, duration)| {
            let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
            geometry::faded(bmp, 0.3 + 0.7 * (1.0 - (1.0 - progress).powi(3)))
        });
        let bmp = entering.as_ref().unwrap_or(bmp);
        let m = self.monitor.rect;
        let x = m.left + (m.width() - bmp.width) / 2;
        if let Err(e) = self.notch.window().update(x, m.top, bmp, 255) {
            eprintln!("dock notch paint failed: {e:?}");
        }
    }

    fn show_notch(&mut self, cx: &mut Context<Self>) {
        if self.suppressed {
            return;
        }
        self.parked_cursor = platform::cursor_pos();
        if std::mem::replace(&mut self.notch_idle, false) {
            self.present_notch();
        }
        let motion = &self.theme(cx).tokens().motion;
        let duration = motion.duration_faster();
        self.notch_enter = if motion.enabled && !duration.is_zero() { Some((Instant::now(), duration)) } else { None };
        self.present_notch();
        self.notch.window().show(None);
        if self.notch_enter.is_some() {
            self.notch.set_timer(TIMER_NOTCH_ENTER, 16);
        }
        self.notch.set_timer(TIMER_IDLE_FADE, IDLE_FADE_MS);
    }

    fn hide_notch(&mut self) {
        self.notch.kill_timer(TIMER_IDLE_FADE);
        self.notch.kill_timer(TIMER_NOTCH_ENTER);
        self.notch_enter = None;
        self.notch.kill_timer(TIMER_DWELL);
        self.dwelling = false;
        self.notch.window().hide();
    }

    /// A topmost window activated later stacks above the notch and would swallow the hover.
    fn raise_notch(&mut self) {
        if self.mode == Mode::Hidden && !self.leaving && !self.suppressed {
            // The z-order change sends a synthetic move to a still cursor.
            self.parked_cursor = platform::cursor_pos();
            self.notch.window().raise();
        }
    }

    // ---- Region and shadow ----------------------------------------------------------------------

    /// Window size, hit-test region and shadow for what is drawn now; called after every render.
    /// `extra` is what is drawn outside the dock now and `reach` where it is heading (canvas px);
    /// `settled` says nothing moves.
    fn sync_natives(
        &mut self,
        full: &Outline,
        extra: Option<Bounds<Pixels>>,
        reach: Option<Bounds<Pixels>>,
        settled: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let visible = self.mode == Mode::Expanded || self.leaving;
        let z = f64::from(self.zoom(cx));
        let screen_w = self.screen_width(window);
        // The show's spring passes the full width: the region holds the widest it gets, capped to the monitor.
        let width = self
            .union_width
            .map_or(full.width, |w| w.max(full.width))
            .max(self.morph.widest(Instant::now()))
            .min(screen_w);
        let left = layout::centred_left(screen_w, width, window.scale_factor()).clamp(0.0, (screen_w - width).max(0.0));
        self.fit_window(left, width, full.bottom(), reach, visible, settled, window, cx);
        // Regions are in window px.
        let offset = self.offset;
        let region = if visible {
            let spec = NotchSpec {
                width: f64::from(width),
                height: f64::from(full.height),
                shoulder: f64::from(full.shoulder),
                corner: f64::from(full.corner),
                top_gap: f64::from(full.top),
                top_corner: f64::from(full.top_corner),
            };
            let mut shapes = vec![Shape::Notch { spec, x: left - offset, margin: REGION_MARGIN }];
            if let Some(b) = extra {
                shapes.push(Shape::Rect {
                    x: f32::from(b.origin.x) - offset,
                    y: f32::from(b.origin.y),
                    width: f32::from(b.size.width),
                    height: f32::from(b.size.height),
                });
            }
            Region::new(shapes)
        } else {
            Region::default()
        };
        if self.region.as_ref() != Some(&region) {
            self.surface.set_region(region.clone());
            self.region = Some(region);
        }
        // Page px, like the Tauri dock's shape reports, for pointer checks and the shadow.
        let page = |v: f32| f64::from(v) / z;
        let spec = NotchSpec {
            width: page(width),
            height: page(full.height),
            shoulder: page(full.shoulder),
            corner: page(full.corner),
            top_gap: page(full.top),
            top_corner: page(full.top_corner),
        };
        let scale = self.monitor.scale;
        let extra_rect = extra.map(|b| Rect {
            left: phys(page(f32::from(b.origin.x)), scale),
            top: phys(page(f32::from(b.origin.y)), scale),
            right: phys(page(f32::from(b.origin.x + b.size.width)), scale),
            bottom: phys(page(f32::from(b.origin.y + b.size.height)), scale),
        });
        self.applied = visible.then_some((page(left), spec, extra_rect));
        let shadow = self.mode == Mode::Expanded && !self.leaving && self.settled && self.union_width.is_none();
        match (shadow, self.shadow_shown) {
            (true, shown) if shown != Some((page(left), spec, self.behind.composed())) => {
                self.show_shadow(page(left), &spec, cx);
            }
            (false, Some(_)) => {
                self.shadow_shown = None;
                if self.animations(cx) { self.fade_out_shadow() } else { self.hide_shadow() }
            }
            _ => {}
        }
    }

    /// Sizes the window to what the dock draws: the dock with room on both sides for the tooltips
    /// and previews under its wells, from the top of the monitor down to the dock's tooltips or the
    /// lowest overlay. Nothing else of the monitor is covered, so window captures hold just the
    /// dock and DWM composes no more than that. Growing happens at once, so an overlay heading
    /// somewhere is never cut; getting shorter waits until nothing moves, and narrowing (which
    /// moves the window's left edge, and so everything drawn in it) until the dock is hidden: a
    /// moved window shows its last frame at the new place until the next one is presented.
    #[allow(clippy::too_many_arguments)]
    fn fit_window(
        &mut self,
        left: f32,
        width: f32,
        bottom: f32,
        reach: Option<Bounds<Pixels>>,
        visible: bool,
        settled: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (z, dpr) = (self.zoom(cx), window.scale_factor());
        let (mut x0, mut x1) = (left - SIDE_ROOM * z, left + width + SIDE_ROOM * z);
        let mut y1 = bottom + TIP_ROOM * z;
        if let Some(r) = reach {
            x0 = x0.min(f32::from(r.left()));
            x1 = x1.max(f32::from(r.right()));
            y1 = y1.max(f32::from(r.bottom()));
        }
        let m = self.monitor.rect;
        let device = |v: f32| (v * dpr).round() as i32;
        let mut want = Rect {
            left: m.left + device(x0).clamp(0, m.width()),
            top: m.top,
            right: m.left + device(x1).clamp(0, m.width()),
            bottom: m.top + device(y1).clamp(1, m.height()),
        };
        if let Some(band) = self.band {
            if visible {
                want.left = want.left.min(band.left);
                want.right = want.right.max(band.right);
            }
            if !settled {
                want.bottom = want.bottom.max(band.bottom);
            }
        }
        if want.width() <= 0 || self.band == Some(want) {
            return;
        }
        self.band = Some(want);
        // Outside this update, or GPUI misses the new size and keeps clipping at the old one
        // (see `Surface::place_exact`).
        let surface = self.surface.clone();
        cx.spawn(async move |_, _| surface.place_exact(want.left, want.top, want.width(), want.height())).detach();
    }

    fn show_shadow(&mut self, left: f64, spec: &NotchSpec, cx: &App) {
        let scale = self.monitor.scale;
        let hollow = self.behind.composed();
        let key = [
            u64::from(hollow),
            spec.width.to_bits(),
            spec.height.to_bits(),
            spec.shoulder.to_bits(),
            spec.corner.to_bits(),
            spec.top_gap.to_bits(),
            spec.top_corner.to_bits(),
            scale.to_bits(),
        ];
        if self.shadow_cache.as_ref().is_none_or(|(k, _)| *k != key) {
            let look = &self.theme(cx).tokens().dock.body_shadow;
            let shadow =
                geometry::Shadow { offset_y: f64::from(look.y), blur: f64::from(look.blur), color: bytes(look.color) };
            self.shadow_cache = Some((key, geometry::shadow_bitmap(spec, scale, &shadow, hollow)));
        }
        let Some((_, bmp)) = &self.shadow_cache else { return };
        self.shadow_target = 255;
        let fade = self.animations(cx) && self.shadow_alpha < 255;
        let alpha = if fade { self.shadow_alpha } else { 255 };
        let m = self.monitor.rect;
        if let Err(e) = self.shadow.update(m.left + phys(left, scale) + bmp.left, m.top + bmp.top, bmp, alpha) {
            eprintln!("dock shadow paint failed: {e:?}");
            return;
        }
        self.shadow.show(Some(self.hwnd));
        self.shadow_alpha = alpha;
        self.shadow_shown = Some((left, *spec, hollow));
        if fade {
            self.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
        }
    }

    fn fade_out_shadow(&mut self) {
        if self.shadow_alpha == 0 {
            self.hide_shadow();
            return;
        }
        self.shadow_target = 0;
        self.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
    }

    fn hide_shadow(&mut self) {
        self.notch.kill_timer(TIMER_SHADOW_FADE);
        self.shadow.hide();
        self.shadow_alpha = 0;
        self.shadow_target = 0;
        self.shadow_shown = None;
    }

    fn step_shadow_fade(&mut self) {
        let step = 255 / SHADOW_FADE_STEPS + 1;
        if self.shadow_target > 0 {
            self.shadow_alpha = self.shadow_alpha.saturating_add(step);
            self.shadow.set_alpha(self.shadow_alpha);
            if self.shadow_alpha < 255 {
                self.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
            }
        } else {
            self.shadow_alpha = self.shadow_alpha.saturating_sub(step);
            if self.shadow_alpha == 0 {
                self.shadow.hide();
            } else {
                self.shadow.set_alpha(self.shadow_alpha);
                self.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
            }
        }
    }

    /// The pointer is on the shape the dock shows now (with a little slack). Geometry, not
    /// `WindowFromPoint`: another topmost window or a region update in flight must not make a
    /// pointer that sits on the dock count as gone.
    fn pointer_over_dock(&self) -> bool {
        let (Some((x, y)), Some((left, spec, extra))) = (platform::cursor_pos(), self.applied) else {
            return false;
        };
        let (m, scale) = (self.monitor.rect, self.monitor.scale);
        let slack = phys(POINTER_SLACK, scale);
        let l = m.left + phys(left, scale) - slack;
        let r = m.left + phys(left + spec.width, scale) + slack;
        let bottom = m.top + phys(spec.top_gap + spec.height, scale) + slack;
        let on_shape = x >= l && x < r && y >= m.top && y < bottom;
        let on_extra = extra.is_some_and(|e| {
            x >= m.left + e.left && x < m.left + e.right && y >= m.top + e.top && y < m.top + e.bottom
        });
        on_shape || on_extra
    }

    fn pointer_over_notch(&self) -> bool {
        let (Some((x, y)), Some(r)) = (platform::cursor_pos(), platform::window_rect(self.notch.window().raw())) else {
            return false;
        };
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    // ---- View model -----------------------------------------------------------------------------

    /// Rebuilds what the dock shows; only while it is visible unless `force`.
    fn rebuild_view(&mut self, force: bool, cx: &mut Context<Self>) {
        if !force && self.mode == Mode::Hidden && !self.leaving {
            return;
        }
        let animations = self.animations(cx);
        let store = Store::of(cx);
        let pinned_name = t(cx, "section.pinned");
        let windows = self.tracker.windows();
        let lookup = Lookup::new(&store.apps);
        let windir = placement::windows_dir();
        let remembered = Default::default();
        let open_in =
            |set: &zuno_core::config::Set| placement::open_items(set, &lookup, &windir, &remembered, &windows);
        let active_open = model::active_set(&store.config).map_or(0, |set| open_in(set).iter().flatten().count());
        let running = model::running_set(&store.config, open_in);
        let media_in_dock = store.config.widget_in_dock(WidgetKind::Media);
        // Added in dock but silent: an idle well, unless it hides then.
        let idle = (media_in_dock
            && crate::widgets::kinds::media::added(&store.config).is_some_and(|s| !s.hide_when_idle))
        .then(MediaInfo::default);
        let media = media_in_dock.then(|| self.media.as_ref().or(idle.as_ref())).flatten();
        #[cfg_attr(not(feature = "focus"), allow(unused_mut))]
        let mut view = model::build(ViewInputs {
            config: &store.config,
            apps: &store.apps,
            pinned_name: &pinned_name,
            tracker: &self.tracker,
            foreground: winevents::foreground(),
            media,
            animations,
            active_open,
            running,
            today: widgets::today(),
            rates: crate::widgets::exchange::rates(cx),
        });
        #[cfg(feature = "focus")]
        {
            view.focus = crate::widgets::kinds::focus::dock_well(cx);
        }
        if view != self.view {
            let old = std::mem::replace(&mut self.view, view);
            self.part_with(old);
            cx.notify();
        }
    }

    /// Keeps what `old` showed for the wells that fade out now.
    fn part_with(&mut self, old: DockView) {
        let last = &mut self.parting;
        last.running_set = old.running_set.or(last.running_set.take());
        last.focus = old.focus.or(last.focus.take());
        last.media = old.media.or(last.media.take());
        last.games = old.games.or(last.games.take());
        last.subscriptions = old.subscriptions.or(last.subscriptions.take());
        last.actions = old.actions.or(last.actions.take());
    }

    /// The row's motion starts over: the next frame shows everything where it belongs.
    fn rest_row(&mut self) {
        self.strip.clear();
        self.slots.clear();
        self.touch.clear();
    }

    fn schedule_rescan(&self) {
        if self.mode != Mode::Hidden {
            self.notch.set_timer(TIMER_RESCAN, RESCAN_DELAY_MS);
        }
    }

    /// The Focus timer moved. The window grows while its well is there, for the preview.
    #[cfg(feature = "focus")]
    pub fn focus_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let well = crate::widgets::kinds::focus::dock_well(cx);
        let resize = well.is_some() != self.view.focus.is_some();
        let changed = well != self.view.focus;
        if let Some(old) = std::mem::replace(&mut self.view.focus, well) {
            self.parting.focus = Some(old);
        }
        if resize {
            if self.view.focus.is_none() {
                self.focus_preview = None;
            }
            self.layout(window, cx);
        } else if (changed || self.focus_preview.is_some()) && (self.mode != Mode::Hidden || self.leaving) {
            cx.notify();
        }
    }

    pub fn set_media(&mut self, info: Option<MediaInfo>, window: &mut Window, cx: &mut Context<Self>) {
        if self.media == info {
            return;
        }
        if info.is_none() {
            self.close_preview();
            self.music.art.clear(window);
        }
        self.media = info;
        self.rebuild_view(false, cx);
        if self.preview_open() {
            cx.notify();
        }
    }

    // ---- Reveal / collapse ----------------------------------------------------------------------

    pub fn toggle_from_hotkey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_frame_mark = Some(Instant::now());
        if self.mode == Mode::Hidden {
            self.reveal(true, window, cx);
        } else {
            self.collapse(true, window, cx);
        }
    }

    pub fn reveal_sticky(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal(true, window, cx);
    }

    /// Grows the notch into the dock. `sticky` (hotkey) reveals do not auto-hide until the
    /// pointer has been inside once.
    fn reveal(&mut self, sticky: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.suppressed && !sticky {
            return;
        }
        let was = self.mode;
        if was == Mode::Expanded && !self.leaving {
            return;
        }
        self.mode = Mode::Expanded;
        self.sticky = sticky || (self.sticky && was != Mode::Hidden);
        self.notch.kill_timer(TIMER_EXIT);
        let was_leaving = std::mem::replace(&mut self.leaving, false);
        if !was_leaving {
            self.hide_notch();
            winevents::watch_windows(Watcher::Dock, true);
            self.tracker.rescan();
            self.rebuild_view(true, cx);
        }
        self.sync_open_apps(cx);
        // Also re-asserts the z-order over other topmost windows.
        self.surface.show(window);
        let now = Instant::now();
        self.well_drag = None;
        self.scroll_x.set(0.0);
        self.last_scroll_x = 0.0;
        self.union_width = None;
        self.settled = false;
        self.gate = Gate::Closed;
        if !was_leaving {
            self.rest_row();
        }
        if was_leaving {
            // On screen already: it heads back out from where it is.
            self.start_show(window, cx);
        } else {
            // Clear, as the capsule, until a first frame of it is on screen: the first frames after a
            // start or a reveal can take a while, and the stretch must not run unseen meanwhile.
            let row = self.row(cx);
            let full = self.full_outline(&row, window, cx);
            self.morph.settle_at(capsule(&full));
            self.surface_alpha.set(0.0);
            self.content.set(0.0);
            self.show = Some(false);
            self.notch.set_timer(TIMER_SHOW, SHOW_WAIT_MS);
        }
        self.notch.kill_timer(TIMER_DWELL);
        if !sticky {
            // Collapse again if the pointer never enters the dock.
            self.notch.set_timer(TIMER_LEAVE, LEAVE_DELAY_MS);
        }
        self.pending_frame_mark.get_or_insert(now);
        self.watch_live(cx);
        cx.notify();
    }

    /// A capsule at the centre stretches out to the dock's width on a spring; the content fades in
    /// during the stretch, clipped by it.
    fn start_show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show = None;
        self.notch.kill_timer(TIMER_SHOW);
        if self.mode != Mode::Expanded {
            return;
        }
        let row = self.row(cx);
        let full = self.full_outline(&row, window, cx);
        let m = &self.theme(cx).tokens().motion;
        let now = Instant::now();
        let stretch = show_length(m);
        let spring = motion::Curve::new(Duration::ZERO, stretch, m.spring(tokens::show::SPRING));
        self.morph.start(capsule(&full), full, spring, now);
        self.content.go(1.0, motion::Curve::new(show_content_delay(m), m.duration_fast(), m.enter), now);
        let fade_in = m.duration_normal().mul_f32(tokens::show::FADE_IN_BEATS);
        self.surface_alpha.go(1.0, motion::Curve::new(Duration::ZERO, fade_in, m.enter), now);
        self.notch.set_timer(TIMER_SETTLE, ms(stretch) + 20);
        cx.notify();
    }

    /// A waiting show on a render: the first draws the clear capsule; on the next one that frame is
    /// on screen and the clock starts (or after `SHOW_WAIT_MS`, whatever the window does).
    pub(super) fn arm_show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.show {
            Some(false) => {
                self.show = Some(true);
                window.request_animation_frame();
            }
            Some(true) => self.start_show(window, cx),
            None => {}
        }
    }

    /// The quick reverse of the show, without bounce: the content fades out first while the body
    /// shrinks back into the capsule at the centre and fades; the native notch comes back then.
    fn collapse(&mut self, animate: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Hidden {
            return;
        }
        self.mode = Mode::Hidden;
        self.sticky = false;
        self.notch.kill_timer(TIMER_LEAVE);
        self.notch.kill_timer(TIMER_DWELL);
        self.notch.kill_timer(TIMER_SETTLE);
        let animate = animate && self.animations(cx);
        self.gate = Gate::Closed;
        self.well_menu = None;
        self.well_drag = None;
        self.close_card(cx);
        self.close_all_previews(cx);
        self.sync_open_apps(cx);
        #[cfg(feature = "game-reminders")]
        self.games.reset_transition();
        self.reset_hover(cx);
        self.pressed = None;
        let m = self.theme(cx).tokens().motion.clone();
        let now = Instant::now();
        let hide = m.duration_fast().mul_f32(tokens::show::HIDE_BEATS);
        let target = capsule(&self.morph.target());
        self.morph.retarget(target, motion::Curve::new(Duration::ZERO, hide, m.standard), now);
        let content = hide.mul_f32(tokens::show::HIDE_CONTENT);
        self.content.go(0.0, motion::Curve::new(Duration::ZERO, content, m.exit), now);
        let fade = hide.mul_f32(tokens::show::HIDE_FADE_FROM);
        self.surface_alpha.go(0.0, motion::Curve::new(fade, hide.saturating_sub(fade), m.standard), now);
        self.leaving = animate;
        if animate {
            // An open preview closes meanwhile and runs to its end.
            let preview = m.duration_fast().mul_f32(tokens::preview::CLOSE_BEATS);
            self.notch.set_timer(TIMER_EXIT, ms(hide.max(preview)) + 20);
            cx.notify();
        } else {
            self.finish_collapse(window, cx);
        }
    }

    fn finish_collapse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Hidden {
            return;
        }
        self.leaving = false;
        // Here too: a hidden window may not draw again.
        self.behind.hide();
        self.show = None;
        self.notch.kill_timer(TIMER_SHOW);
        self.notch.kill_timer(TIMER_EXIT);
        self.surface_alpha.set(0.0);
        self.content.set(0.0);
        self.morph.settle_at(self.notch_outline(window, cx));
        self.hide_shadow();
        self.rest_row();
        self.well_drag = None;
        self.scroll_x.set(0.0);
        self.last_scroll_x = 0.0;
        self.union_width = None;
        self.tip = TipState::default();
        #[cfg(feature = "game-reminders")]
        self.games.reset_transition();
        winevents::watch_windows(Watcher::Dock, false);
        self.watch_live(cx);
        self.show_notch(cx);
        cx.notify();
    }

    /// The pointer entered or left the dock window's region.
    pub(super) fn pointer(&mut self, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if inside {
            self.notch.kill_timer(TIMER_LEAVE);
            // A hotkey reveal auto-hides like a hover reveal once the pointer has been inside.
            self.sticky = false;
            if self.leaving {
                // Came back during the exit animation.
                self.reveal(false, window, cx);
            }
        } else {
            if self.well_drag.is_some() {
                return;
            }
            self.pointer_on = None;
            self.cancel_preview_intent();
            self.actions_leave(cx);
            self.reset_hover(cx);
            if self.mode != Mode::Hidden {
                self.notch.set_timer(TIMER_LEAVE, LEAVE_DELAY_MS);
            }
        }
    }

    // ---- Events ---------------------------------------------------------------------------------

    pub fn on_notch(&mut self, event: NotchEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            NotchEvent::Hover => {
                if !self.edge_reveal(cx) {
                    return;
                }
                if self.parked_cursor.is_some() && self.parked_cursor == platform::cursor_pos() {
                    return;
                }
                self.parked_cursor = None;
                // Armed once per visit: further moves on the notch do not restart the dwell.
                if self.mode == Mode::Hidden && !std::mem::replace(&mut self.dwelling, true) {
                    self.notch.set_timer(TIMER_DWELL, DWELL_MS);
                }
            }
            NotchEvent::Click => {
                if self.mode != Mode::Expanded {
                    self.reveal(false, window, cx);
                }
            }
            NotchEvent::Timer(TIMER_DWELL) => {
                self.dwelling = false;
                if self.mode == Mode::Hidden && self.pointer_over_notch() {
                    self.pending_frame_mark = Some(Instant::now());
                    self.reveal(false, window, cx);
                }
            }
            NotchEvent::Timer(TIMER_LEAVE) => {
                if self.auto_hide(cx) && !self.pointer_over_dock() && !self.sticky && self.well_drag.is_none() {
                    self.collapse(true, window, cx);
                }
            }
            NotchEvent::Timer(TIMER_IDLE_FADE) => {
                self.notch_idle = true;
                self.present_notch();
            }
            NotchEvent::Timer(TIMER_NOTCH_ENTER) => {
                if !self.theme(cx).tokens().motion.enabled
                    || self.notch_enter.is_some_and(|(start, duration)| start.elapsed() >= duration)
                {
                    self.notch_enter = None;
                    self.notch.kill_timer(TIMER_NOTCH_ENTER);
                }
                self.present_notch();
            }
            NotchEvent::Timer(TIMER_SHADOW_FADE) => self.step_shadow_fade(),
            NotchEvent::Timer(TIMER_EXIT) => self.finish_collapse(window, cx),
            NotchEvent::Timer(TIMER_SHOW) => {
                if self.show.is_some() {
                    self.start_show(window, cx);
                }
            }
            NotchEvent::Timer(TIMER_RESCAN) => {
                self.tracker.rescan();
                self.rebuild_view(false, cx);
            }
            NotchEvent::Timer(TIMER_SETTLE) => {
                if self.mode == Mode::Expanded {
                    self.settled = true;
                    cx.notify();
                }
            }
            NotchEvent::Timer(TIMER_SWITCH) => {
                self.union_width = None;
                if self.mode == Mode::Expanded {
                    self.settled = true;
                }
                cx.notify();
            }
            #[cfg(feature = "game-reminders")]
            NotchEvent::Timer(games::TIMER_GAMES) => self.games_timer(window, cx),
            #[cfg(feature = "agents")]
            NotchEvent::Timer(agents::TIMER_AGENTS) => self.agents_timer(window, cx),
            NotchEvent::Timer(subs::TIMER_SUBS) => self.subs_timer(window, cx),
            NotchEvent::Timer(github::TIMER_GITHUB) => self.github_timer(window, cx),
            NotchEvent::Timer(TIMER_DISCORD) => self.hold_timer(TIMER_DISCORD, window, cx),
            NotchEvent::Timer(TIMER_USAGE) => self.hold_timer(TIMER_USAGE, window, cx),
            // Launched apps that never showed a window stop waiting.
            NotchEvent::Timer(TIMER_OPENING) => cx.notify(),
            NotchEvent::Timer(TIMER_TIP) => self.tip_delay_elapsed(cx),
            NotchEvent::Timer(TIMER_GRACE) => {
                self.hovered = None;
                self.hide_tooltip(cx);
            }
            NotchEvent::Timer(TIMER_CARD) => self.card_delay_elapsed(window, cx),
            NotchEvent::Timer(TIMER_PREVIEW_INTENT) => self.preview_intent_elapsed(cx),
            NotchEvent::Timer(zuno_actions::TIMER_PREVIEW) => self.actions_timer(cx),
            NotchEvent::Timer(card::TIMER_PREVIEWS) => self.show_previews(window),
            NotchEvent::Timer(open_apps::TIMER_PREVIEW) => self.apps_timer(cx),
            NotchEvent::Timer(_) => {}
            NotchEvent::DisplayChanged => self.layout(window, cx),
            // Theme-wide: handled by the app, which then calls `theme_changed`.
            NotchEvent::AnimationSettingChanged | NotchEvent::ColorModeChanged => {}
        }
    }

    pub fn on_win_event(&mut self, event: WinEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            WinEvent::Foreground(hwnd) => {
                self.check_fullscreen(hwnd, window, cx);
                self.raise_notch();
                let ours = hwnd == self.hwnd;
                if !ours && self.sticky && self.mode != Mode::Hidden && self.auto_hide(cx) {
                    self.collapse(true, window, cx);
                }
                // The active indicator follows the foreground window.
                self.schedule_rescan();
            }
            WinEvent::ForegroundMoved(hwnd) => self.check_fullscreen(hwnd, window, cx),
            WinEvent::ForegroundGone => self.check_fullscreen(winevents::foreground(), window, cx),
            WinEvent::WindowsChanged => self.schedule_rescan(),
        }
    }

    fn check_fullscreen(&mut self, hwnd: isize, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = Store::of(cx).config.dock.hide_on_fullscreen;
        let fullscreen = enabled && winevents::covers_monitor(hwnd, self.monitor.rect);
        if self.suppressed == fullscreen {
            return;
        }
        self.suppressed = fullscreen;
        if fullscreen {
            self.collapse(false, window, cx);
            self.hide_notch();
            // Nothing of Zuno stays over a fullscreen app, not even the empty dock window.
            self.surface.hide();
            #[cfg(feature = "agents")]
            {
                self.agent_alert = None;
            }
        } else if self.mode == Mode::Hidden {
            self.surface.show(window);
            if self.auto_hide(cx) {
                self.show_notch(cx);
            } else {
                self.reveal(true, window, cx);
            }
            #[cfg(feature = "agents")]
            self.agent_alert(window, cx);
        }
    }

    /// Config, catalog or user themes changed on disk.
    pub fn store_changed(&mut self, changes: Changes, window: &mut Window, cx: &mut Context<Self>) {
        // The view first: the window's height follows what it shows (a Focus well that went away
        // must not leave the window tall).
        if changes.config || changes.catalog {
            self.images.clear_icons();
            self.rebuild_view(false, cx);
        }
        if changes.config {
            self.apply_settings(window, cx);
            self.watch_live(cx);
        }
        if changes.config || changes.catalog {
            self.paint_notch(window, cx);
            self.sync_open_apps(cx);
        }
    }

    /// Feeds read while a surface shows their widget.
    fn watch_live(&self, cx: &mut Context<Self>) {
        for kind in WidgetKind::ALL.into_iter().filter(|k| *k != WidgetKind::OpenApps) {
            let placed = match kind {
                #[cfg(feature = "agent-usage")]
                WidgetKind::AgentUsage => crate::widgets::kinds::agent_usage::dock::shows(cx).is_some(),
                #[cfg(feature = "agents")]
                WidgetKind::Agents => crate::widgets::kinds::agents::dock::enabled(cx),
                _ => Store::of(cx).config.widget_in_dock(kind),
            };
            live::set_shown(kind, live::Place::Dock, placed && self.mode != Mode::Hidden, cx);
        }
    }

    /// Dock options changed: repaint the hidden state, re-check fullscreen and follow auto-hide.
    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preview_mode = self.preview_mode(cx);
        if self.last_preview_mode != preview_mode {
            self.last_preview_mode = preview_mode;
            self.cancel_preview_intent();
            if preview_mode == PreviewMode::Click {
                for kind in [
                    flyout::Kind::OpenApps,
                    flyout::Kind::Focus,
                    flyout::Kind::Media,
                    flyout::Kind::Discord,
                    flyout::Kind::Usage,
                    flyout::Kind::Actions,
                    flyout::Kind::Games,
                    flyout::Kind::Agents,
                    flyout::Kind::Subs,
                    flyout::Kind::Github,
                ] {
                    self.cancel_leave_grace(kind);
                }
            }
        }
        self.layout(window, cx);
        self.check_fullscreen(winevents::foreground(), window, cx);
        if self.suppressed {
            return;
        }
        if !self.auto_hide(cx) && self.mode == Mode::Hidden {
            self.reveal(true, window, cx);
        } else if self.auto_hide(cx)
            && self.mode != Mode::Hidden
            && !self.pointer_over_dock()
            && self.well_drag.is_none()
            && !self.strip.running(Instant::now())
        {
            self.collapse(true, window, cx);
        }
    }

    /// The dock theme changed (theme, personalization, Windows mode or animation setting).
    pub fn theme_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.images.clear();
        self.hide_shadow();
        self.layout_key = None;
        self.layout(window, cx);
        self.rebuild_view(true, cx);
    }

    #[cfg(debug_assertions)]
    pub fn locale_changed(&mut self, cx: &mut Context<Self>) {
        self.rebuild_view(true, cx);
    }

    // ---- Actions --------------------------------------------------------------------------------

    /// Shows the set at `index`, which comes in from the side its dot is on.
    fn switch_to(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let direction = switch_direction(self.view.active, index, self.view.sections.len());
        self.roll_to(index, direction, window, cx);
    }

    /// Shows the set at `index`; `direction` is 1 when it comes in from below, -1 from above.
    fn roll_to(&mut self, index: usize, direction: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.view.sections.get(index) else { return };
        if index == self.view.active {
            return;
        }
        self.slots.direction = direction;
        let id = target.id.clone();
        self.well_drag = None;
        self.cancel_preview_intent();
        self.close_card(cx);
        let old_row = self.row(cx);
        let old_full = self.full_outline(&old_row, window, cx);
        cx.update_global(|store: &mut Store, _| store.edit(|c| c.dock.active_section = Some(id)));
        zuno_actions::section_changed(cx);
        self.tracker.rescan();
        self.rebuild_view(true, cx);
        let row = self.row(cx);
        let full = self.full_outline(&row, window, cx);
        let m = self.theme(cx).tokens().motion.clone();
        let now = Instant::now();
        self.strip.shift(-self.scroll_x.at(now), now);
        self.scroll_x.set(0.0);
        self.last_scroll_x = 0.0;
        self.morph.retarget(full, motion::Curve::new(Duration::ZERO, m.duration_fast(), m.enter), now);
        let fast = m.duration_fast();
        if fast.is_zero() {
            return;
        }
        self.union_width = Some(old_full.width.max(full.width));
        self.settled = false;
        self.notch.set_timer(TIMER_SWITCH, ms(fast) + 20);
        cx.notify();
    }

    /// The next (`1`) or previous (`-1`) set, wrapping around; also while the dock is hidden.
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    pub fn step_section(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.rebuild_view(true, cx);
        let count = self.view.sections.len() as isize;
        if count < 2 {
            return;
        }
        let next = (self.view.active as isize + delta).rem_euclid(count) as usize;
        if self.mode == Mode::Expanded {
            self.roll_to(next, if delta < 0 { -1.0 } else { 1.0 }, window, cx);
            return;
        }
        let id = self.view.sections[next].id.clone();
        cx.update_global(|store: &mut Store, _| store.edit(|c| c.dock.active_section = Some(id)));
        zuno_actions::section_changed(cx);
        self.rebuild_view(true, cx);
        self.paint_notch(window, cx);
    }

    /// Back into the notch until the pointer or the shortcut calls it again.
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    pub fn hide_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The pointer may still be where the dock was: do not reveal under it.
        self.parked_cursor = platform::cursor_pos();
        self.collapse(true, window, cx);
    }

    /// One section per wheel notch, one per touchpad or touch pan (inertia included). Wheel down
    /// goes to the next section, as in a list.
    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let step = self.wheel.feed(e.delta, e.touch_phase, true, Instant::now());
        if step == 0 {
            return;
        }
        let last = self.view.sections.len().saturating_sub(1);
        let next = if step > 0 { (self.view.active + 1).min(last) } else { self.view.active.saturating_sub(1) };
        self.switch_to(next, window, cx);
    }

    /// Routes scroll input: when the dock fits on screen, preserves existing volume + section-switch
    /// behaviour; when overflowing, horizontal input always scrolls the strip and vertical input
    /// switches sections over the pinned left cluster, adjusts volume over the visible Music well,
    /// and scrolls the strip horizontally everywhere else.
    pub(super) fn handle_scroll(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.gate != Gate::Open || self.well_drag_active() {
            return;
        }
        let z = self.zoom(cx);
        let row = self.row(cx);
        let full = self.full_outline(&row, window, cx);
        let max_scroll = self.max_scroll(&row, &full, z);
        if max_scroll <= 0.5 {
            if self.media_wheel(e, cx) {
                return;
            }
            if self.body.is_some_and(|b| b.contains(&self.on_screen(e.position))) {
                self.wheel(e, window, cx);
            }
            return;
        }
        let at = self.on_screen(e.position);
        if !self.body.is_some_and(|b| b.contains(&at)) {
            return;
        }
        let (px_x, px_y, direct) = match e.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y), true),
            ScrollDelta::Lines(l) => (l.x * SCROLL_PX_PER_LINE * z, l.y * SCROLL_PX_PER_LINE * z, false),
        };
        let viewport_l = full.left + full.shoulder + layout::PINNED_W * z;
        if px_x.abs() > px_y.abs() {
            self.scroll_dock_by(px_x, direct, max_scroll, cx);
        } else if f32::from(at.x) < viewport_l {
            self.wheel(e, window, cx);
        } else if !self.media_wheel(e, cx)
            && !(e.touch_phase == TouchPhase::Ended && px_x == 0.0 && px_y == 0.0)
            && px_y != 0.0
        {
            self.scroll_dock_by(px_y, direct, max_scroll, cx);
        }
    }

    fn scroll_dock_by(&mut self, delta: f32, direct: bool, max_scroll: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.clamp_scroll(max_scroll, now);
        let target = (self.scroll_x.target() - delta).clamp(0.0, max_scroll);
        let changed = if direct {
            let cur = self.scroll_x.at(now);
            let moved = (target - cur).abs() > 0.01 || self.scroll_x.running(now);
            self.scroll_x = motion::Value::fixed(target);
            moved
        } else {
            let moved = (target - self.scroll_x.target()).abs() > 0.01;
            if moved {
                let m = self.theme(cx).tokens().motion.clone();
                let curve = motion::Curve::new(Duration::ZERO, m.duration_faster(), m.enter);
                self.scroll_x.go(target, curve, now);
            }
            moved
        };
        if changed {
            self.close_well_menu(cx);
            self.dismiss_tooltip();
            cx.notify();
        }
    }

    /// Launches an item, or focuses its window when it is already running (minimizes it when it
    /// is already in front, like the taskbar).
    fn activate_item(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(id) = self.view.section().and_then(|s| s.items.get(index)).map(|i| i.id.clone()) else { return };
        let store = Store::of(cx);
        let Some(item) = store.find_item(&id) else { return };
        let identity = AppIdentity::of(&item, &Lookup::new(&store.apps));
        let recent = store.recent_path();
        self.tracker.rescan();
        match identity.and_then(|identity| self.tracker.window_of(&identity)) {
            Some(w) if desktop::is_window(w) => {
                if w == winevents::foreground() {
                    desktop::minimize(w);
                } else {
                    desktop::activate(w);
                }
            }
            _ => {
                self.show_opening(index, cx);
                // ShellExecute can block on slow shell extensions: keep the UI thread free.
                std::thread::spawn(move || match zuno_core::launch::launch(&item) {
                    Ok(()) => crate::state::record_recent(&recent, &item),
                    Err(e) => eprintln!("dock launch {} failed: {e}", item.name),
                });
            }
        }
    }

    /// The mark of the app at `index` breathes until its window shows (or the wait is over).
    /// Folders and scripts have no window of their own to wait for.
    fn show_opening(&mut self, index: usize, cx: &mut Context<Self>) {
        let item = self.view.section().and_then(|s| s.items.get(index));
        if item.is_none_or(|item| matches!(item.kind, "folder" | "script")) {
            return;
        }
        self.slots.launched(index, Instant::now());
        self.notch.set_timer(TIMER_OPENING, ms(tokens::icons::OPENING_MAX) + 20);
        cx.notify();
    }

    fn click(&mut self, control: Control, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Expanded || self.gate != Gate::Open {
            return;
        }
        let click_mode = self.preview_mode(cx) == PreviewMode::Click;
        if click_mode && let Some(kind) = toggle_kind_of(control) {
            self.toggle_preview(kind, cx);
            cx.notify();
            return;
        }
        match control {
            Control::Open | Control::Add => {
                self.close_all_previews(cx);
                self.hide_tooltip(cx);
                let request = if control == Control::Open { HubRequest::Toggle } else { HubRequest::Show };
                cx.global::<Inputs>().send(Input::Hub(request));
            }
            Control::Dot(i) => {
                if click_mode {
                    self.close_all_previews(cx);
                }
                self.switch_to(i, window, cx);
            }
            Control::Item(i) => {
                self.close_all_previews(cx);
                self.hide_tooltip(cx);
                self.activate_item(i, cx);
            }
            Control::Previous
            | Control::PlayPause
            | Control::Next
            | Control::Shuffle
            | Control::Repeat
            | Control::Track => self.media_click(control, cx),
            #[cfg(feature = "focus")]
            Control::FocusToggle => {
                crate::widgets::kinds::focus::command(crate::widgets::kinds::focus::Command::Toggle, cx)
            }
            #[cfg(feature = "focus")]
            Control::FocusStop => {
                self.close_focus_preview();
                self.hide_tooltip(cx);
                crate::widgets::kinds::focus::command(crate::widgets::kinds::focus::Command::Stop, cx)
            }
            #[cfg(not(feature = "focus"))]
            Control::FocusToggle | Control::FocusStop => {}
            #[cfg(feature = "discord")]
            Control::Discord => crate::widgets::kinds::discord::feed::open(cx),
            #[cfg(not(feature = "discord"))]
            Control::Discord => {}
            #[cfg(feature = "game-reminders")]
            Control::GamesDone => self.games_done(cx),
            #[cfg(not(feature = "game-reminders"))]
            Control::GamesDone => {}
            #[cfg(feature = "agents")]
            Control::AgentsAllow(_) | Control::AgentsDeny(_) => {
                self.hide_tooltip(cx);
                self.agents_click(control, cx);
            }
            #[cfg(not(feature = "agents"))]
            Control::AgentsAllow(_) | Control::AgentsDeny(_) => {}
            Control::Action(i) => self.actions_click(i, cx),
            Control::OpenAppsIcon(i) => {
                self.close_all_previews(cx);
                self.open_apps_click(i, cx);
            }
            Control::Github | Control::GithubRerun => self.github_click(control, cx),
            Control::Running => {
                if click_mode {
                    self.close_all_previews(cx);
                }
            }
            Control::Media
            | Control::Actions
            | Control::Renewal
            | Control::Usage
            | Control::OpenApps
            | Control::Focus
            | Control::Games
            | Control::Agents => {}
        }
        cx.notify();
    }
}

/// The side set `to` comes from when `from` is shown: 1 below, -1 above. More than three sets turn
/// like a wheel, so the first one follows the last.
fn switch_direction(from: usize, to: usize, count: usize) -> f32 {
    let next = match count {
        0..=3 => to > from,
        _ => (to + count - from) % count <= count / 2,
    };
    if next { 1.0 } else { -1.0 }
}

/// Preview kind whose well body toggles on left-click in [`PreviewMode::Click`].
/// Interactive sub-controls (`Previous`, `PlayPause`, `Next`, `Shuffle`, `Repeat`, `FocusToggle`,
/// `FocusStop`, `GamesDone`, `AgentsAllow`, `AgentsDeny`, `GithubRerun`, `Action(_)`) return `None`
/// so they always perform their own action.
fn toggle_kind_of(control: Control) -> Option<flyout::Kind> {
    Some(match control {
        Control::Renewal => flyout::Kind::Subs,
        Control::Usage => flyout::Kind::Usage,
        Control::OpenApps => flyout::Kind::OpenApps,
        Control::Focus => flyout::Kind::Focus,
        Control::Games => flyout::Kind::Games,
        Control::Agents => flyout::Kind::Agents,
        Control::Actions => flyout::Kind::Actions,
        Control::Discord => flyout::Kind::Discord,
        Control::Github => flyout::Kind::Github,
        Control::Media | Control::Track => flyout::Kind::Media,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoverAction {
    Ignore,
    KeepOpen,
    Delay(u32),
}

fn hover_preview_action(
    mode: PreviewMode,
    kind: flyout::Kind,
    can_open: bool,
    current: Option<flyout::Kind>,
    warm: bool,
) -> HoverAction {
    let Some(delay) = tokens::preview_delay_ms(mode) else {
        return HoverAction::Ignore;
    };
    if current == Some(kind) {
        return HoverAction::KeepOpen;
    }
    if !can_open {
        return HoverAction::Ignore;
    }
    if warm {
        let Some(switch) = tokens::preview_switch_delay_ms(mode) else {
            return HoverAction::Ignore;
        };
        HoverAction::Delay(switch)
    } else {
        HoverAction::Delay(delay)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClickPreviewAction {
    Close,
    Open(flyout::Kind),
}

fn click_toggle_action(target: Option<flyout::Kind>, current: Option<flyout::Kind>) -> ClickPreviewAction {
    match target {
        Some(kind) if current == Some(kind) => ClickPreviewAction::Close,
        Some(kind) => ClickPreviewAction::Open(kind),
        None => ClickPreviewAction::Close,
    }
}

/// Computes the expanded dock outline snapped to even device pixels and clamped to
/// `screen_w - 2 * SCREEN_MARGIN * z` (respecting a minimum outline wide enough for shoulders and
/// the pinned left cluster on tiny viewports).
pub(super) fn clamped_outline(
    row: &Row,
    screen_w: f32,
    body_height: f32,
    look: &zuno_core::tokens::DockLook,
    z: f32,
    dpr: f32,
) -> Outline {
    let shoulder = layout::snap(look.shoulder * z, dpr);
    let corner = layout::snap(look.corner * z, dpr);
    let top = layout::snap(look.top_gap * z, dpr);
    let top_corner = layout::snap(look.top_corner * z, dpr);
    let margin = zuno_core::tokens::sizes::SCREEN_MARGIN * z;
    let min_outline_w = layout::even_width((layout::PINNED_W + layout::PAD) * z, dpr) + 2.0 * shoulder;
    let max_outline_w = layout::floor_even((screen_w - 2.0 * margin).max(min_outline_w), dpr);
    let raw_width = layout::even_width(row.width * z, dpr) + 2.0 * shoulder;
    let width = raw_width.min(max_outline_w);
    let left = layout::centred_left(screen_w, width, dpr);
    Outline { left, width, height: body_height * z, shoulder, corner, top, top_corner }
}

/// Maximum horizontal scroll distance in window logical px (`0.0` when the row fits).
pub(super) fn max_scroll_for(row: &Row, full: &Outline, z: f32) -> f32 {
    let body_w = (full.width - 2.0 * full.shoulder).max(0.0);
    (row.width * z - body_w).max(0.0)
}

pub(super) fn clamp_scroll_value(scroll_x: &mut motion::Value, max_scroll: f32, now: Instant) {
    if max_scroll <= 0.5 {
        if scroll_x.target() != 0.0 || scroll_x.at(now) != 0.0 || scroll_x.running(now) {
            scroll_x.set(0.0);
        }
    } else {
        scroll_x.clamp(0.0, max_scroll, now);
    }
}

/// The capsule the dock shows from and hides into: at the centre of `full`, a little shorter,
/// with round ends.
fn capsule(full: &Outline) -> Outline {
    use tokens::show::{CAPSULE_HEIGHT, CAPSULE_WIDTH};
    let height = full.height * CAPSULE_HEIGHT;
    let body = (full.height * CAPSULE_WIDTH).min(full.width - 2.0 * full.shoulder).max(0.0);
    let width = body + 2.0 * full.shoulder;
    let round = (height / 2.0).min(body / 2.0);
    Outline {
        left: full.left + (full.width - width) / 2.0,
        width,
        height,
        corner: round,
        top_corner: if full.rim_closed() { round } else { 0.0 },
        ..*full
    }
}

/// How long the show's stretch takes.
fn show_length(m: &zuno_core::tokens::Motion) -> Duration {
    m.duration_normal().mul_f32(tokens::show::BEATS)
}

/// When the content starts fading in during the show.
pub(super) fn show_content_delay(m: &zuno_core::tokens::Motion) -> Duration {
    show_length(m).mul_f32(tokens::show::CONTENT_FROM)
}

fn ms(d: Duration) -> u32 {
    d.as_millis().min(u128::from(u32::MAX)) as u32
}

fn empty_view() -> DockView {
    DockView {
        sections: Vec::new(),
        active: 0,
        media: None,
        subscriptions: None,
        running_set: None,
        focus: None,
        games: None,
        animations: true,
        tooltip: Default::default(),
        rich_card: false,
        actions: None,
    }
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::{Appearance, MotionPref},
        theme::Theme as Palette,
        tokens::{Motion, ResolvedTheme},
    };

    use super::*;

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    fn full() -> Outline {
        Outline { left: 500.0, width: 900.0, height: 48.0, shoulder: 8.0, corner: 16.0, top: 0.0, top_corner: 0.0 }
    }

    #[test]
    fn the_show_starts_from_a_round_capsule_at_the_centre() {
        let (full, c) = (full(), capsule(&full()));
        assert_eq!(c.left + c.width / 2.0, full.left + full.width / 2.0);
        assert!(c.width < full.width / 10.0 && c.height < full.height && c.height >= full.height * 0.85);
        assert_eq!(c.corner, c.height / 2.0);
        let floating = Outline { top: 6.0, top_corner: 16.0, shoulder: 0.0, ..full };
        assert_eq!(capsule(&floating).top_corner, capsule(&floating).corner);
    }

    #[test]
    fn the_show_stretches_past_the_width_once_and_settles_and_the_region_holds_it() {
        let m = motion(MotionPref::Full);
        let (full, now) = (full(), Instant::now());
        let length = show_length(&m);
        assert!(length >= Duration::from_millis(230) && length <= Duration::from_millis(280), "{length:?}");
        let mut morph = Morph::default();
        morph.start(
            capsule(&full),
            full,
            motion::Curve::new(Duration::ZERO, length, m.spring(tokens::show::SPRING)),
            now,
        );
        let widest = morph.widest(now);
        let widths: Vec<f32> = (0..=100).map(|i| morph.at(now + length * i / 100).width).collect();
        let top = widths.iter().copied().fold(0.0, f32::max);
        let over = (top - full.width) / full.width;
        assert!((0.015..=0.025).contains(&over), "overshoot {over}");
        assert!(top <= widest + 0.01, "{top} > {widest}");
        // Centred all the way.
        let mid = morph.at(now + length / 3);
        assert!((mid.left + mid.width / 2.0 - (full.left + full.width / 2.0)).abs() < 0.01);
        assert_eq!(morph.at(now + length), full);
        assert_eq!(morph.widest(now + length), full.width);
    }

    #[test]
    fn reduced_motion_shows_shorter_and_without_overshoot() {
        let m = motion(MotionPref::Reduced);
        let (full, now) = (full(), Instant::now());
        let mut morph = Morph::default();
        let length = show_length(&m);
        morph.start(
            capsule(&full),
            full,
            motion::Curve::new(Duration::ZERO, length, m.spring(tokens::show::SPRING)),
            now,
        );
        assert!((0..=50).all(|i| morph.at(now + length * i / 50).width <= full.width + 0.01));
        assert!(show_length(&motion(MotionPref::Off)).is_zero());
    }

    fn dock_look() -> zuno_core::tokens::DockLook {
        ResolvedTheme::resolve(&Palette::resolve("frost"), &Appearance::default(), true).dock
    }

    fn overcrowded_row() -> Row {
        layout::row(&layout::Content {
            apps: 20,
            renewal: Some(110.0),
            running: true,
            focus: true,
            usage: Some(120.0),
            open_apps: Some(150.0),
            discord: Some(114.0),
            games: Some(140.0),
            agents: Some(140.0),
            github: Some(120.0),
            media: Some(layout::Media { text: true, buttons: 5 }),
            actions: Some(6),
            well_order: Vec::new(),
        })
    }

    #[test]
    fn full_outline_never_exceeds_screen_minus_margin_even_with_all_wells_and_20_apps() {
        let look = dock_look();
        let crowded = overcrowded_row();
        for (screen_w, z, dpr) in [(1920.0, 1.0, 1.0), (1536.0, 1.0, 1.25), (1280.0, 1.2, 1.5), (1365.0, 1.0, 1.0)] {
            let margin = zuno_core::tokens::sizes::SCREEN_MARGIN * z;
            let o = clamped_outline(&crowded, screen_w, 48.0, &look, z, dpr);
            assert!(o.width <= screen_w - 2.0 * margin + 1e-3, "w={} screen={screen_w}", o.width);
            assert!(o.left >= margin - 1e-3, "left={} margin={margin}", o.left);
            assert!(o.right() <= screen_w - margin + 1e-3, "right={} screen={screen_w}", o.right());
            let device_w = (o.width * dpr).round() as i32;
            assert_eq!(device_w % 2, 0, "device width must stay even: {device_w}");
        }

        // Tiny test viewports keep room for shoulders + pinned left cluster without underflow.
        let tiny = clamped_outline(&crowded, 60.0, 48.0, &look, 1.0, 1.0);
        assert!(tiny.width >= layout::PINNED_W + layout::PAD + 2.0 * tiny.shoulder);
    }

    #[test]
    fn max_scroll_is_zero_when_content_fits_and_exact_when_overflowing() {
        let look = dock_look();
        let small = layout::row(&layout::Content { apps: 4, running: true, ..layout::Content::default() });
        let fit = clamped_outline(&small, 1920.0, 48.0, &look, 1.0, 1.0);
        assert_eq!(max_scroll_for(&small, &fit, 1.0), 0.0);

        let crowded = overcrowded_row();
        let capped = clamped_outline(&crowded, 1920.0, 48.0, &look, 1.0, 1.0);
        let expected = crowded.width - (capped.width - 2.0 * capped.shoulder);
        assert!(expected > 100.0);
        assert!((max_scroll_for(&crowded, &capped, 1.0) - expected).abs() < 1e-3);
    }

    #[test]
    fn scroll_x_clamps_cleanly_and_resets_when_overflow_disappears() {
        let now = Instant::now();
        let mut scroll_x = motion::Value::fixed(0.0);
        let curve =
            motion::Curve::new(Duration::ZERO, Duration::from_millis(120), zuno_core::tokens::CubicBezier::LINEAR);
        scroll_x.go(400.0, curve, now);
        clamp_scroll_value(&mut scroll_x, 500.0, now + Duration::from_millis(60));
        assert!((scroll_x.at(now + Duration::from_millis(60)) - 200.0).abs() < 1.0);
        assert_eq!(scroll_x.target(), 400.0);

        // Shrink max_scroll below target while easing.
        clamp_scroll_value(&mut scroll_x, 250.0, now + Duration::from_millis(60));
        assert_eq!(scroll_x.target(), 250.0);
        assert_eq!(scroll_x.at(now + Duration::from_millis(120)), 250.0);

        // Shrink below 0.5 px overflow: resets immediately to 0.0 and stops animating.
        clamp_scroll_value(&mut scroll_x, 0.25, now + Duration::from_millis(60));
        assert_eq!(scroll_x.at(now + Duration::from_millis(60)), 0.0);
        assert_eq!(scroll_x.target(), 0.0);
        assert!(!scroll_x.running(now + Duration::from_millis(60)));
    }

    #[test]
    fn clamped_show_spring_overshoot_never_exits_monitor() {
        let look = dock_look();
        let m = motion(MotionPref::Full);
        let crowded = overcrowded_row();
        let screen_w = 1920.0;
        let full = clamped_outline(&crowded, screen_w, 48.0, &look, 1.0, 1.0);
        let now = Instant::now();
        let length = show_length(&m);
        let mut morph = Morph::default();
        morph.start(
            capsule(&full),
            full,
            motion::Curve::new(Duration::ZERO, length, m.spring(tokens::show::SPRING)),
            now,
        );
        for i in 0..=100 {
            let live = morph.at(now + length * i / 100).clamp_to_screen(screen_w);
            assert!(live.left >= 0.0 && live.right() <= screen_w + 1e-3, "{live:?}");
        }
    }

    #[test]
    fn preview_delay_ms_matches_mode_tokens() {
        assert_eq!(tokens::preview_delay_ms(PreviewMode::Fast), Some(120));
        assert_eq!(tokens::preview_delay_ms(PreviewMode::Normal), Some(400));
        assert_eq!(tokens::preview_delay_ms(PreviewMode::Click), None);
        assert_eq!(tokens::preview_switch_delay_ms(PreviewMode::Fast), Some(80));
        assert_eq!(tokens::preview_switch_delay_ms(PreviewMode::Normal), Some(150));
        assert_eq!(tokens::preview_switch_delay_ms(PreviewMode::Click), None);
    }

    #[test]
    fn hover_preview_action_delays_cold_switches_warm_and_ignores_click_mode() {
        use flyout::Kind;
        // Cold hover uses configured delay in Fast and Normal modes.
        assert_eq!(
            hover_preview_action(PreviewMode::Fast, Kind::Subs, true, None, false),
            HoverAction::Delay(tokens::PREVIEW_FAST_MS)
        );
        assert_eq!(
            hover_preview_action(PreviewMode::Normal, Kind::Discord, true, None, false),
            HoverAction::Delay(tokens::PREVIEW_NORMAL_MS)
        );
        // Warm switching (another preview visible or open) waits the short switch delay.
        assert_eq!(
            hover_preview_action(PreviewMode::Normal, Kind::Games, true, Some(Kind::Subs), true),
            HoverAction::Delay(tokens::PREVIEW_SWITCH_NORMAL_MS)
        );
        assert_eq!(
            hover_preview_action(PreviewMode::Fast, Kind::Usage, true, None, true),
            HoverAction::Delay(tokens::PREVIEW_SWITCH_FAST_MS)
        );
        // Hovering the already-open preview keeps it open.
        assert_eq!(
            hover_preview_action(PreviewMode::Normal, Kind::Media, true, Some(Kind::Media), true),
            HoverAction::KeepOpen
        );
        // Click-only mode never opens previews on hover, cold or warm.
        assert_eq!(hover_preview_action(PreviewMode::Click, Kind::Subs, true, None, false), HoverAction::Ignore);
        assert_eq!(
            hover_preview_action(PreviewMode::Click, Kind::Games, true, Some(Kind::Subs), true),
            HoverAction::Ignore
        );
        // A well that cannot open (e.g. idle Media well) is ignored even when warm.
        assert_eq!(
            hover_preview_action(PreviewMode::Normal, Kind::Media, false, Some(Kind::Subs), true),
            HoverAction::Ignore
        );
    }

    #[test]
    fn click_toggle_action_opens_switches_and_closes_cleanly() {
        use flyout::Kind;
        assert_eq!(click_toggle_action(Some(Kind::Discord), None), ClickPreviewAction::Open(Kind::Discord));
        assert_eq!(click_toggle_action(Some(Kind::Discord), Some(Kind::Discord)), ClickPreviewAction::Close);
        assert_eq!(
            click_toggle_action(Some(Kind::OpenApps), Some(Kind::Discord)),
            ClickPreviewAction::Open(Kind::OpenApps)
        );
        assert_eq!(click_toggle_action(None, Some(Kind::Discord)), ClickPreviewAction::Close);
    }

    #[test]
    fn every_preview_well_maps_to_a_flyout_while_sub_controls_stay_interactive() {
        use flyout::Kind;

        // Every preview-capable well body maps to its flyout kind for both hover and click-toggle.
        let bodies = [
            (Control::OpenApps, Kind::OpenApps),
            (Control::Focus, Kind::Focus),
            (Control::Media, Kind::Media),
            (Control::Track, Kind::Media),
            (Control::Discord, Kind::Discord),
            (Control::Usage, Kind::Usage),
            (Control::Actions, Kind::Actions),
            (Control::Games, Kind::Games),
            (Control::Agents, Kind::Agents),
            (Control::Renewal, Kind::Subs),
            (Control::Github, Kind::Github),
        ];
        for (control, kind) in bodies {
            assert_eq!(Kind::of(control), Some(kind), "Kind::of({control:?})");
            assert_eq!(toggle_kind_of(control), Some(kind), "toggle_kind_of({control:?})");
        }

        // Interactive sub-controls belong to their well's hover preview, but never get hijacked by click-toggle.
        let sub_controls = [
            (Control::Previous, Kind::Media),
            (Control::PlayPause, Kind::Media),
            (Control::Next, Kind::Media),
            (Control::Shuffle, Kind::Media),
            (Control::Repeat, Kind::Media),
            (Control::FocusToggle, Kind::Focus),
            (Control::FocusStop, Kind::Focus),
            (Control::GamesDone, Kind::Games),
            (Control::AgentsAllow(7), Kind::Agents),
            (Control::AgentsDeny(7), Kind::Agents),
            (Control::GithubRerun, Kind::Github),
            (Control::Action(0), Kind::Actions),
        ];
        for (control, kind) in sub_controls {
            assert_eq!(Kind::of(control), Some(kind), "Kind::of({control:?})");
            assert_eq!(toggle_kind_of(control), None, "sub-control {control:?} must keep its own click action");
        }

        // Non-preview controls never open a widget preview.
        for control in [Control::Open, Control::Add, Control::Dot(0), Control::Item(0), Control::Running] {
            assert_eq!(Kind::of(control), None, "Kind::of({control:?})");
            assert_eq!(toggle_kind_of(control), None, "toggle_kind_of({control:?})");
        }
    }
}
