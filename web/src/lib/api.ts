// Calls to the ScanRx server. Each throws an Error carrying the server's
// one-line message when a call fails.
import type { DocInfo, Listing, Settings } from './types';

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
