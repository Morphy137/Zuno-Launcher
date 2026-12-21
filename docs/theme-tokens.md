# Theme tokens (typed style layer)

`zuno-core` resolves the look of Zuno into typed Rust values, with no UI-framework dependency; the GPUI
app reads them through `zuno_ui::Theme`. Product decisions stay in `decisions.md`. Names of Svelte files below
refer to the former Tauri UI (removed in phase 8; see git history before it).

## Pipeline

```
resources/themes/*.json ──► Theme (string maps) ──► personalize::apply ──► ResolvedTheme ──► typed fields (GPUI, native parts)
user themes ──────────────┘        Appearance prefs ──┘
```

- `tokens::ResolvedTheme::resolve(base, prefs, windows_animations)` runs `personalize::apply` and types
  the result; `ResolvedTheme::new(personalized, prefs, animations)` does the typing alone. Both take
  exactly the inputs `apply` takes.
- The theme files keep their CSS-like syntax. The tests write every typed token back to it
  (`ResolvedTheme::css_variables()`, test-only since phase 8) and assert byte-identical output against the
  string maps for every built-in theme × accents, materials, transparency, corners, motion options and
  Windows animation setting, so no value is lost or misread.
- A missing or unusable token in a theme (user themes are validated, but) takes the default theme's
  value; resolving never fails. Shadow and color values also accept `rgb()/rgba()` and print back as hex.

## Model

| Field | Type | Source token group |
|---|---|---|
| `id`, `scheme` (`Light`/`Dark`), `icon_mode`, `materials` (window, dock), `rounded_window` | enums / flags | theme file |
| `colors` | `Colors`: 60 `Rgba` fields (`text_primary`, `surface_top`, `accent_top`, `control`, `control_hover`, `sheen`, `well`, …) + `well_glow` (opacity) | `color` |
| `shadows` | `ShadowTokens`: 11 `Shadows` (lists of `Shadow { x, y, blur, spread, color, inset }`) | `shadow` |
| `fonts` | `Fonts`: families (stack), 5 sizes px, 2 weights | `font` |
| `radii` | `Radii { window, control }` px | `radius` |
| `motion` | `Motion`: `faster/fast/normal/slow` as `Duration`, `enter/exit/standard/spring/bounce` as `CubicBezier`, `enabled` | `motion` + motion option |
| `gradients` | `Gradients`: `window_backdrop`, `window_solid`, `popup`, `card`, `accent`, `mark` (vertical, top → bottom) | derived |
| `dock` | `DockLook`: D2 slab gradient, sheen, rim, body/icon/drip shadows, wells, divider, drip joint, shoulder/corner | derived |
| `layout` | `Layout`: tile size, labels, density, `TileMetrics`, row height/gap | prefs |
| `icons`, `ui_scale` | `IconStyle`, factor (1.25 = 125 %) | prefs |

Motion values are the ones in `decisions.md`: durations 120 / 190 / 280 / 380 ms; enter
`(0.22, 0.9, 0.32, 1)`, exit `(0.55, 0, 0.8, 0.4)`, spring `(0.34, 1.56, 0.64, 1)`, bounce
`(0.22, 1.22, 0.36, 1)` (plus standard `(0.33, 0, 0.67, 1)`). With motion off all durations are 0 and
`enabled` is false; reduced scales durations by 0.6 and turns spring and bounce into enter.
`CubicBezier::ease(t)` solves the curve like `easing()` in `app/src/lib/motion.ts`.

A UI crate converts these to its own types (`Rgba::to_f32()`, `Shadow` → framework shadow, `Duration`
and `CubicBezier::points()` → its animation API); `zuno-core` stays free of `gpui`.

Adaptive control fills (`control` and `controlHover`) are scaled by `personalize::apply` alongside the window
backdrop so interactive controls follow material and transparency (user themes that omit them derive values
from the base palette).

## CSS variable inventory

The Svelte UI reads 80 distinct `--zuno-*` properties (`app/src/**`; the other 3 grep hits are the
prefixes `--zuno-motion-`, `…-duration-`, `…-easing-` that `motion.ts` completes at run time). All are
theme tokens in the five groups above, 86 in total: each has a typed field (`Colors::KEYS` and the
parity test enforce it). Six exist but only native code reads them (`color-notch-hairline`,
`color-shadow-dock`, `color-shadow-notch`, `color-surface`, `color-surface-notch`, `shadow-mark`).
Components also define local helper properties (`--round`, `--stagger`, `--shape-delay`, …); those are
animation plumbing, not theme.

Computed only in CSS / TypeScript and now ported to Rust:

| Was | Now |
|---|---|
| `tileMetrics()` in `layout.svelte.ts` | `tokens::TileMetrics::new(size, labels, density)` |
| `[data-density=compact]` rows (36 → 30 px, gap 2 → 0) in `Main.svelte` | `Layout::row_height`, `row_gap` |
| `duration()` zero when motion is off, `easing()` bezier solver in `motion.ts` | `Motion::duration`, `CubicBezier::ease` |
| `calc(duration-normal * 0.4)`, `calc(duration-faster / 12)` (dock content delay, stagger) | `Motion::dock_content_delay`, `Motion::stagger` |
| `linear-gradient(...)` of windows, popups, cards, accent, mark | `Gradients` |
| Dock D2: slab gradient, sheen, rim, well and artwork shadows, icon `drop-shadow`s, divider | `DockLook` |
| Drip label `color-mix(in srgb, surface-top 70%, surface-solid)` | `DockLook::drip_joint` (`Rgba::mix`) |
| `data-icons` + `.on` rules of `Glyph.svelte` (which set, accent tint) | `icons::glyph_look(name, style, on)` |
| `-light` app icon suffix in `icon-scheme.svelte.ts` | `Scheme::app_icon_file` |

Not ported because they are webview-only: `data-material='solid'` page fills (use
`Gradients::window_solid`) and CSS transitions/keyframes (they use `Motion`).

## Strings

`i18n::Messages` (flat `resources/locales/{en,es}.json`, English fills gaps):
`t(key)`, `t_with(key, &[("name", &value)])` and `plural(key, count, &[…])`. Rules match
`i18n.svelte.ts`: `{name}` (ASCII word characters) is replaced by its parameter, an unknown placeholder
stays as written, a missing key shows the key. Plurals follow the call sites: `<key>.one` for 1 when it
exists, else `<key>.other`, else `<key>`, with `{count}` always available. Tests check that `en` and
`es` have the same keys and the same placeholders.

## Icons

`resources/icons/{solar,fluent-color}/<name>.svg` are the source (Solar Bold Duotone, CC BY 4.0; Fluent
Color, MIT; generated until phase 8 by the removed `app/scripts/gen-icons.mjs` from the Iconify sets). A new
glyph is a new SVG file plus its line in `crates/zuno-core/src/icons/table.rs` (the `include_bytes!` table). Rust API (`zuno_core::icons`):
`svg(set, name)`, `names(set)`, `has_lit`, `glyph_look`, and `asset(path)` / `list(dir)` over paths like
`icons/solar/search.svg`, shaped for a GPUI `AssetSource` (`load` → `asset`, `list` → `list`). Glyphs
use `currentColor`, so a UI tints them as a mask; Fluent Color glyphs keep their own colors.
