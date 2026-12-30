# Product & Technical Decisions

Living record of decisions agreed with the project owner. Newest at the bottom of each section.

## Platform
- Windows 11 first. Core written in Rust (`windows-rs` for shell integration).
- ~~UI stack: **Tauri 2 + Svelte**~~ — *superseded by GPUI (UI framework, phase 8, 2026-12-09); the WebView2
  mitigations below no longer apply, the rules on polling, heavy work and the UI thread still do.* (Chosen over
  Slint for theming and widget flexibility, accepting higher WebView2 memory.) Mitigations were mandatory:
  - All windows share one WebView2 environment (single browser process).
  - Hidden windows suspend their webview (`TrySuspend`) and request low memory target level.
  - No JS polling or idle animations; Rust pushes events, the UI only reacts. The one exception is the optional
    moving background, which Windows' compositor runs without waking Zuno (Personalization › Material).
  - Heavy work (app indexing, icons, window placement) stays in Rust.
  - The UI thread never waits on a worker: no lock is held across a call that can wait for another
    thread (window titles are read with `InternalGetWindowText`, which sends no message; Zuno's own windows
    are skipped when enumerating app windows; other apps' windows are shown with `ShowWindowAsync`), and
    commands that rebuild the hub state are async. A worker holding the running-sets lock while
    `GetWindowTextW` waited on the UI thread, which was waiting for that lock, froze the window ("Not
    responding", fixed after owner feedback round 3).

## UI framework
- **GPUI replaces Tauri 2 + Svelte + WebView2** (owner approval after the Phase 0 spike, `spikes/gpui/FINDINGS.md`).
  Supersedes the Platform UI-stack entry above and its WebView2 mitigations: since phase 8 (2026-12-09) the GPUI
  app is the only app and Tauri, Svelte, Node and WebView2 are gone. Why: every
  measured number beats the Tauri build (cold start 190–300 ms vs 456–489, hotkey → dock pixels 24–26 ms vs
  35–59, 26.5 MB vs 40–44 MB private working set, no 50–127 MB spikes, a desktop widget costs ~1 MB instead of
  a WebView, 120 Hz motion), and desktop widgets become cheap enough to ship.
- **Pin**: `gpui-pre` / `gpui-pre-platform` `=0.3.16` (zed@344bcda, the snapshot `gpui-component` 0.13 builds on;
  upstream `gpui` 0.2.2 is frozen). Rust **1.100** via the root `rust-toolchain.toml` (Zed tracks the newest
  stable). Pre-1.0 API: upgrade one snapshot at a time, together with `gpui-component` and the patch.
- **Carried patch**: GPUI's Windows backend redraws every window on every vsync. `patches/gpui-pre-windows-idle.patch`
  implements `PlatformWindow::frame_waker` so the vsync thread sleeps without frame demand (idle CPU 0 ms
  instead of 0.8–2.7 s per 45 s). The patched crate is committed in `vendor/gpui-pre-windows` and wired with
  `[patch.crates-io]`; `scripts/vendor-gpui.ps1` rebuilds it from the crates.io source + patches and `-Check`
  verifies the committed copy. Offer `frame_waker` upstream; re-check the patch on every GPUI upgrade.
- **Backdrop patch** (`patches/gpui-pre-windows-backdrop.patch`): clears legacy `WCA_ACCENT_POLICY` and uses
  Win11 `DWMWA_SYSTEMBACKDROP_TYPE` (including `DWMSBT_TRANSIENTWINDOW` for Acrylic). GPUI's
  `WS_EX_NOREDIRECTIONBITMAP` composites the backdrop with the hub's 1 px bottom frame margin (`cyTopHeight = 0`),
  so DWM never paints native caption buttons behind the custom titlebar.
- **Topmost patch** (`patches/gpui-pre-d3d11-topmost.patch`, one argument): GPUI's renderer takes the upper of the two
  composition slots a window has instead of the lower one, which leaves the lower one for the hub's materials. Without
  the patch composing fails and the system backdrops are used, so no default look depends on it. The crate is vendored
  in `vendor/gpui-pre-d3d11` by the same script.
- **Strangler migration** (`docs/migration-gpui.md`): `crates/zuno-shell` owns GPUI and all Win32 glue behind a
  Zuno API (window kinds, regions, hotkeys, tray, single instance) so GPUI churn stays in one crate;
  `zuno-core` stays UI-agnostic. The Tauri app kept shipping until phase 8 removed it.
- The collapsed dock's micro notch stays the native layered window of `zuno-core` (as in the Tauri dock)
  instead of becoming a GPUI window: it already costs nothing idle, hit-tests on its own alpha (the invisible
  edge band), hosts the dock's one-shot timers and needs no GPUI frame to appear.
- Components live in `crates/zuno-ui`, drawn with Zuno's tokens; from `gpui-component` 0.13 only its headless
  core (`gpui-base`: text input engine with caret, selection and IME) is used, not its styled widgets.
- DPI awareness: GPUI's `windows-manifest` feature (always on through `gpui-pre-platform`) embeds a manifest
  with per-monitor v2 awareness, Windows 10/11 compatibility, common controls v6 and `asInvoker`; Zuno cannot
  add a second one, so `resources/windows/zuno.rc` only adds the icon and version info.
  `zuno_shell::init_process()` still sets the awareness for builds without that manifest.
- **Fast debug workflow**: `[profile.dev]` compiles external dependencies at `opt-level = 2` with `debug = 0`
  and workspace crates with `debug = "line-tables-only"`, linked via Rust's bundled `rust-lld` (`lld-link`
  flavor) in `.cargo/config.toml`; `scripts/dev-run.ps1` handles incremental rebuilds, `-Watch` on `crates/`,
  and `-Isolated <tag>` dev sessions. In debug builds (`#[cfg(debug_assertions)]`), built-in themes and locale
  dictionaries read from `resources/` on disk (`ZUNO_DEV_RESOURCES` or `<workspace>/resources`, falling back to
  embedded JSON on missing or malformed files) and hot-reload live via `ReadDirectoryChangesW` (0% idle CPU,
  compiled out of release builds).

## App structure
- Zuno starts by showing the **dock**. On first run it also opens the **main window**.
- Afterwards the main window opens from the dock's Open Zuno button (or a hotkey), anchored under the dock until the user has a placement, then where they left it. The button and the hotkey work like its taskbar button: they minimize the main window when it is the active window, and open, restore or bring to the front a hidden, minimized or covered one. Close (and Esc with nothing left to close) hides it back to the dock, with no taskbar button while hidden.
- The main window works like the Windows Start menu "Pinned" grid: apps and **sets shown as
  folders** (2×2 mini-icon tiles). Opening a set expands it in place with its actions.
- Base structure: **W10 (apps + widgets)**, made dynamic: the Pinned grid and the widgets panel always show
  (the panel expanded or folded into an icon rail, never hidden: widgets are part of the app); Recent and the
  All apps list are optional sections.
- Opening a set shows it **on top of the window**, like a Windows 11 Start folder (inline rename: clicking the centered title edits it in a box of the same size, no pencil,
  Launch set, Edit layout; both buttons since removed, see Set folders under Sets). Supersedes the in-place
  expansion above.

## Sets
- Creating a set starts an in-memory draft, including any initial app. Save or Enter commits the
  name. Cancel, Escape and outside clicks discard edits. A new set stays out of the dock until the
  user picks **Add to dock** in its context menu (owner, 2026-12-26). Rename uses the same centered editor.
- Deleting even an empty set requires confirmation. The hub offers one Undo for the last deletion,
  including the saved layout, pin, dock position and Run a set references.
- A set behaves like a folder of launchable items (apps, folders, scripts).
- "Launch set" opens every item at once. Before first launch the user defines each
  window's position in a **layout editor** with a window preview and snap guides
  (similar to Windows Snap Layouts). Must support **multiple monitors**.
- Window detection after launch is **event-driven**: WinEvent hooks installed only while a launch
  is pending, removed afterwards; set items launch **concurrently** (S1).
- M4 layouts store, per item, the visible frame (DWM extended frame bounds) relative to the monitor work
  area in physical px, the monitor's DPI and its `QueryDisplayConfig` target device path. On launch a
  different DPI scales the rect, a missing monitor falls back to the primary one, and the rect is kept
  inside the work area. "Save current layout" matches each item to its open window (the window Zuno
  launched for it, Explorer windows by folder title, apps by identity); items without one keep no position.
- Launching a set re-places windows Zuno itself opened for that set that are still open, and opens the
  rest; other windows of the same app are left alone. Items sharing an identity launch one after another,
  everything else concurrently. Detection: process tree → console host (scripts; it wins over a Terminal
  entry that shares the WT process) → new window with the item's identity → after 1 s, an existing window
  brought to the front; timeout 15 s; each placed window is watched for 2.5 s. Results: placed, clamped
  (the app kept its own size), opened without position, failed.
- **What a set is for** (owner, 2026-12-24): keeping the dock organised. It is not a list of apps to keep open, so no
  surface presents its closed apps as missing; opening them all is an occasional action, kept discreet.
- A set is **running** while at least one item has an open window. The Running sets widget shows it; the hub
  section with "Re-arrange" strips was removed (owner feedback round 3) and the dock has no Launch action.
- Chrome, Edge and VS Code may restore several session windows per launch: new windows of such an item
  that appear within 8 s of its first one are placed at the item's saved position too (best effort, not
  watched); other apps keep the one-window rule.
- Multi-monitor with mixed DPI and 125 / 150 % scaling are not yet verified live (spikes ran on one
  1080p monitor at 100 %); they must be checked before M3 (dock) and M4 (sets) are closed.
- **Set folders** (1.0, design row «12 · Set folders»): the hub's **set folder overlay**, not a widget: it has no
  dock well, rail icon, panel or desktop card, or settings page. It shows **title, subtitle and apps — no Launch
  set button, no Edit layout / ⋯ buttons, no footer**. The Running sets widget is a separate thing.
  - Launching a set is the Zuno actions key **Run a set** (no play button on the folder).
  - **Edit layout** moves to the right-click menu: on a set tile in the hub (Open, Edit layout, Delete set) and
    anywhere on the open folder (Edit layout, Delete set), also with the Menu key on the focused title. An
    item's own menu (Open, Remove from set) still wins when right-clicked.
  - Folder metrics follow the design: 394 px wide, 20 px padding, four 84 × 78 tiles 6 px apart, 30 px icons.
    The + tile stays in the grid (the only way to add folders / scripts to a set from the folder).

## Docks
- One dock by default; users can add more (no hard limit).
- A dock can switch its content quickly between sets via **sections/tabs** instead of
  needing a new dock.
- Floats above other windows (does not reserve screen space).
- Snapped to a screen edge by default; can be freely positioned anywhere.
- Docked look: notch-style shape with concave "shoulders" where it meets the edge (top, bottom,
  left, right). Bottom dock grows out of the taskbar. Floating look: regular rounded flyout.
- Auto-hide collapses the dock into a small notch on its edge (or fully invisible, configurable).
- Shape (v6, updated for E1/E5/E6): default **E1 Tight notch** (`tightNotch`: concave shoulders 10 px, outer
  bottom corners 10 px, 0 px top gap); alternatives **E5 Floating island** (`floatingIsland`: detached pill
  6 px below the screen edge, 0 px shoulders, 16 px corners on all four sides) and **E6 Flush tab**
  (`flushTab`: 0 px shoulders dropping 90° from the screen edge, 16 px bottom corners). All fit cleanly at the
  40–72 px taskbar height.
- Hidden state must be subtle: default **micro notch** (~56×8 px); alternatives hairline or
  invisible hot zone. Reveal (v9): hidden → expanded, with no intermediate peek stage.
- v9 height: the dock body is as tall as the Windows 11 taskbar (48 px at 100 %). The real taskbar
  thickness is read with `SHAppBarMessage(ABM_GETTASKBARPOS)` and converted to logical px (40–72 px
  accepted, else 48), so it matches at 125 / 150 % too. Content is scaled to it: 32 px Open Zuno button, 36 × 40
  app slots with 24 px icons (like the taskbar), 34 px media card.
- Dock content structure: **P10 modular slots** (section, apps, media). Left cluster: **L2** (`LEFT = 50 px`) — the Open Zuno
  button (borderless `apps` glyph, 20 px in a 32 px slot, same glow as the app slots) + a 10 px vertical
  column of uniform circular pagination dots (6 px active with glow, 4.5 px inactive, 4.5 px gap; above three sets
  show previous, active and next with wraparound); the section name shows in a tooltip; click a dot
  to switch. The wheel, a two-finger touchpad scroll or a finger swipe anywhere on the dock body also switches
  (owner, 2026-12-12; it used to work only over the left cluster): one section per wheel notch, one per pan
  however long or fast (inertia included), so a touchpad never runs through every set; over the Music well
  the wheel keeps changing the volume (one step per notch or per 40 px of pan). There are no right-hand actions: the Open Zuno and Launch set buttons were removed
  (owner feedback round 3), so the row ends with the apps or the media card and both ends keep the same inset.
- Brand mark (owner, 2026-12-25; replaces the blue Frost `Z`): a rounded white `Z` ending in the yellow dot of an
  open app, on an orange, pink and violet tile. It keeps its own colours in every theme, so it is told apart at a
  glance. Sources in `resources/brand`: `zuno.svg`, and `zuno-small.svg` drawn on the pixel grid for 24 px and less;
  `scripts/build-icon.py` builds `resources/windows/zuno.ico` from them (executable, tray, installer, shortcuts).
  The title bar draws `zuno-small.svg`. The dock left cluster still uses the `apps` glyph.
- The dock slab is made of the **material chosen for the app** (Personalization › Material), composed by Zuno and cut
  to the live outline. DWM's own backdrops ignore `SetWindowRgn` and would fill the whole window rectangle (S2), so
  they are never used here. With Solid, or when the material cannot be shown, it is the v9 theme surface: one vertical
  gradient from surface solid at the screen edge to surface top over the full dock height, shoulders included.
- Dock depth (v11, **D2 · Glass slab, recessed wells**; D1 layered slab and D3 floating layers rejected): the
  slab keeps the v9 gradient plus a 1 px inner rim light (`highlight`) along the whole outline and a soft sheen
  on its lower half (`sheen`: `#FFFFFF2E` Frost, `#C7D2FE14` Midnight); one soft outer shadow (0 12 32) painted
  by the shadow window. App icons float up (`drop-shadow` 0 1 1 contact + 0 4 6 soft). Dock widgets are
  **recessed wells** carved into the slab (`well`: `#E0E5EC` Frost, `#0A0F1F` Midnight; inset 0 2 4 shadow at
  the top, 1 px `highlight` lip at the bottom, 8 px radius, 34 px tall). Separators are engraved (1 px rim +
  1 px highlight). The media well shows a blurred glow of the artwork (artwork as background, blur 18,
  45 % Frost / 60 % Midnight, clipped to the well), computed once per track change. Rim and sheen are an extra
  `shape()` clip layer (inset box-shadow does not follow the clip-path corners). The only idle motion is the
  optional moving background. The soft shadow is left out under a see-through slab.
- Dock widgets (v11): besides the media card, two compact wells: **next subscription renewal** (clean circular
  logo without a cycle ring, name, days and price, then what is left this month; hover opens the calendar) and **running set** (emblem, name
  and the icons of its apps, the open ones lit). They reuse the Subscriptions and Running sets data of the hub widgets.
  They show only while the hub has the matching widget; the running well shows the dock's own set when it is
  running, else the first running one. Data comes with the dock state (event-driven, only while visible).
  Tokens `sheen`, `well` and `wellGlow` (artwork glow opacity) exist in every theme.
