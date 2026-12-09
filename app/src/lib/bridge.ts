// Typed contract with the Rust host. Rust pushes state through events; the UI never polls.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';

export type LanguagePref = 'system' | 'en' | 'es';

export interface Locale {
  language: string;
  pref: LanguagePref;
  entries: Record<string, string>;
}

export type Material = 'mica' | 'micaAlt' | 'acrylic' | 'solid';
export type MaterialPref = 'theme' | Material;
export type Corners = 'sharp' | 'default' | 'rounded';
export type TileSize = 'small' | 'medium' | 'large';
export type Density = 'compact' | 'comfortable';
export type IconStyle = 'highlight' | 'color' | 'mono';
export type MotionPref = 'system' | 'full' | 'reduced' | 'off';

export interface ThemePayload {
  id: string;
  scheme: string;
  material: Material;
  iconMode: string;
  variables: [string, string][];
  /** Anything animates (Personalization › Motion, or Windows' "Animation effects"). */
  motion: boolean;
  icons: IconStyle;
  tileSize: TileSize;
  labels: boolean;
  density: Density;
}

/** Settings › Personalization options as stored (`accent`/`transparency` null: the theme's own). */
export interface AppearancePrefs {
  theme: string;
  uiScale: UiScale;
  accent: string | null;
  material: MaterialPref;
  transparency: number | null;
  corners: Corners;
  tileSize: TileSize;
  labels: boolean;
  density: Density;
  icons: IconStyle;
  motion: MotionPref;
}

export type AppearancePatch = Partial<Omit<AppearancePrefs, 'theme' | 'uiScale'>>;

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

/**
 * The theme changed (Settings › Personalization, or the Windows mode under Adaptive). Each surface
 * gets its own payload (the dock's differs), so a page listens only to the events sent to it.
 */
export const onTheme = (handler: (theme: ThemePayload) => void): Promise<UnlistenFn> =>
  getCurrentWebviewWindow().listen<ThemePayload>(EVENT_THEME, (e) => handler(e.payload));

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
  /** Monitors its open windows are on. */
  monitors: number;
}

export type WidgetKind = 'media' | 'runningSets' | 'subscriptions';
export type Repeat = 'monthly' | 'yearly';

export interface SubscriptionView {
  id: string;
  name: string;
  /** Catalog app id whose icon it shows. */
  app: string | null;
  icon: string | null;
  /** `YYYY-MM-DD` renewal date the repeats start from. */
  date: string;
  repeat: Repeat;
  /** Next renewal (`YYYY-MM-DD`). */
  next: string;
  /** Days until the next renewal, as of the last time the hub was shown. */
  days: number;
}

export type WidgetView =
  | { kind: 'media' }
  | { kind: 'runningSets'; sets: RunningSetView[] }
  | { kind: 'subscriptions'; entries: SubscriptionView[] };

