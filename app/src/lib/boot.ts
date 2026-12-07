import { mount, type Component } from 'svelte';
import { bootstrap, onLocale, onTheme, ready, type Bootstrap } from './bridge';
import { setLocale } from './i18n.svelte';
import { disableBrowserBehavior } from './nobrowser';
import { applyTheme, switchTheme } from './theme';
import './base.css';

let session: Bootstrap | undefined;

/** Start-up data of this window; available once `boot` has mounted the app. */
export function bootData(): Bootstrap {
  if (!session) throw new Error('bootData() called before boot()');
  return session;
}

/**
 * Shared start-up for every window: theme and locale first, then the window's own `prepare`
 * (data it needs for the first paint), then render, then report ready.
 */
export async function boot(App: Component, prepare?: () => Promise<void>): Promise<void> {
  disableBrowserBehavior();
  session = await bootstrap();
  applyTheme(session.theme);
  setLocale(session.locale);
  await onLocale(setLocale);
  await onTheme(switchTheme);
  await prepare?.();
  mount(App, { target: document.getElementById('app')! });
  await ready();
}