- Well previews (every widget kind: Music, Focus, Open apps, Discord, Agent usage, Zuno actions, Game reminders, Agents,
  Subscriptions, GitHub) share one lifecycle (`dock/flyout.rs`) and one unified trigger mode
  (`dock.previewMode`, configured in Settings › Dock): **Fast** (`120 ms`), **Normal** (`400 ms`, default — Windows 11
  taskbar standard), or **Click only** (`click`). In hover modes (`fast` / `normal`), hovering any preview-enabled well
  from cold waits the configured intent delay (`dock/tokens.rs` `PREVIEW_FAST_MS` / `PREVIEW_NORMAL_MS` on one shared
  timer) before opening, while gliding to another well while any preview is already open/visible waits a short
  switch delay (`PREVIEW_SWITCH_FAST_MS` 80 ms / `PREVIEW_SWITCH_NORMAL_MS` 150 ms, kept below `LEAVE_GRACE_MS`); each kind keeps its leave grace (`250 ms`, or `300 ms` for the wider Open apps and Zuno actions wells) and
  stays open while the pointer is on the preview. In **Click only** mode, hovering never opens or auto-closes previews
  (Game reminders still pauses rotation on hover); clicking any preview-capable well body toggles its preview (preserving
  all interactive sub-controls like media transport, focus pause/stop, reminder done, agent allow/deny, GitHub re-run,
  and action keys), clicking non-preview controls or empty dock background dismisses it, and the Discord preview header
  launches Discord directly. Only one preview is open at a time. Open (2026-12-14,
  tightened 2026-12-15): a 9 px dot in the preview surface shows just below the well (`fast` × 0.2 ≈ 38 ms), drops to
  the card's top on a tight spring (`fast` × 0.55 ≈ 105 ms, 8 % overshoot) and, on the way back
  (65 % into the drop), grows into the card (`fast` × 0.75 ≈ 142 ms, 2 % overshoot): width and height from the
  dot, corners from fully round to 10 px, centred on the well with the usual screen clamping, shadow growing in;
  the content fades in over the last 40 % (≈ 210 ms in all). Close (`fast` × 0.75 ≈ 142 ms, no bounce): the
  content leaves in the first 35 %, the card shrinks back into the dot in the first 60 %, and the dot rises into
  the well from 45 % while it fades out from 40 %. Coming back during a close reverses it from where it is, with no
  new dot. Lengths and bounces are tokens (`dock/tokens.rs` `preview`); reduced motion shortens them and takes the
  bounce away. The open waits, as a clear dot, until the dock window has grown to hold the card and what its spring
  passes it by (at most 100 ms; also with motion off, so it never shows cut for a frame), so its motion starts on a
  frame that is seen. A close always
  runs to its end: when the dock collapses (auto-hide) the card fades out during the collapse instead of vanishing
  with its first frame, and a label (T1/T3) slides away under a preview that takes over instead of being dropped,
  also on collapse. While the card moves the window region holds both its last and its new frame, so a glide never
  clips an edge of the frame still on screen. Moving to another well
  never closes and reopens: **one card** (2026-12-13) glides to the new well and takes the new preview's width and
  height (`fast`, enter) while the old content fades out inside it (`faster`) and the new one fades in a beat later,
  clipped to the card, so two cards are never on screen. Each kind lays out only its content; the shared card draws
  its background (one preview surface for every kind, `gradients.preview`, since 2026-12-13; the Focus scene keeps
  its sky), 10 px corners (Focus too: its 16 px corners jumped during the glide), `cardStroke` ring, top highlight
  and the popup shadow (0 10 28 `shadowPopup`). Previews are 260 (Music, Focus, Discord, GitHub) or
  300 px wide with 12 px padding.
  Every preview sits one 8 px gap under the dock, centred on its well and kept 8 px inside the screen. While one is on
  screen in hover mode, moving to the next well uses the short warm-switch delay instead of the cold intent delay. Frames run only while a value moves; motion
  off or Windows animations off make it instant.
- The dock window (2026-12-13) covers only what the dock draws: the dock plus 190 px each side and 48 px below for
  tooltips and previews (an overlay that needs more grows it), and down to an open preview's shadow while one shows.
  It grows at once, gets shorter once nothing moves and narrows only while the dock is hidden (a moved window shows
  its last frame at the new place until the next one is presented, so the dock would jump). Layout happens on a
  canvas the size of the monitor drawn shifted by the window's offset; pointer positions are shifted back. Before it
  was as wide as the monitor and as tall as the tallest card any widget could open (433 px), so window captures held
  half the desktop and DWM composed all of it. The window region (`SetWindowRgn`) clips what is drawn, so it holds
  each card's whole shadow (2.5 sigma); everything else of the window lets clicks through.
- Shadows are CSS shadows: `zuno_ui::theme::box_shadow` passes half the CSS blur to GPUI, whose blur radius is the
  gaussian's sigma (CSS blur is two sigma). Passed as is, every shadow spread twice as far as designed, and the dock
  previews' shadows were cut by the window region into a dark rectangle.
- The collapsed dock is a **native layered micro-notch window** (no webview) that doubles as the
  hover hot zone. No global mouse hook, no polling (S2). *Tauri era, superseded by the GPUI dock:* the dock webview window stays shown with a
  live page and an empty region while collapsed (low WebView2 memory target, no suspend): hiding and
  suspending it made every reveal wait for WebView2 to present fresh frames, so reveal motion ran unseen
  and the dock could look stuck on the pill (MVP feedback).
- *Tauri era (superseded by the GPUI dock, `docs/migration-gpui.md` phase 4):* M3 dock window: as wide as the primary monitor and 124 px tall (`DOCK_WINDOW_HEIGHT`), transparent (per-pixel alpha), stripped to a bare `WS_POPUP` tool window (`prepare_dock_window`) with uxtheme disabled (`SetWindowTheme("", "")`), DWM non-client rendering disabled (`DWMNCRP_DISABLED`), a Win32 subclass returning `MA_NOACTIVATE` on `WM_MOUSEACTIVATE` and swallowing `WM_NCPAINT`/`WM_NCACTIVATE`/`WM_NCUAHDRAWCAPTION`/`WM_NCUAHDRAWFRAME`/`WM_ERASEBKGND`/`WM_NCCALCSIZE`, and `bRedraw = false` on `SetWindowRgn` so `uxtheme`/`DefWindowProcW` never paints the classic Aero Basic caption behind the concave shoulders. Closing the main window does not collapse the dock while the pointer is still on it (auto-hide collapses naturally after pointer leave). The page draws the shape anti-aliased as **one element**: a single `clip-path: shape()` outline
  (shoulders, body and corners) over one gradient, so the shoulders can never differ from the body (the
  earlier body + radial-gradient shoulders drifted apart: the body's solid band was dropped and the
  shoulders stayed flat, leaving a seam). Widths, shoulders and corners are snapped to device pixels so
  the clip keeps crisp straight sides at every interface size; no CSS `mask` is used. The page reports the shape; `SetWindowRgn` only limits hit-testing, grown 2 px
  outside the drawn edge so it never cuts it. The soft shadow is a separate **click-through layered
  window** painted from the same geometry, so the shadow never swallows clicks and is never cut.
- Dock sections are the sets listed in `dock.sections` (in order; new sets are not added on their own); with no sets
  the dock shows the pinned items as one section. The active section is remembered.
- Dock app slots: click launches, or focuses the app's window when it runs (minimizes it when it is
  already in front, like the taskbar). Running/active state is computed only while the dock is
  visible (window WinEvent hooks installed on reveal, removed on collapse).
