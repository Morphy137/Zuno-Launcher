//! Zuno's window kinds on top of GPUI. A [`Surface`] is a GPUI window plus the Win32 setup its
//! kind needs; views only see this API, never raw handles or GPUI window options.
//!
//! The collapsed dock's micro notch is not a surface: it stays the native layered window of
//! `zuno_core::dock::notch` (shared with the Tauri dock), which costs no GPUI frame, hit-tests on
//! its own alpha and hosts the dock's timers. See `docs/migration-gpui.md`.

use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, Context, DisplayId, Pixels, Render, SharedString, Size, Task, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{HWND_BOTTOM, HWND_TOPMOST},
};

use crate::{backdrop, dpi, region::Region, win};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// Top-edge dock: transparent, topmost, never activates, hidden from the taskbar and Alt+Tab.
    /// Starts with an empty region (no input) until its view sets one.
    Dock,
    /// The dock's soft outer shadow: a paint-only, click-through window under the dock (a window
    /// region clips DirectComposition content, so the shadow cannot live in the dock window).
    DockShadow,
    /// The main window: Mica backdrop, custom titlebar (GPUI `window_control_area`s become native
    /// caption / button hit-test areas, so Snap layouts work), activates normally.
    Hub,
    /// A widget on the desktop: bottom of the z-order, survives "Show desktop", never activates,
    /// dragged by native caption hit-testing (`WindowControlArea::Drag` in its view).
    Widget,
}

impl SurfaceKind {
    /// Kinds that never take activation.
    pub fn is_passive(self) -> bool {
        !matches!(self, Self::Hub)
    }
}

/// What to open. Bounds are logical px in GPUI's global display coordinates.
#[derive(Clone, Debug)]
pub struct SurfaceOptions {
    pub kind: SurfaceKind,
    pub bounds: Bounds<Pixels>,
    pub display: Option<DisplayId>,
    /// Shown at once. A hub opened hidden renders nothing until [`Surface::show`].
    pub show: bool,
    /// Window title (taskbar, Alt+Tab, accessibility); hub only.
    pub title: Option<SharedString>,
    pub min_size: Option<Size<Pixels>>,
}

impl SurfaceOptions {
    pub fn new(kind: SurfaceKind, bounds: Bounds<Pixels>) -> Self {
        Self { kind, bounds, display: None, show: true, title: None, min_size: None }
    }

    pub fn on_display(mut self, display: DisplayId) -> Self {
        self.display = Some(display);
        self
    }

    pub fn hidden(mut self) -> Self {
        self.show = false;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn min_size(mut self, size: Size<Pixels>) -> Self {
        self.min_size = Some(size);
        self
    }

    /// The GPUI options for this surface.
    pub fn window_options(&self) -> WindowOptions {
        let base = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(self.bounds)),
            show: self.show,
            display_id: self.display,
            window_min_size: self.min_size,
            ..Default::default()
        };
        match self.kind {
            SurfaceKind::Hub => WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: self.title.clone(),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                focus: self.show,
                window_background: WindowBackgroundAppearance::MicaBackdrop,
                ..base
            },
            SurfaceKind::Dock | SurfaceKind::DockShadow | SurfaceKind::Widget => WindowOptions {
                titlebar: None,
                focus: false,
                kind: WindowKind::PopUp,
                is_movable: self.kind == SurfaceKind::Widget,
                is_resizable: false,
                is_minimizable: false,
                window_background: WindowBackgroundAppearance::Transparent,
                // GPUI caps inactive windows at ~30 fps; these are never active, so their
                // animations would always run at 30 fps.
                inactive_frame_interval: None::<Duration>,
                ..base
            },
        }
    }
}

/// Handle to an open surface's native side. Cheap to clone; only valid on the UI thread.
#[derive(Clone, Debug)]
pub struct Surface {
    hwnd: isize,
    kind: SurfaceKind,
}

