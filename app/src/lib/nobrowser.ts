// Zuno pages are app surfaces, not web pages: no browser context menu, zoom or navigation keys.
// WebView2 settings (`webview::harden` in Rust) disable these natively; this is the page-side
// fallback. App-defined menus open from their own `contextmenu` handlers, which still run.

/** Browser shortcuts with no meaning in Zuno (refresh, print, find, zoom, back/forward, DevTools). */
function isBrowserShortcut(e: KeyboardEvent): boolean {
  const key = e.key.toLowerCase();
  const mod = e.ctrlKey || e.metaKey;
  if (key === 'f5' || key === 'f7' || key === 'browserback' || key === 'browserforward') return true;
  if (e.altKey && (key === 'arrowleft' || key === 'arrowright' || key === 'home')) return true;
  if (mod && ['r', 'p', 'f', 'g', 'u', 'j', 's', 'o', 'n', 't', 'w', '+', '-', '=', '0'].includes(key)) return true;
  if (import.meta.env.PROD && (key === 'f12' || (mod && e.shiftKey && ['i', 'j', 'c'].includes(key)))) return true;
  return false;
}

export function disableBrowserBehavior(): void {
  window.addEventListener('contextmenu', (e) => e.preventDefault());
  window.addEventListener(
    'keydown',
    (e) => {
      if (isBrowserShortcut(e)) e.preventDefault();
    },
    { capture: true },
  );
  // Ctrl+wheel zoom.
  window.addEventListener('wheel', (e) => e.ctrlKey && e.preventDefault(), { passive: false });
  // A press on a scrollbar must scroll, also when its scroll container is a window drag region
  // (Tauri drags the window on a direct press of such an element, and the scrollbar is part of
  // it). This runs before Tauri's own `mousedown` listener on the document.
  window.addEventListener(
    'mousedown',
    (e) => {
      const el = e.target;
      if (!(el instanceof HTMLElement) || !el.hasAttribute('data-tauri-drag-region')) return;
      if (e.offsetX >= el.clientWidth || e.offsetY >= el.clientHeight) e.stopPropagation();
    },
    { capture: true },
  );
  // Dropped files would navigate the page away.
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => e.preventDefault());
}
