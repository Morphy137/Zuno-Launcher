import type { LanguagePref, Locale } from './bridge';

// Messages arrive already resolved (English fallback applied) from Rust.
const locale = $state<Locale>({ language: 'en', pref: 'system', entries: {} });

export function setLocale(next: Locale): void {
  Object.assign(locale, next);
  document.documentElement.lang = next.language;
}

export function languagePref(): LanguagePref {
  return locale.pref;
}

/** Localized text for `key`; the key itself if missing, so gaps are visible. */
export function t(key: string): string {
  return locale.entries[key] ?? key;
}
