// What the page does differently in the desktop app's window (slice 14),
// copied from photoRx's lib/desktop.ts. The app gives this window's pages
// two things, and only pages from its own server get them:
//
// - `window.__SCANRX_DESKTOP__.key`, a secret the server also holds. Sent
//   as `X-ScanRx-Desktop` with every request to the server, it tells the
//   server the request comes from the person at this computer, who may
//   open the server to other devices, see its token and make a new one.
// - Tauri's IPC (`window.__TAURI_INTERNALS__`), allowed to call the app's
//   three commands: Keep running's two, and the file it was started with.
//
// In a browser neither exists, and the page is as it always was.

interface TauriInternals {
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
}

declare global {
  interface Window {
    __SCANRX_DESKTOP__?: { key: string };
    __TAURI_INTERNALS__?: TauriInternals;
  }
}

const HEADER = 'X-ScanRx-Desktop';

/** This window's key, or null outside the desktop app. */
export function desktopKey(): string | null {
  return typeof window === 'undefined' ? null : (window.__SCANRX_DESKTOP__?.key ?? null);
}

/** In the desktop app's window, with its commands to call? */
export function inDesktop(): boolean {
  return desktopKey() !== null && typeof window.__TAURI_INTERNALS__?.invoke === 'function';
}

/**
 * In the desktop app, send the key with every request to this server: one
 * wrapper around `fetch`, so no call can forget it. Requests to anywhere
 * else (there are none at present) go as they are.
 */
export function sendDesktopKey() {
  const key = desktopKey();
  if (!key) return;
  const plain = window.fetch.bind(window);
  window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(input instanceof Request ? input.url : String(input), location.href);
    if (url.origin !== location.origin) return plain(input, init);
    const headers = new Headers(init?.headers ?? (input instanceof Request ? input.headers : undefined));
    headers.set(HEADER, key);
    return plain(input, { ...init, headers });
  };
}

/** Keep running: whether this app offers it, and whether it is on. */
export interface KeepRunning {
  available: boolean;
  on: boolean;
}

/** The file the app was started with (a double-clicked `.snrx`), once;
 *  null if none, or outside the desktop app. */
export async function launchFile(): Promise<string | null> {
  if (!inDesktop()) return null;
  const path = await window.__TAURI_INTERNALS__!.invoke('launch_file');
  return typeof path === 'string' ? path : null;
}

/** Keep running's state, or null outside the desktop app. */
export async function keepRunning(): Promise<KeepRunning | null> {
  if (!inDesktop()) return null;
  return (await window.__TAURI_INTERNALS__!.invoke('keep_running')) as KeepRunning;
}

/**
 * Turn Keep running on or off. The app hands the server over to the
 * systemd service, or back to itself; it resolves once the new one answers.
 * Refused (it throws, with the reason) while the scanner works.
 */
export async function setKeepRunning(on: boolean): Promise<void> {
  await window.__TAURI_INTERNALS__!.invoke('set_keep_running', { on });
}