- Dock hotkey is separate from the main window's: default **Ctrl+Alt+D** (`dock.hotkey`).
- Reveal (v9, replaces the peek sequence): resting on the notch for a 60 ms dwell, a click on it or the
  hotkey grows the notch straight into the expanded dock; there is never an intermediate pill. The dwell
  is armed once per visit and checked in Rust against the notch window, so a pointer that only crosses
  the edge does not open the dock; leave is decided from the drawn geometry. Show (2026-12-14, tightened 2026-12-15;
  every reveal: startup, notch, hotkey, settings and fullscreen changes): a small capsule (its body one dock height
  wide, 90 % of the dock's height, round ends) fades in at the dock's centre in 70 ms and stretches to both sides on a
  tight spring (`normal` × 0.9 ≈ 252 ms, passing the full width by 2 % at half of it, settled at the end); the
  content fades in cleanly as a unit from 40 % of the stretch over `fast` (no per-control staggered jump/bounce),
  clipped to the live shape and kept clear of its round ends, so nothing ever shows outside the capsule; the window
  region holds the widest the spring gets. Width resizes and the slides of the row use `fast` enter (190 ms, no
  bounce). The capsule is
  drawn clear first and the stretch's clock starts on the next frame (at most 100 ms later), so a slow first frame
  at startup or after a reveal never eats the start of the motion; a width change meanwhile waits for it. Hide is the quick
  reverse without bounce (`fast` × 1.05 ≈ 200 ms, standard ease): the content is gone by half of it while the shape
  shrinks back into the centre capsule, which fades out over the last 45 %; then the native notch returns. It does
  not slow auto-hide down (before: ≈ 330 ms in two beats into the notch); an open preview closes meanwhile and the
  dock waits for it to end. Spring and lengths are tokens (`dock/tokens.rs` `show`, `motion::Spring`); reduced
  motion makes them 60 % and takes the overshoot away, motion off makes both instant. An empty section still shows the whole dock with a borderless icon-only `+` slot (`plus` glyph, `38 × 40 px` matching an app slot so empty sets never resize the dock); dock controls avoid inline text labels and native Windows `title` tooltips in favor of one custom label positioned below the dock (reported in `SetWindowRgn` `extra` so it never clips while gliding). The label's look is a Settings › Dock choice (v12, `dock.tooltipStyle`; the floating halo text of round 4 and the accent-edge card T2 were rejected): **T1 Drip** (default) — the slab flows down from the hovered control into a short tab with concave fillets, painted in the exact colour of the body's lower edge (token `dock.edge`: `surfaceTop` under the full sheen, in every theme; 2026-12-13, the earlier darker joint blend stood out on the dark themes) with the same 1 px rim and a shadow that never reaches above the joint, so it reads as one outline. It slides out from under the body on show (`fast`, enter) and back under it on hide (`faster`, exit), with no fade or scale: its frame clips it at the body's lower edge, and the window region keeps it until the exit ends. Moving to another control never hides the label: it outlives its control for 140 ms and glides to the next one, easing its position and width (`fast`, enter). T1 Drip always remains an attached drip tab clamped strictly to the dock's straight bottom edge `[lo, hi]` (even mid-glide); on narrow docks it drops secondary detail first, tightens horizontal padding down to `5 px` inside the fillet, and ellipsizes the label cleanly if it still exceeds the flat bottom edge; **T3 Capsule** — a small piece of the dock 8 px under the control (its slab gradient, sheen and rim; crisp `faster` enter from 85 % scale, no overshoot); **T4 Inside the dock** — an app's name appears under its icon in the slab, the icon lifts 4 px, the next neighbours slide 10 px aside, shrink to 0.88 and dim to 75 %, the ones after slide 4 px, so the label (max 64 px, ellipsis) never collides; other controls use the capsule. Apps show only their name in every style; other controls keep their detail. The tab and capsule are reported in `SetWindowRgn` `extra`; the inline label needs none. Optional **T5 App card** (`dock.richCard`, off by default): resting 900 ms on an app grows a card from it with the name, window count and set, live window previews (DWM thumbnails registered on the dock window only while it is open; click focuses that window), New window / Open and Close all; the pointer has a 250 ms grace to travel into it, and moving to another app glides the card there while its contents change. Hovering app slots expands the icon smoothly to 1.12 (enter easing, no overshoot) with a subtle ambient glow and color boost; a held app sinks to 92 % and comes back when it is let go, never a repeated hop (see the motion entry below). While the dock grows or shrinks, pointer events, hover and tooltips stay off until every finite animation ends and then until the pointer really moves, so an item that slid under a still cursor does not light up. The notch fades to 85 % after 3 s by repainting its bitmap (never the window alpha, which would make the alpha-1 hot band click-through) and re-asserts its topmost place on every foreground change. "Hide over fullscreen" ignores cloaked windows and maximized resizable windows (they cover the monitor when the taskbar auto-hides). Animations follow the Windows "Animation effects"
  setting.
- Config adds `dock.tooltipStyle` (`drip` | `capsule` | `inline`, default `drip`), `dock.previewMode`
  (`fast` | `normal` | `click`, default `normal`), and `dock.richCard` (default false); all are filled by serde
  defaults with lenient fallback, no schema migration.
- Hidden style (M5): micro notch (default), hairline (44 × 3 px at 25 % ink, 3 px below the edge) or invisible
  (only the 2 px hot band). All three are the same native layered window, so the band stays the hot zone.
  "Show at the screen edge" off ignores the hover (the hotkey still reveals). Dock options apply live; turning
  auto-hide off shows the expanded dock at once, also when a fullscreen app closes.
- **Drag-to-reorder dock widget wells** (2026-12-16): widget wells reorder directly inside the dock via left-drag
  (`5 px` scaled threshold, preserving normal clicks on well buttons/controls and suppressing auto-hide, previews,
  tooltips and wheel switching while active). The dragged well paints above its siblings with its normal well styling,
  sibling wells make room on a spring (3 % past) using a strictly monotonic slot-center rule (zero ping-pong
  for mixed well widths), right-click cancels smoothly back, and drop settles into the final slot and saves to
  `dock.widgetOrder` (additive, leniently deserialized, portable, independent of `config.widgets` panel order; hidden
  or toggled-off dock widgets keep their relative slots).
- **Screen-width cap & chrome-free horizontal scroll** (2026-12-16): the dock outline is capped to the monitor width
  minus `SCREEN_MARGIN` (`8 px` scaled) on each edge, snapped to even device pixels, and reveal spring overshoot is
  clamped to `[0, screen_w]` so shoulders never clip off-screen. When content fits, behaviour is unchanged. When
  content overflows, the left cluster (`Open Zuno` + pagination dots + left divider) stays pinned while `[Apps + Wells]`
  scrolls horizontally inside a chrome-free clipped viewport (no scrollbar or fade chrome, 0 % idle CPU); hit targets,
  Music wheel bounds, and preview/card anchors clip cleanly to the visible viewport and close if scrolled out of view.
  While overflowing, horizontal wheel/touchpad/Shift+Wheel always scrolls the strip (touchpad pixels directly, discrete
  wheel notches eased over `faster`), vertical wheel switches sections over the pinned left cluster, adjusts volume over
  the visible Music well, and scrolls horizontally over the rest of the strip. Well drag-to-reorder operates in
  content-space and smoothly edge auto-scrolls when dragging within `28 px` scaled of either viewport edge.

- **Motion of the dock** (2026-12-25): one language. Things that enter decelerate, exits are shorter, springs are only for
  what the user moves, and every value heads for its target from wherever it is, so nothing jumps when it is
  interrupted. Frames are requested only while a value runs.
  - **Touch** (`dock/touch.rs`): every control answers on the press, not on the click: apps sink to 92 %, glyphs and
    dots to 88 %, wells veil their content. The hovered app grows to 1.12 and rises 1.5 px, and the two beside it lean
    30 % of that.
  - **Changing set** (`dock/slots.rs`): the old icons leave in 84 ms towards the side opposite to the new set, then the new
    ones roll in from the side of its dot, 14 ms apart for the first six. The two are never legible at once (a crossing of
    both was tried and read as clutter). The dots turn with them.
  - **Launching**: the mark under the app stretches into the accent bar and breathes until its window shows, 4 s at most.
    A bouncing icon was left out (a repeated hop was already rejected). With reduced motion the bar is still.
  - **Row** (`dock/strip.rs`): a new well opens in the room the others make, one taken away fades where it was with its
    last content, and a dragged one is lifted (shadow) over an outline of the slot it will fall into.
  - **Labels, menus, app card**: the words of a label cross while it glides, and the widget menu and the app card come down
    8 px out of the dock and go back up.
  - Left out because every pointer move would redraw the row: icons that magnify by distance, and a light under the
    pointer on the wells (measured in a debug build: sweeping the dock went from 25 % to 31 % of a core, for something hardly seen).

## App window
- v6 window design (V1–V4) approved as is.

- Main window: undecorated, resizable and maximizable Mica window (`860 × 474` default with widgets expanded, min `580 × 400`, shown in the taskbar while visible) with a 34 px frameless titlebar hosting Minimize, Maximize/Restore and Close (hides) controls. Esc closes the innermost layer first (menu, picker, set, search) and hides Zuno when nothing is left. Opening the window focuses no control, the search included (owner feedback): it takes focus on a click, on typing anywhere (which focuses it) or through a Zuno action's Search; arrows move focus spatially across tiles and rows; search results and the set picker rank most-used (`recent.json` launch counts) and most-recent apps first.
- No window border (owner feedback): the main window draws no stroke, no top light edge and no corner radius
  of its own, and DWM draws no border line. The edge is the content, the Windows corners and the DWM shadow
  (popups, menus and dialogs keep `windowStroke` + `highlight`). The client area is the whole window: with a
  side frame, Windows 11 shows the bare backdrop on a 1 px strip around it. The resize border is therefore
  6 px inside the left, right and bottom edges, and a 1 px DWM frame margin keeps the shadow of square windows.
- Home uses a headerless Pinned grid and a single bottom bar beside the widgets panel. Search fills the
  space before three 34 px icon buttons (Recent when enabled, All apps and Quick settings). Recent opens
  upward for about four rows, scrolling the rest. Selecting Recent during search clears the query. Down from
  search reaches the first result and Up reaches the nearest row above. Names and empty messages use the
  primary body text (14 px at 100 %). Right-clicking empty space in the Pinned grid, including gaps and unused
  space below tiles, opens a context menu at the pointer within window bounds. Menu or Shift+F10 with Home
  focused opens the same menu. Tiles keep their own menus. The grid menu offers New set, Pin a folder, Pin a script and
  checks for Recent and All apps (A–Z). All apps opens as a right-hand column beside the Pinned grid.
  Toggling it, clicking Back, typing into search or pressing Esc closes the column.
- The window size is the user's (owner feedback round 3). Defaults: 860 with the panel, 660 with the rail
  (440 px workspace plus the 34 px titlebar). Expanding or folding the panel only adds or removes the panel's
  width difference (200 px × interface size) from the current width: one native motion of the right edge, the
  left edge fixed (it only moves, in the same motion, when the work area has no room). Before the window moves,
  the page holds the left column at its width and lays out the final panel or rail inside a slot that fills the
  rest, so nothing reflows and the panel is revealed or covered by the moving edge; Rust signals the end
  (`zuno://main-resized`) and the column is released. A maximized window keeps its size and the page reflows.
  The fixed-width widgets panel (`280` / `80` px) keeps a 34 px header and its directional chevron (`<` folds,
  `>` expands) as the only toggle. The size and position (restore bounds and maximized state, physical px with
  the DPI scale) are saved on hide and quit in `mainWindow` (local, never exported or replaced by import/reset)
  and restored at start inside the nearest work area; the first open anchors under the dock.
- Pinned tiles glide (FLIP) only when the tile list changes (drag, move, pin, unpin), never after a width
  change: animating a reflow from the old layout made tiles fly across the grid and snap back. Drag works from the 34 px titlebar and empty header, widgets panel and settings areas. A press on a scrollbar always scrolls, also
  when its container is a drag region (the Settings content was: dragging its scrollbar moved the window). Recent shows as rows with a relative time.
- Settings (v8): **SA + SC**. Settings is a view inside the main window (SA: back arrow, nav list General /
  Dock / Apps / Backup / About, Windows 11 setting cards), so it adds no window or WebView2 renderer. The gear
  opens a quick flyout (SC: Start with Windows, Auto-hide dock, Language, "All settings" → SA). The standalone
  settings window (SB) was rejected.
- M5 settings: the view fills the window at its current size (opening or closing it never resizes the window;
  the window minimum, 580 × 400, is the view's minimum). Pages: General (language, start with Windows, theme read-only, both
  shortcuts as key chips with an edit button that records a new one), Dock (auto-hide, hidden style, edge
  reveal, fullscreen, Sections drill-in with a toggle per set), Apps (refresh catalog, installed count, All apps
  section toggle), Backup (export, import, reset with an in-window confirmation) and About (version, project
  page `https://github.com/Morphy137/Zuno-Launcher` opened in the default browser, settings folder, icon credits).
- Quick flyout rows toggle on a click anywhere on the row; "Language ›" swaps the rows for the language list
  inside the same flyout. Esc closes the innermost layer (dropdown, recording, dialog, Sections, settings).
- Shortcut changes are validated by registering them: Zuno's other shortcut is a conflict, a shortcut Windows
  refuses is "used by another app"; the old one stays in both cases.
- Motion uses the `--zuno-motion-*` tokens and only runs during interaction. Tokens: faster 120, fast 190,
  normal 280, slow 380 ms; enter `cubic-bezier(0.22, 0.9, 0.32, 1)`, exit `cubic-bezier(0.55, 0, 0.8, 0.4)`, spring `cubic-bezier(0.22, 1.15, 0.36, 1)` (softened 2026-12-15; reserved for tactile state changes like toggle ON/OFF slides, drag-reorder FLIP, and the music tonearm), bounce `cubic-bezier(0.22, 1.22, 0.36, 1)`. Hover states never bounce, lift, or slide horizontally (no `+2 px` row slides or `-1 px`/`-3 px` vertical lifts; subtle scales use `enter` without overshoot: dock transport/focus buttons 1.10, pagination dots 1.20), and structural panels/accordions (Settings layer, sub-pages, All apps column, Quick settings swap, collapsible `Section`) open with `fast` enter (190 ms, no overshoot).
  The main window has no motion of its own (owner feedback: the custom curtain felt foreign): it opens, closes,
  minimizes and restores with Windows' own window motions, Mica, the DWM shadow and the Windows corners intact, and
  its content does not animate in. It keeps `WS_CAPTION`, `WS_SYSMENU` and `WS_MINIMIZEBOX` (with `WM_NCCALCSIZE`
  making the client area the whole window, so no caption shows): Windows animates only windows with a caption, and
  only then does a click on the taskbar button minimize the active window. DWM transitions stay enabled for it (only
  the dock, its shadow and the desktop widgets disable them). Windows plays its open motion only on a window's first
  show, so every open (hidden → shown) goes through the restore motion instead: the window is shown minimized (no
  motion, its taskbar button appears) and restored, coming up from its taskbar button. Close plays the native fade-out.
  Tiles raise onto a card and expand the icon to 1.1 on hover (no lift, no overshoot; set folder tiles keep their inner 2×2 box steady on `card` fill and `card` shadow without inner hover lighting) and play the same single press as the dock on click; colour transitions (`zuno_ui::style::mix`) interpolate in premultiplied alpha space (`Button::Secondary` and `Dropdown` hover from `control` to `controlHover`, popup menu/picker rows use `subtleHover`) so dark themes never flash mid-transition or drop alpha; sections, set overlay, All apps, settings,
  dialogs, menus, and the quick flyout scale their motion by action impact using the same tokens. Menus, dropdowns,
  the ⋯ and widget pickers and the quick flyout fade in quickly while they slide 8 px out of their anchor and
  scale up from it, and reverse faster on close; a dropdown opens anchored below its trigger (flipping above only
  on overflow) with a right-aligned accent checkmark rather than an over-button offset or left accent bar, and
  closes on window deactivation; dialogs scale in from 94 %
  over a scrim that fades in with a 3–4 px backdrop blur. A set folder opens like a Windows 11 Start folder: the
  popup grows out of its tile (uniform zoom plus a clip to the tile's shape, so nothing stretches) over a dimmed,
  blurred hub and folds back into the tile on close. No overshoot on any of them; only transform, opacity, clip
  and the scrim blur animate, and nothing runs once they end. Personalization › Motion (or the Windows
  "Animation effects" setting when it follows Windows) turns all of it off.
- The search field stays completely neutral while unfocused (subtle `stroke` ring, tertiary magnifier, no glow or
  bottom bar) and blurs to the hub root on an outside click; while focused it brightens (`fieldFocus` token) with a
  subtle tinted border, a crisp accent bottom bar, a soft blurred outer glow and the magnifier in the accent, all
  eased; no browser outline. Closing overlays, menus, quick settings or settings returns focus to the hub root rather
  than highlighting the search field.
- Every scroll area (Settings pages, hub lists, the dock) takes the mouse wheel, a precision touchpad and a
  finger drag. Touchpad and touch go through Direct Manipulation in the vendored GPUI backend
  (`patches/gpui-pre-windows-wheel-touch.patch`): frames are pumped only while a gesture runs or glides, so idle
  CPU stays at zero. A finger on a caption or resize edge keeps the native drag; a tap is still a click.
- Zuno pages behave like app surfaces, not a browser: no default context menu, zoom, pinch or swipe
  navigation, and in release builds no browser shortcuts (refresh, print, find, back) or DevTools. App
  menus still open on right-click.
- Sets are always pinned as a folder tile (creating one pins it; deleting it removes the tile). Pinned apps,
  folders and scripts and sets share one ordered grid. Tiles reorder by dragging (pointer events, 5 px
  threshold; the dragged tile follows the pointer raised on its card while the others reflow with the spring
  token) and the order is saved on drop; Move left / Move right in the tile menu is the keyboard alternative.
- Apps can be hidden from All apps and search from their menu (catalog apps outside the Pinned grid);
  Settings › Apps lists them in a Hidden apps card with Unhide. A pinned app stays pinned.
- M4: "Edit layout" opens a compact layout panel inside the set overlay (each item's saved monitor and
  size, "Save current layout", "Clear position"); the visual layout editor stays post-MVP. "Launch set"
  places every window at its saved position and shows per-item progress on the tiles.

## Motion (hub)
- **One language**, all from the motion tokens: what enters decelerates (190 ms), what leaves is shorter (120 ms),
  springs are only for what the user moves. Lists that enter are staggered by an eighth of the entrance, up to six
  entries (`marker::cascade`). Everything retargets from where it is, so nothing jumps when interrupted.
- **One light per list**: the highlight of menus, dropdowns, All apps, Recent and the Settings pages, the raised part
  of segmented controls, the drop slot and the keyboard ring are one `marker` that glides from item to item.
- **Places**: a set popup carries its content out of its tile and back into it, a Settings page comes from its side of
  the list, a drill-in from the right and the way back from the left. Search results glide only along their row; one
  that changes row fades in there (tiles flying across the grid were rejected before). The rail
  and the cards are laid out at their final width while the panel folds, and the moving edge uncovers them.
- **Answers**: controls light on hover, give a pixel or a few percent while pressed, and an app that opens sends a ring
  out of its icon. A dragged tile leans towards its slot once it is near and slides into it when let go.
- **Cost**: the left side and every panel card are views of their own (`hub/part.rs`), so a frame redraws only what
  moves. Readings that creep ease only from a noticeable step (`gauge::jump`), and transitions nobody touched the hub
  for in two seconds run at 30 to 45 frames a second. Nothing runs for ever. Debug, the eleven widgets at Large: 12.9 %
  of a core before, 2 to 3 % after, 0.1 to 0.5 % without the live readings.
- Reduced shortens all of it to 60 %; Off makes it instant, with no ring and no stagger.

## Widgets
- **Visual direction** (owner, 2026-12-24): widgets inform graphically where they can (icons, rings, bars, charts) and
  keep text to what a graphic cannot say. Designs are attractive, never a plain list of labels and values.
- **Every visible change moves**: `zuno_ui::motion` has the shared pieces: `animate` with `Transition::data` for bars,
  rings and figures, `swap` for content replaced by other content (fade out, then in) and `rows` for lists whose
  entries come, go and change place. Motion off makes them instant; frames run only while something moves.
- **Live data** (`widgets/live.rs`): a feed calls `live::changed(kind)` and only the views showing that kind redraw
  (never `refresh_windows`). Surfaces report `live::set_shown(kind, place, …)`; a desktop widget covered by an app
  window does not count as shown (looked up 400 ms after window events, no polling), so its feed pauses or slows down.
- The widgets panel (v6 V1, restyled with the v9 tokens) shows widget cards from a registry; the config keeps
  which widgets show, their order and their settings (`widgets`, config v7). A kind appears at most once.
  Default: **Media, Running sets, Subscriptions**. The panel's + opens a picker of the registry; each card has
  a menu (Remove), also on right-click. Cards reorder by dragging (owner feedback round 4; Move up / Move down
  removed): the Pinned grid's feel, a 5 px threshold, the lifted card follows the pointer on an opaque fill, its
  slot stays as an accent drop indicator while the others reflow with the spring token, and the order is saved
  on drop. The rail's icons reorder the same way; Alt+Up / Alt+Down moves the focused widget. Collapsed to the rail (V4), the rail scrolls vertically, supports right-click widget menus on each tile, and renders each widget as a 48 × 48
  circular live tile with its hint as a tooltip (artwork in its progress ring, running dot + count, nearest renewal "3d");
  widgets that draw their own 48 px circular ring (Music, Subscriptions, Open apps, Focus, GitHub, Agents, Game reminders) skip the round card behind it, while compact grids/summaries (Running sets, Agent usage, Zuno actions) sit inside the 48 px circular card (owner rule: every rail tile is
  a 48 × 48 circle; Music always uses the circular cover/vinyl disc in the rail even when Look is Square; Open apps uses a circular center app tile; idle Agents and Subscriptions wrap their glyph in a 48 px circular track ring).
- **Music** (1.0, config kind `media` for compatibility; shown as Music): the Windows media sessions (SMTC)
  shared with the dock, event-driven. One worker thread watches them only while the widget is added; removing
  it stops the thread, and the dock has no media well without the widget. Cargo feature `media`.
  - **Followed player:** Spotify, YouTube Music, Apple Music, browser media or other apps, told apart by the
    session's app id. A playing session wins (the last started, or the highest priority when "switch to the
    player that starts last" is off); a pause never jumps to another player. A single player can be pinned,
    players can be left out, and priority is set by dragging (Alt+Up / Alt+Down).
  - **Look:** round artwork in a progress ring, square artwork, or vinyl; "Match player" (default) picks round
    for Spotify, square for YouTube Music and Apple Music, vinyl for the rest (the compact rail always stays circular
    with the 48 px progress ring and 36 px circular cover or vinyl disc). The accent comes from the
    artwork, the player's colour or one of five fixed colours.
  - **Surfaces:** dock well (artwork and the chosen buttons; title or artwork only as options) over an accent
    glow; a hover preview with progress and volume instead of button tooltips; the cover as the rail icon; a
    panel card (Small: cover, play / pause and progress; Medium adds previous, next and volume; Large is the round
    cover, the artwork or the turntable over every control); desktop cards (round, square, turntable) at S / M / L. Music
    cards have no ⋯ button: right-click or the menu key opens the menu. The preview names the song, then artist and
    album, and always has previous, play / pause and next, since the well may show only the artwork; its height
    comes from the artwork look and the progress / times settings, never from the track. The three desktop looks
    share one row of five controls.
  - **Position:** a press or drag on the progress bar (panel, preview, square and turntable cards) or on the ring
    (round card and preview) seeks on release, only when the player allows it. The chosen position stays shown until
    the player reports one, at most 1.5 s.
  - **Motion:** covers cross-fade, the accent and the title follow, jumps of the position glide (the normal tick does
    not animate), and starting or ending playback fades one state out before the other comes in. All of it takes
    `durationNormal` and asks for no frames afterwards.
  - **Volume:** the playing app's audio session (Core Audio), else the system volume; the wheel over the well
    changes it in 5 % steps (can be turned off). A click on the artwork or title opens the player (can be
    turned off).
  - **Cost:** progress ticks once a second and round artwork spins at 20 fps, only while playing and visible
    (not under other windows, not with motion off). Only desktop cards spin: the dock well and rail never do, nor the
    panel card (2026-12-25), since each frame there redraws the whole hub. The panel's volume is read when the player
    changes, on hover and at most every 15 s, off the UI thread.
  - A debug build started with `ZUNO_MEDIA_SAMPLE=<json file>` follows that scripted player instead of Windows'.
  - With no session the panel card says "Nothing playing" next to an empty record with the music glyph, and the
    desktop card shows the ring over the text, centered; the rail shows that same ring as a bare 48 px live icon (no card, no shadow), as the designed ring
    without progress or cover; the dock well hides unless "Hide when nothing plays" is off.
  - **Left out, no public Windows API:** like, lyrics, release year and output device switching.
  - Settings: Settings › Widgets › Music. Defaults are not written, so an untouched entry stays
    `{ "kind": "media" }`.
- Running sets (redrawn 2026-12-24): one tile per running set in the set's own colour, with its emblem and the icons of
  its apps, open ones lit and closed ones calm. No app counts: what does not fit is a "more" glyph. The dock's current
  set has a stronger tint, a ring and a solid emblem. Clicking an app brings it forward or opens it, clicking the set
  opens it in the hub, and "Open all" lives only in the right-click menu. Kept current by window WinEvents only while
  a surface shows it. Desktop heights: S 132, M 200, L 264. In the panel, Small puts up to three sets side by side (more
  are two columns), Medium and Large stack them, and Large ends with the sets that rest. With none in use the card is
  the user's sets as calm tiles that open them.
- Subscriptions: manual, local entries; the 1.0 model and surfaces are described under "Subscriptions 1.0" below.
- The expanded panel gives every widget one of three card sizes, saved in `widgetSurfaces[kind].size` (owner request
  2026-12-25; it replaced the one-line `compact` view, which became Small). Heights are the same for every widget
  (`WidgetSize::panel_height`): Small 84, Medium 178 and Large 272 px, a grid of 84 px units with 10 px gaps, so any
  mix of cards lines up. The size decides how much a card tells, never its height: Small is one graphic summary as in
  the "App · panel expanded" frames of the Widgets design page, Medium adds the main detail and Large the whole
  picture. Cards carry no title row. Folding the whole panel leaves the sizes intact.
  - **Resize:** the menu offers the other two sizes; dragging a card's bottom edge (a short bar shows on it while the
    pointer is over the card) gives a little and then snaps to the next size, saved on release; Alt+Shift+Down / Up does
    the same for the card that has the focus.
  - **Motion:** cards that are added, removed, moved or resized glide and their neighbours follow. Slots come from the
    known heights, not from the last frame's bounds, so nothing jumps. A dragged card takes a neighbour's place when its
    edge passes the neighbour's centre, so cards of different heights never swap back and forth.
  Return to panel in the desktop menu
  removes the desktop placement and enables the panel in one edit, preserving Dock visibility.
- **Desktop widgets** (phase 6, GPUI build; owner picked v13 **A — Card**): the theme's widget card on the
  material chosen for the app (on an opaque base with Solid) and a soft `0 4 12` desktop shadow, no ⋯ button and
  no title row. The card's own fill is thinned to 30 % over a material, which already is the card. Focus keeps its
  painted scene. Dragging a card or rail icon past the hub's edge (with a `28 px` scaled
  drag-out dead-zone hysteresis) turns it into a live ghost of the card that follows the pointer over every
  window; dropping it outside the hub moves it off the panel onto the desktop at that spot (preserving its Dock
  state), dropping it back over the hub cancels.
