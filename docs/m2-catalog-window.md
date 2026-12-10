# M2 — App catalog + main window: notes

> Historical (Tauri era). `app/` was removed in phase 8; the catalog parts in `zuno-core` still apply.

## Architecture
- `zuno-core::catalog`
  - `model` — pure rules: ids, classification, filtering, dedupe, fingerprints (unit-tested).
  - `cache` — `%LOCALAPPDATA%\Zuno\catalog.json` (+ `icons/`), schema version, `reconcile` by id +
    fingerprint, icon pruning (unit-tested).
  - `scan` (STA thread) and `icons` (up to 4 STA workers) — Windows only; ported from the S3 spike.
  - `helper` — the short-lived process: scan, reconcile with the cache, extract only what changed.
  - `watch` — Start Menu `ReadDirectoryChangesW` threads (blocking, zero idle CPU), `PackageCatalog`
    events, one shared debouncer.
  - `lookup` — resolves config items to catalog entries (icons, "not installed").
- `zuno-core::config` — schema v2, `edit` (pin/unpin, set CRUD), migration.
- `zuno-core::{launch, dialog, recent}` — single-item launch, native folder/script pickers, Recent list.
- `app/src-tauri` — `state` (config + catalog + recent), `hub` (view models + commands, one
  `zuno://hub` push replaces the UI state), `catalog` (helper orchestration, icon scheme), `hotkey`.
- `app/src` — Svelte components; they read only theme tokens and localized strings.

## Measurements (release build, this PC, Windows 11 26300, 194 apps)
| What | Result |
|---|---|
| Full scan + icons, first run (helper) | ~3.1 s (scan 0.3–0.6 s, 194 icon pairs) |
| Reconcile with warm cache (helper) | ~0.35–0.45 s, no icon work |
| Idle, main + dock hidden, after full scan | **9.5-11.4 MB** private working set for the whole tree (zuno.exe 6.3 MB + 7 WebView2 processes); one earlier run read 27 MB before WebView2 trimmed itself |
| Idle CPU, hidden | zuno.exe **0 ms / 60 s**; whole tree 0.00-0.16 % of one core (a single WebView2 process, ~31 ms / 60 s) |
| Main window shown and idle | ~55 MB private working set, ~0.8 % CPU right after showing |
| Main window, cold: process start → first paint | 430–480 ms (4 runs, WebView2 profile warm) |
| Main window, warm: show request → first paint | 23–47 ms (median ~28 ms, suspended webview resumed) |
| Start Menu change → catalog updated | ~2 s (shortcut created), removal ~0.5 s |
| Package event → reconcile | fires on re-registering an installed Store package |

A true after-reboot cold start was not measured. Multi-monitor / mixed-DPI placement is not exercised by M2.

## Deferred
- Drag to reorder pinned tiles and set items; drag-and-drop of files/folders onto the window.
- User "hidden apps" list and per-locale filter names (S3 follow-up); dark/light icon variants.
- Widgets panel content, Running sets (M4), layout editor and positions (M4), dock button (M3).
- Settings beyond language and hotkey (start with Windows, export/import UI) — M5.
