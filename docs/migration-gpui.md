# Migration to GPUI

Decision and rationale: `decisions.md` › UI framework. Spike: `spikes/gpui/FINDINGS.md`.

Strategy: **strangler**. The Tauri app (`app/`) kept building, passing its tests and shipping until phase 8
removed it. `crates/zuno-core` stays UI-agnostic. Names of Svelte files in code comments refer to that former
UI (git history before phase 8). GPUI is only used through `crates/zuno-shell`
(it re-exports `gpui`), so a GPUI upgrade or a Windows-backend quirk is fixed in one crate.

| Phase | Scope | Status |
|---|---|---|
| 0 | Feasibility spike (`spikes/gpui`) | Done: GO with the idle patch |
| 1 | `crates/zuno-shell`: window kinds, Win32 glue, hotkeys, tray, single instance, patched GPUI, toolchain | **Done** |
| 2 | Typed theme tokens, i18n and icons in `zuno-core` (no CSS variables) | **Done** |
| 3 | `crates/zuno-ui`: component library (theme bridge, motion, assets, strings, components, accessibility) | **Done** |
| 4 | Dock: D2 shape, reveal, labels, slots, media well, shadow window; reuses the native notch | **Done** |
| 5 | Hub: pinned grid with drag reorder, sets overlay, recent, all apps, widgets panel | **Done** |
| 6 | Desktop widgets (pinned widget windows, dragged out of the hub) | **Done** |
| 7 | Settings view in the hub | **Done** |
| 8 | Remove Tauri: drop `app/`, call `zuno-core` directly, new installer (manifest with DPI awareness), no WebView2 | **Done** (`zuno.exe`) |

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

## Phase 4 — the GPUI dock (`crates/zuno-app`, binary `zuno-gpui` until phase 8)

- **App shell** (`main.rs`, `app.rs`, `state.rs`, `watch.rs`): one input loop for shell events (hotkey, tray,
  second launch), notch events, WinEvents, media and file changes. `Store` reads the same
  `%APPDATA%\Zuno\config.json`, catalog cache and themes as the Tauri app, **read-only** (never renames or
  rewrites them; the active section is kept in memory; Recent is load-modify-save). Config, catalog and theme
  files are watched (`ReadDirectoryChangesW`, 150 ms settle) and applied live (language, theme, dock settings).
  `Modules` is where the hub (5), widgets (6) and settings (7) plug in.
- **Side by side until phase 8**: instance name `Gpui`, dock hotkey `ctrl+alt+g`, tray "Zuno Launcher (GPUI
  preview)". Open Zuno and `+` start the installed Tauri app (`bridge.rs`). Quit Tauri while comparing: both
  draw a notch at the same place.
- **Moved to `zuno-core`** (Tauri uses them too): dock view model (`dock::view`), window tracker
  (`window::tracker`), set probes (`placement::set_probes`/`open_items`), `widgets::shows`.
- **Dock** (`dock/`): the native notch, layered shadow window, WinEvents and media from `zuno-core` drive a
  GPUI `Dock` surface. `shape.rs` (D2 outline, rim, slab and sheen stops), `layout.rs` (the row measured
  analytically, no layout lag), `motion.rs` (delayed eased values, the notch ↔ dock morph), `view.rs`
  (render + own hit-testing for the pointer gate), `tip.rs` (drip / capsule / inline labels with grace and
  glide), `card.rs` (T5 card with DWM previews placed from the laid-out placeholders), `bake.rs` + `images.rs`
  (radial glows, icon drop shadows and the artwork glow baked once into cached images: GPUI has no radial
  gradients or filters).
- **Verified on screen at 100 %** against Tauri: Frost and Midnight, collapsed hairline, expanded, drip label,
  edge-hover reveal and collapse, live theme switch, T5 card (within ~2 px). Expanded dock: mean pixel
  difference 3/765 (sub-pixel icon/glyph antialiasing). Comparison sheet in the phase 4 hand-over note.
- **Numbers** (release, same machine, `docs/mvp.md` method):

  | | Tauri | GPUI |
  |---|---|---|
  | Launch → notch pixels | 456–489 ms | 149–241 ms (in-app 114–150 ms) |
  | Hotkey → first dock pixels (probe 30 px deep, so it includes the grow) | 50–59 ms | 50–58 ms (first frame 13–33 ms) |
  | Private working set, dock only | 44.3 MB (zuno + WebView2) | 19.6 MB; 22.9 MB after reveals |
  | Idle CPU over 45 s, collapsed / expanded untouched | 0 ms | 0 ms / 0 ms |

