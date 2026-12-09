# Migration to GPUI

Decision and rationale: `decisions.md` › UI framework. Spike: `spikes/gpui/FINDINGS.md`.

Strategy: **strangler**. The Tauri app (`app/`) keeps building, passing its tests and shipping until phase 8.
`crates/zuno-core` stays UI-agnostic and is used by both hosts. GPUI is only used through `crates/zuno-shell`
(it re-exports `gpui`), so a GPUI upgrade or a Windows-backend quirk is fixed in one crate.

| Phase | Scope | Status |
|---|---|---|
| 0 | Feasibility spike (`spikes/gpui`) | Done: GO with the idle patch |
| 1 | `crates/zuno-shell`: window kinds, Win32 glue, hotkeys, tray, single instance, patched GPUI, toolchain | **Done** |
| 2 | Typed theme tokens, i18n and icons in `zuno-core` (no CSS variables) | **Done** |
| 3 | `crates/zuno-ui`: component library (theme bridge, motion, assets, strings, components, accessibility) | **Done** |
| 4 | Dock: D2 shape, reveal, labels, slots, media well, shadow window; reuses the native notch | Pending |
| 5 | Hub: pinned grid with drag reorder, sets overlay, recent, all apps, widgets panel | Pending |
| 6 | Desktop widgets (pinned widget windows, dragged out of the hub) | Pending |
| 7 | Settings view in the hub | Pending |
| 8 | Remove Tauri: drop `app/`, call `zuno-core` directly, new installer (manifest with DPI awareness), no WebView2 | Pending |

## Phase 1 — what `zuno-shell` provides

- `SurfaceKind` + `Surface::open`: **Dock** (transparent, topmost, non-activating tool window, starts with an
  empty region), **DockShadow** (layered click-through), **Hub** (Mica, custom titlebar via GPUI
  `window_control_area`, may open hidden; the first `show` goes through GPUI so it gets its requested size),
  **Widget** (bottom z-order, owned by `Progman` so Win+D keeps it, never activates, native drag).
  `Surface::{show, hide, is_visible, set_region, scale}`.
- Fixes for GPUI's Windows backend, all in `win.rs`: `MA_NOACTIVATE` subclass, `inactive_frame_interval: None`
  for passive kinds, the PopUp 4 px client offset (`align_client`), DWM frame/corners/transitions off, the
  invisible-border offset for regions, region re-applied on `WM_DPICHANGED`.
- `Region` / `Shape` (polygon, rect, `zuno-core` notch spans) in logical px → physical window coordinates.
- `ShellService`: one idle-free background thread for global hotkeys (`Accelerator` parses the settings
  format, e.g. `ctrl+alt+z`), the tray icon + menu (localized labels from the caller, re-added after Explorer
  restarts) and activation requests from later launches. Events arrive on an `async_channel`.
- `instance::{acquire, activate_running}`: named mutex + `WM_COPYDATA` to the primary's service window.
- `init_process()`: per-monitor v2 DPI awareness (GPUI does not set it).
- `examples/shell_demo.rs`: one surface of each kind plus the native notch, hotkeys, tray and single instance.

## Phase 3 — what `zuno-ui` provides

