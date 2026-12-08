// Dock contract with the Rust host (`src-tauri/src/dock`). Rust pushes state and mode changes;
// the page reports the shape it draws so Rust can clip the window and paint the shadow.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { DockGeometry, ItemKind, TooltipStyle } from './bridge';

export type DockMode = 'hidden' | 'expanded';

export interface DockItem {
  id: string;
  name: string;
  kind: ItemKind;
  icon: string | null;
  running: boolean;
  active: boolean;
}

export interface DockSection {
  id: string;
  name: string;
  isSet: boolean;
  items: DockItem[];
  /** Items with an open window (active section only). */
  open: number;
}

export interface DockMedia {
  title: string;
  artist: string;
  icon: string | null;
  /** Artwork generation (0: none). */
  art: number;
  playing: boolean;
  canPrevious: boolean;
  canNext: boolean;
}

export interface DockRenewal {
  name: string;
  icon: string | null;
  days: number;
  /** Elapsed part of the current cycle, 0..1. */
  progress: number;
}

export interface DockRunningSet {
  name: string;
  open: number;
  total: number;
  /** The first items of the set, for its 2×2 folder. */
  items: { kind: ItemKind; icon: string | null }[];
}

export interface DockView {
  sections: DockSection[];
  active: number;
  media: DockMedia | null;
  renewal: DockRenewal | null;
  runningSet: DockRunningSet | null;
  animations: boolean;
  tooltip: TooltipStyle;
  richCard: boolean;
}

/** An open window of a dock app (rich hover card). */
export interface DockWindow {
  hwnd: number;
  title: string;
}

/** Where to draw a live window preview, in page px of the dock window. */
export interface PreviewSlot {
  hwnd: number;
  rect: { x: number; y: number; width: number; height: number };
}

export interface NotchSpec {
  width: number;
  height: number;
  shoulder: number;
  corner: number;
}

export interface ShapeReport {
  mode: Exclude<DockMode, 'hidden'>;
  left: number;
  spec: NotchSpec;
  shadow: 'dock' | null;
  extra: { x: number; y: number; width: number; height: number } | null;
}

export interface ModeChange {
  mode: DockMode;
  byHotkey: boolean;
  /** The pointer is already on the dock (hover reveal). */
  pointerInside: boolean;
}

export type MediaCommand = 'previous' | 'togglePlayPause' | 'next';

export const EVENT_DOCK = 'zuno://dock';
export const EVENT_DOCK_MODE = 'zuno://dock-mode';
export const EVENT_DOCK_GEOMETRY = 'zuno://dock-geometry';

export const dockState = () => invoke<DockView | null>('dock_state');
export const dockMode = () => invoke<DockMode | null>('dock_mode');
export const onDockState = (handler: (view: DockView) => void): Promise<UnlistenFn> =>
  listen<DockView>(EVENT_DOCK, (e) => handler(e.payload));
export const onDockMode = (handler: (change: ModeChange) => void): Promise<UnlistenFn> =>
  listen<ModeChange>(EVENT_DOCK_MODE, (e) => handler(e.payload));

/** The taskbar height (and so the dock body) changed. */
export const onDockGeometry = (handler: (geometry: DockGeometry) => void): Promise<UnlistenFn> =>
  listen<DockGeometry>(EVENT_DOCK_GEOMETRY, (e) => handler(e.payload));

export const reportShape = (report: ShapeReport) => invoke<void>('dock_shape', { report });
export const reportPointer = (inside: boolean) => invoke<void>('dock_pointer', { inside });
export const collapsed = () => invoke<void>('dock_collapsed');
export const switchSection = (section: string) => invoke<void>('dock_switch', { section });
export const activateItem = (id: string) => invoke<void>('dock_activate', { id });
export const openMain = () => invoke<void>('dock_open_main');
export const mediaCommand = (command: MediaCommand) => invoke<void>('dock_media', { command });
export const itemWindows = (id: string) => invoke<DockWindow[]>('dock_windows', { id });
export const showPreviews = (previews: PreviewSlot[]) => invoke<void>('dock_previews', { previews });
export const focusWindow = (hwnd: number) => invoke<void>('dock_focus_window', { hwnd });
export const newWindow = (id: string) => invoke<void>('dock_new_window', { id });
export const closeWindows = (id: string) => invoke<void>('dock_close_windows', { id });

let initial: DockView | null = null;

/** Fetches the state Rust has when the page loads; later changes arrive as events. */
export async function loadInitialView(): Promise<void> {
  initial = await dockState();
}

export function initialView(): DockView | null {
  return initial;
}