impl Surface {
    /// Opens a surface; `build` creates its root view.
    pub fn open<V: Render + 'static>(
        cx: &mut App,
        options: SurfaceOptions,
        build: impl FnOnce(Surface, &mut Window, &mut Context<V>) -> V + 'static,
    ) -> Task<anyhow::Result<WindowHandle<V>>> {
        let window_options = options.window_options();
        cx.open_window(window_options, move |window, cx| {
            let surface = Surface::attach(window, &options);
            cx.new(|cx| build(surface, window, cx))
        })
    }

    fn attach(window: &mut Window, options: &SurfaceOptions) -> Self {
        let hwnd = win::hwnd_of(window);
        let kind = options.kind;
        if kind != SurfaceKind::Hub {
            win::disable_dwm_frame(hwnd);
            let scale = window.scale_factor();
            let origin = options.bounds.origin;
            win::align_client(hwnd, dpi::to_physical(origin.x.into(), scale), dpi::to_physical(origin.y.into(), scale));
        }
        match kind {
            SurfaceKind::Dock => {
                win::make_tool_no_activate(hwnd);
                win::set_topmost(hwnd);
            }
            SurfaceKind::DockShadow => {
                win::make_click_through(hwnd);
                win::set_topmost(hwnd);
            }
            SurfaceKind::Widget => {
                win::make_tool_no_activate(hwnd);
                win::pin_to_desktop(hwnd);
            }
            SurfaceKind::Hub => win::make_app_frame(hwnd),
        }
        let surface = Self { hwnd: hwnd.0 as isize, kind };
        if kind == SurfaceKind::Dock {
            surface.set_region(Region::default());
        }
        surface
    }

    fn hwnd(&self) -> HWND {
        win::hwnd(self.hwnd)
    }

    /// Raw `HWND` value, for `zuno-core` helpers that take one (e.g. fullscreen checks).
    pub fn raw_handle(&self) -> isize {
        self.hwnd
    }

    pub fn kind(&self) -> SurfaceKind {
        self.kind
    }

    /// Current scale factor of the surface's monitor.
    pub fn scale(&self) -> f32 {
        win::scale(self.hwnd())
    }

    /// Places the client area at `(x, y)` with `width` × `height`, physical screen px (moving the
    /// window itself would shift the client area by GPUI's border offset).
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        win::place_client(self.hwnd(), x, y, width, height);
    }

    /// Like [`Surface::place`], but `width` × `height` is the client area itself (the window grows
    /// by whatever invisible frame it has). Call it outside GPUI updates (e.g. from a spawned
    /// task): GPUI drops a size change that arrives while the app is borrowed, and keeps
    /// drawing at the old size.
    pub fn place_exact(&self, x: i32, y: i32, width: i32, height: i32) {
        win::place_client_exact(self.hwnd(), x, y, width, height);
    }

    /// Shows the surface: the hub activates with Windows' own restore motion (never through
    /// GPUI's first activation, which would put back the bounds it was created with, so place
    /// the hub before its first show); every other kind shows in its z-band without taking focus.
    pub fn show(&self, window: &mut Window) {
        match self.kind {
            SurfaceKind::Hub => win::show_activate(self.hwnd(), false),
            SurfaceKind::Widget => {
                let floating = !win::with_behavior(self.hwnd(), |b| b.bottom);
                win::show_no_activate(self.hwnd(), if floating { HWND_TOPMOST } else { HWND_BOTTOM });
            }
            SurfaceKind::Dock | SurfaceKind::DockShadow => win::show_no_activate(self.hwnd(), HWND_TOPMOST),
        }
        window.refresh();
    }

    /// Hub only: shows it maximized (its restore bounds stay where the window was placed).
    pub fn show_maximized(&self, window: &mut Window) {
        if self.kind == SurfaceKind::Hub {
            win::show_activate(self.hwnd(), true);
            window.refresh();
        }
    }

    /// Hub only: minimizes it to its taskbar button with Windows' own motion.
    pub fn minimize(&self) {
        if self.kind == SurfaceKind::Hub {
            win::minimize(self.hwnd());
        }
    }

    pub fn is_minimized(&self) -> bool {
        win::is_minimized(self.hwnd())
    }

    /// The surface is the foreground window (the one the keyboard goes to).
    pub fn is_foreground(&self) -> bool {
        win::is_foreground(self.hwnd())
    }

    /// Smallest size (logical client px) the user can resize the window to; `None` lifts it.
    pub fn set_min_size(&self, size: Option<(f32, f32)>) {
        win::with_behavior(self.hwnd(), |b| b.min_size = size);
    }

    /// Physical offset of the client area inside the window rectangle (invisible resize border).
    pub fn client_offset(&self) -> (i32, i32) {
        win::client_offset(self.hwnd())
    }

    pub fn hide(&self) {
        win::hide(self.hwnd());
    }

    /// Widget only: floats over every window (`true`, while dragged out of the hub) or goes back
    /// to the bottom of the z-order.
    pub fn set_floating(&self, floating: bool) {
        if self.kind == SurfaceKind::Widget {
            win::set_floating(self.hwnd(), floating);
        }
    }

    /// Widget only: the surface moves as the image it last drew until [`Surface::thaw`]; GPUI
    /// neither relayouts nor draws it meanwhile, and a DPI change waits for the thaw.
    pub fn freeze(&self) {
        if self.kind == SurfaceKind::Widget {
            win::freeze(self.hwnd());
        }
    }

    /// Ends [`Surface::freeze`]: GPUI catches up with the move (and DPI) and draws once. Call it
    /// outside GPUI updates (e.g. from a spawned task), like [`Surface::place_exact`].
    pub fn thaw(&self) {
        win::thaw(self.hwnd());
    }

    /// Moves the client area's top-left to `(x, y)` physical screen px, keeping its size and
    /// z-order, without activation.
    pub fn move_to(&self, x: i32, y: i32) {
        win::align_client(self.hwnd(), x, y);
    }

    /// Brings a passive surface to the foreground on purpose (a widget's own menu); clicks
    /// still never activate it.
    pub fn activate(&self) {
        win::activate(self.hwnd());
    }

    /// Client area origin in physical screen px.
    pub fn client_origin(&self) -> (i32, i32) {
        win::client_origin(self.hwnd())
    }

    pub fn is_visible(&self) -> bool {
        win::is_visible(self.hwnd())
    }

    /// Composes `look` behind the content, gliding from what showed before. `false` when Windows
    /// cannot: the view then paints its own background.
    pub fn show_material(&self, look: &backdrop::Look, glide: backdrop::Glide) -> bool {
        backdrop::show(self.hwnd(), look, None, glide)
    }

    /// The same for one part of the window, which moves and changes shape with what the view draws:
    /// call it on every frame. The rest of the window stays clear.
    pub fn show_material_in(&self, cut: &backdrop::Cut, look: &backdrop::Look, glide: backdrop::Glide) -> bool {
        backdrop::show(self.hwnd(), look, Some(cut), glide)
    }

    /// Holds a moving background while the surface is out of sight.
    pub fn rest_material(&self, resting: bool) {
        backdrop::rest(self.hwnd(), resting);
    }

    /// Lets go of the composed material, once the view paints an opaque background again.
    pub fn remove_material(&self) {
        backdrop::remove(self.hwnd());
    }

    /// Limits hit-testing (and painting) to `region`, in logical client px. Clicks outside reach
    /// the window below. Re-applied automatically when the window's DPI changes.
    pub fn set_region(&self, region: Region) {
        let hwnd = self.hwnd();
        win::apply_region(hwnd, &region);
        win::with_behavior(hwnd, |b| b.region = Some(region));
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn options(kind: SurfaceKind) -> WindowOptions {
        SurfaceOptions::new(kind, Bounds::new(point(px(0.), px(0.)), size(px(100.), px(50.)))).window_options()
    }

    #[test]
    fn passive_kinds_are_transparent_popups_at_full_frame_rate() {
        for kind in [SurfaceKind::Dock, SurfaceKind::DockShadow, SurfaceKind::Widget] {
            let o = options(kind);
            assert!(kind.is_passive());
            assert_eq!(o.kind, WindowKind::PopUp, "{kind:?}");
            assert!(!o.focus && o.titlebar.is_none() && !o.is_resizable);
            assert_eq!(o.inactive_frame_interval, None);
            assert_eq!(o.window_background, WindowBackgroundAppearance::Transparent);
        }
        assert!(options(SurfaceKind::Widget).is_movable);
        assert!(!options(SurfaceKind::Dock).is_movable);
    }

    #[test]
    fn hub_is_a_mica_window_with_a_custom_titlebar() {
        let o = options(SurfaceKind::Hub);
        assert_eq!(o.kind, WindowKind::Normal);
        assert_eq!(o.window_background, WindowBackgroundAppearance::MicaBackdrop);
        assert!(o.titlebar.as_ref().is_some_and(|t| t.appears_transparent));
        let hidden = SurfaceOptions::new(SurfaceKind::Hub, Bounds::default()).hidden().window_options();
        assert!(!hidden.show && !hidden.focus);
    }
}
