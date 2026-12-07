import type { ThemePayload } from './bridge';
import { setIconScheme } from './icon-scheme.svelte';

let current = '';

function apply(theme: ThemePayload): void {
  const root = document.documentElement;
  for (const [name, value] of theme.variables) root.style.setProperty(name, value);
  root.style.colorScheme = theme.scheme;
  setIconScheme(theme.scheme);
  root.dataset.theme = theme.id;
  root.dataset.material = theme.material;
  root.dataset.iconMode = theme.iconMode;
  current = `${theme.id}/${theme.material}`;
}

/** Exposes theme tokens as CSS custom properties; components read nothing else. */
export function applyTheme(theme: ThemePayload): void {
  apply(theme);
}

/**
 * Switches a live page to another theme with a crossfade of the whole page (a view transition),
 * or at once when Windows animations are off. A theme the page already shows is ignored.
 */
export function switchTheme(theme: ThemePayload): void {
  if (`${theme.id}/${theme.material}` === current) return;
  const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (still || !document.startViewTransition || document.visibilityState !== 'visible') {
    apply(theme);
    return;
  }
  document.startViewTransition(() => apply(theme));
}
