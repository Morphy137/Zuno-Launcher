# S2 — Dock window spike: findings

Tauri 2.13 + Svelte 5, WebView2, Windows 11 (build 26300), 1920×1080 @ 100 %, release build.
Throwaway code; the parts worth keeping are called out in **Recommended approach**.

## Run

```powershell
npm install
npm run tauri dev                                  # dev (Vite on :1420)
npx tauri build --no-bundle                        # release exe in src-tauri/target/release
./scripts/smoke.ps1                                # functional checks (moves the mouse briefly)
./scripts/measure.ps1 -Seconds 60                  # CPU / memory, shown vs hidden, ± mitigations
./scripts/hover-cost.ps1                           # hot-zone window vs WH_MOUSE_LL
./scripts/capture.ps1                              # screenshots per backdrop -> %TEMP%\zuno-dock-captures
```

Variants are environment variables read at start: `ZUNO_START=shown`, `ZUNO_MITIGATIONS=0`,
`ZUNO_REGION=0`, `ZUNO_HOVER=llhook`, `ZUNO_BACKDROP=mica|acrylic|tabbed|blur|legacy-acrylic`,
`ZUNO_FORCE_ACTIVE=1`. Hotkey: **Ctrl+Alt+Z**. Log: `%TEMP%\zuno-dock-spike.log`.

## Results

| # | Requirement | Result |
|---|---|---|
| 1 | Transparent, undecorated, topmost, no taskbar, non-activating, top-centre, DPI | ✅ |
| 2 | Notch shape + click-through outside it | ✅ `SetWindowRgn` |
| 3 | Micro notch + hover reveal + 400 ms auto-hide, no polling | ✅ native layered hot-zone window |
| 4 | Hide while a fullscreen app is focused | ✅ WinEvent hooks |
| 5 | Mica / Acrylic on the shaped window | ❌ backdrop ignores the region → solid fill fallback |
| 6 | Global hotkey | ✅ `tauri-plugin-global-shortcut` |
| 7 | WebView2 idle cost + suspend | ✅ see numbers |

### 1. Window
- Builder: `transparent(true) decorations(false) shadow(false) always_on_top(true)
  skip_taskbar(true) focusable(false) focused(false) visible(false)`. Tao maps
  `focusable(false)` to `WS_EX_NOACTIVATE`; the spike adds `WS_EX_TOOLWINDOW` (hides it from
  Alt+Tab) on the HWND.
- Clicking the dock (synthetic click) leaves the foreground window unchanged ✅.
- **Gotcha:** tao rewrites `GWL_EXSTYLE` from its own flags whenever a flag changes, and its
  `show()` uses `SW_SHOW` (activates). After init the dock is shown/hidden only with raw
  `SetWindowPos(HWND_TOPMOST, SWP_SHOWWINDOW | SWP_NOACTIVATE)` / `ShowWindow(SW_HIDE)`.
- Placement: primary monitor (`MonitorFromPoint(0,0)`), `GetDpiForMonitor`, centred on the top
  edge; re-laid out on `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE(SPI_SETWORKAREA)`.
- DPI: only 100 % could be checked live (changing display scale was out of bounds for an
  unattended run). Geometry is computed in physical px from the monitor DPI and unit-tested at
  100/125/150 % (`cargo test`): all window sizes are integral (484×72 → 605×90 → 726×108,
  notch 56×8 → 70×10 → 84×12), region spans are symmetric and match the SVG path. The webview
  scales its CSS px with the window DPI, so the SVG (`viewBox`) needs nothing extra.
  **To verify manually at 125/150 %.**

### 2. Shape and click-through
- SVG path drawn exactly as specified (`#F3F3F3`, `drop-shadow`) inside a 484×72 window
  (8 px shadow pad left/right/bottom).
- **`SetWindowRgn`** with a region built from per-row spans of the notch (anti-aliased edge
  pixels included, +4 px margin for the visible part of the shadow): `WindowFromPoint` in the
  shoulder gap, below the shadow and outside the outer corners returns the window underneath ✅.
  Without the region (`ZUNO_REGION=0`) the same points hit the dock (WebView2 does not do
  per-pixel hit-testing on transparent pixels).
