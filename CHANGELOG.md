# Changelog

## [Unreleased]

## [0.6.3] - 2026-12-30

### Changes
- The main window keeps its theme and artwork without moving background lights.
- App names in the attached tooltip share the dock's material, gradient and border.

### Fixes
- Set indicators stay in place on hover and highlight the first and last sets at opposite ends.
- Windows notifications show the Zuno logo only in the header.

## [0.6.2] - 2026-12-30

### Features
- The dock opens for pending requests when Agents is enabled there.
- Answer Claude Code questions with one or more choices directly in the dock.
- Approve or deny Codex permissions after installing and trusting the optional hook.
- Open Codex or Antigravity from the dock for questions that need a reply in the app.

### Fixes
- Windows notifications now show the Zuno logo.
- Agents uses session names from Claude Code, Codex and Antigravity instead of the first prompt.
- Agents detects completed turns sooner and picks up resumed sessions in older logs.
- Simultaneous requests wait in order and canceled requests leave the queue.
- Agents flags disabled or outdated Claude Code hooks.

### Setup
- To answer questions, reinstall the Claude Code hooks in Settings → Widgets → Agents and start a new session.
- For Codex permissions, install the hook in the same settings and trust it in Codex CLI with `/hooks`.

## [0.6.1] - 2026-12-28

### Features
- Agents and Agent usage now track Claude Code, Codex and Antigravity together.
- Zuno reads Antigravity sessions and token counts locally without an SDK export.
- Active subagents appear beside their parent session and share its usage total.
- Agent settings show missing sources and when Zuno falls back to local logs.
- The selected material now applies to the hub, dock and desktop widgets.
- Optional background lights pause when hidden.

### Changes
- Choose window materials from a new gallery in Personalization.
- The hub, dock and widgets have clearer controls and smoother transitions.
- The installer tour shows progress more clearly and respects reduced motion.

### Fixes
- Claude Code sessions appear even without hooks or a session list.
- Missing or invalid telemetry exports no longer hide local usage.
- Codex logs with missing session details stay separate.
- Completion alerts arrive promptly and skip past turns.
- Agent usage avoids a stack overflow when loading reports.
- Covered desktop widgets pause updates until visible again.
- Warning text is easier to read in light themes.

## [0.6.0] - 2026-12-26

### Features
- **Agent usage**: fifteen more agents can be followed, among them GitHub Copilot, Qwen Code, Kimi Code, Grok, DeepSeek and Cline. Choose them in the settings catalog, where the ones found on the PC come first. Includes prices for DeepSeek, Kimi, Grok, GLM and Qwen models.
- **Subscriptions**: the catalog grows to 117 services, with search and categories.
- **Game reminders**: the catalog grows to 54 games, with search.
- **Window artwork**: the decoration of every theme is redrawn.

### Changes
- **Sets**: a new set no longer goes straight to the dock. Right-click it and choose "Add to dock".

## [0.5.0] - 2026-12-26

