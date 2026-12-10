# MVP — Zuno Launcher v0.1

Approved scope for the first usable version. Decisions behind it live in `decisions.md`.

## In scope
- **Dock** (top edge, one dock): P10 slots with the L2 left cluster (an `apps` glyph button and a column of
  circular section pagination dots), apps of the active section with running indicators, one media widget
  (Windows media session / SMTC). No right-hand actions (see `decisions.md` › Docks). Auto-hide to the micro
  notch, reveal on edge hover, global hotkey.
- **Main window**: v6 design V1 (Pinned, Recent, Running sets, collapsible sections, widgets panel)
  and V2 (set opens on top, Win11 folder style). Pinned tiles reorder by drag; apps can be hidden.
- **Widgets**: registry with an add-widget picker and per-card menu; Media (SMTC with artwork), Running sets
  and Subscriptions (manual renewals) by default; icon rail when collapsed.
- **App catalog**: installed Win32 and Store apps with icons; folders and scripts as items.
- **Sets**: create, rename, edit items; **Launch set** opens every item and places each window at
  its saved position across monitors. Layout is captured from the current window positions
  ("Save current layout"); the visual layout editor comes later.
- **Config**: local file under `%APPDATA%\Zuno`; export/import that survives different paths
  (environment-variable paths, AUMIDs for Store apps).
- **Settings**: hotkey, start with Windows, auto-hide behavior, export/import.
- **Theme**: v9 built-ins (Frost default, Graphite, Midnight, Adaptive), read exclusively from theme tokens.
- **Interface size**: 50–150 % for the window, settings, flyout and dock.
- **i18n**: infrastructure plus `en` and `es` dictionaries.

## Out of scope (later)
Multiple docks, vertical/floating docks, "Edit dock" drag mode (presets only),
other widgets (AI quotas, messages, weather), several widgets of one kind, visual layout editor, taskbar integration, plugins, final logo.

## Performance budget
- Idle CPU (dock hidden): ~0 %, no timers or polling in the UI.
- Memory (dock + hidden main window): target < 150 MB total private working set.
- Dock reveal: < 100 ms from hover; cold start to dock visible: < 1 s.

## Milestones

> Historical (Tauri era). M1–M5 below describe the original Tauri plan. The GPUI phases that replaced it, and
> their numbers, are in [`migration-gpui.md`](migration-gpui.md).

- **M0 — Spikes** (below): de-risk before building.
- **M1 — Scaffold**: Tauri 2 + Svelte app, Rust workspace (`core` crate + app), config, i18n,
  theme tokens.
- **M2 — Catalog + main window.**
- **M3 — Dock.**
- **M4 — Sets + launch with layout.**
- **M5 — Polish**: perf budget check, settings, export/import.

## M0 spikes

> Historical (Tauri era). The spikes' findings are in `spikes/*/FINDINGS.md`; the current app is described in
> [`migration-gpui.md`](migration-gpui.md).

Each spike is a throwaway, standalone crate under `spikes/<name>/` (not part of any workspace) with
a short `FINDINGS.md`: what works, what does not, recommended approach, measured numbers.

- **S1 — Window placement**: launch an app (Win32 exe, Store app by AUMID, Chrome/VS Code style
  multi-process apps), find its real top-level window, move/resize it to a target rect on a given
  monitor with correct per-monitor DPI, and restore maximized/snapped states. Capture current
  positions of running windows to a list.
- **S2 — Dock window (Tauri 2)**: transparent, shaped (notch with concave shoulders), always-on-top,
  non-activating window on the top edge; edge hot zone reveal/auto-hide; hide while a fullscreen
  app is focused; Mica/acrylic background; global hotkey; WebView2 suspend when hidden. Report idle
  CPU and memory.
- **S3 — App catalog**: enumerate Start menu apps (Win32 shortcuts + Store/UWP via the AppsFolder /
  PackageManager), resolve launch targets, extract icons to PNG at 32/64 px, and time a full scan.

## Measurements (Tauri era)

> Historical. The sections from here to the end of this file were measured on the Tauri app. The method is
> still the one [`migration-gpui.md`](migration-gpui.md) uses: release build, 1920×1080 at 100 %, private working
> set 60 s after start, idle CPU over 45 s with the dock collapsed and the hub hidden. The GPUI numbers are there.

## M5 performance check (release build, isolated instance, 1920×1080 @ 100 %)
- Cold start to dock (micro notch visible): 456–489 ms. Dock reveal from an edge hover to the dock window
  shown: 5–9 ms.
- Private working set, zuno + 7 WebView2 processes: 12.8 MB with the hub never shown, 52.7 MB right after the
  hub was shown and hidden, 16.8 MB a minute later (suspended pages are trimmed).
- Idle, dock and hub hidden: 0 ms CPU in zuno.exe over 45 s; 16 ms in one WebView2 process.

## MVP feedback check (release build, isolated instance, 1920×1080 @ 100 %)
- Dock reveal (hotkey or notch hover) to first dock pixels on screen: ~35–45 ms; the grow-out-of-the-notch
  motion then plays on screen (the page stays live while collapsed).
- Private working set, zuno + 7 WebView2 processes: 40.7 MB with the hub never shown, 47.9 MB right after
  the hub was shown and hidden, 19.6 MB a minute later.
- Idle, dock collapsed and hub hidden: 0 ms CPU in zuno.exe and its WebView2 processes over 45 s.

## Widgets and interface size check (release build, isolated instance, 1920×1080 @ 100 %)
- Dock reveal from the hotkey to the first dock pixels on screen: 50–59 ms.
- Private working set, zuno + 7 WebView2 processes: 44.3 MB with the hub never shown (a minute after start),
  126.7 MB right after the hub was shown and hidden, 16.3 MB a minute later.
- Idle, dock collapsed and hub hidden, with a media session playing: 0 ms CPU in zuno.exe and 32 ms in the
  WebView2 processes over 45 s.

## Dock shape and memory recheck (release build, isolated instance, 1920×1080 @ 100 %)
- Private working set, zuno + 7 WebView2 processes: 44.3 MB with the hub never shown (60 s after start), 87.0 MB
  right after the hub was shown and hidden, then 24.2, 25.1 and 27.2 MB 1, 2 and 5 minutes later. The build
  measured above (7fb0639) gives the same on the same machine and day (44.6, 75.6, then 24.9, 25.4 and 27.4 MB), so
  the earlier 16–20 MB readings were run-to-run variance in WebView2 trimming, not a code regression; the
  133 MB seen in round 3 came from a debug build measured right after the hub was used.
- Idle, dock collapsed and hub hidden: 0 ms CPU in zuno.exe and its WebView2 processes over 45 s.
