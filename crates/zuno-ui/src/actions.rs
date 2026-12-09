//! Keyboard actions shared by the components and their bindings. Esc layering needs no stack:
//! an open overlay holds focus, so `Cancel` reaches the innermost one first and it stops there.

use zuno_shell::gpui::{self, App, KeyBinding, actions};

/// Key context of every focusable Zuno component.
pub const CONTEXT: &str = "ZunoUi";
/// Key context of overlays (menus, dropdown lists, popovers, dialogs).
pub const OVERLAY: &str = "ZunoOverlay";

actions!(
    zuno_ui,
    [
        /// Esc: close the innermost overlay.
        Cancel,
        /// Enter or Space on a focused control.
        Activate,
        /// Down arrow in a list or menu.
        SelectNext,
        /// Up arrow in a list or menu.
        SelectPrev,
        /// Home in a list or menu.
        SelectFirst,
        /// End in a list or menu.
        SelectLast,
        /// Tab.
        FocusNext,
        /// Shift+Tab.
        FocusPrev,
        /// Context-menu key or Shift+F10.
        ShowContextMenu,
    ]
);

pub(crate) fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
        KeyBinding::new("escape", Cancel, Some(OVERLAY)),
        KeyBinding::new("enter", Activate, Some(CONTEXT)),
        KeyBinding::new("space", Activate, Some(CONTEXT)),
        KeyBinding::new("menu", ShowContextMenu, Some(CONTEXT)),
        KeyBinding::new("shift-f10", ShowContextMenu, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(OVERLAY)),
        KeyBinding::new("up", SelectPrev, Some(OVERLAY)),
        KeyBinding::new("home", SelectFirst, Some(OVERLAY)),
        KeyBinding::new("end", SelectLast, Some(OVERLAY)),
    ]);
    cx.on_action(|_: &FocusNext, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, cx| window.focus_next(cx));
        }
    });
    cx.on_action(|_: &FocusPrev, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, cx| window.focus_prev(cx));
        }
    });
}