### Features
- **Automatic updates**: Zuno looks for a new version on GitHub when it opens, installs it and comes back in a few seconds. Settings › About shows where it stands, checks on demand and turns it off.
- **New installer window**: a guided tour shows the dock, sets, window and widgets while you install, update or remove Zuno. Folder, desktop shortcut and start with Windows are under Options, and removing Zuno can also delete your settings. Silent updates work as before.
- **New icon**: a white Z with the dot of an open app on an orange, pink and violet tile, in the taskbar, the tray, the installer and the title bar.
- **Icon families**: choose Phosphor Duotone (default) or Tabler Outline for every interface, widget and title bar glyph, independently of the theme.
- **Music**: previous, play / pause and next in the dock preview, and a press or drag on the progress bar or ring jumps to that point of the track (when the player allows it). Track changes, playback starting or ending, jumps and the volume are animated, and the desktop card with nothing playing is centered.
- **Widgets panel**: Music, Running sets, Zuno actions and Subscriptions are redrawn at three sizes that show more the bigger they are, also with nothing to show. Drag a card's bottom edge to change its size, or press Alt+Shift+Up / Down on it. Cards glide when they are added, removed, moved or resized.
- **Desktop widgets**: changing the size of a widget is animated. Cards fade in and out, lift when you pick them up, are drawn into the place they snap to and land softly, and a locked one shows its lock when you try to move it.
- **Dock motion**: everything answers as soon as you press it, icons roll in from the side of the set you choose, the mark under an app breathes until its window opens, widgets open and close in the room the others make, and a dragged one shows the slot it will fall into. Labels, menus and the app card no longer appear or vanish abruptly.
- **Side panel**: the Open apps, Focus and Game reminders cards are drawn for each of the three sizes, with rings, charts and bars. Focus counts the sessions finished today.
- **Focus**: the sun or the moon crosses the sky with the phase, a notification tells when it ends (can be turned off), and the session survives a restart.
- **Game reminders**: energy and time left are rings, the rotation and completing a reminder are animated, and every game can be reached in the large board.
- **Subscriptions**: the month is a bar with every service in its colour, and logos of close charges no longer overlap.
- **Currencies**: Chilean and Argentine pesos join the Mexican one in Subscriptions, and less common currencies leave the list. Agent usage can show its costs in any of them at the exchange rate of the day. Subscriptions totals now add what is paid in any currency, converted the same way.
- **Discord**: mark one or all conversations as seen, in a redesigned and animated list. Reading the notifications costs about a fifth of what it did.
- **GitHub**: counters open their lists, old data says why and can be retried, nothing is fetched needlessly while hidden, and the small and large cards no longer cut their content.
- **Agents**: Claude Code sessions are followed without hooks, OpenCode is supported, and a closed terminal ends its session. Permission requests show the whole command and a countdown, and can be answered by keyboard in the panel.
- **Agent usage**: redrawn with limit gauges, charts and bars per provider, with an optional notification at 75 % and 90 % of a limit.
- **Hub panel cards of Agents, Agent usage, GitHub and Discord**: drawn for each of the three sizes, from a graphic summary to the whole picture, with empty, loading and signed-out states of their own. Agents shows the last sessions when none is running.
- **Running sets**: every set is a tile in its own colour with the icons of its apps; click one to bring it forward or open it. The dock's current set stands out.
- **Open apps**: clicking a program opens its window, and the small and medium cards show more programs. Windows' own processes and the ones that cannot be ended are no longer listed (Settings › Widgets › Open apps shows them again).
- **Zuno actions**: keys that cannot run yet are no longer shown, and states and presses are animated.
- **Window materials**: Mica, Mica Alt and Acrylic now look clearly different from each other, and there are two new ones: Liquid Glass, clear and bright with lit edges that follow the pointer, and Aurora, clouds of the theme's colors. Settings shows each one as a preview, the transparency slider is seen on the window while it moves, and a hint tells when Windows has transparency turned off.
- **Animations**: the hub answers every hover, press and drag, and highlights glide from item to item in menus, lists, settings and choices. Sets grow out of their tile with their content, results and tiles come, go and change place smoothly, dragged tiles are drawn to their slot, and an app that opens sends a ring out of its icon.
- **Window artwork**: position the hub decoration by dragging it in the settings preview.

### Fixes
- **Open apps** shows its last reading, dimmed, from the first moment Zuno starts until the current one arrives, and the dock no longer changes width while its widgets load.
- **Subscriptions**: a price typed with a thousands separator, such as 12.990, is no longer read as 12.99.
- **Music**: the dock preview shows the song title (it showed the album), its volume knob follows the level, and it has no empty space at the bottom. The turntable desktop card fills its space with times, shuffle and repeat, and long titles are no longer cut at the bottom. Spinning covers use less than half the CPU.
- **Widgets panel**: dragging a card no longer swaps it with the next one at the slightest move.
- Widgets hidden behind other windows slow their readings down, and new data redraws only the widget it belongs to: ten covered desktop widgets use about a tenth of the CPU they did.
- **Agents**: a permission request showed only the first line of a command, and its small card cut "Deny" in Spanish.
- The hub with every widget in its panel uses about a fifth of the CPU it did while nothing happens.
- **Agent usage**: figures match what Claude Code reports, with current model prices.
- **Open apps** no longer stays on "Measuring…" while another window covers it.
- Window artwork stays clear of the title bar, search footer and widgets panel.
- Icon controls no longer draw translucent backplates, and selected icons no longer show rendering artifacts.
- Settings cards are more compact, with shorter texts and hints shown on hover.
- Codex sessions from before Zuno connected no longer send notifications, and one that starts right after connecting is no longer missed.

