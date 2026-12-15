// Calls to the ScanRx server. Each throws an Error carrying the server's
// one-line message when a call fails.
import type { Box, DocInfo, Format, HolderInfo, Listing, Output, ScannerStatus, ScanSettings, Settings } from './types';

async function check(r: Response): Promise<Response> {
  if (!r.ok) throw new Error((await r.text()).trim() || `${r.status} ${r.statusText}`);
  return r;
}

const post = (url: string, body: unknown, signal?: AbortSignal) =>
  fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
    signal,
  }).then(check);

/** A folder's folders and the files Open offers. */
export const browse = (path: string): Promise<Listing> =>
  fetch(`/api/browse?files=true&path=${encodeURIComponent(path)}`)
    .then(check)
    .then((r) => r.json());

/** A folder's folders only, for the folder picker. */
export const folders = (path: string): Promise<Listing> =>
  fetch(`/api/browse?path=${encodeURIComponent(path)}`)
    .then(check)
    .then((r) => r.json());

/** New folder: make `name` in `path`; resolves with the new folder's listing. */
export const newFolder = (path: string, name: string): Promise<Listing> =>
  post('/api/mkdir', { path, name }).then((r) => r.json());

/** Open one file; resolves when it is read (seconds for a big scan). */
export const open = (path: string): Promise<DocInfo> => post('/api/open', { path }).then((r) => r.json());

export const close = (id: number): Promise<unknown> => fetch(`/api/docs/${id}`, { method: 'DELETE' });

export const thumbUrl = (id: number) => `/api/docs/${id}/thumb`;

/** The preview with these settings, or the negative as it is. */
export const render = (id: number, s: Settings, negative: boolean, signal?: AbortSignal): Promise<Blob> =>
  post(`/api/docs/${id}/render`, { ...s, negative }, signal).then((r) => r.blob());

/** The film base's color at a point (0 to 1 across and down). */
export const sampleBase = (id: number, x: number, y: number, sourceGamma: number): Promise<[number, number, number]> =>
  post(`/api/docs/${id}/base`, { x, y, source_gamma: sourceGamma })
    .then((r) => r.json())
    .then((b: { base: [number, number, number] }) => b.base);

// ---- The scanner and the holder ----------------------------------------

export const scanner = (): Promise<ScannerStatus> => fetch('/api/scanner').then(check).then((r) => r.json());

/** Start a holder preview; poll scanner() for its progress. */
export const preview = (): Promise<unknown> => post('/api/preview', {});

export const cancel = (): Promise<unknown> => post('/api/cancel', {});

/** The last preview's frames and bases; null before the first. */
export const holder = async (): Promise<HolderInfo | null> => {
  const r = await fetch('/api/holder');
  if (r.status === 404) return null;
  return (await check(r)).json();
};

/** The preview as the eye sees it; the serial keeps the browser from
 *  showing an older one. */
export const holderImageUrl = (serial: number) => `/api/holder/image?v=${serial}`;

/** One frame of the preview, converted with these settings. */
export const renderFrame = (box: Box, s: Settings, negative: boolean, signal?: AbortSignal): Promise<Blob> =>
  post('/api/holder/render', { area: box, strip: box.strip, ...s, negative }, signal).then((r) => r.blob());

/** The film base's color at a point of the holder (shares of it). */
export const holderBase = (x: number, y: number): Promise<[number, number, number]> =>
  post('/api/holder/base', { x, y, source_gamma: 1.0 })
    .then((r) => r.json())
    .then((b: { base: [number, number, number] }) => b.base);

export const scanSettings = (): Promise<ScanSettings> => fetch('/api/settings').then(check).then((r) => r.json());

export const saveScanSettings = (s: ScanSettings): Promise<ScanSettings> =>
  fetch('/api/settings', {
    method: 'PUT',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(s),
  })
    .then(check)
    .then((r) => r.json());

/** One frame for Scan: its box, its name, its settings. */
export interface ScanFrame extends Settings {
  area: Box;
  strip: number;
  name: string;
}

/** Scan the frames and write them; rejects before the lamp moves when a
 *  name is bad or a file is already there. Poll scanner() for progress. */
export const scan = (folder: string, output: Output, format: Format, frames: ScanFrame[]): Promise<unknown> =>
  post('/api/scan', { folder, output, format, frames });
