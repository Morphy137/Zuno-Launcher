# Migration to GPUI

Decision and rationale: `decisions.md` › UI framework. Spike: `spikes/gpui/FINDINGS.md`.

Strategy: **strangler**. The Tauri app (`app/`) keeps building, passing its tests and shipping until phase 8.
`crates/zuno-core` stays UI-agnostic and is used by both hosts. GPUI is only used through `crates/zuno-shell`
(it re-exports `gpui`), so a GPUI upgrade or a Windows-backend quirk is fixed in one crate.

| Phase | Scope | Status |
|---|---|---|
| 0 | Feasibility spike (`spikes/gpui`) | Done: GO with the idle patch |
| 1 | `crates/zuno-shell`: window kinds, Win32 glue, hotkeys, tray, single instance, patched GPUI, toolchain | **Done** |
| 2 | Typed theme tokens, i18n and icons in `zuno-core` (no CSS variables) | In progress (separate session) |
| 3 | Component library on `gpui-component` 0.13 (same pin); accessibility roles live here | Pending |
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

## Notes for later phases

- **Kept in `zuno-core`, used by both hosts**: notch window (`dock::notch`), layered windows, notch geometry and
  region spans, taskbar thickness, monitors, fullscreen detection (`dock::winevents::covers_monitor`), WinEvents.
- **Duplicated until phase 8**: the Tauri app keeps `tauri-plugin-global-shortcut`, `tauri-plugin-single-instance`
  and Tauri's tray; `zuno-shell` has its own implementations. Delete the Tauri ones with `app/`.
- Single-instance names differ (`Zuno.Instance.<name>`), so the GPUI build and the Tauri build can run side by side.
- DPI: the math is unit-tested at 100/125/150 %, but on screen only 100 % has been checked so far.
- Accessibility (AccessKit roles) and text input (`gpui-component` `Input`) are phase 3 work.
