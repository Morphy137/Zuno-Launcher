import type { Density, ThemePayload, TileSize } from './bridge';

/** Hub tile metrics (CSS px) of Settings › Personalization › Layout. */
export interface TileMetrics {
  width: number;
  height: number;
  /** App icon size. */
  icon: number;
  /** Set folder tile and its mini icons. */
  folder: number;
  mini: number;
  /** Inset of the 2×2 mini icons inside the folder. */
  folderPad: number;
  /** Grid gap between tiles. */
  gap: number;
}

const SIZES: Record<TileSize, { width: number; height: number; icon: number; folder: number; mini: number }> = {
  small: { width: 100, height: 72, icon: 24, folder: 34, mini: 11 },
  medium: { width: 126, height: 84, icon: 32, folder: 42, mini: 13 },
  large: { width: 150, height: 104, icon: 44, folder: 54, mini: 17 },
};

let prefs = $state<{ tileSize: TileSize; labels: boolean; density: Density }>({
  tileSize: 'medium',
  labels: true,
  density: 'comfortable',
});

export function setLayout(theme: ThemePayload): void {
  prefs = { tileSize: theme.tileSize, labels: theme.labels, density: theme.density };
}

export const showLabels = (): boolean => prefs.labels;

/** Medium, labelled and comfortable is the v8 grid (126 × 84, 32 px icons). */
export function tileMetrics(): TileMetrics {
  const size = SIZES[prefs.tileSize];
  const compact = prefs.density === 'compact';
  // Without labels a tile is a square around its icon.
  const square = Math.round(size.folder * 1.6);
  const width = prefs.labels ? size.width - (compact ? 8 : 0) : square - (compact ? 6 : 0);
  const height = prefs.labels ? size.height - (compact ? 10 : 0) : square - (compact ? 6 : 0);
  // Medium keeps the v8 inset; other sizes centre two mini icons and their 3 px gap.
  const folderPad = prefs.tileSize === 'medium' ? 6 : (size.folder - 2 * size.mini - 3) / 2;
  return { width, height, icon: size.icon, folder: size.folder, mini: size.mini, folderPad, gap: compact ? 2 : 4 };
}
