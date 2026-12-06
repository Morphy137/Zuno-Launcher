// Dock contract with the Rust host (`src-tauri/src/dock`). Rust pushes state and mode changes;
// the page reports the shape it draws so Rust can clip the window and paint the shadow.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { ItemKind } from './bridge';

export type DockMode = 'hidden' | 'peek' | 'expanded';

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
  playing: boolean;
  canPrevious: boolean;
  canNext: boolean;
}

export interface DockView {
  sections: DockSection[];
  active: number;
  media: DockMedia | null;
  animations: boolean;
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
  shadow: 'dock' | 'peek' | null;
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

export const dockState = () => invoke<DockView | null>('dock_state');
export const onDockState = (handler: (view: DockView) => void): Promise<UnlistenFn> =>
  listen<DockView>(EVENT_DOCK, (e) => handler(e.payload));
export const onDockMode = (handler: (change: ModeChange) => void): Promise<UnlistenFn> =>
  listen<ModeChange>(EVENT_DOCK_MODE, (e) => handler(e.payload));

export const reportShape = (report: ShapeReport) => invoke<void>('dock_shape', { report });
export const expand = () => invoke<void>('dock_expand');
export const reportPointer = (inside: boolean) => invoke<void>('dock_pointer', { inside });
export const collapsed = () => invoke<void>('dock_collapsed');
export const switchSection = (section: string) => invoke<void>('dock_switch', { section });
export const activateItem = (id: string) => invoke<void>('dock_activate', { id });
export const openMain = () => invoke<void>('dock_open_main');
export const mediaCommand = (command: MediaCommand) => invoke<void>('dock_media', { command });
export const launchSet = (setId: string) => invoke<void>('launch_set', { setId });

/** SVG path of a notch (same formula as `NotchSpec::svg_path` in Rust). */
export function notchPath({ width: w, height: h, shoulder: s, corner: c }: NotchSpec): string {
  return (
    `M0 0 A${s} ${s} 0 0 1 ${s} ${s} L${s} ${h - c} A${c} ${c} 0 0 0 ${s + c} ${h} ` +
    `L${w - s - c} ${h} A${c} ${c} 0 0 0 ${w - s} ${h - c} L${w - s} ${s} A${s} ${s} 0 0 1 ${w} 0 Z`
  );
}

let initial: DockView | null = null;

/** Fetches the state Rust has when the page loads; later changes arrive as events. */
export async function loadInitialView(): Promise<void> {
  initial = await dockState();
}

export function initialView(): DockView | null {
  return initial;
}
