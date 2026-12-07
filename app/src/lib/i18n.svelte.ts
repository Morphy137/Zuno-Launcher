import type { LanguagePref, Locale } from './bridge';

// Messages arrive already resolved (English fallback applied) from Rust.
const locale = $state<Locale>({ language: 'en', pref: 'system', entries: {} });

export function setLocale(next: Locale): void {
  Object.assign(locale, next);
  document.documentElement.lang = next.language;
}

/** Resolved BCP 47 tag (`en`, `es`) for `Intl` formatting. */
export function languageTag(): string {
  return locale.language;
}

export function languagePref(): LanguagePref {
  return locale.pref;
}

/** Localized text for `key` with `{name}` placeholders filled in; the key itself if missing, so gaps are visible. */
export function t(key: string, params?: Record<string, string | number>): string {
  const text = locale.entries[key] ?? key;
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (match, name: string) => String(params[name] ?? match));
}