- **Independent widget surfaces & inactive retention** (config v10): each widget independently toggles its three
  surfaces — **Panel**, **Dock**, and **Desktop** — so a widget can live on any subset of them at the same time.
  - **Option A (inactive data retention):** turning off all three surfaces keeps the widget's saved entry and
    settings in `config.widgets` while gating every background service, watcher, feed and dock well on
    `widget_active` (0 % idle CPU when inactive). Settings › Widgets lists all available kinds with uniform
    `Panel · Dock · Desktop` pills, allows configuring a widget before enabling any surface, shows an
    "Inactive · settings saved" note when retained with all surfaces off, and provides an explicit destructive
    **Delete data** action inside each widget's settings header to wipe its saved entry.
  - **Surface-scoped actions:** the hub `+` picker toggles the Panel surface non-destructively (showing active
    Dock/Desktop or Saved tags). Only the Hub panel/rail right-click menu manages Dock and Desktop placement too
    (alongside Settings and Remove from panel); the Dock menu offers target edit, Settings and
    Remove from dock. The Desktop menu offers target edit, Settings, Lock / Unlock position, the two other
    sizes, Return to panel and Remove from desktop. Redundant per-widget dock-off controls (`Hidden` /
    `Never` / `dockTimer`) are removed from widget settings UI (serde variants stay backwards-compatible).
- A desktop widget is its own window (≈1 MB, 0 ms idle): bottom of the z-order, owned by the desktop so
  Win+D / Show desktop keeps it, no taskbar or Alt+Tab entry, never activated by a click. It shows the same
  card and body as the panel (one module per kind in `crates/zuno-app/src/widgets/kinds`), with Small (208 px),
  Medium (240 px, also used in the hub panel), and Large (300 px) scaling density, typography, icons, and
  controls proportionally. Media buttons work in place without focus; a Running sets tile opens the set and a
  Subscriptions row opens its editor in **Settings › Widgets › Subscriptions**, which shows the hub and takes focus
  (text input needs an active window). The widget menu (right-click: target edit if any, Settings, Lock / Unlock
  position, the two other sizes S 208 / M 240 / L 300 px, Remove from desktop) is the only thing that brings the
  widget window itself
  to the foreground, temporarily floating it above active windows (`HWND_TOPMOST`) until closed so it is never
  covered by the hub; it closes when the window loses focus. The window is the card plus room for its shadow
  (a few px around the card do not reach the desktop below) and grows while the menu is open. Every desktop widget
  uses a deterministic fixed `(width, height)` preset per `(WidgetKind, WidgetSize)` (`WidgetSize::size_for`, scaled
  by interface size) and never resizes dynamically with live data, empty/loading transitions, or tab/game switches;
  variable lists scroll inside an internal `ScrollArea`. Hub panel cards have fixed heights of their own.
  Choosing another size glides (`durationNormal`, off with motion off): the window takes the room of both sizes at once
  and gives it back at the end, and only the card moves inside it. The Music card scales as one piece; the others fade
  the old layout out and the new one in.
- Dragging a desktop widget moves it (5 px threshold, unless locked) with gentle snapping: within 16 px an
  edge lands 12 px inside the work area or 12 px beside another widget, or lines up with its edge. The card
  moves **frozen** (owner feedback, 2026-12-13: its content re-rendered on every step): only the window moves
  (`SWP_NOSIZE`, no activation), floating over every window; GPUI never hears of the moves and draws nothing
  (the shell's window subclass swallows `WM_MOVE` / `WM_PAINT` and holds back a `WM_DPICHANGED`), so live
  content, relayout and re-measuring wait. On release the card goes back to the bottom of the z-order, GPUI
  catches up once (the held DPI change, the new place, one frame), and the card is clamped into the work
  area of its display and saved. No vendored GPUI patch is needed. Windows never makes a window owned by the
  desktop (`Progman`) topmost, so a floating widget (moved, ghost, menu open) lets go of that owner until it
  goes back to the bottom.
- **Motion of the desktop widgets** (2026-12-25, `widgets/afloat.rs`): a card fades in while it rises 10 px, and fades out
  before its window closes. The pointer over an unlocked card lifts it a little (shadow), holding it lifts it fully, and
  the window is frozen once that is drawn. The snap draws the card in over `faster` instead of jumping, also while the
  pointer rests. When it is let go it glides to its place if that is elsewhere (a drop past an edge) and lands with a
  slight spring. Locking, unlocking or trying to drag a locked card shows a lock on it for 0.9 s.
- Config (`desktopWidgets`, additive, no version bump; local to the PC, never exported): kind, display id
  (`QueryDisplayConfig` target path), the card's top-left in logical px of that display, size and lock. The
  widget's settings stay in `widgets`, so a build without desktop widgets (such as the 0.1.0 Tauri release) still
  reads the file and shows the widget in its panel; the hub's panel skips desktop widgets. At start and
  when monitors, DPI or work areas change each widget goes back to its saved place, clamped onto its display
  or, when that display is gone, the primary one. A Subscriptions widget on the desktop recounts its days at
  local midnight (one timer); Running sets follows window events only while it is on the desktop.
- **Widget model for 1.0** (owner, 2026-12-11): every widget ships **built in**, no marketplace. The 1.0 set is
  the `Widgets · 1.0.0 proposals` page of `design/zuno-launcher.fig` (Music, Discord, Agents, Agent usage, Game
  reminders, Open apps, Subscriptions, Focus, Zuno actions, GitHub), each with its
  dock well, preview, rail icon, expanded panel, desktop card and settings screen. The page's row 12, Set folders,
  is not a widget but the hub's set folder overlay (see Sets).
  - Why: release `zuno.exe` is 10.2 MB with three kinds; all of them are estimated at ~12–14 MB. A plugin system
    would add more than it saves: Rust has no stable ABI and GPUI is pinned, so native DLL plugins break on
    every upgrade and run third-party code; a WASM runtime costs several MB and needs a declarative UI layer;
    hosting, signing and review become the project's job in a public repo.
  - **Lazy:** a widget that is not added starts nothing (no thread, timer, hook, listener or network); its
    source starts when it is added to the panel, desktop or dock and stops when removed. Unused widgets cost
    disk only.
  - **Cargo features:** one feature per kind in `zuno-app` (all on by default), so a fork can build a subset;
    a disabled kind is missing from the registry and its config entry is kept but skipped.
  - **OS APIs before crates:** WinHTTP for HTTP/TLS, WinRT for notifications and media, PDH /
    `NtQuerySystemInformation` for process stats, `serde_json` for local logs. Any new heavy dependency needs
    the owner's yes.
  - **Secrets:** tokens (GitHub) live in Windows Credential Manager, never in the config, exports or the repo.
    Discord is read from Windows notifications only (no account login, no self-bot).
  - Later, if the community asks: third-party widgets as a declarative manifest (data source + template), never
    foreign native code.
  - Delivery: the first six widgets (Music, Agent usage, Open apps, Focus, Game reminders, Zuno actions) were
    built in parallel without the foundation task and integrated afterwards (2026-12-11) onto one shared base:
    - One registry in `zuno-app/src/widgets/mod.rs`: `spec`, `available` (one Cargo feature per kind),
      `own_card` / `own_radius` for kinds that draw their whole card, `dress` for the shared `WidgetCard`
      (`radius`, `bare`) and `hub::has_settings`, which adds **Settings** as the first entry
      of every widget menu (panel and desktop) for kinds with a page.
    - **Widget chrome (owner rule, 2026-12-12; unified 2026-12-16): no ⋯ button anywhere.** Right-clicking anywhere
      on a widget (panel card, rail tile including its hover rim, desktop card, or any dock widget well — including
      idle/playing Music and Zuno actions wells), or pressing the Menu key / Shift+F10 on a focused card or rail
      tile, opens the widget menu — panel: Settings, Place on desktop, Remove widget; desktop: Settings, Return to
      panel, Lock / Unlock, the two other sizes, Remove widget; dock: Settings, Place on desktop / Return to panel,
      Remove widget. Child-specific edit actions ("Edit reminder" on Game reminders, "Edit key" on Zuno actions)
      appear as the top entry followed by a separator rather than swallowing the widget menu. A desktop widget window
      is never activated by a click, so its menu is reached by right-click only.
    - **Widget hover and press (owner feedback, 2026-12-12).** Everything in a widget that answers the pointer
      shows it with the shared look (`zuno_ui::style::Feedback`): theme wash on hover, dimmed while pressed, the
      hand cursor only where a left click does something (elements with their own fill get a veil with a hairline;
      rows that only right-click edits, and Subscriptions calendar days, react without the cursor). Bare action
      icons that already grow on hover keep that. Dock wells are hit-tested by the dock, which paints the same wash
      over them. Purely informational tiles and rows stay quiet.
    - One **Settings › Widgets** page: a row per kind with settings (Add when it is not placed) that drills into
      that kind's page; Esc or the breadcrumb goes back. Every page opens with the shared `PageHeader` (small breadcrumb,
      title, one-line description and the widget-wide options card on the right), then its panes.
    - One dock window rule: it covers the dock and what it draws now (see the dock window entry), and a size
      change is applied from a spawned task outside the update (else GPUI keeps clipping at the old size). Dock
      timer ids are unique per widget preview.
    - One toast helper (`zuno-app/src/toast.rs`) under the AppUserModelID `Morphy137.Zuno`.
      Setup registers the name and absolute path to `zuno.png` for this user on install and update.
      Zuno restores them on the first notification and includes the local logo beside the message
      even when the Windows shell omits the sender icon. Without the PNG, messages remain text-only.
