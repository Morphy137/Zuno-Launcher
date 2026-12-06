// Typed contract with the Rust host. Rust pushes state through events; the UI never polls.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type LanguagePref = 'system' | 'en' | 'es';

export interface Locale {
  language: string;
  pref: LanguagePref;
  entries: Record<string, string>;
}

export interface ThemePayload {
  id: string;
  scheme: string;
  material: string;
  iconMode: string;
  variables: [string, string][];
}

export interface Notch {
  path: string;
  width: number;
  height: number;
  pad: number;
}

export interface Bootstrap {
  locale: Locale;
  theme: ThemePayload;
  notch: Notch | null;
}

export const EVENT_LOCALE = 'zuno://locale';

export const bootstrap = () => invoke<Bootstrap>('bootstrap');

/** Tells the host the page has rendered; a hidden window is suspended after this. */
export const ready = () => invoke<void>('ready');

export const setLanguage = (pref: LanguagePref) => invoke<void>('set_language', { pref });

export const onLocale = (handler: (locale: Locale) => void): Promise<UnlistenFn> =>
  listen<Locale>(EVENT_LOCALE, (e) => handler(e.payload));
