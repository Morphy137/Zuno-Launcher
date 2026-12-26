<div align="center">
  <img src="resources/brand/zuno.svg" width="96" alt="">
  <h1>Zuno Launcher</h1>
  <p>A fast app hub, dock and widget layer for Windows. Native, written in Rust.</p>
  <p>
    <a href="https://github.com/Morphy137/Zuno-Launcher/releases/latest"><b>Download</b></a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="docs/decisions.md">Design decisions</a>
  </p>
</div>

![Zuno's dock, window and desktop widgets on a Windows 11 desktop](docs/images/overview.webp)

## What it does

- **Window**: your pinned apps, folders and scripts, grouped into sets, with search over everything installed.
- **Sets**: open a whole set at once, each app in the position you saved, across monitors.
- **Dock**: hides on the top edge and comes out when the pointer reaches it. Scroll to change its set; hover a
  widget to see more of it.
- **Widgets**: in the window, in the dock or on the desktop, in three sizes. Music, Running sets, Subscriptions,
  Focus, Open apps, Game reminders, Zuno actions, Discord, GitHub, Agents and Agent usage.
- **Themes**: nine built in, plus your own, with accent color, window materials (Mica, Acrylic, Liquid Glass…) and
  two icon families.
- **Light**: next to no CPU while idle, and no browser engine inside.

<table>
  <tr>
    <td width="50%"><img src="docs/images/dock.webp" alt="The dock with the month of subscriptions open"></td>
    <td width="50%"><img src="docs/images/themes.webp" alt="The window in six themes: Frost, Sand, Rose, Ember, Forest and Aurora"></td>
  </tr>
  <tr>
    <td align="center">Dock and its widget previews</td>
    <td align="center">Some of the themes</td>
  </tr>
</table>

<sub>The screenshots use sample data.</sub>

## Install

1. Download `Zuno_<version>_x64-setup.exe` from the
   [latest release](https://github.com/Morphy137/Zuno-Launcher/releases/latest). Windows 10 or 11, 64-bit.
2. Run it. It installs for your user only, without administrator rights. The installer is not signed, so Windows
   may warn about an unknown publisher.

**Updates**: versions after 0.4.0 look for a new release when they start and install it by themselves. Settings ›
About checks on demand and turns it off.

## Use it

| | |
|---|---|
| Open the window | `Ctrl+Alt+Z`, the tray icon, or start Zuno again |
| Show the dock | Move the pointer to the top edge, or `Ctrl+Alt+D` |
| Add widgets | **+** in the window's Widgets panel |
| Change shortcuts, theme, language (English, Spanish) | Settings, the gear in the window |

Zuno has no account and no cloud sync, and sends no usage data. It goes online only to look for updates, for exchange
rates when you mix currencies, and for the GitHub widget if you use it. Your settings are in
`%APPDATA%\Zuno\config.json`; Settings › Backup exports and imports them.

## Development

Requirements: Windows 10/11 and Rust (the toolchain pinned in `rust-toolchain.toml`, MSVC build tools and the
Windows SDK for `rc.exe`). No Node.js; only the installer's window uses WebView2, which comes with Windows. The installer also needs [NSIS 3](https://nsis.sourceforge.io).

```powershell
cargo run -p zuno-app                  # debug build with a console for logs
cargo build --release -p zuno-app      # release exe (no console): target\release\zuno.exe
.\installer\build.ps1                  # release exe + target\release\bundle\nsis\Zuno_<version>_x64-setup.exe
.\scripts\update-local.ps1             # the above, then a silent in-place update of the installed Zuno
```

The installer is per-user (`%LOCALAPPDATA%\Zuno`) and upgrades earlier installs in place: it closes the running Zuno,
keeps the config and starts Zuno again. Flags: `/S` silent, `/P` progress only, `/UPDATE`, `/R` start Zuno afterwards,
`/NS` no shortcuts, `/D=<folder>`. `zuno.exe --quit` asks a running Zuno to quit.

The app catalog cache, icons and recent launches live in `%LOCALAPPDATA%\Zuno`. Set `ZUNO_PERF=1` to append timings to
`%TEMP%\zuno-perf.log`.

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
| `spikes/` | Throwaway spikes with their `FINDINGS.md` (not part of the workspace). |
| `docs/`, `design/` | [Decisions](docs/decisions.md), [MVP scope](docs/mvp.md), [GPUI migration](docs/migration-gpui.md) and OpenPencil design files. |

## License

Intended to be open source, but no license is chosen yet: until then all rights are reserved. Icon sets keep their own licenses, credited in
Settings › About and in [`resources/icons`](resources/icons).