- **Agent usage widget** (2026-12-11): tokens and cost of Claude Code (`~/.claude/projects`) and Codex
  (`~/.codex/sessions`, compressed logs included) read from their local logs. `CLAUDE_CONFIG_DIR` and `CODEX_HOME` are honoured.
  - **Reading:** per-file offsets, so a refresh reads only what was appended; files untouched for 62 days (the
    longest range plus the period it is compared with) are never opened; repeated requests count once. It runs
    every 60 s while a surface shows the widget, every 10 min while only an alert is on, otherwise never.
  - **Accounting** (2026-12-20). Each range compares usage by provider with the preceding period of the
    same length. Reasoning is a subset of output. A positive reported cost takes precedence when cache
    tokens count or no rate is available. Otherwise Zuno estimates the USD equivalent with the embedded
    `resources/pricing/agent-models.json` table. Tokens without a price stay visible. An incomplete total
    shows a lower bound or a dash when no cost is known. API estimates can differ from subscription bills.
    A local snapshot caches aggregates, including project names, for startup.
  - **Currency** (2026-12-25). Everything is summed in USD and converted when printed, with one rate for the day
    (`zuno-core::rates`): a public CC0 file with every rate, from jsDelivr or its Cloudflare mirror, that carries
    nothing about the user. It is asked for at most once a day, only while another currency than USD is chosen and
    the widget is in use (or Subscriptions has something to convert), and kept in the cache folder. Without a rate the amounts stay in USD and the settings say so.
    The daily limit is stored in the chosen currency and becomes a round amount when that changes. ARS uses the
    official rate.
  - **[Quota sources](agent-quotas.md)**. Codex session logs and the optional Claude Code status line
    provide independent usage windows. Only an explicit refresh starts Codex App Server, which can
    contact the provider. Zuno discards expired observations and derives no quotas from token counts.
    The optional **Quota usage** dock mode keeps a 240 px width and shows the highest active percentage
    per enabled provider, with a ring around the app icon. Its 300 × 205 px preview lists up to two
    windows per provider with renewal times. Missing observations stay unavailable.
  - **[Local telemetry](agent-telemetry.md)**. The optional bridge writes per-turn counts under
    `%LOCALAPPDATA%/Zuno/usage`. A selected Claude Code or Gemini CLI import or a detected Antigravity SDK
    export replaces that provider's native history only while it has valid turns within the 62-day window.
    Missing, empty or unreadable exports fall back to local logs. Switching sources retires the previous
    records to avoid duplicates. Settings report fallback and missing data. Zuno leaves provider configurations untouched.
  - **Native Antigravity** (2026-12-28). Both widgets share a read-only SQLite reader for
    `~/.gemini/antigravity/conversations/*.db`. It tracks database and WAL changes, reads step metadata,
    model IDs and project folder names, and skips message payloads and credentials. Each generation counts once
    by response ID, with a conversation and step fallback. When the local conversation index provides
    parent IDs, nested helpers contribute tokens to their root and appear as a count while active.
    Unknown models stay unpriced.
  - **Sizes:** desktop Small is a 224 px card, Medium the designed 500 px card, Large the same at 120 %.
    **Usage**, **Limits** and **Costs** are local views of the desktop card, initially Usage. Usage and Costs
    cover seven days on the Small card. Medium and Large use the default range from Settings
    until the user selects a different range in that window. Limits shows current observations only.
    Settings opens the guides folder beside the executable, with a source-tree fallback for debug builds.
  - **Panel card** (2026-12-25): no tabs, always seven days. Small: today's cost and tokens, a bar per day and a ring
    with the limit closest to its end (without limits, the share read from the cache). Medium: today and the week, a
    gauge per agent that reports limits (pressing Codex's asks for them) and the bars. Large: also the four models that
    cost the most and the split of tokens.
  - **Alerts** (off by default, never cap): daily cost over an amount; an hour costing over 3× the usual active
    hour of the last 14 days (and over $2); a limit window reaching 75 % and 90 %; a weekly summary. Each is sent once, as a Windows toast (shared
    helper, see Delivery above).
  - **Card:** no ⋯ button; right click (or the Menu key) opens the widget menu, which includes its settings.
  - **Look** (2026-12-24): limits are gauges, green, amber from 75 % and red from 90 %; costs and tokens are bars per
    provider and per day. The Small card fits every provider without scrolling. The last tab is local state, not config.
  - **Rescans** wait for 2 s without writes, 15 s at most (2026-12-24).
  - **Prices:** a model version missing from the table stays unpriced; it never takes an older version's price.
  - **Dependency:** `ruzstd` (pure Rust), only with the `agent-usage` feature, because Codex compresses logs;
    kept for now, pending the owner's explicit yes.
  - **More agents** (2026-12-26): fifteen others (GitHub Copilot, Qwen Code, Kimi Code, Grok, DeepSeek, Cline,
    Kilo Code, Amp, Droid, Goose, Pi, OpenClaw, Hermes, ZCode, Codebuff) are off until chosen in the settings catalog,
    which lists the ones found on the PC first. Nothing of an agent that is off is read. Log formats follow the
    documentation of ccusage (MIT) with our own readers, tested with sample logs only. DeepSeek, Kimi, Grok, GLM and
    Qwen rates come from LiteLLM's table; a model without a rate shows tokens and no cost. Cards list the six most
    used providers.
  - **OpenCode and Gemini CLI** (2026-12-14), each with its own source toggle (on by default):
    - **OpenCode** keeps everything in `opencode.db` (SQLite in WAL mode, gigabytes because of the message parts;
      `$XDG_DATA_HOME/opencode`, else `~/.local/share/opencode`). Only the `message` table is read: each
      assistant row's JSON has its tokens (`input` without the cache; `reasoning` apart and added to output),
      model, session, folder and cost. The database is opened read-only (`SQLITE_OPEN_READONLY`, the same as
      `mode=ro`) once per scan and closed right after, so OpenCode's writer is never held; a scan is skipped
      while the database and its WAL keep their size and time, and only rows with a `rowid` above the last one
      read are fetched (plus replies still being written, read again for up to 6 h). A database that shrank
      (a vacuum renumbers rows) is read again whole; messages count once by id. The cost OpenCode reports wins
      when above zero (with cache tokens counted); otherwise the price table prices the model. `auth.json`
      (secrets) is never opened. Message rows hold the same totals as OpenCode's per-session ones (checked on
      the owner's database), so the parts table is never read.
    - **Gemini CLI** (`$GEMINI_CLI_HOME/.gemini/tmp`, else `~/.gemini/tmp`): the `chats` folders of each
      project, `session-*.jsonl` (header line, then messages, a reply written again whole once its tokens
      arrive) and the older whole-file `session-*.json`; both count each message once by session and id.
      `input` includes `cached`, `tool` counts as input, `thoughts` as output. The project name comes from the
      folder's `.project_root`. Format
      checked against Gemini CLI's source (`chatRecordingService.ts`); not installed on the owner's PC, so
      verified with fixtures only.
    - **Families:** one Gemini family (its model names no longer say Pro or Flash). Model ids routed through a
      provider (`openrouter/anthropic/claude-sonnet-4.5`) drop the prefix, and Claude's dotted versions are
      read as dashed, for both family and price. Gemini prices (Standard paid tier) are in the table; Gemini
      has no cache write fee.
    - **Dependency:** `rusqlite` with `bundled` (SQLite compiled in, no system library), only with the
      `agent-usage` and `agents` features.
  - **Last snapshot on disk** (2026-12-14): every changed snapshot is saved off the UI thread to
    `%LOCALAPPDATA%\Zuno\agent-usage-snapshot.json` (next to the other caches) and loaded when the widget's
    settings are first read, so the surfaces show the last numbers right after a restart instead of
    "Reading logs…". It is ignored if the sources read or the cache setting differ, or its format changed; one
    from an earlier day keeps its ranges and starts today empty. Once there is data a scan only replaces it in
    place. The store's per-file offsets and records are **not** saved: the Codex and Gemini tail state, the
    interned names and up to 62 days of records would need a versioned format of the whole store, and with
    the snapshot shown at once the first full scan runs unseen in the background.
- **Open apps** (2026-12-11, feature `open-apps`; not in a new install's panel, added from the picker):
  - **Measured** per app, summed over its processes: CPU as a share of all cores (30 s history), memory, GPU 3D
    engine (PDH `GPU Engine`), process count and, off by default, disk. Memory is the **private working set**
    (what Task Manager shows), so shared pages are not counted once per process. **No network per app:** Windows
    only gives it to administrators, so the design's "Disk and network" is "Disk".
  - **Apps** are the programs with a window, named and drawn like the catalog, plus the processes they started.
    Everything else is **background**: the heaviest 1–3 show below, minus the never list (System Idle Process,
    Antimalware Service and Zuno by default).
  - **System processes are hidden** (owner, 2026-12-25): no surface lists Windows' own processes nor what End task
    may not end, while the CPU and RAM totals still count them. It is a rule, not a list of names
    (`zuno_core::open_apps::system`), and a program with a window of its own is always kept. **Show system processes**
    (off) brings them back; the never list works either way.
  - **Panel cards** (2026-12-25): S two rings and the three heaviest icons, M meters and four rows, L the CPU chart,
    the RAM by app and six rows. A short list stretches its rows a little and stands in the middle.
  - **Icons:** running apps and background processes resolve icons via a lazy STA worker cached in
    `%LOCALAPPDATA%\Zuno\process-icons` (250-file cap): catalog → packaged AUMID → embedded exe icon (guarded by
    `ExtractIconExW(-1) > 0`) → bounded 50 ms window `HICON` fallback → glyph. Resolved paths persist in a
    lightweight in-memory map on `Monitor` across sampler restarts (cleared only when Open apps has no active
    surface) so re-revealing the dock never flashes generic icons or spawns the STA worker on cache hits.
  - **Close** is labeled in every app row with an available action. **End task** asks
    in the row itself (no dialog), sends `WM_CLOSE`, waits 3 s and only then terminates; both
    steps can be turned off. It is hidden for the system's own processes and Zuno, never ends a reused process id,
    and "Open Task Manager" is there for the rest.
  - **Cost:** one thread samples every 2 s (1/2/5/10) only while the widget can be seen: hub shown with its panel
    or rail, dock expanded, or a desktop card that no app window covers. On cold start (no cached snapshot yet),
    the prime sample emits immediately with apps, icons and RAM (`cpu: None`) while `Gpu::open()` initializes
    lazily during the `220 ms` warm-up window; subsequent reveals keep the last snapshot until the first live
    sample arrives. When the last visible surface hides, a `3 s` teardown grace avoids cold starts on quick
    re-reveals before dropping the thread to zero background threads and 0 % idle CPU (deactivating all surfaces
    shuts down immediately and clears cached state). Measured (debug build): 0 ms of CPU in 45 s hidden, 0.4 %
    of one core while sampling.
  - **At start** (2026-12-25): the feeds start before the windows are made, and the last reading, kept in
    `open-apps-snapshot.json` (local app data, written when it settles, every 10 minutes and on stop), fills the
    first frame. It is dimmed and End task waits until the first live reading, so it never passes for a current one;
    without it the lists show their outlines. The dock wells take their final width from the first frame.
  - **Surfaces:** dock well and hover preview (up to 8 apps), rail icon (48 px CPU ring, heaviest app, app
    count), panel card and desktop S/M (compact list), desktop L (500 px: totals, table, sort switch). Its card
    has no ⋯ button: right click opens the menu, which also leads to **Settings › Widgets › Open apps**.
  - **Clicking** a row or an icon of the dock well restores its window and brings it forward (2026-12-24).
  - **Desktop sizes** (2026-12-24): S 208 × 176 (4 programs, CPU and RAM rings), M 240 × 236 (5, a chart and columns).
    A covered card takes one first reading and then neither samples nor redraws. The usage order compares whole points
    and small changes are not animated, so idle programs keep still.
- **Focus** (feature `focus`; not added by default): a Pomodoro timer (focus, short break, long break every N
  sessions; +30 s / 1 min / 5 min, pause, stop; session dots and label) under a day, afternoon or night sky
  picked by configurable ranges, or by sunrise and sunset at the PC's location (Windows location, opt-in).
  - The sky colours are illustration art, fixed per scene and the same in every theme.
  - **Cost:** one timer per second only while the countdown runs; clouds and stars step with that redraw, so
    nothing animates while idle or paused. The scene clock sleeps until the next range boundary.
  - **Dock:** the well exists only during a session (running or paused) with "Keep the timer in the dock" on;
    hovering it opens the 260 × 290 preview card.
  - **Cards:** no ⋯ button; right-click opens Focus settings, desktop and remove. The rail icon is 48 px.
  - **End sound:** a chime synthesized in memory, the Windows notification sound, or none (`PlaySoundW`).
  - **End notice** (2026-12-24): a silent Windows notification with what comes next, on by default.
  - **Progress** (2026-12-24): the sun or the moon crosses a dotted arc over the sky with the phase.
  - **Restarts** (2026-12-24): the session is kept in `focus-session.json` (local app data, wall clock). A phase that
    ended while Zuno was closed advances silently, one phase at most; finished rounds expire after 8 hours.
  - **Panel cards** (2026-12-25): the scene fills the three heights, S with the time under its arc beside the buttons.
    M and L count the focus sessions finished today (L with their minutes), kept in `focus-today.json` (local app data).
  - **While focusing:** "Lower music volume" turns media apps (those with a system media session) down to 30 %
    through Core Audio and restores them. "Hide Discord previews" is exposed as `zuno_core::focus::quiet()` for
    the widgets that show them.
  - **Left out:** "Turn on Do not disturb" (Windows has no public API; `FocusSessionManager` is a Limited Access
    Feature that needs an unlock token) and "Hide other widgets" (would change how every widget is shown).
- **Game reminders** (feature `game-reminders`; design row «Game reminders» and its settings frame):
  - Everything is computed locally from what the player enters. Six types: energy (current / maximum, minutes per
    point, optional stored overflow), daily, weekly, every N days, monthly pass and event. Resets follow the
    game's server (Asia UTC+8, America UTC−5, Europe UTC+1, TW/HK/MO UTC+8, or the PC's time zone). Presets for
    54 games are starting points and stay editable; their dated reminders start switched off. Four ship art; the
    others show the installed game's icon or a tile with their initials, so no more artwork is redistributed.
  - One check completes a reminder for its cycle; on energy it means "spent" (back to 0, stored overflow kept).
    Spent energy counts as completed until it is full again (owner, 2026-12-14): it shows "Done" instead of
    `0/240` and leaves the queue like any other; reopening it does not give the energy back. The board's energy
    tiles keep showing the real amount.
  - Once everything is completed, every surface shows "All done" under the game icons, which keep taking turns.
    With "Skip completed" off the completed reminders keep rotating instead.
  - A held (hovered) rotation keeps its place, not its time: completing the shown reminder brings up the next.
  - A completed reminder is seen done for about 650 ms before the rotation goes on. Energy and time left are rings and
    repetitions are marks (2026-12-24); the board's game chips scroll sideways, so every game can be reached.
  - The widget rotates through the reminders that are on, most urgent first or in the user's order; "Skip
    completed" and "Pause on hover" are options. Dock well and preview, rail ring, panel card, desktop S / M and
    a 500 px Large board (spotlight, one energy tile per game, scrollable agenda by Today / This week / Later;
    the desktop spotlight banner uses a bare centered check glyph with no white circular plate, and the all-done
    banner shares the exact 112 px spotlight height).
  - Panel cards (2026-12-25): S is the reminder whose turn it is with the rings of the next two, M adds three rows, L
    a spotlight and five rows, completed ones last. With few rows the current reminder stands under a large ring, and
    with no games the rings wait for the first one, which a click adds.
  - Right-clicking anywhere on the card (or dock preview) opens the widget menu; on a specific reminder's hero,
    row, energy tile or agenda row, **Edit reminder** sits as the top entry before a separator.
  - Dock well: the value (`223/240`, a countdown, Done) starts at the name's x like every well that
    pairs a label with a value (owner, 2026-12-14), in a fixed 54 px column of tabular digits, so the
    complete button after it never moves and the well keeps its width. The well carries **no rotation
    marks or divider** (owner, 2026-12-14, design variant A): it is icon, name over value and the check,
    still rotating through the reminders; the marks stay in the preview, the card and the desktop sizes.
    When the shown reminder or resting game swaps while expanded, the well runs a clipped vertical
    slide-from-top + crossfade (`durationNormal`, `enter` easing, no overshoot; respects Reduced motion
    and Motion Off; zero frames at rest and reset on collapse).
  - **Game art:** a game shows the image the user picks, drops or pastes (copied to `%APPDATA%\Zuno\games`),
    else the installed app's icon, else its initials. The accent comes from the banner. **Presets ship their
    own icon and banner** (owner, 2026-12-12; this replaces "no third-party game art in the repository"):
    `resources/presets/games/`, WebP, icon 128 px and banner 520 × 224 px (the 260 × 112 board banner at 2×),
    about 165 KB in total, embedded in `zuno.exe` and copied next to the config when the game is added so the
    user can replace them. They are the owners' trademarks or artwork, shown only to identify the game
    (`resources/presets/NOTICE.md`); a rights holder's request removes them.
  - Preset values checked against public guides (2026-12-12): NTE stamina is 240, 1 per 6 min, daily reset at
    05:00 server time, as in the preset. NTE's cap grows with Eden apartment upgrades, so the user edits it.
  - Idle cost: one redraw timer armed only by surfaces that are drawing (0 ms CPU with all hidden), and one
    notification timer only while a reminder asks to be announced. Notifications are Windows toasts through the
    shared helper (see Delivery above).
  - Differences from the design: dates are typed as `YYYY-MM-DD` (no date picker yet); the game's name, server
    and reset fields open from its line on the banner; energy has Current / Stored fields to enter the values.
- **Zuno actions** (1.0 widget, feature `zuno-actions`): a grid of bare keys, mostly for the dock. Not added by
  default. Keys and options are the widget's entry in the config (additive, no version bump); keys show the
  config's own state, so the widget has no source, timer or listener.
  - Keys reuse what exists: Auto-hide, Show over fullscreen and Shape edit the dock settings; Next / Previous
    set (wrapping) and Hide dock now call the dock; Theme toggles light and dark and remembers the theme it left;
    Open Zuno, Search, Settings and Run a set call the hub; Open folder, URL (https) and script launch.
  - **Move to edge, Lock and New dock are neither drawn nor offered** (2026-12-24, before: drawn dimmed): the dock is
    single, top-only and has no lock. A config that has them keeps them.
  - **Default keys:** Auto-hide, Next set, Theme and Search (also in the dock well), then Shape, Show over fullscreen,
    Hide dock and Settings. The grid leaves no holes.
  - Surfaces: panel card (right-click: widget menu; no menu button; the keys fill it, so fewer keys are bigger ones,
    and it has no title: Small drops the labels from seven keys on, Large draws the dock the keys control, with its
    shape, over them unless "Show dock status" is off), rail 2 × 2, desktop card S/M/L, dock well
    (the first 2/3/4/6 keys marked for it) with a hover preview of every key, and Settings › Widgets › Zuno
    actions. Right-clicking anywhere on the card, dock well or preview opens the widget menu, with **Edit key** as
    the top entry before a separator when right-clicking a specific key; in the settings grid right-click still
    removes the key.
  - **Per-key global shortcuts**, registered only while the widget is added; one already used by Zuno or refused
    by Windows is rejected and the old one stays.
  - Action glyphs follow the selected icon family.
- **Discord** (feature `discord`; design row «Discord» and its settings frame; not added by default): mentions and
  direct messages read from **Discord's Windows notifications only**. No sign-in, token or self-bot, nothing is
  sent, and message text stays in memory (never written to disk). A click anywhere opens Discord (`discord://`).
  - **Source:** `UserNotificationListener` works for the unpackaged `zuno.exe`, so no package identity, installer
    or signing change. Its `NotificationChanged` event does not (it fails with `0x80070490`, "Element not found",
    without identity), so the list is **polled**: every 3 s while a surface shows the widget, every 30 s otherwise,
    and only while the widget is placed. The seam is `zuno_core::discord::source::Source`; debug builds read fixed
    messages with `ZUNO_DISCORD_SAMPLE=1`.
  - **What a toast says:** `Name`, `Name (Group)` or `Name (#channel, Server)` plus the text. It cannot tell a
    role mention from a mention of the user, so "Role mentions" is drawn but unavailable. An image-only message is
    recognised by an empty text or Discord's English / Spanish "sent an image" line. Server messages only show what
    Discord itself notifies. Servers are learnt from notifications and listed in the settings.
  - **Kept** for 15 minutes to 1 day (default 1 hour), also after Windows drops the notification. Zuno cannot know
    what was read; the badge counts conversations. Favourite people come first.
  - **Seen** (2026-12-24): one or every conversation can be marked as seen. It is kept in memory only, hides it in Zuno
    until its next message, and never touches Windows' notification or Discord.
  - **Privacy:** text is withheld while a Focus session asks for it (`zuno_core::focus::quiet()`) or, with "Hide in
    Focus sessions", during any focus phase. "Hide while screen sharing" has no public API: it reads the capture
    records Windows keeps under `CapabilityAccessManager\ConsentStore\graphicsCapture*`; it covers apps that use
    Windows Graphics Capture, not older capture methods. "Blur text until hover" covers bubbles of the desktop
    card until the pointer is on them (GPUI has no text blur, so a bar stands in); the dock preview already opens
    on hover.
  - **Surfaces:** dock well and hover preview, rail icon, panel card, desktop S (a row of people) / M (the designed
    340 px card) / L (120 %), and Settings › Widgets › Discord. No ⋯ button and no voice controls.
  - **Panel card** (2026-12-25): Small shows who wrote, or what the only one said. Medium and Large put Discord's band
    over the conversations that fit whole, two and three, with as many lines as there is room for; the other people
    wait in the band. There is no presence or voice to show: notifications are the only source.

- **Agents widget** (2026-12-12): live coding-agent sessions and their permission requests (feature `agents`;
  nothing starts until the widget is placed).
  - **Session names** (2026-12-28). Use Claude Code's custom title or session name, Codex's
    thread name from its state database or session index, and Antigravity's conversation title.
    Fall back to the project or the agent. Never derive a name from the first prompt.
  - **Claude Code sessions come from its own files** (2026-12-24): `~/.claude/sessions` lists the open ones and their
    transcripts say what they do, appended bytes only. Clients without a session list are followed from up to
    16 recent primary project logs, initially reading the last MiB of each. Listed sessions and hooks take
    precedence. Five minutes of silence in an unfinished unlisted session ends tracking without a completion
    notification. Hooks enable replies to permissions and questions. A session whose
    process is gone ends as interrupted.
  - **The end of a turn is told at once** (2026-12-27; before, up to 30 s later, the period of the reads). Windows tells
    of changes to Claude Code sessions and projects, Codex logs and Antigravity conversations.
    Group writes for 35–150 ms and rest 100–400 ms between reads. Recheck active agents after one second
    while Windows may buffer writes, including a fresh search after changes to Claude or Codex logs.
    For a turn observed in progress, compare a late completion with when it was first seen.
    OpenCode keeps its database journal open and Windows does not tell of those writes, so while
    `opencode.exe` runs the journal's size and time are looked at once a second. The full read, every 4 s while a
    surface shows and 30 s otherwise, stays for what is on screen and as a safety net.
  - **Only turns seen going are told** (2026-12-27): a session that Zuno saw working and then ends, or a turn that starts
    and ends between two reads. Opening an agent lists its last session as idle since that moment, and a Codex session
    forked from another copies its history dated now; neither is news, nor is anything older than Zuno's start. An old
    session that goes on with a new prompt is told when it ends, once per end. A turn the user stops, or an agent
    closed in the middle of one, is not told.
  - **OpenCode sessions** are read from its database, read-only (2026-12-24).
  - **Permission requests** show every line of a command, never only the first, and a ring with the time left. In the
    hub panel a waiting request takes the place of the rings and is answered by keyboard; desktop cards take no focus.
  - **Claude Code hooks.** A hook runs `zuno.exe --agent-hook <Event>` in exec form (`command` +
    `args`, no shell quoting); the helper reads the hook JSON from stdin, sends one line to the running Zuno over
    the named pipe `\\.\pipe\zuno-agents[-<ZUNO_ISOLATED tag>]` (local clients only, first instance only) and
    prints the answer. Events: SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, PermissionRequest,
    Notification, Stop, SessionEnd. PermissionRequest and AskUserQuestion in PreToolUse wait for
    answers. Both hook registrations use 900 s to cover the widget timeout. Other PreToolUse events
    return immediately, with the same two-second helper deadline as other non-interactive events.
    Earlier registrations with a short PreToolUse timeout are marked for reinstallation.
  - **Never blocks the agent:** with no pipe (Zuno closed, widget not placed) the helper exits 0 at once with no
    output, so Claude Code does what it would without Zuno; the same when Zuno quits mid-request. A Zuno-side
    pass also prints nothing.
  - **Install only on request.** Settings › Widgets › Agents shows the exact JSON first; Install merges into
    Claude Code's `settings.json` (honours `CLAUDE_CONFIG_DIR`) keeping key order and every other hook, replaces
    older Zuno entries, writes atomically and keeps `settings.json.zuno-backup`; an unreadable file is never
    touched. Remove hooks takes out only Zuno's handlers (and the groups/events they leave empty). Status:
    installed / disabled in user settings / outdated (another path, missing event or old timeout) / missing.
    A Claude Code version too old to read `args` would run
    `zuno.exe` bare (it just opens or focuses Zuno).
  - **Antigravity sessions** (2026-12-28). A missing live toggle inherits the prior Agent usage opt-in.
    The two settings can then change independently. Recent steps determine activity. Timeouts do not send
    completion notifications. A waiting step (status 9) opens a notice in the dock. The user
    answers in Antigravity. Opening a session focuses the editor when available.
  - **Codex: read-only session files** (`$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl`, the two newest days
    plus periodic checks of older folders, appended bytes only). Active subagents have a separate count on
    their parent card. Usage totals keep the parent session ID. A synchronous request_user_input
    call offers to open Codex until its result arrives. On explicit installation, the separate
    PermissionRequest handler in $CODEX_HOME/hooks.json can receive decisions from Zuno after
    the user reviews and trusts it in Codex. An escalation always needs an explicit decision,
    even for an otherwise allowed read or test. Deny rules still apply.
  - **Dock requests** (2026-12-28). With Agents placed in the dock and widget requests selected,
    a waiting session reveals its preview even in click mode. Respect fullscreen suppression.
    Pending requests queue in arrival order, including simultaneous requests in the same session.
    Buttons target the displayed request ID. The visible queue discards disconnected helpers. Claude Code questions show the options and descriptions,
    support multiple questions and selections, and return the original input plus answers. An
    unsupported form or absent dock hands the question back to Claude. A read-only signal offers
    to open the client instead of presenting a decision the client cannot receive.
  - **Gemini CLI** is "Not installed" unless `gemini` is on PATH (`~/.gemini` alone is not a signal); its
    sessions are not followed yet.
  - **Rules:** Allow / Ask / Deny per category (read files, run tests, edit files, other commands, network,
    destructive); a compound command takes its most severe part. Ask shows the request in the dock well and
    preview, panel and desktop card (Allow, Deny, the shield = allow this category for the session, open).
    The shield never unlocks destructive commands. If nobody answers in N (30 s–10 min): Deny, or leave it to
    the agent's terminal. "Ask in the terminal" as the request mode makes Zuno pass every Ask.
  - Sessions keep the current action (paths shown relative to the project), diff size and files, group by
    project, finished ones stay N minutes; a click focuses the agent's terminal window (by its process
    ancestry) or opens the project folder. Sound on request; toast when a session finishes.
  - **Panel card** (2026-12-25): Small is one session in three lines or a ring per session; Medium puts the most urgent
    one over the others (or over the figures of the only one); Large lists up to four with their diff bar. A request
    comes first at every size, with Allow and Deny. When nothing runs, the last six sessions that left the list stand
    in with how long ago they ended (kept in memory only); without any, a button opens the settings.
  - Surfaces: dock well (most urgent / latest session; Allow and Deny inline) with a hover preview, panel card, rail ring with a count, desktop card S/M/L and the settings page.

