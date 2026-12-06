import type { ThemePayload } from './bridge';

/** Exposes theme tokens as CSS custom properties; components read nothing else. */
export function applyTheme(theme: ThemePayload): void {
  const root = document.documentElement;
  for (const [name, value] of theme.variables) root.style.setProperty(name, value);
  root.style.colorScheme = theme.scheme;
  root.dataset.theme = theme.id;
  root.dataset.material = theme.material;
  root.dataset.iconMode = theme.iconMode;
}
