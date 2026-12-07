// Typed contract with the Rust host. Rust pushes state through events; the UI never polls.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type LanguagePref = 'system' | 'en' | 'es';

export interface Locale {
  language: string;
  pref: LanguagePref;
  entries: Record<string, string>;
}

export type Material = 'mica' | 'micaAlt' | 'solid';

export interface ThemePayload {
  id: string;
  scheme: string;
  material: Material;
  iconMode: string;
  variables: [string, string][];
}

/** Dock shape constants from the Rust geometry (logical px). */
export interface DockGeometry {
  shoulder: number;
  corner: number;
  /** Body height: the real Windows taskbar height. */
  height: number;
  windowHeight: number;
  /** The collapsed micro notch the dock grows out of and shrinks back into. */
  notch: { width: number; height: number; shoulder: number; corner: number };
}

export interface Bootstrap {
  locale: Locale;
  theme: ThemePayload;
  dock: DockGeometry | null;
}

export const EVENT_LOCALE = 'zuno://locale';
export const EVENT_THEME = 'zuno://theme';

export const bootstrap = () => invoke<Bootstrap>('bootstrap');

/** Tells the host the page has rendered; a hidden window is suspended after this. */
export const ready = () => invoke<void>('ready');

export const setLanguage = (pref: LanguagePref) => invoke<void>('set_language', { pref });

export const onLocale = (handler: (locale: Locale) => void): Promise<UnlistenFn> =>
  listen<Locale>(EVENT_LOCALE, (e) => handler(e.payload));

/** The theme changed (Settings › Personalization, or the Windows mode under Adaptive). */
export const onTheme = (handler: (theme: ThemePayload) => void): Promise<UnlistenFn> =>
  listen<ThemePayload>(EVENT_THEME, (e) => handler(e.payload));

// ---- Main window ----------------------------------------------------------------------------

export type ItemKind = 'app' | 'folder' | 'script';

export interface ItemView {
  id: string;
  name: string;
  kind: ItemKind;
  /** Icon file stem served by the `zuno-icon` scheme; null for folders, scripts and unknown apps. */
  icon: string | null;
  missing: boolean;
  launchCount: number;
  lastUsedAt: number;
}

/** An item launched at `at` (Unix seconds). */
export interface RecentView extends ItemView {
  at: number;
}

export type PinnedView =
  | { type: 'item'; item: ItemView }
  | { type: 'set'; setId: string; name: string; count: number; preview: ItemView[] };

/** A saved window position, as shown in the layout panel. */
export interface ItemLayoutView {
  itemId: string;
  /** 1-based monitor number (primary first); null when that monitor is not connected. */
  monitor: number | null;
  width: number;
  height: number;
  maximized: boolean;
}

export interface SetView {
  id: string;
  name: string;
  items: ItemView[];
  layout: ItemLayoutView[];
  layoutMonitors: number;
}

/** A set with at least one item window open. */
export interface RunningSetView {
  setId: string;
  name: string;
  open: number;
  total: number;
}

export interface AppView {
  id: string;
  name: string;
  icon: string | null;
  pinned: boolean;
  launchCount: number;
  lastUsedAt: number;
}

export interface SectionPrefs {
  visible: boolean;
  collapsed: boolean;
}

/** `widgets.collapsed` is the icon-rail state of the panel. */
export type SectionId = 'pinned' | 'recent' | 'runningSets' | 'allApps' | 'widgets';

export type HubConfig = Record<SectionId, SectionPrefs>;

export type HiddenStyle = 'microNotch' | 'hairline' | 'invisible';

export type ThemeId = 'frost' | 'graphite' | 'midnight' | 'adaptive';

/** A theme card: `--preview-*` colors of its palette (Adaptive has a light and a dark one). */
export interface ThemeOption {
  id: ThemeId;
  light: [string, string][];
  dark: [string, string][] | null;
}

export interface SectionChoice {
  id: string;
  name: string;
  enabled: boolean;
}

export interface SettingsView {
  /** Real "Start with Windows" state (the Run key), not only the stored preference. */
  startWithWindows: boolean;
  theme: ThemeId;
  themes: ThemeOption[];
  dock: {
    autoHide: boolean;
    hiddenStyle: HiddenStyle;
    edgeReveal: boolean;
    hideOnFullscreen: boolean;
    sections: SectionChoice[];
  };
  catalogBusy: boolean;
  /** Unix seconds. */
  catalogScannedAt: number;
  lastExport: { at: number; file: string } | null;
  version: string;
}