- **Subscriptions 1.0** (rebuilt to design row 07; config kind `subscriptions` unchanged):
  - Entry: name, plan, price, currency, weekly / monthly / yearly every N ("Custom" is N ≠ 1), next charge,
    category, paid with, free trial, remind N days before, show in widget, paused, logo. New fields are optional
    with defaults, so older entries load and round-trip unchanged. Charge n is computed from the stored anchor
    (day clamped to short months); saving without touching the next charge keeps the anchor.
  - Surfaces: all subscription logos are circular across every surface (`rounded_full`), without a cycle ring
    around the logo on the dock well, panel card or desktop Small card (the 48 px cycle progress ring stays only on
    the compact rail, and an empty rail wraps the calendar glyph in an idle track ring). The panel card is the next
    charge over the month's bar (Small), plus the next 30 days as a line with
    logos and the month's cost (Medium), or those days as five weeks from this one (Large). Dock well and month calendar
    (Monday first; a charge day shows only the circular logo with a circular hover veil, amber ring inside the
    highlight window, past charges at 40 %; hovering a charge day lists its charges, other days do nothing), rail
    ring with a days badge, panel card, desktop card (Small = next charge and list, Medium 460 px, Large 552 px; runway of
    the next 30 days and the upcoming list) and the settings page (options, list with pause and catalog stacked in the
    left column beside the editor on the right).
  - Currencies (2026-12-25): USD, EUR, CLP, ARS, MXN, BRL, GBP, CAD and JPY (`zuno-core::money`, shared with Agent
    usage). AUD, INR, CHF, SEK and PLN are no longer offered; an entry that has one keeps it. A new entry starts in the
    currency of the totals. Prices take either separator (`12.990`, `1.299,50`), CLP and JPY have no cents, and long
    amounts widen the price columns and the dock well.
  - Totals add every currency (2026-12-25), converted to the chosen one with the day's rate shared with Agent usage;
    each price stays in its own currency. A total with converted prices starts with "≈", and the settings name the
    rates and their day. The rates are asked for only while an active entry is in another currency than the totals. A
    price without a rate is left out of the totals and of the month's bar, and the settings say so. "Yearly plans as monthly cost" off shows this
    month's real charges instead of the monthly equivalent. The runway's "Due" adds the charges it shows.
  - The month is a bar with one part per charge, as wide as its price and in the service's colour, the paid ones dimmed
    (2026-12-24). Runway logos on close days stand at two heights; charges of the same day share a count badge.
  - No polling: days are computed when a surface is built, and the desktop card recounts at local midnight.
    Reminders are Windows toasts, once per subscription and charge date (`subscription-reminders.json` in the
    cache folder, local to the PC), checked at start, on config changes and as the day changes.
  - Catalog presets carry their own small SVG logos (`resources/subscription-presets`, ≈20 KB in all, CC0 sets;
    `NOTICE.md` lists sources; trademarks belong to their owners). Disney+ and Prime Video are text marks. The
    catalog (117 services since 2026-12-26) has a search box and category chips, and unfolds to show them all.
    Games and agents use the same component (`hub/settings/catalog.rs`).
  - Uploaded logos (PNG, JPG, WebP, SVG) are copied to `%APPDATA%\Zuno\subscriptions`; only Zuno's copy is ever
    deleted. Left out of the design: ICO and drop-onto-the-logo. The next charge is typed as `YYYY-MM-DD`.

