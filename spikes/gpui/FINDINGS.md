# Phase 0 — GPUI feasibility spike: findings

Question: is GPUI good enough to replace Tauri 2 + Svelte + WebView2 for Zuno (dock, hub, and desktop
widgets that live on the desktop as their own windows)?

**Answer: GO**, on one condition: Zuno carries a ~40-line patch to GPUI's Windows backend (or gets it
upstream) so idle windows stop redrawing. With the patch every number beats the Tauri build, idle CPU is
0 ms, and one more desktop widget costs about 1 MB instead of a WebView.

Throwaway code. Windows 11 (build 26300), 1920×1080 @ 100 %, 120 Hz display, release build, same machine
as the Tauri numbers in `docs/mvp.md`.

![Dock, hub and five desktop widgets](screenshots/overview.jpg)
![Dock, hover label](screenshots/dock-zoom.png)

## Run

```powershell
cargo fetch
./scripts/vendor-patched.ps1          # vendor/gpui-pre-windows = crates.io source + patches/*.patch
cargo build --release
./target/release/spike-gpui.exe --hub-hidden --widgets 5 --tick
./scripts/measure.ps1 > results.txt   # every number below (sends hotkeys and wheel input)
```

Flags: `--no-dock`, `--hub` (shown at start) / `--hub-hidden`, `--widgets N`, `--tick` (widget #1 updates
once per second), `--no-progman`. Hotkeys: **Ctrl+Alt+G** dock, **Ctrl+Alt+H** hub, **Ctrl+Alt+Q** quit
(not Ctrl+Alt+D, so it runs next to the installed Zuno). Log: `%TEMP%\zuno-gpui-spike.log`. Icons come
from the real catalog cache (`%LOCALAPPDATA%\Zuno\catalog.json` + `icons/`). `SPIKE_SHADOW=none|plain|transparent`
switches the shadow-window experiments of workaround 5; `SPIKE_DEBUG=1` logs region geometry.

## Version

- `gpui = { package = "gpui-pre", version = "=0.3.16" }` and `gpui_platform = { package =
  "gpui-pre-platform", version = "=0.3.16" }`: the crates.io snapshot of **zed@344bcda**, the same one
  `gpui-component` 0.13 builds on. Upstream `gpui` 0.2.2 is frozen since Oct 2025; do not use it.
- Needs **Rust 1.100** (`std::mem::DropGuard`): pinned with `rust-toolchain.toml` (installed 1.100.1 next
  to the default 1.99). Zed tracks the newest stable, so Zuno must too.
- API stability: pre-1.0, breaking changes between snapshots (e.g. `open_window` became async and returns
  a `Task`, `with_spring`, frame-interval options). Pin an exact version and upgrade deliberately, one
  snapshot at a time; `gpui-component` pins the same version, so upgrade them together.
- Cost: 6.3 k-line `Cargo.lock`, 12.4 MB stripped exe, first release build ~4 min, incremental release
  build ~45 s (no hot reload like Vite).

## Results vs Tauri

| Metric | Tauri (docs/mvp.md) | GPUI spike |
|---|---|---|
| Cold start → first dock frame | 456–489 ms | **190–300 ms** (process creation → first dock frame, in-app) |
| Hotkey → first dock pixels on screen | 35–59 ms | **24–26 ms** (screen-pixel probe, 10 runs); 12–16 ms to frame presented (in-app) |
| Reveal motion (260 ms) | plays on screen | **22–31 frames, 8.3 ms average at 120 Hz, 0 frames over 25 ms** (a few runs had one 16.7–17.6 ms frame) |
| Hub: cold start → first paint | — | 300–360 ms (hub shown at start) |
| Hub: hotkey → first pixels (opened hidden) | — | 18–30 ms |
| Private WS, dock + hub never shown | 40.7–44.3 MB | **26.5 MB** |
| Private WS, hub shown (+ scrolled 200 tiles) | — | 38.6 MB |
| Private WS right after hub hidden | 47.9–126.7 MB | **31.8 MB** |
| Private WS 1 min after hub hidden | 16.3–27.2 MB (WebView2 trims) | 31.4 MB (no trim; see risks) |
| Desktop widgets 0 / 1 / 5 / 10 (dock + hidden hub) | each widget = another WebView | 26.4 / 33.0 / 38.4 / 43.5 MB: **~1–1.3 MB per widget** after the first (+6.6 MB) |
| Everything open: dock expanded, hub shown, 10 widgets | — | 55.3 MB |
| Idle CPU over 45 s, dock collapsed, hub hidden | 0 ms (zuno.exe) | **0 ms** |
| Idle CPU over 45 s, dock expanded / hub shown / 10 widgets / all open | — | **0 ms** each |
| CPU over 45 s, 1 or 10 widgets with one ticking at 1 Hz | — | 47–78 ms |
| Idle CPU **without** the patch | — | 800–2 700 ms per 45 s, growing with the window count |