- Cost: zero at runtime (one region per layout change). Trade-off: the region clips the soft
  shadow to ~4 px; a wider margin makes the shadow area swallow clicks.
- Rejected: `WS_EX_TRANSPARENT` toggling (`set_ignore_cursor_events`) needs to know when the
  cursor re-enters the shape while the window ignores input → requires a global mouse hook or
  polling. `WM_NCHITTEST → HTTRANSPARENT` only forwards within the same thread and the WebView2
  child HWND belongs to another process.

### 3. Hidden state and hover
- The micro notch is **not** drawn by the webview: a tiny native `WS_EX_LAYERED` popup paints it
  once with `UpdateLayeredWindow` (premultiplied BGRA, 4×4 supersampled, hairline outline).
  Layered windows hit-test per pixel alpha, so the window only captures the mouse on the notch
  and on a 2 px alpha=1 (invisible) band along the edge, as wide as the dock body; everything
  else clicks through. This lets the webview stay fully hidden **and suspended** while collapsed.
- Reveal: `WM_MOUSEMOVE` on that window → resume webview → show dock. Hover → first presented
  frame: **76 ms** cold (first ever show), **15–28 ms** from a suspended webview (budget < 100 ms ✅).
- Auto-hide: the page reports `mouseover`/`mouseout` with no `relatedTarget` (window
  enter/leave) through sync commands; leave arms a 400 ms `SetTimer`; on expiry a one-shot
  `WindowFromPoint` check keeps the dock if the cursor is still on it. Also armed right after a
  hover reveal in case the pointer never enters. Verified: collapse ~400 ms after leaving.
- Cost comparison (`scripts/hover-cost.ps1`, dock hidden, synthetic mouse moves in the middle of
  the screen for 10 s): host CPU 31 ms for **both** modes (0.3 % of one core) — below what
  `TotalProcessorTime` (15.6 ms ticks) and `Sleep(1)`-paced injection (~64 moves/s) can
  separate. The difference is structural, not measurable here: the hot-zone window gets no
  messages unless the cursor is on it; `WH_MOUSE_LL` runs our hook for every mouse move
  system-wide (cost scales with mouse polling rate, up to 1000+/s on gaming mice), and stalls all
  input if our UI thread blocks past the hook timeout.
  The hot-zone window gets no messages unless the cursor is on it; `WH_MOUSE_LL` runs our hook
  for every mouse move system-wide (and adds latency to all input if our UI thread stalls).
  → **Hot-zone window.**

### 4. Fullscreen
- `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT | SKIPOWNPROCESS)` plus an
  `EVENT_OBJECT_LOCATIONCHANGE` hook scoped to the **foreground process only** (re-registered on
  each foreground change) catches apps that go fullscreen without a focus change (F11, video).
  Rule: foreground window (DWM frame bounds) covers the dock's monitor rect; desktop/taskbar
  classes ignored.
- Verified with a borderless monitor-sized window: dock + notch hide, notch returns on close.
  Only 2 WinEvents were delivered during a hover/leave cycle.
- Compared signals (logged side by side): `SHQueryUserNotificationState`, queried inside the
  hook, returned `5` (ACCEPTS_NOTIFICATIONS) when the fullscreen window came up and `2` (BUSY)
  right after it closed — the shell updates it lazily, so it lags behind the hook. It is a
  query (no event), so using it alone would require polling → rejected. `ABN_FULLSCREENAPP` from a
  space-less appbar registration (`ABM_NEW` without `ABM_SETPOS`) fired open/close within ~30 ms
  of the hook and is a valid fallback, but it is per-appbar-monitor and known to be flaky with
  multiple monitors. → **WinEvent hooks as the source of truth.**

### 5. Mica / Acrylic
Tested via `window-vibrancy` 0.8 (`apply_mica`, `apply_tabbed`, `apply_acrylic` →
`DWMWA_SYSTEMBACKDROP_TYPE`; `apply_blur` → accent blur) and the undocumented
`SetWindowCompositionAttribute(ACCENT_ENABLE_ACRYLICBLURBEHIND)`:
- **All of them paint the full window rectangle** — DWM draws the backdrop/accent ignoring
  `SetWindowRgn`, so the concave shoulders, the outer corners and the shadow pad get filled.
  Hit-testing still follows the region. Legacy blur renders black outside the SVG.
