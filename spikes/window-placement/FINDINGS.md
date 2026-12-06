# S1 — Window placement: findings

Throwaway spike (`spike-placement`, `windows` 0.62). Build: `cargo build --release`.

```
spike-placement monitors | capture | bench
spike-placement launch <target> --monitor N --rect x,y,w,h [--maximized] [--args ".."]
spike-placement apply <layout.json>        # see layout.example.json
spike-placement close <hwnd>...
```

`--rect` is the **visible frame** (DWMWA_EXTENDED_FRAME_BOUNDS) relative to the monitor **work
area**, physical px. `capture` prints `rel_rect` in the same space so it can feed a layout.

**Test machine:** Windows 11 Pro 26300, **one monitor only** (1920×1080, 96 DPI, 100 %).
Cross-monitor and mixed-DPI moves were **not tested** (see "Not verified").

## Result: everything placed

All 7 targets were found and placed, cold (app not running) and warm (already running),
standalone and through `apply`. Times are from the launch call to the window first observed at
the target rect (`placed`); `found` is when the combined rule picked the window.

| App (target) | Cold found / placed (ms) | Warm found / placed (ms) | Who owns the window | Works with |
|---|---|---|---|---|
| Notepad (`notepad.exe`, Store alias) | 284–509 / 317–530 | 154–155 / 182–188 | `Notepad.exe` (one process for all windows) | cold: PID tree; warm: identity |
| Explorer folder | 418–860 / 435–893 | 738–802 / 786–840 | existing `explorer.exe` (new window, not a tab) | identity / diff / event |
| Calculator (AUMID) | 445–513 / 458–524 | 378–441 / 393–454 | `ApplicationFrameHost.exe` | identity (AUMID) / diff / event |
| Chrome (`--profile-directory=Default --new-window`) | 499–671 / 560–781 | 154–278 / 193–300 | `chrome.exe` browser process | cold: PID tree; warm: identity |
| VS Code (`Code.exe`) | 366–939 / 543–999 | 338–413 / 424–515 | `Code.exe` main process | cold: PID tree; warm: identity |
| Windows Terminal (`wt.exe`) | 440–630 / 458–646 | 219–232 / 229–250 | `WindowsTerminal.exe` | cold: PID tree; warm: launched-AUMID |
| PowerShell `.ps1` | 177–213 / 191–229 | 160–213 / 177–229 | **`WindowsTerminal.exe`** (default terminal) | console host probe only |

Extra cases:
- **Maximized** (`--maximized`): Chrome warm 251 ms, Notepad cold 455 ms. Restore rect stays at
  the target (+ invisible border), so un-maximize lands on the layout rect.
- **Already running, single instance, minimized**: VS Code with the same folder focuses the
  existing window (no new window). Found via foreground event on an existing matching window,
  restored from minimized and placed — 1525 ms, of which 1500 ms is the reuse grace period.
- **Chrome without a profile arg** (several profiles): first window is the *profile picker*
  (AUMID `Chrome.UserData.SystemProfile`); a second launch just focuses it.
- **`apply`, 7 entries, sequential**: 24.9 s cold / 23.4 s warm wall time, but that is 7 × the
  3 s post-placement watch. Sum of `placed` times ≈ 2.4 s (warm).

## Strategy comparison

All three ran side by side on every launch (10 ms polling for PID/diff; hook events carry their
own timestamp).

| Strategy | Result | Fails when |
|---|---|---|
| **PID / process tree** (launched pid + descendants) | Exact and earliest when it works (Notepad, Chrome, VS Code, Terminal cold) | The launched process hands off and exits: Explorer, every warm launch of Notepad/Chrome/VS Code/Terminal, `wt.exe` alias warm, Store apps (window is in `ApplicationFrameHost`, not the pid `IApplicationActivationManager` returns), scripts in Windows Terminal. ≈ half of the cases. Toolhelp snapshot costs **6.4 ms** each. |
| **EnumWindows diff** (snapshot before vs now) | Found a new window in every new-window case; within 10 ms of the hook | No new window (single-instance reuse). Cannot tell *whose* window appeared; with parallel launches or an unrelated popup it would pick wrong. Cheap: **49 µs** per pass (16 windows). |
| **SetWinEventHook** (`OBJECT_SHOW`, `OBJECT_UNCLOAKED`, `SYSTEM_FOREGROUND`, out-of-context) | Same or earlier than diff, no polling; only strategy that sees **reuse** (foreground of an existing window) | Needs `EVENT_OBJECT_UNCLOAKED`: UWP frames are shown cloaked, so `OBJECT_SHOW` alone missed Calculator. Same attribution problem as diff. |
| **Console host probe** (scripts) | `AttachConsole(pid)` → `GetConsoleWindow` → `GetAncestor(GA_ROOTOWNER)` returns the Windows Terminal window that owns the ConPTY pseudo-window (or the conhost window). Exact, ~250 µs. | Only for console processes. |

