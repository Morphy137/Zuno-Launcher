const named: Record<string, string> = {
  Space: 'space',
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
  Enter: 'enter',
  Tab: 'tab',
  Backspace: 'backspace',
  Delete: 'delete',
  Insert: 'insert',
  Home: 'home',
  End: 'end',
  PageUp: 'pageup',
  PageDown: 'pagedown',
};

/** Key part of an accelerator from a physical key, or undefined for modifier-only presses. */
function keyName(code: string): string | undefined {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3).toLowerCase();
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code.toLowerCase();
  return named[code];
}

/**
 * Builds a `tauri-plugin-global-shortcut` accelerator (`ctrl+alt+z`) from a key press.
 * Needs a modifier unless it is a function key, so a plain letter never becomes a global hotkey.
 */
export function acceleratorFrom(e: KeyboardEvent): string | undefined {
  const key = keyName(e.code);
  if (!key) return undefined;
  const mods = [e.ctrlKey && 'ctrl', e.altKey && 'alt', e.shiftKey && 'shift', e.metaKey && 'super'].filter(
    (m): m is string => typeof m === 'string',
  );
  if (mods.length === 0 && !/^f\d{1,2}$/.test(key)) return undefined;
  return [...mods, key].join('+');
}

/** `ctrl+alt+z` → `['Ctrl', 'Alt', 'Z']`, one entry per key chip. */
export function acceleratorKeys(accelerator: string): string[] {
  return accelerator
    .split('+')
    .filter(Boolean)
    .map((part) => (part === 'super' ? 'Win' : part.charAt(0).toUpperCase() + part.slice(1)));
}
