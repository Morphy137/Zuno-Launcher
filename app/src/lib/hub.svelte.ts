import { hubState, onHub, type HubState } from './bridge';

const empty: HubState = {
  pinned: [],
  sets: [],
  recent: [],
  apps: [],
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
};

// Replaced wholesale on every push from Rust, so shallow reactivity is enough.
let current = $state.raw<HubState>(empty);

export function hub(): HubState {
  return current;
}

/** Loads the first state and keeps it in sync with Rust's pushes. */
export async function initHub(): Promise<void> {
  current = await hubState();
  await onHub((next) => (current = next));
}
