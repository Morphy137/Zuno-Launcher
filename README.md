# Zuno Launcher

A fast, premium-feeling app hub and widget layer for Windows.

- **Hub** — an improved Start menu: group apps, folders and scripts into folders and sets.
- **Dock** — one auto-hiding dock on the top edge. It collapses to a micro notch, reveals on hover or with its
  hotkey, and shows the apps of the active set section. Multiple, vertical or floating docks and a drag-to-edit
  mode are planned (see [`docs/mvp.md`](docs/mvp.md) › Out of scope).
- **Set launch** — open a whole set at once, each window in a pre-defined position across monitors.
- **Widgets** — Music, Running sets, Subscriptions, Agent usage, Open apps, Focus, Game reminders, Zuno actions,
  Discord, Agents and GitHub, each in the hub's panel, the dock or on the desktop.

> Status: 0.4.0 shipped (native app); since the GPUI migration (`docs/migration-gpui.md`) Zuno is a native Rust app.
> Scope and milestones: [`docs/mvp.md`](docs/mvp.md);
> decisions: [`docs/decisions.md`](docs/decisions.md); visual prototype: [`design/`](design/).

## Repository layout

| Path | What |
|---|---|
| `crates/zuno-core` | Core library, no UI framework: config, catalog, sets and placement, i18n, theme tokens, dock geometry, Win32 helpers. |
| `crates/zuno-shell` | GPUI (re-exported) plus the Win32 glue: window kinds, regions, hotkeys, tray, single instance. |
| `crates/zuno-ui` | Component library drawn with Zuno's theme tokens. |
| `crates/zuno-app` | The app (`zuno.exe`): dock, hub with settings, desktop widgets. |
| `resources/` | `locales/{en,es}.json`, `themes/*.json`, glyph SVGs and `windows/` (app icon, version info). |
| `crates/zuno-setup` | The installer's and uninstaller's own window. |
| `installer/` | Per-user installer: the window's page (`ui/`), the NSIS package (`zuno.nsi`) and `build.ps1`. |
| `vendor/` | Patched GPUI Windows backend and renderer (`scripts/vendor-gpui.ps1`). |
| `spikes/` | M0 throwaway spikes with their `FINDINGS.md` (not part of the workspace). |
| `docs/`, `design/` | Decisions, MVP scope, migration notes and OpenPencil design files. |

## Development

Requirements: Windows 10/11 and Rust (the toolchain pinned in `rust-toolchain.toml`, MSVC build tools and the
Windows SDK for `rc.exe`). No Node.js; only the installer's window uses WebView2, which comes with Windows. The installer also needs [NSIS 3](https://nsis.sourceforge.io).

```powershell
cargo run -p zuno-app                  # debug build with a console for logs
cargo build --release -p zuno-app      # release exe (no console): target\release\zuno.exe
.\installer\build.ps1                  # release exe + target\release\bundle\nsis\Zuno_<version>_x64-setup.exe
.\scripts\update-local.ps1             # the above, then a silent in-place update of the installed Zuno
```

The installer is per-user (`%LOCALAPPDATA%\Zuno`) and upgrades earlier installs in place, Tauri-era ones
included: it closes the running Zuno, keeps the config and starts Zuno again. Flags: `/S` silent, `/P` progress
only, `/UPDATE`, `/R` start Zuno afterwards, `/NS` no shortcuts, `/D=<folder>`. `zuno.exe --quit` asks a running
Zuno to quit.

An installed Zuno updates itself from this repository's
[releases](https://github.com/Morphy137/Zuno-Launcher/releases) when it starts (Settings › About turns it off).

Zuno starts in the tray with the dock collapsed to a micro notch on the top edge; the very first start
also opens the main window. Use the tray icon, the global hotkey (default `Ctrl+Alt+Z`, changeable in
Settings) or launch it again to show it. Hover the notch or press the dock hotkey (default `Ctrl+Alt+D`) to
reveal the dock.
Config lives in `%APPDATA%\Zuno\config.json`; the app catalog cache, icons and recent launches in
`%LOCALAPPDATA%\Zuno`. Set `ZUNO_PERF=1` to append timings to `%TEMP%\zuno-perf.log`.

Dev-only: `ZUNO_ISOLATED=<tag>` (letters, digits, `-`, `_`, `.`; `1` works too) runs a second Zuno next to
your own (its own single instance named after the tag; the global hotkeys stay with the first). Run
`zuno.exe --quit` with the same `ZUNO_ISOLATED` value to close it. Point `APPDATA` and `LOCALAPPDATA` at a scratch folder for that process too, or both
instances share the same config and cache:

```powershell
$env:ZUNO_ISOLATED = '1'; $env:APPDATA = "$env:TEMP\zuno-qa\roaming"; $env:LOCALAPPDATA = "$env:TEMP\zuno-qa\local"
.\target\release\zuno.exe
```

Quality gates (from the repository root):

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Conventions for contributors and agents: [`AGENTS.md`](AGENTS.md). User-facing strings go in
`resources/locales`; colors, radii, fonts and materials come only from the theme tokens.

## License

Intended to be open source (license TBD).