- **Network layer** (`zuno-core::net`, shared by the widgets below): HTTP and TLS through WinHTTP, tokens in
  Windows Credential Manager; no new crates. ETag revalidation, rate-limit and `Retry-After` respect, and backoff
  on errors. Credential targets carry the `ZUNO_ISOLATED` tag, so a QA run never reads the real token.
  Nothing is requested while a widget is not placed.
- **GitHub** (feature `github`): a fine-grained token pasted in settings (Credential Manager, never in the config
  or an export), or the GitHub CLI login (`gh auth token`, asked only on request, kept in memory).
  - GraphQL for pull requests, repositories and contributions; REST with ETags for workflow runs and jobs.
    Refresh every 1–15 min (default 2), repositories and the calendar every 30 min.
  - That pace holds only while a surface shows the widget (2026-12-24). Unseen, it asks at most every 5 minutes for the
    notifications, or not at all when they are off, and refreshes on appearing when the data is old. A failed refresh
    keeps the data and says why and how old it is.
  - Desktop heights: S 184, L 640, so nothing is cut off. Each counter opens its list on GitHub.
  - Re-run asks GitHub to run the failed jobs (needs Actions write). **Merge is not done by Zuno**: the merge
    icon opens the pull request, where checks and merge options are visible.
  - Avatars are coloured initials (nothing is downloaded). The add-widget picker shows a generic glyph.
  - Differences from the design: no "Open links in" option (the default browser is the only choice), no
    "Add" for repositories outside the account, the run is labelled with its repository instead of a PR number.
  - Debug builds only: `ZUNO_GITHUB_FIXTURE=1` shows recorded answers, for screenshots without an account.
    It and `ZUNO_DISCORD_SAMPLE` also accept the path of a script file, to see data arrive. The Discord script may
    start with `only` (without the fixed messages) or `denied`.
- **Service status was removed** (owner, 2026-12-24): not needed. Its config entries are dropped on load (schema v12).
- **Panel card** (2026-12-25): Small is the ring of checks, the latest run and the counters; Medium its pipeline (or the
  counters and a pull request), what broke and who waits; Large also the pull requests and the contribution squares,
  which grow with the room left. It follows the widget's "show" settings.
- Surfaces: dock well with a hover preview (dock timer 31), rail ring, panel card, desktop S (the panel's
  Medium) / M / L and a settings page; its strings live in `resources/locales/net.{en,es}.json`.

## Interface size
- Settings › Personalization › Interface size: 50, 75, 100 (default), 125, 150 % (`appearance.uiScale`, config
  v7). In the GPUI app it scales the theme's logical px (`zuno_ui::Theme::px`); in the Tauri app it was the
  WebView2 zoom factor of every page, on top of the Windows display scaling, so CSS pixels,
  pointer coordinates and `devicePixelRatio` stay consistent; the main window (sizes, minimum size, open/close
  motion), the settings view, the quick flyout and the dock all scale together. A change applies live: the main
  window resizes with the motion tokens (kept under the dock when it was anchored there) while its content
  settles in.
- The dock follows the size: its body is the taskbar height × the interface size, so at 100 % it is exactly the
  taskbar height (v9) and at other sizes its content keeps the v9 proportions instead of being squeezed or
  clipped. The page reports its shape in page pixels; Rust converts with DPI scale × zoom for the region, the
  shadow window, the notch / hot zone and the gap to the main window. Native `title` tooltips of the hub are
  drawn by Windows and do not scale; the dock's own tooltips do.

## Releases
- Pre-MVP test builds started at **0.0.1**; **0.1.0** is the MVP release (tag `v0.1.0`, merged into `main`).
- **0.2.0** is the first native (GPUI) release: tag `v0.2.0` on `development`, published as a GitHub
  pre-release with its installer for testing on other machines; `main` stays at 0.1.0 until promoted.
- Installer (phase 8, supersedes Tauri's NSIS bundle and its WebView2 bootstrapper): our own unsigned per-user
  NSIS script, `installer/zuno.nsi`, bilingual (`installer/l10n/{English,Spanish}.nsh`), built by
  `installer/build.ps1` into `target\release\bundle\nsis\Zuno_<version>_x64-setup.exe`. It keeps the Tauri
  install's identity so it upgrades it in place: folder `%LOCALAPPDATA%\Zuno`, uninstall key
  `HKCU\…\Uninstall\Zuno`, `HKCU\Software\Zuno\Zuno`. It closes the running Zuno first (`zuno.exe --quit`, then by
  executable path; Tauri builds by path at once), never touches `%APPDATA%\Zuno` or the catalog cache that shares
  the install folder, keeps an existing "Start with Windows" entry pointing at `zuno.exe`, and deletes only Tauri's
  WebView2 data (`%LOCALAPPDATA%\dev.zuno.launcher\EBWebView`). Flags: `/S`, `/P` (progress only), `/UPDATE`,
  `/R` (start Zuno after a silent or passive install), `/NS` (no shortcuts), `/D=`. The uninstaller removes the
  program, shortcuts, sign-in entry and registry keys; deleting the config and cache is an unchecked option.
  `scripts/update-local.ps1` builds, installs with `/S /UPDATE /R` and checks the installed binary.
- **Installer window** (owner decision, 2026-12-25): people see our own window instead of NSIS's pages. It shows
  Zuno in use (dock, sets, window, widgets) as a guided tour a large pointer repeats, not something to play with,
  over a thin dark footer with small buttons. **The window has one size, 1040 × 626, on every screen**: install,
  options, progress, done, update, error and uninstall; options replace the tour's caption in the footer. It scales
  whole only when the display has no room for it.
  - `crates/zuno-setup` (`zuno-setup.exe`) is that window; the page is `installer/ui` (en/es), which also opens in a
    browser with a bar to visit every screen (`target/<profile>/build/zuno-setup/*/out/page.html`). It is drawn by the
    WebView2 of Windows: only the installer uses it, never Zuno. Without WebView2, NSIS's own pages appear.
  - NSIS still does the work: `installer/build.ps1` appends its package to the window, which runs it silently with
    `/UI=<window>` (progress), `/DESKTOP=` and `/STARTUP=` (options, both on by default). `/S` and `/P` go straight to
    NSIS, so unattended updates are unchanged. The same window without a package is installed as the uninstaller
    (`UninstallString`); `QuietUninstallString` stays NSIS's `uninstall.exe /S`.
  - A `zuno.exe` that stays locked ends the setup with code 3 and the window offers to try again.
  - `installer/build.ps1 -SkipBuild -Product ZunoTest` builds one with other keys and folders, to test it next to the
    installed Zuno (run it with `ZUNO_ISOLATED` set).
- **Automatic updates** (owner request, 2026-12-25): Zuno updates itself from this repository's GitHub releases,
  which is why the repository is public. Three seconds after it starts it asks for the latest release (retried after
  30 s, 2 min and 15 min without network), and again when the window opens after 12 h. A newer one is downloaded to
  `%LOCALAPPDATA%\Zuno\updates` and its installer runs with `/S /UPDATE /R`: Zuno is gone for about five seconds and
  comes back, window included, with a notification. On by default; Settings › About turns it off and checks by hand.
  - It installs at once in the first minute; later it waits until the window is closed. A Focus session always comes
    first. The window's bottom bar shows a button while one waits.
  - Only an installed Zuno does it (its folder is the one in `HKCU\Software\Zuno\Zuno`), never a build run from
    `target`. A version whose installer failed is noted (`attempt.json`) and only tried again on request.
  - The installer must come from this repository over HTTPS and match the size and SHA-256 GitHub publishes. It is not
    signed, so whoever controls the GitHub account controls the updates.
  - **What a release needs:** tag `vX.Y.Z` with the version in `Cargo.toml`, the asset `Zuno_X.Y.Z_x64-setup.exe`, and
    not being a draft or pre-release (those are never offered). 0.4.0 and older have no updater: update them once by hand.
    Check a new one with `cargo test -p zuno-core the_published_release -- --ignored`.
  - `crates/zuno-core/src/update.rs`, `crates/zuno-app/src/update.rs`. Dev only: with `ZUNO_ISOLATED` set,
    `ZUNO_UPDATE_FEED=http://127.0.0.1:<port>/…` answers instead of GitHub.

## Visual iteration rules
- Proposals are shown in **light mode, English, Fluent/Mica** until the structure is fixed;
  other themes and Spanish come after.
- Window radii follow Windows 11 (8 px window, 4 px controls); no exaggerated curves.
- Each design iteration is a new page in `design/zuno-launcher.fig`; superseded versions are
  moved (never deleted) into a single **History** page, one labeled row per version.
- **Fixed sizes, adaptive content** (owner rule, 2026-12-13; compacted 2026-12-15; desktop widgets 2026-12-16): no component resizes with live
  text or ticking numbers. Every dock well, preview, rail tile, badge and desktop widget card has a deterministic
  fixed size (`WidgetSize::size_for` for desktop widgets; per widget size or per setting, never per text, value,
  track, name, tab/game filter, or active item count) and its content adapts: text truncates with an ellipsis,
  variable desktop lists scroll inside an internal `ScrollArea`, values sit in fixed columns (right-aligned where they line up: reminder times, prices,
  the Game reminders value with its complete button), and multi-icon wells (Open apps, Agent usage) share a fixed
  42 px max-3 adaptive stack (`26 / 23 / 20 px` for `1 / 2 / 3` icons: Open apps routes catalog and extracted process
  icons through `picture::dressed` so filled app icons draw bare keeping their own edge while sparse bare-glyph
  silhouettes under 60 % fill automatically get an opaque rounded `cardSolid` backing plate, and Agent usage keeps
  circular icons with a `2 px` opaque well cutout ring when stacked). Only the dock bar grows, with the number of wells. Well widths
  (unscaled px): Subscriptions 195, Running sets 135, Focus 126, Agent usage 119 (cost) / 240 (activity or quotas),
  Open apps 189, Discord 114 (room for three people, centering 1–2), Game reminders 115, Agents 135 (diff off) / 185 (diff on; the
  request pill flexes with Allow and Deny inside the same width), GitHub by what it shows (Reviews 152, CI 86
  passing / 112 failing with re-run button, Both 239), Music by its settings (text column 98 and
  the chosen buttons, e.g. 206 with 3 buttons; nothing playing spans the same width), Zuno actions by key count (118
  for 4 keys, 174 for 6 keys). The app card (T5) is one width (room for three window previews). Before, each well
  measured its live text, so a countdown, a cost or a new track moved every other well and resized the dock window.
- **Tabular digits**: changing numbers (countdowns, costs, tokens, percentages, sizes, timers) draw with the
  `tnum` OpenType feature (`zuno_ui::style::Numeric`, set once on the dock, the widgets panel and the
  desktop widget roots, and on the well columns that tick), so a value keeps its width as it changes. The
  dock measures labels with the same weight and features it draws them with (`view::text_width`).
- **Shared layout tokens** are defined once: `zuno_core::tokens::sizes` (well height 34, well spacing `WELL_PAD_X` 8,
  `WELL_PAD_COMPACT` 7, `WELL_GAP` 7, `WELL_GAP_TIGHT` 6, `well_stack` fixed 42 px / max 3 / 2 px cutout ring /
  26-23-20 px adaptive icons, rail tile 48,
  preview widths narrow 260 / regular 300, preview padding 12 and radius 10, popup gap 8, screen margin 8,
  the badge's 16 px height, 16–30 px width and `99+` cap, the Agent usage preview's fixed 205 px height
  (its legend lists the four costliest families in two rows), and the elevations preview 0 10 28, app card
  0 12 28, capsule 0 6 16, desktop card 0 4 12, lifted card 0 10 16), the theme's `gradients.preview`
  (the popup surface, the fill of every dock preview card), `Theme::card_radius` / `Theme::corners` (card
  radii follow Personalization › Corners, Sharp included) and `dock/tokens.rs` (hover grace 250 / 300 ms,
  open delays Music 450, Focus 150, actions 120, labels 100, app card 900, the preview card's open length
  (`fast` × 1.2) and its wait for the window (≤ 100 ms), fallback preview heights 220 / 170, entrance staggers). A shared value is never repeated as a literal.

## Activation & behavior (all user-configurable)
- Show via hotkey and/or mouse proximity to the edge.
- Per-behavior toggles, e.g. whether the dock appears while a fullscreen/maximized app is focused.
- Replacing the Win key is optional, never forced.

## Taskbar
- Windows 11 does not allow extending the native taskbar. Integration approach (tray,
  overlay, or custom bar) to be decided when that feature is built.

## Launchable items
- Apps (Win32 + Store/UWP), folders, and user scripts. No generic file shortcuts.
- App catalog source is **`shell:AppsFolder`** (exactly what Start shows, Win32 and Store in one
  pass); icon extraction runs in a short-lived helper process so the resident app stays small (S3).

## Visual direction
- Premium, clean, ordered; never obstructs content (translucency, Mica/Acrylic, auto-hide).
- Prototypes live in `design/` as OpenPencil files.
- **Themes are a core feature**: the UI reads only theme tokens (surface, text, accent, border,
  radius, material, font, icon mode); no hardcoded colors. Users can switch, create, import
  and export themes.
- Themes are JSON token files in `resources/themes`. Rust resolves their color, shadow, font, radius and motion tokens for the native GPUI interface.
- The original v9 choices were Frost, Graphite, Midnight and Adaptive. Frost remains the default. The retired `fluent-light` migrates to Frost in config v6.
- Built-in themes give the dock and window coordinated, distinct palettes. Frost uses glacier glass, Graphite machined charcoal, Midnight indigo, Aurora polar light, Ember black cherry and copper, Forest pine, Sand parchment and terracotta, and Rose porcelain. Adaptive follows Windows mode with a lavender dawn finish over Frost and a blue and gold evening finish over Graphite. The hub follows the app mode and the dock follows the system or taskbar mode live. Saved themes retain the resolved finish. Static native treatments per palette are shared by the dock and previews and inherited by custom themes.
- v9 depth: surfaces are a vertical gradient (`surfaceTop` → `surface`) with a 1 px top `highlight`;
  cards are a `cardTop` → `cardBottom` gradient with a `cardStroke` and restrained layered shadows
  (`shadow.*`) for subtle depth rather than heavy glow (`accentGlow` and popup/hover shadows stay muted);
  key chips are keycaps (bottom inner edge).
- Settings › **Personalization** opens a scrollable gallery of built-in and user themes. Each preview uses its theme's colors. Selection applies live to the window, material, DWM dark mode, dock, notch and dock shadow. Pages crossfade with a view transition.
- Personalization options (config v9, owner request after round 3), below the theme cards and applied live
  to the window, settings, quick flyout, dock and notch. Rust applies them on top of the resolved theme
  (`personalize::apply`), so every surface still reads only theme tokens and the defaults leave the look of
  v8 unchanged:
  - **Colors**: accent = theme default, 8 curated presets or a custom color (picker + hex). `accent`,
    `accentTop`, `accentBottom`, `accentGlyph`, `accentGlow`, the mark gradient, `textOnAccent` and the toggle
    shadow are derived from it; the fill and glyph are darkened (light themes) or lightened (dark themes)
    until they reach 3:1 against the surface (glyph 4.5:1 on dark), and the text on the accent is white or
    dark ink, whichever contrasts more.
  - **Material**: background of the window, the dock and the desktop widgets (owner request: one look everywhere;
    before, only the window had it), theme default / Mica / Mica Alt / Acrylic / Liquid Glass / Aurora / Solid. **Open materials** shows them in
    a gallery like the one of themes (owner request: names were hard to read on the page's own material; same dialog
    and `PreviewCard`), each painted from the same recipe as the window (`zuno-core/src/material_preview.rs`), plus a transparency slider (0–100, 50 = the theme) that is seen on
    all of them while it is dragged.
    - Each material is a **recipe** (`zuno-core/src/material.rs`): what it looks at (wallpaper or the windows behind),
      blur, saturation, theme tint, colour clouds, sheen, pointer light, rim, lens band and grain. Windows' own
      backdrops gave no control over any of it, and under a theme's tint they all looked the same (owner feedback).
    - `personalize::plain` applies accent, corners and motion; `material::dress` then sets the tint and the fills of
      panels, cards and controls for the material and the transparency. The tint never goes below the alpha at which
      the theme's text reaches 4.5:1 with white, black or a vivid colour behind, tested for every theme.
    - **Liquid Glass** is a barely blurred lens band along the edge around a softly blurred, saturated centre, with
      little tint, a sheen at the top, a bright rim and a light that follows the pointer (or the window's place on the
      screen while it moves). Backdrop brushes cannot be bent, so there is no true refraction.
    - `zuno-shell/src/backdrop` composes it with the public `Windows.UI.Composition` API in the window's lower
      composition slot. Windows blurs everything behind again on every frame it draws
      there, so the pointer's light moves in 32 ms steps (28 % → 6–10 % of an integrated GPU while the pointer moves
      over Liquid Glass; under 1 % and no CPU while idle).
    - The dock and the desktop cards use the same layer clipped to a `Cut` (`zuno-app/src/behind.rs`): a rounded
      rectangle for a card, the outline joined with the hanging label for the dock. They are never active windows, so
      they always show the material, also while the main window is solid because it is inactive. On the dock, Liquid
      Glass has no lens along the screen edge and the rim is the dock's own. Popups, menus, previews and the hidden
      dock's marker stay opaque.
    - **Moving background** (`appearance.backgroundMotion`, on by default): two faint lights of the accent, or Aurora's
      clouds, go round slow figures of eight (31–47 s) on every surface with the material, Solid included. The lights
      never lower the worst contrast of the text under 6.5:1, or under what the material had. Windows runs it in 12
      steps a second: at the display's 120 Hz the dock alone took 14 % of an integrated GPU and twice the CPU of
      `dwm`; in steps it takes 2–4 % and next to no CPU, and Zuno never wakes.
      It stops while the dock is hidden, a card is covered or the window is inactive, with Reduced or no motion, and
      whenever the material itself is off (energy saver, no transparency effects).
    - The window shows the theme's solid look while it is inactive (as Windows does), and every surface does with
      transparency effects off, with energy saver on and on Windows 10; Settings says why when Windows is the reason.
      If composing fails on Windows 11 the hub falls back to the closest system backdrop and the others are solid.
  - **Shape** offers Sharp, Default and Rounded corners. Default retains each theme's window and control radius tokens. Sharp uses 0 and 2 px, while Rounded uses 12 and 8 px. A 0 px window radius also turns off Windows 11 corner rounding. The main window uses Windows' own corners. The window radius token shapes popups and cards.
    `appearance.dockShape` (`tightNotch` E1 default `10/10`, `floatingIsland` E5 `gap 6 / r16`, `flushTab` E6
    `0/16`) is selectable in Settings › Personalization › Shape and updates the GPUI outline, hit-test region,
    and shadow live with snapped edges.
  - **Layout**: hub tile size Small / Medium / Large (100×72 / 126×84 / 150×104 px, icons 24 / 32 / 44), app
    names on or off (square tiles without them; the name stays in the tooltip) and density Compact /
    Comfortable (tile and list-row spacing). Interface size moved into this group. Set overlay tiles keep
    their size.
  - **Icons**: Phosphor Duotone (default) or Tabler Outline, independent of the theme.
  - **Motion**: Follow Windows / Full / Reduced (durations × 0.6, no overshoot) / Off. Rust resolves it with
    the Windows "Animation effects" setting into the motion tokens, the native motion and `data-motion` on
    every page (it replaced `prefers-reduced-motion`, so "Full" can override Windows).
  - **Custom themes** (`%APPDATA%\Zuno\themes`, one JSON file per theme, the file name is the id `user-…`):
    "Save as theme" keeps the current colors, material, transparency and corners as a theme (base palette +
    the tokens that differ, before the material dresses them, and an optional `transparency`), selects it and puts those options back to their defaults so nothing changes on
    screen. User themes show as cards after the built-ins with Duplicate, Export and Delete (deleting the theme
    in use falls back to its base). Import validates the file: unknown or invalid tokens are ignored, missing
    ones come from the base theme, and fonts, motion and `url()` values are never read. Exported settings keep
    the selected theme id; a missing user theme falls back to Frost.
  - **Reset personalization** puts every option back to its default and keeps the theme and interface size.
  - **Decoration** is an optional local image in the hub, drawn over its material behind the interface. It
    preserves aspect ratio and transparency in a square box whose side is 10–70% of the shorter viewport
    dimension with the widgets panel expanded, capped as needed to fit below the title bar, above the search footer and left of the widgets
    panel. The stable left column also reserves space for the expanded panel within the monitor work area,
    so folding widgets does not move the image even when expansion is limited by the screen. The preview
    shows reserved regions and supports clicking or dragging the image, with live position updates saved on
    release. Horizontal and vertical positions cover the safe area's available travel (0-100%); opacity is
    limited to 5–60% and reduced further in settings and dense app views. The built-in artwork is muted
    when the image is visible. The dock and desktop remain independent. The image is decoded off the UI
    thread and painted from a small set of device-size buckets to keep resizing inexpensive. Choosing
    a different image or removing the decoration retires its cached sizes, including pending bakes. Its path
    and options live in `appearance.decoration`, are included in portable settings exports, and reset with
    personalization. Missing files fall back to the theme's artwork and can be selected again.