Private working set = `Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate` summed over the process
tree (GPUI is one process). Tauri's 16–27 MB "a minute later" relies on WebView2 suspending and trimming;
GPUI keeps its 31 MB but never has the 50–127 MB spikes.

## What works

- **Dock**: one transparent (`WindowBackgroundAppearance::Transparent`, DirectComposition, per-pixel alpha),
  topmost, non-activating tool window (no taskbar, no Alt+Tab) as wide as the monitor. The notch with
  concave shoulders is painted as **one antialiased path** (`PathBuilder` polygon) with the D2 look: v9
  gradient slab, dark hairline + 1 px inner rim light, lower-half sheen, recessed media well (GPUI has
  **inset box shadows**), engraved separator. `SetWindowRgn` limits hit-testing; clicks outside the shape
  reach the window below (verified with `WindowFromPoint`), clicks on it do not steal focus.
- **Reveal/hide**: grows straight out of the 56×8 notch in 260 ms (enter curve) and retracts in 190 ms
  (exit curve), content fades in clipped to the live shape, driven by `request_animation_frame` only while
  it runs. Hover: icon scale 1.12 + glow with interruptible springs (`with_spring`, no overshoot); the
  drip label slides out from under the body and glides between slots (spring on its position), lingering
  140 ms. All motion tokens fit in a few lines of Rust (`motion.rs`).
- **Soft outer shadow** in a separate click-through window (`WS_EX_LAYERED | WS_EX_TRANSPARENT`) under the
  dock, the same split as the Tauri dock: layered + DirectComposition works once DWM's frame is off.
- **Hub**: Mica (`WindowBackgroundAppearance::MicaBackdrop`), custom 34 px titlebar where the min/max/drag
  areas are real Win32 hit-test areas (`window_control_area` → `HTCAPTION`/`HTMAXBUTTON`, so Snap layouts and
  double-click maximize work), type-to-search over 200 tiles, `uniform_list` virtualised scrolling,
  hover cards. A hidden window does not render at all until shown.
- **Desktop widgets**: each is its own window (~1 MB), bottom of the z-order (subclass forces
  `HWND_BOTTOM` on `WM_WINDOWPOSCHANGING`), tool window (no taskbar / Alt+Tab), **survives Win+D** (owner =
  `Progman`: still visible and not minimised after "show desktop", checked on screen), **draggable** by the
  whole card (`window_control_area(Drag)` → native `HTCAPTION` move, no activation). A 1 Hz clock costs
  ~1–1.7 ms of CPU per second.
- **Raw HWND**: `Window` implements `raw_window_handle::HasWindowHandle` → `RawWindowHandle::Win32`. Every
  Win32 style, subclass, region and DWM attribute in this spike goes through it.
- Text is DirectWrite (`font_family("Segoe UI")`), images load from paths (PNG icons from the catalog cache).

## What needed Win32 workarounds (all small, all in `src/win.rs` unless noted)

1. **Idle CPU (the big one)**: the Windows backend runs a `VSyncProvider` thread that calls `DwmFlush()`
   forever and `RedrawWindow`s **every window on every vsync**, even when nothing changed. GPUI already has
   the hook to avoid it (`PlatformWindow::frame_waker`, implemented on macOS and web), but Windows does not
   implement it. `patches/gpui-pre-windows-idle.patch` implements it: the vsync thread blocks on a condvar
   until a presentable window has frame demand (dirty view, next-frame callback, animation). Result: 0 ms
   idle in every scenario; animations, hover, input, ticking widgets and hidden→shown windows all still
   draw. Hidden, minimised or cloaked windows do not create demand (they would spin the loop without being
   able to present; showing them sends `WM_PAINT`, which draws them).
2. GPUI answers `WM_MOUSEACTIVATE` with `MA_ACTIVATE` → subclass returning `MA_NOACTIVATE` (dock, widgets).
3. Inactive windows are capped at ~30 fps by default → `inactive_frame_interval: None` on the dock, its
   shadow and widgets (they are never active). Without it the reveal ran at 30 fps.