### Removed
- **Service status widget**.

## [0.4.0] - 2026-12-21

### Features
- **Agent usage**: added quota windows, optional local telemetry imports, consumption and cost views, and dock and desktop widget improvements.
- **Personalization**: added five built-in themes, a redesigned theme gallery, configurable window artwork with interactive positioning, and independent interface and desktop widget scales.
- **Dock and widgets**: improved hidden dock indicators with a custom color picker, added compact widget summaries and desktop return actions, and refined navigation and set management.

### Fixes
- Improved open apps resource reporting, agent usage refresh and model reporting, decoration image cache invalidation, and disabled-motion behavior.
- Fixed set folder sizing, label clipping, dock hover updates and set deletion and undo workflows.

## [0.3.3] - 2026-12-17

### Fixes
- **Dock warm preview switch delay**: gliding between dock widget wells while a preview is already open now waits a short switch delay (`80 ms` in `Fast`, `150 ms` in `Normal`, kept below `250 ms` leave grace) instead of swapping at `0 ms`.

## [0.3.2] - 2026-12-17

### Features
- **Configurable dock widget previews**: added `dock.previewMode` (`Fast` 120 ms / `Normal` 400 ms default / `Click only`) in Settings › Dock. Unified all 11 preview-enabled dock wells under a single cold hover-intent delay while keeping instant `0 ms` switching when gliding between wells while a preview is already open. In `Click only` mode, hover never opens or dismisses previews, clicking a well body toggles its preview cleanly while preserving all interactive sub-controls, and the Discord preview header launches Discord directly.

## [0.3.1] - 2026-12-17

### Features
- **Fixed desktop widget dimensions**: enforced deterministic fixed `(width, height)` sizes across `Small`, `Medium`, and `Large` for all 12 desktop widgets (`WidgetSize::size_for`), eliminating dynamic window resizing when switching games, tabs, or item counts, with centered empty/loading states and internal `ScrollArea` scrolling for variable lists (Hub panel auto-height unchanged).

### Fixes
- **Open apps instant dock reveal**: emit the prime snapshot immediately on cold start (showing RAM, apps, and icons within ~20–50 ms), defer `Gpu::open()` until after priming so it overlaps a shorter `220 ms` warm-up, persist resolved process icon paths across sampler restarts (no generic-icon flicker), fix the initial `Wake::Refresh` race, and add a `3 s` teardown grace period before dropping the sampler thread (still `0%` idle CPU when hidden).
- **Game reminders spotlight banner**: removed the white circular plate behind the Large desktop spotlight banner check button and centered the bare `20 px` check glyph cleanly inside a `28×28` hit box.

## [0.3.0] - 2026-12-16

### Features
- **Independent widget surfaces**: widgets now toggle independently per surface (`Panel`, `Dock`, `Desktop`) under config schema v10 (`widgetSurfaces`) with inactive data retention — turning off all three surfaces stops polling (`0%` idle CPU) while keeping widget data intact, an explicit **Delete data** action in Settings › Widgets clears stored data, and dock/desktop context menus are scoped to their own surface.
- **Dock widget well drag-to-reorder**: drag widget wells directly inside the dock (`5 px` threshold) with spring FLIP reflow, edge auto-scroll, and independent `dock.widgetOrder` persistence.
- **Dock screen-width cap & horizontal scroll**: clamps the dock to the monitor width (`SCREEN_MARGIN`) with chrome-free horizontal scrolling over overflowing apps and widget wells, keeping the left cluster pinned and routing mouse wheel and touchpad gestures cleanly.
- **Open apps process icons & auto-plating**: Task Manager-style process icon extraction via a lazy STA worker cached in `%LOCALAPPDATA%\Zuno\process-icons` (covering apps and background processes), with automatic opaque rounded plating (`Shape::PlateRounded`) for bare silhouette icons in the dock.
- **Game reminders transition**: smooth clipped slide-from-top and crossfade transition when rotating through reminders in the dock well.
- **Dock well context menus & dev workflow**: right-click context menus on dock widget wells, plus a fast debug iteration setup (`scripts/dev-run.ps1`, `rust-lld` linker, and debug-only live theme/locale hot-reload).

