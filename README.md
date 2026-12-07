# Zuno Launcher

A fast, premium-feeling app hub and widget layer for Windows.

- **Hub** — an improved Start menu: group apps, folders and scripts into folders and sets.
- **Docks** — floating, auto-hiding docks that show any set; snap to an edge or place anywhere.
- **Set launch** — open a whole set at once, each window in a pre-defined position across monitors.
- **Widgets** — extensible modules (AI agents, subscription quotas, messages…) shown on screen edges, the taskbar area or on triggers.

> Status: v0.1 in development (milestone M1, app scaffold). Scope and milestones: [`docs/mvp.md`](docs/mvp.md);
> decisions: [`docs/decisions.md`](docs/decisions.md); visual prototype: [`design/`](design/).

## Repository layout

| Path | What |
|---|---|
| `crates/zuno-core` | Rust core library, no UI framework: config, i18n, theme tokens, notch geometry, Win32 helpers. |
| `app/` | Tauri 2 + Svelte 5 + Vite UI; `app/src-tauri` is the Tauri host (crate `zuno`). |
| `resources/` | Shared data: `locales/{en,es}.json` dictionaries and `themes/*.json` theme tokens. |
| `spikes/` | M0 throwaway spikes with their `FINDINGS.md` (not part of the workspace). |
| `docs/`, `design/` | Decisions, MVP scope and OpenPencil design files. |

## Development

Requirements: Windows 11, Rust (stable, edition 2024), Node.js 22+, the WebView2 runtime (ships with Windows 11)
and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) (MSVC build tools).

```powershell
cd app
npm install
npm run tauri dev                 # run the app (Vite on :1420, Rust host rebuilt on change)
npx tauri build --no-bundle       # release exe: target/release/zuno.exe
```

Zuno starts in the tray with the dock collapsed to a micro notch on the top edge; the very first start
also opens the main window. Use the tray icon, the global hotkey (default `Ctrl+Alt+Z`, changeable in the
main window's settings) or launch it again to show or hide it. Hover the notch or press the dock hotkey
(default `Ctrl+Alt+D`) to reveal the dock.
Config lives in `%APPDATA%\Zuno\config.json`; the app catalog cache, icons and recent launches in
`%LOCALAPPDATA%\Zuno`. Set `ZUNO_PERF=1` to append first-paint timings to `%LOCALAPPDATA%\Zuno\perf.log`.

Dev-only: `ZUNO_ISOLATED=1` skips the single-instance check so a second Zuno can run next to your own, e.g.
for automated UI checks. Point `APPDATA` and `LOCALAPPDATA` at a scratch folder for that process too, or both
instances share (and overwrite) the same config and cache:

```powershell
$env:ZUNO_ISOLATED = '1'; $env:APPDATA = "$env:TEMP\zuno-qa\roaming"; $env:LOCALAPPDATA = "$env:TEMP\zuno-qa\local"
..\target\release\zuno.exe
```

An isolated instance also keeps its own WebView2 data in `%LOCALAPPDATA%\Zuno\WebView2`, and
`$env:ZUNO_DEVTOOLS_PORT = '9333'` opens a WebView2 remote debugging port for it (Chrome DevTools Protocol).

Quality gates (run from the repository root unless noted):

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app; npm run check
```

Conventions for contributors and agents: [`AGENTS.md`](AGENTS.md). User-facing strings go in
`resources/locales`; colors, radii, fonts and materials come only from the theme tokens.

## License

Intended to be open source (license TBD).
