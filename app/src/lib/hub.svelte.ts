import { hubState, onHub, onSetProgress, type HubState, type SetProgress } from './bridge';

const empty: HubState = {
  pinned: [],
  sets: [],
  recent: [],
  apps: [],
  runningSets: [],
  hub: {
    pinned: { visible: true, collapsed: false },
    recent: { visible: true, collapsed: true },
    runningSets: { visible: false, collapsed: false },
    allApps: { visible: false, collapsed: false },
    widgets: { visible: true, collapsed: false },
  },
  hotkey: '',
  dockHotkey: '',
  catalogReady: false,
  settings: {
    startWithWindows: false,
    theme: 'frost',
    themes: [],
    dock: { autoHide: true, hiddenStyle: 'microNotch', edgeReveal: true, hideOnFullscreen: true, sections: [] },
    catalogBusy: false,
    catalogScannedAt: 0,
    lastExport: null,
    version: '',
  },
};

// Replaced wholesale on every push from Rust, so shallow reactivity is enough.
let current = $state.raw<HubState>(empty);

export function hub(): HubState {
  return current;
}

// Per set, the latest progress of each item of its last launch (or re-arrange).
let launches = $state.raw<Record<string, Record<string, SetProgress>>>({});

export function launchProgress(setId: string): Record<string, SetProgress> | undefined {
  return launches[setId];
}

/** Forgets a finished launch so its results stop showing. */
export function clearLaunch(setId: string): void {
  const { [setId]: _, ...rest } = launches;
  launches = rest;
}

/** Loads the first state and keeps it in sync with Rust's pushes. */
export async function initHub(): Promise<void> {
  current = await hubState();
  await onHub((next) => (current = next));
  await onSetProgress((p) => {
    if (!p.launch) return;
    // A new launch of the set starts over.
    const previous = p.stage === 'waiting' && isFinished(launches[p.setId]) ? {} : (launches[p.setId] ?? {});
    launches = { ...launches, [p.setId]: { ...previous, [p.itemId]: p } };
  });
}

export function isFinished(progress: Record<string, SetProgress> | undefined): boolean {
  return !!progress && Object.values(progress).every((p) => p.stage === 'done');
}
