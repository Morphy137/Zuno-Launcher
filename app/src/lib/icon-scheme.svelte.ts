const BASE = 'http://zuno-icon.localhost/';

/** Scheme of the current theme; packaged apps ship a dark-glyph icon for light backgrounds. */
const state = $state({ light: false });

export function setIconScheme(scheme: string): void {
  state.light = scheme === 'light';
}

/** `src` and `srcset` of a cached app icon for the current theme scheme (the 64 px file on 2x). */
export function appIconSources(stem: string): { src: string; srcset: string } {
  const suffix = state.light ? '-light' : '';
  const file = (size: number) => `${BASE}${stem}-${size}${suffix}.png`;
  return { src: file(32), srcset: `${file(32)} 1x, ${file(64)} 2x` };
}