- **Theme bridge** (`theme.rs`): `zuno_core::tokens::ResolvedTheme` as the `Theme` GPUI global: `hsla(Rgba)`,
  vertical gradients (GPUI paints two stops; a held first colour moves the start stop), shadows incl. inset,
  `ring()` (the CSS `inset 0 0 0 1px`), `popup_shadows()`, radii, text sizes and weights, the DirectWrite family
  (first installed of the theme's families, else Segoe UI Variable Text / Segoe UI) and `px()` at the interface
  size. `Theme::set` swaps it and redraws every window (live theme / personalization changes).
- **Motion** (`motion.rs`): `Transition` from the duration/easing tokens (motion off = zero length) and
  `animate(id, target, transition)`: a keyed `Tween` that retargets from its current value and requests frames
  only while it runs. Verified: 0 ms CPU over 45 s with the gallery open, before and after interacting.
- **Assets** (`assets.rs`): `Assets` serves `icons/<set>/<name>.svg` from `zuno_core::icons` and
  `catalog/<file>.png` from `%LOCALAPPDATA%\Zuno\icons` (a missing `-light` file falls back to the plain one,
  like the Tauri icon route). **Strings** (`i18n.rs`): the `I18n` global, `t`, `t_with`, `plural`,
  `I18n::set_language` (live).
- **Keys** (`actions.rs`): Tab/Shift+Tab move focus (deferred: the window is busy dispatching), Enter/Space
  activate, arrows/Home/End move in overlays, Menu/Shift+F10 open context menus, Esc cancels. Esc layering needs
  no stack: an open overlay holds focus, so the innermost one handles Esc first.
- **Components**: `Button` (primary/secondary/subtle/icon), `Glyph`, `AppIcon`, `Tile` (item and set folder
  with 2×2 minis, status badge, press bounce), `Section` (measured height fold), `SearchInput`, `Toggle`,
  `Dropdown`, `ContextMenu`, `Popover`, `Dialog` (scrim, focus trap), `Tooltip`/`Label`, `SettingCard`,
  `ScrollArea` (thin thumb, no overscroll bounce), `WidgetCard`. Each sets its AccessKit role and label
  (Button, Switch + toggled, ComboBox/ListBox/ListBoxOption + selected, Menu/MenuItem + active descendant,
  Dialog, SearchInput, Group, Alert) and takes part in the tab order only when enabled.
- `examples/gallery.rs`: every component in a hub surface with theme (Frost, Graphite, Midnight, Adaptive
  light/dark), language and motion switchers; `--theme`, `--lang`, `--motion`, `--quit-after`.

## Notes for phase 4 and later

- **Input engine**: `SearchInput` uses `gpui-base` 0.13 (the headless core of `gpui-component` 0.13, same pin)
  for caret, selection, clipboard, undo and IME, painted with Zuno tokens via `InputEditorStyle`. The styled
  `gpui-component` widgets are not used: they would bring a second look (shadcn) and 60 components we do not ship.
- **Component pattern**: components are `RenderOnce` values with a stable id; pointer, focus, bounds and tweens
  live in GPUI keyed state under that id. Overlays take an `open` flag and must keep being rendered while closed
  to play their exit; render `Dialog` as a child of the surface root so its scrim covers the window.
- **No div transforms in GPUI 0.3.16**: CSS `scale()` is emulated by resizing around the centre (tile icons,
  set folder, toggle knob, widget menu button) and `translate` by relative offsets; SVG glyphs use
  `Transformation`. Flyouts and dialogs fade and slide (8 px / 6 px) but skip their 4–6 % scale, and there is no
  `filter` (no drop-shadow on hovered icons, primary hover brightness is a white overlay).
- Not done: dragging the scrollbar thumb (wheel and keyboard scroll work), a spinning busy badge (static ring),
  the dock's three-stop sheen beyond the two-stop approximation.

## Notes for later phases

- **Kept in `zuno-core`, used by both hosts**: notch window (`dock::notch`), layered windows, notch geometry and
  region spans, taskbar thickness, monitors, fullscreen detection (`dock::winevents::covers_monitor`), WinEvents.
- **Duplicated until phase 8**: the Tauri app keeps `tauri-plugin-global-shortcut`, `tauri-plugin-single-instance`
  and Tauri's tray; `zuno-shell` has its own implementations. Delete the Tauri ones with `app/`.
- Single-instance names differ (`Zuno.Instance.<name>`), so the GPUI build and the Tauri build can run side by side.
- DPI: the math is unit-tested at 100/125/150 %, but on screen only 100 % has been checked so far.
- Accessibility roles and text input are done in `zuno-ui` (phase 3); new components must keep setting both.