- **GPUI quirks found**: the dock's client area sits 8 px right of the window rect after a plain
  `SetWindowPos` (use `Surface::place`, which places the client area); DWM thumbnails are placed relative to
  the window rect, not the client area; GPUI reports the pointer leaving a window only as a window hover
  change (`Window::is_window_hovered`), never to element `on_hover`.

## Phase 5 — the GPUI hub (`crates/zuno-app/src/hub`)

- **Shared with Tauri** (`zuno-core::hub`): the hub view model (`build`, `search` ranking, `picker_candidates`,
  `widget_views`, `relative_time`); the Tauri app now builds its `HubState` from it.
- **Config writes, both hosts** (`decisions.md` › Distribution & config): every change goes through
  `ConfigStore::edit` (per-file named mutex, re-read, apply, atomic write only if changed; a missing, corrupt or
  newer file is never overwritten); Recent through `RecentList::record_in` under the same lock. The GPUI app
  writes via `state::Store::edit`, which keeps the in-memory dock section, and tells every surface
  (`Input::StoreEdited`). The Tauri hub re-reads the config on show (`state::refresh_config`).
- **Surface**: Mica `Hub` window with the shared TitleBar; search (type-to-search, usage ranking, arrow-key
  spatial navigation); pinned grid with sets as folders and drag reorder (5 px threshold, spring reflow, accent
  drop slot, save on drop); Recent drawer, Running sets, All apps; context menus (pin/unpin, hide, move, set
  items); hidden apps; set overlay (inline rename, launch with progress, items edit with picker, Save current
  layout) growing out of its tile; widgets panel and icon rail (drag reorder, Alt+Up/Down, Media, Running sets,
  Subscriptions with its dialog, add-widget picker, per-card menu); open/close curtain under the dock; window
  placement shared with Tauri (`mainWindow`); Esc layering; accessibility roles. Open location and run as admin
  are not there because the Tauri app has neither.
- **Wiring**: tray left click and "Open Zuno", the dock's Open and `+`, a second launch and the hub hotkey open
  the GPUI hub. Side by side the hub hotkey is `ctrl+alt+h`. Settings stays in Tauri until phase 7: the gear
  runs the installed `zuno.exe --settings` (`bridge::open_settings`; a Tauri build older than this phase
  ignores the flag and only shows its hub).
- **GPUI rules learned**: keyed element state (`use_keyed_state`, `bounds_state`, `focus_handle`) may only be
  read while rendering, so handlers read last-frame bounds and focus handles from `hub::ui::Anchors`; an
  `occlude`d layer hides pointer moves from its parents (the pointer gate listens itself); a deferred menu that
  held focus must hand it back on close or the hub's keys go nowhere; minimum window size changes at runtime
  through `Surface::set_min_size` (zuno-shell `WM_GETMINMAXINFO`).
- **No transforms**: the set overlay grows as a clip box from the tile's rect to the popup's (no scale); the
  lifted tile and widget card are absolutely placed copies.
- **Verified on screen at 100 %** against the installed Tauri app: Frost and Midnight, default, search with
  results, set overlay, widgets expanded and rail, context menu, drag in progress, live theme switch. Layout
  within ~1–2 px. Comparison sheet in the phase 5 hand-over note.
- **Numbers** (release, same machine, `docs/mvp.md` method, both apps running):

  | | Tauri | GPUI |
  |---|---|---|
  | Hotkey → first hub pixels (probe mid-window, so it includes the curtain) | 98–107 ms | 74–84 ms (in-app 3–15 ms) |
  | Private working set, hub never shown (60 s after start) | 43.9 MB (zuno + WebView2) | 21.8 MB |
  | Private working set, hub shown / right after hidden / 1 min later | 89.0 / 79.1 / 15.1 MB | 34.8 / 29.9 / 25.8 MB |
  | Idle CPU over 45 s, hub hidden / hub open untouched | 62 ms / 0 ms | 0 ms / 0 ms |

  The focused search caret follows Windows' caret timeout (`GetCaretBlinkTime`, `SPI_GETCARETTIMEOUT`):
  it stops blinking after 5 s, as in every Windows text box; before that fix an open hub repainted at 2 Hz.