/** Media widget state; `art` is the artwork generation (0: none). */
export interface MediaView {
  title: string;
  artist: string;
  icon: string | null;
  art: number;
  playing: boolean;
  canPrevious: boolean;
  canNext: boolean;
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

/** Optional hub sections, shown or hidden from the ⋯ menu. */
export type SectionId = 'recent' | 'allApps';

export type HubConfig = Record<SectionId, SectionPrefs> & {
  /** `collapsed`: the widgets panel shows as the icon rail. */
  widgets: { collapsed: boolean };
};

export type HiddenStyle = 'microNotch' | 'hairline' | 'invisible';
/** Dock hover label (v12): T1 drip, T3 capsule, T4 inline. */
export type TooltipStyle = 'drip' | 'capsule' | 'inline';

export type ThemeId = 'frost' | 'graphite' | 'midnight' | 'adaptive';

/**
 * A theme card: `--preview-*` colors of its palette (Adaptive has a light and a dark one). User
 * themes carry their `name` and the built-in `base` they were made from.
 */
export interface ThemeOption {
  id: string;
  name: string | null;
  base: ThemeId | null;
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
  theme: string;
  themes: ThemeOption[];
  appearance: AppearancePrefs;
  accentPresets: string[];
  /** The selected theme's own accent. */
  themeAccent: string;
  windowMaterial: Material;
  dock: {
    autoHide: boolean;
    hiddenStyle: HiddenStyle;
    edgeReveal: boolean;
    hideOnFullscreen: boolean;
    tooltipStyle: TooltipStyle;
    richCard: boolean;
    sections: SectionChoice[];
  };
  catalogBusy: boolean;
  /** Unix seconds. */
  catalogScannedAt: number;
  lastExport: { at: number; file: string } | null;
  version: string;
  /** Interface size in percent. */
  uiScale: UiScale;
}

export type UiScale = 50 | 75 | 100 | 125 | 150;

export interface HubState {
  pinned: PinnedView[];
  sets: SetView[];
  recent: RecentView[];
  apps: AppView[];
  widgets: WidgetView[];
  /** Apps hidden from All apps and search. */
  hidden: AppView[];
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
/** Moves a Pinned tile (`key`: item id or `set:<id>`) to position `to`. */
export const movePinned = (key: string, to: number) => invoke<void>('move_pinned', { key, to });
export const hideApp = (id: string) => invoke<void>('hide_app', { id });
export const unhideApp = (id: string) => invoke<void>('unhide_app', { id });

// ---- Widgets --------------------------------------------------------------------------------

export const EVENT_MEDIA = 'zuno://media';
export const hubMedia = () => invoke<MediaView | null>('hub_media');
export const onMedia = (handler: (media: MediaView | null) => void): Promise<UnlistenFn> =>
  listen<MediaView | null>(EVENT_MEDIA, (e) => handler(e.payload));
export const mediaCommand = (command: 'previous' | 'togglePlayPause' | 'next') =>
  invoke<void>('dock_media', { command });
export const addWidget = (kind: WidgetKind) => invoke<void>('add_widget', { kind });
export const removeWidget = (kind: WidgetKind) => invoke<void>('remove_widget', { kind });
/** Moves a widget to `to`, its index once moved. */
export const moveWidget = (kind: WidgetKind, to: number) => invoke<void>('move_widget', { kind, to });

export interface SubscriptionInput {
  /** Empty for a new entry. */
  id: string;
  name: string;
  app: string | null;
  date: string;
  repeat: Repeat;
}

export const saveSubscription = (entry: SubscriptionInput) => invoke<string>('save_subscription', { entry });
export const removeSubscription = (id: string) => invoke<void>('remove_subscription', { id });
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
export const setWidgetsCollapsed = (collapsed: boolean) => invoke<void>('set_widgets_collapsed', { collapsed });
export const EVENT_MAIN_OPENING = 'zuno://main-opening';
export const EVENT_MAIN_REVEAL = 'zuno://main-reveal';
export const EVENT_MAIN_CLOSING = 'zuno://main-closing';
/** The window finished a widgets width change. */
export const EVENT_MAIN_RESIZED = 'zuno://main-resized';
/** The open curtain unfold finished (or needed no native resize): the page releases its stage height. */
export const EVENT_MAIN_SETTLED = 'zuno://main-settled';
export const onMainResized = (handler: () => void): Promise<UnlistenFn> => listen<void>(EVENT_MAIN_RESIZED, () => handler());
export const onMainOpening = (handler: (height: number | null) => void): Promise<UnlistenFn> =>
  listen<number | null>(EVENT_MAIN_OPENING, (e) => handler(e.payload));
export const onMainReveal = (handler: (height: number | null) => void): Promise<UnlistenFn> =>
  listen<number | null>(EVENT_MAIN_REVEAL, (e) => handler(e.payload));
export const onMainClosing = (handler: (height: number | null) => void): Promise<UnlistenFn> =>
  listen<number | null>(EVENT_MAIN_CLOSING, (e) => handler(e.payload));
export const onMainSettled = (handler: () => void): Promise<UnlistenFn> => listen<void>(EVENT_MAIN_SETTLED, () => handler());

/** Performance instrumentation: first paint after load (`cold`) and after each show (`warm`). */
export const reportPaint = (kind: 'cold' | 'warm') => invoke<void>('report_paint', { kind });
/** The shown page painted a fresh frame: Rust starts the window's open motion. */
export const mainPainted = () => invoke<void>('main_painted');

// ---- Settings -------------------------------------------------------------------------------

export type DockOption =
  | { option: 'autoHide'; value: boolean }
  | { option: 'hiddenStyle'; value: HiddenStyle }
  | { option: 'edgeReveal'; value: boolean }
  | { option: 'hideOnFullscreen'; value: boolean }
  | { option: 'tooltipStyle'; value: TooltipStyle }
  | { option: 'richCard'; value: boolean };

/** Hotkey commands reject with one of these codes. */
export type HotkeyError = 'conflict' | 'unavailable';
export type ImportError = 'newer' | 'invalid';

/** The settings view always uses the full-width window; Rust resizes it. */
export const setTheme = (id: string) => invoke<void>('set_theme', { id });
export const setAppearance = (patch: AppearancePatch) => invoke<void>('set_appearance', { patch });
export const resetPersonalization = () => invoke<void>('reset_personalization');
/** Saves the current look as a user theme and selects it; resolves to its id. */
export const saveTheme = (name: string) => invoke<string>('save_theme', { name });
export const duplicateTheme = (id: string) => invoke<string>('duplicate_theme', { id });
export const deleteTheme = (id: string) => invoke<void>('delete_theme', { id });
/** Resolves to the file name, or null when cancelled. */
export const exportTheme = (id: string) => invoke<string | null>('export_theme', { id });
/** Resolves to the imported theme's name, or null when cancelled; rejects with 'newer' or 'invalid'. */
export const importTheme = () => invoke<string | null>('import_theme');
export const setStartWithWindows = (enabled: boolean) => invoke<void>('set_start_with_windows', { enabled });
export const setDockOption = (change: DockOption) => invoke<void>('set_dock_option', { change });
export const setDockSections = (ids: string[]) => invoke<void>('set_dock_sections', { ids });
/** Resolves the exported file name, or null when the user cancels. */
export const exportSettings = () => invoke<string | null>('export_settings');
/** Resolves the imported file name, or null on cancel; rejects with an `ImportError`. */
export const importSettings = () => invoke<string | null>('import_settings');
export const resetSettings = () => invoke<void>('reset_settings');
export const openConfigFolder = () => invoke<void>('open_config_folder');
export const openProjectPage = () => invoke<void>('open_project_page');
export const setUiScale = (percent: UiScale) => invoke<void>('set_ui_scale', { percent });

/** The interface size changed (zoom factor): pages settle into the new size. */
export const EVENT_UI_SCALE = 'zuno://ui-scale';
export const onUiScale = (handler: (zoom: number) => void): Promise<UnlistenFn> =>
  listen<number>(EVENT_UI_SCALE, (e) => handler(e.payload));
export const refreshCatalog = () => invoke<void>('refresh_catalog');

/** Settings asked for from outside (the GPUI build's gear until phase 8): true once. */
export const takeSettingsRequest = () => invoke<boolean>('take_settings_request');
export const onSettingsRequest = (handler: () => void): Promise<UnlistenFn> =>
  listen('zuno://open-settings', () => handler());