### Fixes
- **Window backdrop & caption buttons**: fixed window backgrounds getting stuck in Acrylic (`patches/gpui-pre-windows-backdrop.patch` uses Windows 11 `DWMWA_SYSTEMBACKDROP_TYPE` and clears legacy `WCA_ACCENT_POLICY`), unified Hub DWM material setup, and removed duplicate Windows 11 caption buttons.
- **Adaptive theme surfaces**: added `control` / `controlHover` tokens and a translucent `backdropTop` so dropdowns, buttons, inputs, and chips adapt cleanly to window material and transparency.
- **Dropdowns & popups**: anchored dropdown menus below their trigger without selected-index jumps, replaced the left accent bar with a right-aligned checkmark, and hardened dropdown/slider dismissal on focus loss.
- **Hub search & widgets panel**: refined search bar focus styling (soft blurred glow, neutral unfocused state, blur on outside click and overlay close) and removed the empty-state placeholder card from the widgets panel.
- **Widgets & dock polish**: fixed widget right-click context menus over text, rows, and controls across all surfaces (integrating **Edit reminder** / **Edit key** at the top of widget menus), fixed collapsed rail scrolling and menus, added a widget picker scrollbar gutter, standardized fixed-width 3-icon adaptive stacks for Open apps and Agent usage, and added a `28 px` drag-out dead-zone.

## 0.2.1

### Fixes
- **Game reminders**: completing an energy reminder marks it done (instead of showing `0/240`) and removes it from the queue until full again; once everything is completed, every surface shows "All done" and rotates the game icons (including circularly clipped catalog icons in the rail).
- **Subscriptions**: circular logos across all surfaces, removed the unwanted amber/accent ring behind panel and dock well icons, and stacked the catalog pane directly below the Subscriptions list in settings.
- **Compact widget rail**: unified every widget into 48 px circular tiles/rings (Music, Open apps, Zuno actions, Agent usage, Agents, Game reminders).
- **Hover consistency**: premultiplied color transitions prevent brightness spikes on dark themes, set folder inner boxes stay steady while only the outer tile highlights, and dark-theme buttons, dropdowns, and menus keep consistent hover fills.
- **Hub**: opening the window no longer auto-focuses the search bar (typing anywhere or the Search action still focuses it); All apps opens as a right-hand column beside pinned folders without hiding them.

## 0.2.0 — Native app

### Highlights
- **Native app**: Zuno is now a single native Rust app (GPUI) instead of Tauri + WebView2. It uses about half
  the memory (22 MB instead of 44 MB with the hub never shown), runs as one process, starts faster and stays at
  0 ms idle CPU. No WebView2 runtime is needed.
- **New installer**: per-user, English and Spanish, no WebView2 download. It updates an existing Zuno in place
  (closes it, keeps your settings, sets, shortcuts and "Start with Windows", starts it again) and removes the
  old WebView2 data. The uninstaller can optionally delete your settings and app cache.

### Features
- **Agent usage widget**: tokens and cost per day, model and session for Claude Code, Codex, OpenCode and
  Gemini CLI, read from their local logs; it shows the last reading at once, even right after a restart.
- **GitHub widget**: reviews waiting for you, your pull requests with CI and review state, the latest workflow
  run with re-run, and the contribution graph, in the dock, panel and desktop.
- **Service status widget**: official status pages and your own URLs, with 30 days of history and alerts.
- **Personalization**: accent color (theme default, 8 presets or any color), window material (Mica, Mica
  Alt, Acrylic, Solid) and panel transparency, corner style (the dock follows), hub tile size, app names and
  density, icon style and motion (follow Windows, full, reduced, off), all applied live.
- **Custom themes**: save the current look as a theme, duplicate, delete, import and export themes as JSON.
- Reset personalization in one click.
- **Settings**: the gear opens quick settings (start with Windows, auto-hide, language) and
  "All settings", a view inside the main window with General, Personalization, Dock, Apps, Backup and About.
- **Widgets** reorder by dragging their cards (or the rail icons); Alt+Up / Alt+Down moves the focused one.
- **Desktop widgets**: drag a widget out of the hub onto the desktop, or use "Place on
  desktop" in its menu. It stays under your windows, survives Win+D, snaps gently to screen edges and other
  widgets, remembers its place per monitor, and has its own menu: return to panel, lock, size, remove.