## Phase 6 — desktop widgets (`crates/zuno-app/src/widgets`)

- **Registry**: one module per kind in `widgets/kinds/` (its `Spec` and card body), dispatched by
  `widgets::spec` / `widgets::body`. The hub's panel and the desktop windows draw the same bodies; what their
  controls do comes from `widgets::Actions` (the hub acts in place, a desktop widget asks the hub through
  `HubRequest::OpenSet` / `EditSubscription`). A new widget kind is a `zuno-core` variant plus one module.
- **Model** (`zuno-core::widgets::desktop`, shared with Tauri): `Config::desktop_widgets` (additive, not
  exported), per-display logical positions (`resolve`, `locate`, `clamp_into`), snapping (`snap`) and the
  config edits (`place_on_desktop`, `edit_desktop_widget`, `return_to_panel`). `hub::widget_views` (both
  hosts) skips desktop widgets; `hub::widget_view` builds one widget wherever it is.
- **Windows** (`widgets/window.rs`, `widgets/desktop.rs`): a `Widget` surface per widget, the card plus room
  for its shadow, grown while its menu is open; its own move with snapping (window-level pointer listener,
  the capture-phase release swallows the click that ends a move); the module keeps windows in step with the
  config, media, WinEvents (Running sets) and the date (one timer to midnight, only with Subscriptions out),
  and owns the ghost a hub card becomes while dragged past the hub's edge.
- `zuno-shell`: `Surface::{set_floating, activate, client_origin, place_exact}`; a floating widget shows
  topmost.
- **GPUI rules learned**: a window resized from inside a GPUI update keeps drawing at its old size (the
  `WM_SIZE` arrives while the app is borrowed and GPUI drops the new viewport size): resize from a spawned
  task (`Surface::place_exact`). A window resized before GPUI has finished creating it is ignored too. Element
  `on_mouse_move` / `capture_any_mouse_up` only fire over the element: drags that leave it register
  `Window::on_mouse_event` from a canvas (`hub::ui::window_pointer`). An element measured while painting is
  only known after the frame: read it in `on_next_frame` through the bounds entity.
- **Verified on screen at 100 %**: three widgets placed (Frost and Graphite, live theme switch, size S/M/L
  live, clamped onto the screen when they grow), Show desktop keeps them, restart restores them; Tauri app
  `cargo check` and the shared config tests pass with desktop widgets present.
- **Numbers** (release, same machine, `docs/mvp.md` method, dock collapsed, hub never shown, 60 s after start):

  | Desktop widgets | 0 | 1 | 3 |
  |---|---|---|---|
  | Private working set | 21.8 MB | 23.7 MB | 24.4 MB |
  | Idle CPU over 45 s | 0 ms | 0 ms | 0 ms |

- Also verified on screen with the pointer: drag out of the hub (live ghost over other windows, drop makes
  the widget, the panel loses the card), move with horizontal snapping to another widget, Lock (no move),
  the widget menu (flips left at the screen edge), Return to panel, Subscriptions + opening the dialog in
  the hub.
