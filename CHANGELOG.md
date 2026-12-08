# Changelog

## Unreleased

### Features
- **Personalization**: accent color (theme default, 8 presets or any color), window material (Mica, Mica
  Alt, Acrylic, Solid) and panel transparency, corner style (the dock follows), hub tile size, app names and
  density, icon style and motion (follow Windows, full, reduced, off), all applied live.
- **Custom themes**: save the current look as a theme, duplicate, delete, import and export themes as JSON.
- Reset personalization in one click.

### Fixes
- The main window could freeze ("Not responding") when the widgets panel was folded or expanded while
  the app catalog refreshed in the background (a lock-order deadlock between the UI thread and the
  catalog refresh).
- Folding and expanding the widgets panel quickly no longer drifts the window width.

## 0.1.0 — MVP

First usable version of Zuno Launcher for Windows 11.

### Features
- **Dock**: auto-hiding top dock that grows out of a micro notch, taskbar-height, with set sections,
  running indicators, media controls and actions. Hover, click or `Ctrl+Alt+D` to reveal; hides over
  fullscreen apps.
- **Main window** (`Ctrl+Alt+Z`): Pinned grid with sets as folders, Recent, optional Running sets and
  All apps sections, search ranked by usage, drag to reorder, hidden apps.
- **Sets**: create, rename and edit sets of apps, folders and scripts; **Launch set** opens every item
  and places each window at its saved position (per monitor, DPI aware).
- **Widgets**: media (Windows media session), running sets and subscriptions, addable and reorderable,
  with a collapsible icon rail.
- **App catalog**: installed Win32 and Store apps with theme-aware icons, kept fresh by system events.
- **Settings**: in-window settings plus a quick flyout — language, start with Windows, themes, interface
  size (50–150 %), shortcuts, dock behavior, export / import / reset of the config.
- **Themes**: Frost (default), Graphite, Midnight and Adaptive (follows Windows light/dark); Solar Bold
  Duotone icons that light up in Fluent Color when selected.
- **Languages**: English and Spanish.

### Notes
- Unsigned per-user installer: Windows SmartScreen may warn on first run.
- Idle CPU stays near 0 %; WebView2 pages are suspended while hidden.