- The dock never activates, so DWM system backdrops stay in their inactive (flat tint) look;
  forcing `WM_NCACTIVATE(TRUE)` changed nothing visible.
- **Fallback:** solid theme surface (`#F3F3F3`) drawn by the webview, which already matches the
  approved light design. A real shaped material would need a Windows.UI.Composition host
  backdrop brush clipped to the notch geometry (`DWMWA_USE_HOSTBACKDROPBRUSH` +
  `ICompositorDesktopInterop`) composed under a WebView2 in visual hosting mode — a separate
  spike if translucency becomes a must for the dock.

### 6. Global hotkey
`tauri-plugin-global-shortcut` 2.4 (`RegisterHotKey` under the hood, event-driven). Handler
forwards to the main thread (`run_on_main_thread`) and toggles; triggered by `SendInput` in the
measurement script ✅. A hotkey reveal is not auto-hidden until the pointer enters and leaves.

### 7. WebView2 idle cost
Hide path: `ShowWindow(SW_HIDE)` → `controller.SetIsVisible(false)` →
`ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` → `ICoreWebView2_3::TrySuspend` (completes in
1–4 ms). Show path: `Resume` → `SetIsVisible(true)` → target `NORMAL`. A dock that starts hidden is
suspended as soon as the page reports ready. Baseline ("no mitigations") hides the window only.

`scripts/measure.ps1 -Seconds 60`: host + all `msedgewebview2.exe` descendants (7 processes),
10 s settle, 60 s window, idle desktop. CPU in % of one core (÷ 16 logical cores for Task
Manager style). Private WS = Task Manager "Memory"; commit = private bytes.

| Mitigations | State  | CPU (% core) | Private WS | Host only | Commit |
|-------------|--------|-------------:|-----------:|----------:|-------:|
| off         | shown  | 0.23 %       | 86.3 MB    | 3.3 MB    | 142 MB |
| off         | hidden | 0.52 %       | 84.7 MB    | 3.2 MB    | 140 MB |
| **on**      | shown  | 0.52 %       | 87.7 MB    | 3.3 MB    | 143 MB |
| **on**      | hidden | **0.05 %**   | **10.1 MB**| 3.3 MB    | 142 MB |

(A first 30 s run gave the same picture: 84.7 → 7.6 MB hidden with mitigations.)
- Idle CPU is near zero in every state (≤ ~0.5 % of one core = a few 15.6 ms scheduler ticks per
  minute, mostly in a WebView2 child); only the suspended state is effectively 0.
- Suspend + low memory target trims the private working set by ~88 % (≈ 75 MB) while hidden.
  Commit stays (~142 MB): pages are trimmed, not freed, so they come back on reveal (first frame
  15–28 ms after resume, no visible cost).
- Budget check (`mvp.md`: < 150 MB private WS for dock + hidden main window): dock alone is
  ~88 MB shown / ~10 MB hidden; a second window in the same WebView2 environment adds a renderer,
  so keep **one shared environment** and suspend everything that is hidden.
- Note: the foreground-process location hook delivered 204 WinEvents in 70 s while the
  foreground app (an Electron app) was animating — cheap, but it is the one event source that
  scales with someone else's activity.

## Recommended approach for the real dock
1. One Tauri webview window per dock, created hidden with the builder flags above; after
   creation only raw Win32 show/hide (`SWP_NOACTIVATE`), `WS_EX_TOOLWINDOW` added by hand.
2. Click-through via `SetWindowRgn` from the shared notch geometry (keep `geometry.rs` as the
   single source for SVG, region and native notch; generalise for left/right/bottom edges).
3. Collapsed state = native layered micro-notch window (no webview) that is also the hover hot
   zone. No `WH_MOUSE_LL`, no polling.
4. Suspend + low memory target whenever the dock is collapsed; resume on reveal (< 30 ms).
5. Fullscreen: foreground WinEvent hook + foreground-process-scoped location hook.
6. No DWM material on the notch: theme token solid surface; revisit with a composition
   host-backdrop spike only if a translucent dock theme is required.
7. Hotkey through `tauri-plugin-global-shortcut`.
8. Keep all of this in the Rust `core` crate; the UI only renders and reports enter/leave.