- **Not verified on screen yet**: 125 %, a playing media session.
- **Show desktop fix**: a widget opened (restart, drag-out) while Win+D is active stayed invisible until the
  desktop was toggled. Cause: the bottom-pin hook in `zuno-shell/src/win.rs` rewrote every `WM_WINDOWPOSCHANGING`
  to `HWND_BOTTOM` and cleared `SWP_NOZORDER`, so even a plain move or resize (GPUI's and ours) became a
  hook-injected z-order change, which the shell's Show-desktop state leaves hidden; only a z-order change
  asked for by the caller (`SetWindowPos(HWND_BOTTOM)`) brings the window back. The hook now only redirects
  calls that already ask for a z-order change. Verified on screen (restart with Win+D active, three
  further toggles, widget menu in that state, idle CPU 0 ms over 45 s). Not retested: the hub drag-out ghost
  while Win+D is active.
- Fixed on the way: the app's input loop dropped the first input that arrived during a burst of file
  changes (a config edit's `StoreEdited` was lost behind its own file event); passive surfaces (dock,
  widgets) are restored when something minimizes them ("minimize all").

## Phase 7 — settings in the hub (`crates/zuno-app/src/hub/settings`)

- **View**: a layer of the hub (`Page`: General, Personalization, Dock with the Sections drill-in and its
  breadcrumb, Apps, Backup, About) plus the quick-settings flyout the gear opens. `bridge::open_settings` and
  the Tauri `--settings` flag are gone. Every write goes through `ConfigStore::edit` and applies live; an
  interface-size change rescales the hub around the dock side.
- **New in `zuno-ui`**: `HotkeyCard`, `InfoBar`, `Slider`, `Swatch`, `ThemeCard`, attached card panels.
  **In `zuno-shell`**: recording and labelling `Accelerator`s. **In `zuno-core`**: the system color dialog and
  Windows date formatting.
- **Shortcuts** (`hotkeys.rs`): the preview keeps its own chords (ctrl+alt+g / ctrl+alt+h). The configured ones
  are registered only when changed here or by an import, because the installed Tauri app owns them.
- **Dialogs** (file, color) run off the UI thread; the app list refresh runs in the catalog helper process.
- **Verified on screen** (100 % Windows scale): every page and the flyout; live theme, accent, transparency,
  language, interface size 125 % and motion off; theme save / duplicate / delete; shortcut recording, the
  conflict message and a new chord opening the hub; backup export, import and the reset dialog (cancelled);
  app list refresh; the color dialog; the dock following the accent and size. From phase 6: the drag-out ghost
  and drop work while Win+D is active.
- **Not verified on screen**: Windows display scale 125 %+, "Start with Windows" (it writes the `Run` key),
  confirming a reset, theme import / export, the About links, hidden apps rows (none hidden), the Tauri
  frontend type check after removing `--settings` (`app/node_modules` was not installed).
- **Differences from Svelte**: the window cannot be dragged from the settings area (only the title bar); the
  hidden-app row has no exit animation; arrows step focus instead of navigating spatially.
- **Numbers** (release, same machine, `docs/mvp.md` method, one process):

  | | Private working set | Idle CPU over 45 s |
  |---|---|---|
  | Hub never shown (60 s after start) | 21.9 MB | 0 ms |
  | Settings open, untouched | 28.0 MB | 0 ms |
  | Settings and hub closed: right after / 1 min later | 27.8 / 27.6 MB | 0 ms |

## Phase 8 — GPUI is the app, Tauri is gone

- **Identity**: binary `zuno.exe` (crate `zuno-app`), single-instance name `Zuno`, the configured shortcuts
  registered at start (no preview chords), tray tooltip "Zuno Launcher", "Start with Windows" registers the
  running executable. Icon and version info come from `resources/windows/zuno.rc` (`crates/zuno-app/build.rs`);
  the manifest is GPUI's (`windows-manifest`, always on through `gpui-pre-platform`): per-monitor v2, Windows
  10/11, common controls v6, `asInvoker`. Release builds are windows-subsystem.
- **Parity with the Tauri host**: catalog watchers (Start Menu folders, package events), the start-up scan, the
  8 s settle pass and the 30 min stale rescan on hub show (`zuno-app/src/catalog.rs`; Settings › Apps shares the
  same coalescing scan); a missing config is the first run (saved once, the hub opens); a corrupt one is moved
  aside; the dock persists its active section. `zuno.exe --quit` quits a running Zuno; `ZUNO_ISOLATED=1` runs a
  second instance.
- **Removed**: `app/` (Svelte, the `zuno` Tauri crate, npm tooling and the icon generator), the Tauri global
  shortcut / single-instance / tray plugins, and from `zuno-core` what only the webview host used (dock window
  and region helpers, window alpha, the default dock width, `Theme::css_variables`; the CSS write-back of the
  tokens is now a test oracle). The app icon moved to `resources/windows/zuno.ico`, the installer strings to
  `installer/l10n`.
- **Installer** (`installer/`, `decisions.md` › Releases): own NSIS script, per-user, unsigned, en/es, no WebView2
  bootstrapper; same folder, uninstall key and app key as the Tauri install, so it upgrades it in place.
- **Verified** (release, same machine, 100 %): `scripts/update-local.ps1` over the installed Tauri 0.1.0 (owner's
  install, running): Tauri closed, GPUI started from `%LOCALAPPDATA%\Zuno\zuno.exe` in ~9 s end to end; config
  byte-identical (SHA-256); uninstall entry, app key, Start menu and desktop shortcuts point at the new exe;
  Tauri's `MainBinaryName` and `dev.zuno.launcher\EBWebView` removed; catalog cache kept and rescanned at start;
  an existing `Run` entry kept and pointed at `zuno.exe`; `Ctrl+Alt+Z` and `Ctrl+Alt+D` owned by Zuno at start
  (released after `--quit`); `--quit` with no Zuno running is a no-op; `cargo clippy --workspace --all-targets
  -D warnings`, `cargo test` and a workspace release build pass. A second update over the GPUI install closed it
  through `--quit` and restarted it (config unchanged, hotkeys registered again).
- **Numbers** (`docs/mvp.md` method, installed build, owner's config, dock collapsed, hub never shown):

  | | Tauri 0.1.0 (phase 4/5 baseline) | GPUI `zuno.exe` |
  |---|---|---|
  | Private working set, 60 s after start | 43.9–44.3 MB (zuno + WebView2) | 22.2 MB |
  | Idle CPU over 45 s | 0 ms zuno.exe, 16–62 ms in WebView2 | 0 ms |
  | Processes | zuno.exe + 7 WebView2 | zuno.exe (plus the short-lived catalog helper) |
  | Installed size | 4.6 MB exe + WebView2 runtime | 10.1 MB exe |

- **Checked on screen after the install** (100 %, owner's config): a second launch opens the hub (pinned sets,
  widgets panel, search); the gear's quick flyout; "Start with Windows" on writes `"%LOCALAPPDATA%\Zuno\zuno.exe"`
  to the `Run` key and off removes it (left off, as the owner had it); All settings › General (shortcuts
  Ctrl+Alt+Z / Ctrl+Alt+D) and Apps (195 apps; Refresh shows "Scanning your apps…", then "just now");
  `Ctrl+Alt+D` reveals and collapses the dock, `Ctrl+Alt+Z` shows and hides the hub.
- **Not verified**: the tray menu by hand (its service window exists; Explorer was not granted), the
  installer's finish page and passive (`/P`) UI, and uninstall (not run; the owner's pre-update state is backed
  up). Desktop widgets after the install and the tray tooltip were checked on 2026-12-10 (see below).

## After phase 8 — on-screen check and fixes (2026-12-10)

- **Verified on screen at 100 %** on the installed build: hub (search and Tab focus, sets overlay and layout
  panel, All apps and its context menu, the `…` menu, Recent, the widgets panel: add, remove, collapse), the
  subscription dialog, Place on desktop / move / size / Return to panel, Settings in Frost, Graphite and Spanish,
  the maximized hub, the dock with drip labels, and the tray tooltip "Zuno Launcher".
- **Fixed in the same round** (user-facing list in `CHANGELOG.md` › Unreleased): singular counts and Spanish
  settings copy, the brand-mark app icon, widget card hover and size scaling, desktop widget menu z-order and
  hover, dock circular section dots and drip-label clamping, overlay close, caption clicks, arrow navigation,
  hover alpha and dialog/settings layout, and scrollbar thumb dragging, track clicks and wheel fixes.
- **Still not verified**: Windows scale 125 %+, a real IME, Win+. emoji, the tray right-click menu, Win+D on the
  installed build, uninstall and the installer `/P` UI.

## Notes for phases 6 and 7

- Not verified on screen yet: 125 %+ Windows scale, running-set progress during a real launch, the dock media
  well with a playing session. (The maximized hub and the subscription dialog were checked on 2026-12-10.)
- Tauri bug, not fixed (Tauri goes away in phase 8): after Win+D, Tauri windows come back as minimized bars.
- The installed Tauri build only re-reads the config on restart; builds from this phase re-read it on show.

## Notes from phase 3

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
- Not done: a spinning busy badge (static ring), the dock's three-stop sheen beyond the two-stop approximation.
  Scrollbar thumb dragging was added after phase 8 (see [After phase 8](#after-phase-8--on-screen-check-and-fixes-2026-12-10)).

## Notes for later phases

- **Kept in `zuno-core`**: notch window (`dock::notch`), layered windows, notch geometry and region spans,
  taskbar thickness, monitors, fullscreen detection (`dock::winevents::covers_monitor`), WinEvents.
- The Tauri plugins (global shortcut, single instance, tray) were deleted with `app/` in phase 8; `zuno-shell`
  has the only implementations.
- DPI: the math is unit-tested at 100/125/150 %, but on screen only 100 % has been checked so far.
- Accessibility roles and text input are done in `zuno-ui` (phase 3); new components must keep setting both.
