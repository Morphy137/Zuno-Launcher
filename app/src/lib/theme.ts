import type { ThemePayload } from './bridge';
import { setIconScheme } from './icon-scheme.svelte';
import { setLayout } from './layout.svelte';

let current = '';

/** Everything a payload changes, so an identical push is skipped. */
const keyOf = (theme: ThemePayload) => JSON.stringify(theme);

function apply(theme: ThemePayload): void {
  const root = document.documentElement;
  for (const [name, value] of theme.variables) root.style.setProperty(name, value);
  root.style.colorScheme = theme.scheme;
  setIconScheme(theme.scheme);
  root.dataset.theme = theme.id;
  root.dataset.material = theme.material;
  root.dataset.iconMode = theme.iconMode;
  // Personalization flags read by CSS (`:root[data-motion='off']`, `[data-icons]`, …).
  root.dataset.motion = theme.motion ? 'on' : 'off';
  root.dataset.icons = theme.icons;
  root.dataset.density = theme.density;
  setLayout(theme);
  current = keyOf(theme);
}

/** Exposes theme tokens as CSS custom properties; components read nothing else. */
export function applyTheme(theme: ThemePayload): void {
  apply(theme);
}

/**
 * Switches a live page to another theme with a crossfade of the whole page (a view transition),
 * or at once when motion is off. A theme the page already shows is ignored.
 */
export function switchTheme(theme: ThemePayload): void {
  if (keyOf(theme) === current) return;
  if (!theme.motion || !document.startViewTransition || document.visibilityState !== 'visible') {
    apply(theme);
    return;
  }
  document.startViewTransition(() => apply(theme));
}