4. `WindowKind::PopUp` places the client area 4 px above the requested origin (border-offset bug) →
   `align_client` moves the window after creation; regions also need the invisible-border offset.
5. Transparent PopUps without a region get DWM's frame shadow and rounded corners (a milky band over the
   desktop) → `DWMWA_NCRENDERING_POLICY = DISABLED` + `DWMWCP_DONOTROUND`.
6. `SetWindowRgn` clips DirectComposition content too → the outer shadow needs its own window (as in Tauri).
7. No show/hide API → `ShowWindow`; a window opened hidden only gets its requested size through
   `window.activate_window()` the first time (plain `ShowWindow` shows it at `CW_USEDEFAULT` size).
8. No global hotkey → `RegisterHotKey` on a message thread, forwarded with `async-channel` to a
   `cx.spawn` loop (works well: hotkey → frame 12–16 ms).
9. No tool-window / bottom / desktop-owner options → `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, subclass, owner.

## Not done or not good yet

- **Accessibility**: GPUI has AccessKit → UI Automation on Windows, but it is **opt-in per element**
  (`.id(...).role(Role::Button)` + labels). The spike sets no roles, so a screen reader sees an empty
  window. WebView2 gave this for free; the migration must budget it (roles in the component library).
- **Text input**: GPUI core has no text field (the hub search is hand-rolled key handling, no caret, no IME,
  no selection). `gpui-component` has `Input`; use it.
- No drop-shadow filter for images (dock icons have no float shadow here; bake it in the cached PNGs or
  paint a blurred copy), no CSS-like clip-path (paths cover it), no blur/backdrop filters.
- Only checked at 100 % scale on one monitor; DPI is handled by GPUI (logical px) but the Win32 parts
  (regions, `align_client`) were only verified at 100 %.
- No screen recording: smoothness is measured from frame timestamps (no frame over 25 ms; 120 Hz).
- Notch hover-dwell reveal, fullscreen detection, theme tokens and i18n were out of scope.

## Risks for a full migration

1. **Carrying a GPUI patch.** Without it idle CPU is not zero (800–2 700 ms/45 s). Options: a fork pinned to
   the snapshot (`[patch.crates-io]`, as here), plus an upstream PR implementing `frame_waker` on Windows
   (the hook exists, so it is likely welcome). Each GPUI upgrade must re-check it.
2. **Pre-1.0 API churn + newest-Rust requirement.** Snapshot upgrades will break code; keep GPUI behind
   Zuno's own component layer so churn stays in one crate.
3. **Accessibility and text input are now Zuno's job** (roles, focus order, IME).
4. **Windows-specific quirks** (items 2–7 above) are each small but live in GPUI's backend; a GPUI update can
   change them (e.g. the 4 px offset). Keep them in one `shell` module with tests.
5. **Iteration speed**: ~45 s release rebuilds vs Vite HMR; design iteration in code gets slower (debug
   builds and a small preview binary per component help).

## Adjusted migration phases

1. **Shell crate** (`crates/zuno-shell`): GPUI app + Win32 glue from this spike (`win.rs`): window kinds
   (dock, shadow, hub, widget), regions, z-order, hotkeys, DWM attributes, the vendored
   `gpui-pre-windows` patch and `rust-toolchain.toml`. Upstream PR for `frame_waker` in parallel.
2. **Theme + i18n in Rust**: theme JSON tokens → a `Theme` global (colors, radii, motion tokens as
   `motion.rs`); `resources/locales` read directly in Rust (already shared today). No CSS variables.
3. **Component library** on `gpui-component` 0.13 (same `gpui-pre` pin): buttons, input (search), menus,
   flyouts, dialogs, toggles, setting cards, tooltips; **accessibility roles here**, once.
4. **Dock** first (smallest surface, biggest win): port the D2 shape, reveal, label styles, app slots,
   wells, notch window (can become another GPUI window instead of a layered GDI one), shadow window.
5. **Hub**: pinned grid with drag reorder, sets overlay, recent, all apps, widgets panel.
6. **Desktop widgets** (new feature, now cheap: ~1 MB and 0 ms idle each) — drag out of the hub into a
   pinned widget window.
7. **Settings** view inside the hub.
8. **Remove Tauri**: drop `app/` (Svelte, WebView2 tuning, 68 commands → direct calls into `zuno-core`),
   replace the NSIS/Tauri bundler with a plain installer (e.g. WiX or NSIS script) and drop the WebView2
   bootstrapper.

`zuno-core` stays UI-agnostic and is reused as is; the 68 Tauri commands become plain method calls.