Attribution ("is this new window ours?") is what makes diff/hook usable. The identity check that
worked for every case: window exe == target exe, **or** == image of the launched process, **or**
window AUMID == launched-process AUMID / target AUMID. Reading the launched process' image and
AUMID from the `ShellExecuteEx` process handle right after launch resolves app-execution aliases
(`wt.exe` → Terminal AUMID) even after the stub exits. Window AUMID: `SHGetPropertyStoreForWindow`
(`PKEY_AppUserModel_ID`), else `GetApplicationUserModelId` of the window's process, else of the
`ApplicationFrameHost` child CoreWindow's process (~150 µs per window).

Combined pick order used by the spike: PID tree → console host → new window with matching
identity → (after 1.5 s grace) foreground of an existing matching window → (after grace) the only
new window.

## What fails / gotchas

- **Minimum size**: Chrome refused 480 px width (kept 654 px); Calculator once kept 533 px height
  for 516. Re-applying never converges — detect "re-apply changed nothing" and accept (spike does,
  `clamped: true`).
- **First `SetWindowPos` sometimes partially ignored** right after the window appears (Notepad,
  VS Code: 2 passes). Re-measure and re-apply up to 3 passes.
- **Explorer**: forward-slash paths silently open *Documents*; normalise to backslashes. On this
  machine a folder opens a new window in the existing shell process (not a tab).
- **Win11 Notepad** restores previous session tabs on cold start (first window title was an old
  file), so titles are not a reliable identity.
- **No app moved itself** after placement during a 3 s watch (Chrome/VS Code/Terminal restore
  their own bounds *before* showing). Keep a short watch anyway; it costs nothing event-driven.
- **Elevated windows**: not tested; UIPI makes `SetWindowPos` fail from a non-elevated process.
- **Snap state** (Snap Layouts / snap groups) has no public API to restore; only the rect can be
  reproduced (`IsWindowArranged` can detect it at capture time).
- **Minimized windows** report frame `-32000`; `capture` falls back to `rcNormalPosition`
  (workspace coords, includes invisible borders — needs the same border compensation).

## Not verified (single monitor)

Second monitor, mixed DPI, `WM_DPICHANGED` resizing during the move, monitor unplugged. The code
re-measures borders after each pass (borders scale with DPI) and maximizes only after the window
sits on the target monitor, but this is unproven. Re-run `launch --monitor 1` on a two-monitor,
mixed-scale setup before M4.

## Recommendation for `core`

1. **DPI**: process is Per-Monitor-V2; all geometry in physical px. Store layout rects relative to
   the monitor work area **plus** the monitor's DPI at capture and a stable monitor id
   (`QueryDisplayConfig` target device path, not `\\.\DISPLAYn` or enumeration index). If DPI
   differs on apply, scale the rect; if the monitor is missing, fall back to primary.
2. **Detection — event-driven, no polling**: install the WinEvent hooks (`OBJECT_SHOW`,
   `OBJECT_UNCLOAKED`, `SYSTEM_FOREGROUND`, out-of-context, skip own process) **only while a launch
   is pending**, unhook afterwards (idle CPU stays 0). Take one `EnumWindows` snapshot (50 µs)
   before launch. Attribute each candidate with: launched process tree (compute on demand, not per
   event: 6 ms), console-host probe for scripts, then identity (target exe / launched image /
   AUMID). Reuse = foreground of an existing matching window after ~1 s grace. Timeout ~15 s.
3. **Launch**: `ShellExecuteExW` + `SEE_MASK_NOCLOSEPROCESS` for exe, folder (`explorer.exe
   "<backslash path>"`) and `.ps1` (`powershell.exe -File`); `IApplicationActivationManager` for
   AUMIDs. Keep the process handle to read image/AUMID even if it exits. Catalog entries for
   Chrome should carry `--profile-directory`, VS Code `--new-window` when a new window is wanted.
4. **Placement**: `SW_RESTORE` if min/max → `SetWindowPos` (`SWP_NOZORDER|SWP_NOACTIVATE`) with
   border compensation (`GetWindowRect` − extended frame bounds), up to 3 re-measured passes →
   `SW_SHOWMAXIMIZED` if wanted. Then watch `EVENT_OBJECT_LOCATIONCHANGE` for that hwnd only for
   2–3 s, re-apply on drift, accept size clamps.
5. **Apply**: launch entries **concurrently**, serialising only entries that share an identity
   (two Notepad windows), so a set takes ≈ the slowest app (< 1 s here) instead of the sum.
   Report per entry: found/placed/clamped/failed reason.