export interface HubState {
  pinned: PinnedView[];
  sets: SetView[];
  recent: RecentView[];
  apps: AppView[];
  runningSets: RunningSetView[];
  hub: HubConfig;
  hotkey: string;
  dockHotkey: string;
  catalogReady: boolean;
  settings: SettingsView;
}

export const EVENT_HUB = 'zuno://hub';

export const hubState = () => invoke<HubState>('hub_state');
export const onHub = (handler: (state: HubState) => void): Promise<UnlistenFn> =>
  listen<HubState>(EVENT_HUB, (e) => handler(e.payload));

export const launchItem = (id: string) => invoke<void>('launch_item', { id });
/** Starts launching a set with its layout; per-item progress arrives through `onSetProgress`. */
export const launchSet = (setId: string) => invoke<void>('launch_set', { setId });
/** Moves the set's open windows back to their saved positions. */
export const arrangeSet = (setId: string) => invoke<void>('arrange_set', { setId });
export const saveLayout = (setId: string) => invoke<{ saved: number; total: number }>('save_layout', { setId });
/** Forgets one item's position, or all of them without `itemId`. */
export const clearLayout = (setId: string, itemId?: string) => invoke<void>('clear_layout', { setId, itemId });

export type LaunchStage = 'waiting' | 'launching' | 'placing' | 'done';
export type LaunchOutcome = 'placed' | 'clamped' | 'launched' | 'failed';
export type LaunchFailure = 'launchFailed' | 'noWindow' | 'denied' | 'closed' | 'notOpen';

export interface SetProgress {
  setId: string;
  /** False for a re-arrange, which the set overlay does not show. */
  launch: boolean;
  itemId: string;
  stage: LaunchStage;
  outcome: LaunchOutcome | null;
  failure: LaunchFailure | null;
}

export const EVENT_SET_PROGRESS = 'zuno://set-progress';
export const onSetProgress = (handler: (progress: SetProgress) => void): Promise<UnlistenFn> =>
  listen<SetProgress>(EVENT_SET_PROGRESS, (e) => handler(e.payload));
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
export const minimizeMain = () => invoke<void>('minimize_main');
export const toggleMaximizeMain = () => invoke<boolean>('toggle_maximize_main');
export const isMainMaximized = () => invoke<boolean>('is_main_maximized');
export const EVENT_MAIN_CLOSING = 'zuno://main-closing';
export const onMainClosing = (handler: () => void): Promise<UnlistenFn> => listen<void>(EVENT_MAIN_CLOSING, () => handler());

/** Performance instrumentation: first paint after load (`cold`) and after each show (`warm`). */
export const reportPaint = (kind: 'cold' | 'warm') => invoke<void>('report_paint', { kind });

// ---- Settings -------------------------------------------------------------------------------

export type DockOption =
  | { option: 'autoHide'; value: boolean }
  | { option: 'hiddenStyle'; value: HiddenStyle }
  | { option: 'edgeReveal'; value: boolean }
  | { option: 'hideOnFullscreen'; value: boolean };

/** Hotkey commands reject with one of these codes. */
export type HotkeyError = 'conflict' | 'unavailable';
export type ImportError = 'newer' | 'invalid';

/** The settings view always uses the full-width window; Rust resizes it. */
export const setSettingsOpen = (open: boolean) => invoke<void>('set_settings_open', { open });
export const setTheme = (id: ThemeId) => invoke<void>('set_theme', { id });
export const setStartWithWindows = (enabled: boolean) => invoke<void>('set_start_with_windows', { enabled });
export const setDockOption = (change: DockOption) => invoke<void>('set_dock_option', { change });
export const setDockSections = (ids: string[]) => invoke<void>('set_dock_sections', { ids });
/** Resolves the exported file name, or null when the user cancels. */
export const exportSettings = () => invoke<string | null>('export_settings');
/** Resolves the imported file name, or null on cancel; rejects with an `ImportError`. */
export const importSettings = () => invoke<string | null>('import_settings');
export const resetSettings = () => invoke<void>('reset_settings');
export const openConfigFolder = () => invoke<void>('open_config_folder');
export const refreshCatalog = () => invoke<void>('refresh_catalog');