- Interface glyphs use Phosphor Duotone or Tabler Outline (MIT); active glyphs take the accent while keeping their family. Credits appear in About.
- Every add action uses one bare `plus` glyph (no circle, no "Add" label): the set Add tile shows it at
  36 px like an app icon, the dock `+` at the 24 px app icon size; labels and tooltips stay localized.

- Catalog freshness (verified M2): Start Menu `Programs` directory changes (user + all-users) and
  `PackageCatalog` install/update/uninstall events both fire for an unpackaged process. Signals are
  debounced (1.5 s quiet, 15 s max) and followed by one settle pass 8 s later, because Explorer
  registers a new shortcut slightly after the file appears. No polling; a reconcile also runs when the
  window is shown after 30 min without one.
- The catalog helper is the app executable itself (`zuno.exe --catalog-helper <dir>`, below-normal
  priority, no window): scan + icons run there and the app only reads `catalog.json`. Icons are served to
  the UI straight from the cache folder (`zuno_ui::Assets`, `catalog/<file>.png`). Packaged apps pick their logo the way
  Start does: `altform-unplated` for dark themes and, when shipped, `altform-lightunplated` for light ones
  (a `-light` sibling file the page asks for from the theme scheme; the route falls back to the dark file),
  then the plain targetsize/scale assets. The cache schema version is hashed into icon file names, so a bump
  re-extracts every icon under new names.
- Pictures drawn in a fixed-size box (subscription logos, game icons and banners, picked images) go
  through `zuno-app/src/picture.rs`, never a plain `img(path)`: GPUI's D3D11 renderer samples images
  bilinearly without mipmaps and rasterises `img` SVGs at 2× their own size, so a 128 px icon shrunk to
  18 px came out jagged (2026-12-12). Each picture is resampled once per device size (Catmull-Rom on
  premultiplied colour; SVGs rasterised at that size) on a background thread and drawn 1:1; the cache
  keeps one image per picture and size. A picture rounded inside a tile is rounded itself:
  `overflow_hidden` clips to a rectangle.
- **App and service icons inside widgets are the apps' original icons** (owner, 2026-12-14: the Claude
  mark tinted on a white disc was not Claude's icon). Agent usage, Agents and Discord
  draw them through `zuno-app/src/brand.rs`: the installed app's own catalog icon (the same extraction
  as the dock's app slots; Claude → Claude desktop, OpenAI / Codex → ChatGPT or Codex, Gemini, Discord),
  else a bundled full-colour icon (`resources/icons/brands`, Simple Icons CC0 paths in the brands'
  colours, `NOTICE.md`). The app is
  looked up when the icon is drawn, so the dock follows the catalog too. `picture.rs` cuts each icon
  to its slot's shape with an antialiased edge: a circle where the design draws discs (rings,
  stacks, the Discord rail), a rounded square with the theme's corners (`Theme::corners`) where it
  draws tiles (dock and card tiles, settings rows, service logos). **No white plate** (owner,
  2026-12-14): an icon with its own background or shape (Claude's square, Discord's disc with
  transparent corners) is drawn as it is, keeping its transparency; only a bare glyph (under 60 % of
  its square covered: ChatGPT's, Gemini's) gets a plate in the theme's solid
  card colour, drawn at 62 % in the theme's version (packaged apps' `-light` file and black bundled
  marks on light themes, white ones on dark themes). Slot sizes and overlaps are unchanged. Music, Open apps and Game reminders already drew catalog icons
  as they are; the GitHub widget keeps GitHub's own one-colour mark.
- Scripts launch in a visible PowerShell console with `-ExecutionPolicy RemoteSigned` for that process only.
- "Recent" lives in `%LOCALAPPDATA%\Zuno\recent.json` (state, never exported); sets and pinned items live in
  the config.

## Distribution & config
- Config writes: every change goes through
  `ConfigStore::edit`, which takes a per-file named mutex, re-reads the file, applies the change to that copy and
  writes atomically only if something changed. A newer-version file is never overwritten; a missing one is
  the first run (saved once, the hub opens). Recent uses the same lock (`RecentList::record_in`). A file watcher
  applies outside edits live. A file that cannot be read at all (a syntax error) is moved aside to a timestamped
  `config.invalid-<unix time>.json` (never overwriting an earlier backup), on start (defaults are used) and in
  `edit` (the edit is then written to a fresh file); if it cannot be moved, `edit` leaves it alone.
- Reading the config is tolerant, and saving never erases what this build could not read. A bad scalar option
  (an unknown enum value, a wrong type) falls back to its default and a bad section resets only that section.
  A list entry that still cannot be read (a pinned or set item with an unknown target, a widget kind from a newer
  build, a subscription with an invalid date, a game or reminder with an unknown schedule) is left out of the
  typed config and its raw JSON is written back in the same list on save (`Config::unparsed`); it goes away
  only with the widget, set or game that holds it. Exports drop the entries kept for desktop widgets (local).
- Config schema v4 adds a per-set `layout` (item id → window layout); v3 files migrate with empty layouts.
- Config schema v3: `pinned` entries are tagged `item` or `set`, and `hub` stores section
  visibility/collapsed state, including `widgets` (collapsed = icon rail). v1 files migrate on load (each
  pinned item gets `type: "item"`); v2 files get the v3 defaults (Running sets and All apps hidden, widgets
  folded into a section); files from a newer Zuno are never overwritten.
- Personal use first, intended to be open source; avoid design choices that block public release.
- Config schema v6 retires the `fluent-light` theme: v5 files that chose it get `frost`.
- Config schema v7 adds `widgets` (the panel's widgets in order, with their settings), `hiddenApps` and
  `appearance.uiScale`; v6 files get the default widgets and 100 %. Unknown or duplicate widget entries are
  skipped on load instead of making the file unreadable (unknown ones are kept raw, see above).
- Config schema v9 adds the personalization options to `appearance` (`accent`, `material`, `transparency`,
  `corners`, `tileSize`, `labels`, `density`, `icons`, `motion`, later `backgroundMotion`); their defaults are the v8 look, so v8 files
  load unchanged. An unusable value falls back to its default instead of making the file unreadable.
- Config schema v12 drops the entries of the removed Service status widget (`widgets`, `desktopWidgets`,
  `widgetSurfaces`, `dock.widgetOrder`).
- Config schema v10 adds portable `widgetSurfaces` (`kind → { panel, dock, compact? }`, omitted
  with both surfaces enabled and the panel card expanded),
  decoupling hub panel, dock, and desktop (`desktopWidgets`, kept local) visibility per widget while retaining
  inactive widget settings in `widgets`. Migrating from v9 marks existing desktop widgets `panel: false` and
  folds legacy per-widget dock-off settings (`agentUsage.dock: "hidden"`, `agents.dock: "hidden"`,
  `focus.dockTimer: false`) into `dock: false` while resetting those fields so
  re-enabling Dock works immediately.
- Config schema v8 drops `hub.runningSets` and `hub.pinned` and reduces `hub.widgets` to `{ collapsed }`; v7
  files with the panel hidden get the rail. It adds `mainWindow`, the local window placement.
- Config schema v5 adds `dock.hiddenStyle`, `dock.edgeReveal` and `backup.lastExport` (local bookkeeping, never
  exported); v4 files get micro notch and edge reveal on.
- Export writes the config with portable paths (`%VAR%`, AUMIDs) and without `backup`; Recent is not included.
  Import replaces the whole setup, expands paths for this PC and applies everything live (language, shortcuts,
  start with Windows, dock, window width); a file from a newer Zuno is refused with a message. Reset restores
  defaults (sets and pinned items included) after confirmation.
- "Start with Windows" is the `HKCU\…\Run` value `Zuno`; the toggle reads the registry (and Task Manager's
  `StartupApproved` disable), so it shows the real state. Enabling clears a Task Manager disable.
- Import keeps the local backup record, window placement and desktop widgets; reset keeps the backup record
  and window placement.
- "Start with Windows" registers the running `zuno.exe`; the configured shortcuts are registered at start.
- No cloud sync. Provide **config export/import** that tolerates different paths across PCs.

## i18n
- All user-facing strings localized: `en` (default) and `es`.
- One set of flat JSON dictionaries in `resources/locales`, used by Rust (tray) and sent resolved to
  the UI; English fills missing keys. Language follows the Windows display language unless the
  user picks one in settings (stored in the config). Debug builds override and hot-reload dictionaries live
  from `resources/locales` with per-file fallback to embedded JSON; release builds use embedded strings only.

- **Open apps mini task manager** (owner request): the dock preview and desktop cards rank up to seven programs together by resource use, including background programs, without a separate background section. Show column labels and an icon for ending a task. Compact desktop cards show the rows that fit.

- Open apps ranks resident working set including shared pages for each process, so background applications with heavily shared memory remain visible. Group totals may count shared pages more than once.

- Agent usage reports exact model IDs from local agent logs; when prices are unknown, the dock preview charts tokens instead of an empty cost graph. ChatGPT web usage is not available from these logs.

- The hidden dock marker offers micro notch, hairline, sphere, beacon and invisible. Visible markers remain legible at rest; they fade in briefly when the dock hides, respecting motion preferences. Invisible preserves only the edge reveal band.

- Hidden dock indicators can use a custom color or the theme default; the sphere has a shaded bubble highlight.
- The hidden dock indicator color uses an in-app saturation/brightness plane, hue strip and editable hexadecimal value, with the selected color shown on its control.

- Interface size is configured independently for the main window, dock, and desktop widgets. Existing setups retain their former size on all three surfaces.

- Agents reconstructs sessions silently on connection; only turns seen going notify (see Agents widget). Historical timestamps control session expiry.

- Interface glyphs use Phosphor Duotone by default or Tabler Outline, selected independently of the theme. Active glyphs use the accent without switching families.
