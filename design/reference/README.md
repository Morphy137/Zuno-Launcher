# Design reference

Exports of the approved frames in `design/zuno-launcher.fig`, for implementing the UI without
OpenPencil. PNGs are 2x; `.jsx` files hold exact sizes, spacing, radii and colors (OpenPencil JSX).
The `.fig` file stays the source of truth: re-export when a frame changes.

| File | Frame |
|---|---|
| `window-v1-default` | Main window, default sections (Pinned + Recent, widgets panel) |
| `window-v2-set-open` | Set opened on top of the window (Win11 Start-folder style) |
| `window-v3-section-menu` | Compact window + "Show sections" menu (optional sections) |
| `window-v4-widget-rail` | Widgets collapsed to an icon rail, Recent expanded |
| `dock-shape` | Final notch shape: 24 px shoulders, 12 px outer corners (top and bottom) |
| `dock-hidden-states` | Hidden state; H1 micro notch is the default |
| `dock-reveal-sequence` | Hidden → peek → expanded |
| `dock-expanded-l2` | Expanded dock: P10 slots with the L2 left cluster (mark + section dots) |
| `settings-sa1-general` | Settings view inside the main window: nav list + General page |
| `settings-sa2-dock` | Settings · Dock page (auto-hide, hidden style, edge reveal, fullscreen, sections) |
| `settings-sa3-backup` | Settings · Backup page (export, import, reset) |
| `settings-sc-quick-flyout` | Quick settings flyout above the gear (links to the full settings view) |

> Note: the shipped dock uses the `apps` glyph button and circular pagination dots in the left cluster, not the
> mark + section dots shown in `dock-expanded-l2`, and has no right-hand actions. This export predates that
> change; see [`docs/decisions.md`](../../docs/decisions.md) › Docks.