- **Search** lights up when focused: accent edge and glow, a brighter field and an accent magnifier.
- **Dock labels**: hovering an app shows just its name floating under it, readable on any wallpaper.
- **Livelier dock**: the dock appears as a small capsule at the centre that stretches out to its full width
  with a light bounce while its apps fade in, and hides by shrinking back quickly. Widget previews drop as a dot
  from their well, bounce once and grow into the card; closing shrinks them back into the well. Both stay short
  (about 0.2–0.4 s), lose the bounce with reduced motion and are instant with motion off.
- **Motion**: the main window opens, minimizes and restores with Windows' own animations, and its taskbar
  button minimizes and restores it like any app (so do the dock's Open Zuno button and the hotkey); menus,
  dropdowns and flyouts grow
  from their anchor; dialogs scale in over a dimmed, blurred backdrop; a set folder opens out of its tile
  and folds back into it. All of it follows the Motion setting.

### Fixes
- Settings and every list scroll with a precision touchpad and a finger drag, not only the mouse wheel; the
  dock switches sets with the wheel, touchpad or a swipe anywhere on it (one set per notch or per swipe).
- Settings › Widgets has its own icon instead of the Apps one.
- Dock widget previews open and close with a short fade, and moving between wells glides the open preview
  to the next one instead of closing and reopening it; Discord and Agent usage previews stay while the pointer
  travels into them.
- No more dark rectangle behind dock previews and tooltips: shadows are as soft and short as designed, and the
  dock window covers only the dock and what it shows, so a window capture holds just the dock.
- Every dock preview opens at the same height under the dock, and switching wells moves and resizes one card
  instead of showing two.
- The dock's tooltips use the dock's own colours in every theme.
- Everything in a widget that reacts to the pointer now shows hover and press feedback, with the hand cursor
  only where a click does something.
- Subscription logos and game art are sharp at every size instead of jagged when scaled down.
- A desktop widget opened while Show desktop (Win+D) is active appears at once instead of staying hidden
  until the desktop is toggled.
- The main window could freeze ("Not responding") when the widgets panel was folded or expanded while
  the app catalog refreshed in the background (a lock-order deadlock between the UI thread and the
  catalog refresh).
- Folding and expanding the widgets panel quickly no longer drifts the window width.
- Lowering Transparency turned dark-theme cards near-white with unreadable titles; 0 % now gives opaque
  cards in the theme's own color and 100 % lets the chosen material show through with readable text.
  Transparency is disabled for a solid background.
- Dragging the Settings scrollbar moved the window instead of scrolling.
- The main window flashed one opaque, sometimes stale frame before its fade-in.
- Opening and closing the main window in quick succession no longer creeps it upward.
- Scrolling past the end of a list no longer drags the whole window content up or down.
- Scrollbars: the thumb can be dragged, a click on the track scrolls, and a drag ends when the mouse is released
  outside the window.
- The mouse wheel scrolls over the theme card menu button and over the set overlay rows.
- Counts read "1 item" in the singular, and the Spanish settings labels now consistently say "ajustes".
- The app icon is the Zuno brand mark instead of a placeholder.
- Widget cards show a hover state, keep their width within bounds and scale with the widget size.
- Desktop widget menus open above the widget and track the pointer correctly; the widgets panel no longer clips
  its cards.
- The dock's section indicator is a column of small circular dots instead of a pill.
- Dock labels stay inside the dock's edge; on narrow docks they fall back to a capsule.
- Closing an overlay no longer blocks clicks behind it, and the title bar buttons respond to clicks reliably.
- Arrow-key navigation in the hub, hover highlights in overlays, and the dialog and settings layouts were fixed.
- Dock wells keep one width: a ticking countdown, a new cost, track or name no longer pushes the other wells
  aside; long text ends with an ellipsis, numbers use tabular digits, and Spanish texts fit.
- Every dock preview shares one surface, width set and corner radius, so the glide between wells no longer
  changes colour or corners; previews fade in from clear and fade out fully, also when the dock hides.
- The Sharp and Rounded corner styles now reach every widget card, in the panel and on the desktop.
- Desktop widgets move frozen while dragged and update once on drop, and floating ones stay on top.
- The Game reminders dock well is narrower: it dropped the divider and rotation marks, which stay in its
  preview.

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
