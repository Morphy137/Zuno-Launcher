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

/** Dock shape constants from the Rust geometry (logical px). */
export interface DockGeometry {
  shoulder: number;
  corner: number;
  height: number;
  peekHeight: number;
  windowHeight: number;
}

export interface Bootstrap {
  locale: Locale;
  theme: ThemePayload;
  dock: DockGeometry | null;
}

export const EVENT_LOCALE = 'zuno://locale';

export const bootstrap = () => invoke<Bootstrap>('bootstrap');

/** Tells the host the page has rendered; a hidden window is suspended after this. */
export const ready = () => invoke<void>('ready');

export const setLanguage = (pref: LanguagePref) => invoke<void>('set_language', { pref });

export const onLocale = (handler: (locale: Locale) => void): Promise<UnlistenFn> =>
  listen<Locale>(EVENT_LOCALE, (e) => handler(e.payload));

// ---- Main window ----------------------------------------------------------------------------

export type ItemKind = 'app' | 'folder' | 'script';

export interface ItemView {
  id: string;
  name: string;
  kind: ItemKind;
  /** Icon file stem served by the `zuno-icon` scheme; null for folders, scripts and unknown apps. */
  icon: string | null;
  missing: boolean;
}

/** An item launched at `at` (Unix seconds). */
export interface RecentView extends ItemView {
  at: number;
}

export type PinnedView =
  | { type: 'item'; item: ItemView }
  | { type: 'set'; setId: string; name: string; count: number; preview: ItemView[] };

export interface SetView {
  id: string;
  name: string;
  items: ItemView[];
}

export interface AppView {
  id: string;
  name: string;
  icon: string | null;
  pinned: boolean;
}

export interface SectionPrefs {
  visible: boolean;
  collapsed: boolean;
}

/** `widgets.collapsed` is the icon-rail state of the panel. */
export type SectionId = 'pinned' | 'recent' | 'runningSets' | 'allApps' | 'widgets';

export type HubConfig = Record<SectionId, SectionPrefs>;

export interface HubState {
  pinned: PinnedView[];
  sets: SetView[];
  recent: RecentView[];
  apps: AppView[];
  hub: HubConfig;
  hotkey: string;
  dockHotkey: string;
  catalogReady: boolean;
}

export const EVENT_HUB = 'zuno://hub';

export const hubState = () => invoke<HubState>('hub_state');
export const onHub = (handler: (state: HubState) => void): Promise<UnlistenFn> =>
  listen<HubState>(EVENT_HUB, (e) => handler(e.payload));

export const launchItem = (id: string) => invoke<void>('launch_item', { id });
export const launchSet = (setId: string) => invoke<void>('launch_set', { setId });
export const pinItem = (id: string) => invoke<void>('pin_item', { id });
export const unpinItem = (id: string) => invoke<void>('unpin_item', { id });
export const createSet = () => invoke<string>('create_set');
export const renameSet = (setId: string, name: string) => invoke<void>('rename_set', { setId, name });
export const deleteSet = (setId: string) => invoke<void>('delete_set', { setId });
export const addToSet = (setId: string, itemId: string) => invoke<void>('add_to_set', { setId, itemId });
export const removeFromSet = (setId: string, itemId: string) =>
  invoke<void>('remove_from_set', { setId, itemId });

export type PathDestination = { to: 'pinned' } | { to: 'set'; setId: string };
/** Opens the native picker; resolves false when the user cancels. */
export const addPath = (kind: 'folder' | 'script', destination: PathDestination) =>
  invoke<boolean>('add_path', { kind, destination });

export const setSection = (section: SectionId, change: Partial<SectionPrefs>) =>
  invoke<void>('set_section', { section, visible: change.visible, collapsed: change.collapsed });
export const setHotkey = (accelerator: string) => invoke<void>('set_hotkey', { accelerator });
export const setDockHotkey = (accelerator: string) => invoke<void>('set_dock_hotkey', { accelerator });
export const hideMain = () => invoke<void>('hide_main');

/** Performance instrumentation: first paint after load (`cold`) and after each show (`warm`). */
export const reportPaint = (kind: 'cold' | 'warm') => invoke<void>('report_paint', { kind });
