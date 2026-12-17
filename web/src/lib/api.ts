// Calls to the ScanRx server. Each throws an Error carrying the server's
// one-line message when a call fails.
import type { Box, DocInfo, Format, HolderInfo, Listing, Output, Profile, ScanSettings, ScannerStatus, Settings, Used } from './types';
import type { FilmFormat } from './formats';

/** A part of a picture: left, top, width, height as shares of it. */
export interface Area {
  x: number;
  y: number;
  w: number;
  h: number;
}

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

/** A thumbnail of a file Open offers (thumbs.rs), as it is; `v` changes
 *  with the file, so the browser keeps it while the file stays the same. */
export const fileThumbUrl = (path: string, v: string) =>
  `/api/thumb?path=${encodeURIComponent(path)}&v=${encodeURIComponent(v)}`;

/** A file's thumbnail; `rev` changes when a project is saved again. */
export const thumbUrl = (id: number, rev = 0) => `/api/docs/${id}/thumb?v=${rev}`;

/** One of a roll of open files, for Balance Roll: a file, or a frame cut
 *  from one. */
export type RollPart = number | { id: number; area: Area };

/** Save an open project over itself with these settings; its new info. */
export const save = (id: number, s: Settings, roll: RollPart[]): Promise<DocInfo> =>
  post(`/api/docs/${id}/save`, { ...s, negative: false, roll }).then((r) => r.json());

/** A render, and what its conversion used (base and ends). */
export interface Rendered {
  blob: Blob;
  used: Used | null;
}

async function rendered(r: Response): Promise<Rendered> {
  const head = r.headers.get('x-conversion');
  return { blob: await r.blob(), used: head ? (JSON.parse(head) as Used) : null };
}

/** The preview with these settings, or the negative as it is; `area`, a
 *  frame cut from it; `roll`, the open files of its roll, for Balance Roll. */
export const render = (id: number, s: Settings, negative: boolean, roll: RollPart[], area: Area | null = null): Promise<Rendered> =>
  post(`/api/docs/${id}/render`, { ...s, negative, roll, area }).then(rendered);

/** Find the frames along an open strip scan: boxes on it, as shares. */
export const findFrames = (id: number, format: FilmFormat, positive: boolean): Promise<Area[]> =>
  post(`/api/docs/${id}/frames`, { format, positive }).then((r) => r.json());

/** One picture of an export: its name, its part of the file (none: all of
 *  it), its settings and its roll. */
export interface ExportPart extends Settings {
  name: string;
  area: Area | null;
  roll: RollPart[];
}

/** Check an export's folder and every name before writing (throws what
 *  is wrong). */
export const exportCheck = (folder: string, output: Output, format: Format, names: string[]): Promise<unknown> =>
  post('/api/export/check', { folder, output, format, names });

/** Export an open file's pictures; the files written. */
export const exportDoc = (id: number, folder: string, output: Output, format: Format, items: ExportPart[]): Promise<string[]> =>
  post(`/api/docs/${id}/export`, { folder, output, format, items: items.map((i) => ({ ...i, negative: false })) })
    .then((r) => r.json())
    .then((w: { files: string[] }) => w.files);

/** The film base's color at a point (0 to 1 across and down). */
export const sampleBase = (id: number, x: number, y: number, sourceGamma: number): Promise<[number, number, number]> =>
  post(`/api/docs/${id}/base`, { x, y, source_gamma: sourceGamma })
    .then((r) => r.json())
    .then((b: { base: [number, number, number] }) => b.base);

// ---- The scanner and the holder ----------------------------------------

/** The scanner profile: its model and resolutions. */
export const profile = (): Promise<Profile> => fetch('/api/profile').then(check).then((r) => r.json());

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

/** Find the frames on the last preview again, for this format. */
export const findHolderFrames = (format: FilmFormat): Promise<{ frames: Box[] }> =>
  post('/api/holder/frames', { format }).then((r) => r.json());

/** The holder's area of a box: its place only. */
export const areaOf = (b: Area): Area => ({ x: b.x, y: b.y, w: b.w, h: b.h });

/** One frame of the preview, converted with these settings; `roll`, the
 *  frames of its roll, for Balance Roll. */
export const renderFrame = (box: Box, s: Settings, negative: boolean, roll: Box[], signal?: AbortSignal): Promise<Rendered> =>
  post('/api/holder/render', { area: areaOf(box), strip: box.strip, ...s, negative, roll: roll.map(areaOf) }, signal).then(rendered);

/** One frame for the contact view. */
export interface ContactFrame {
  box: Box;
  settings: Settings;
  roll: Box[];
}

/** The holder with each frame shown as its positive, in place. */
export const contact = (frames: ContactFrame[]): Promise<Blob> =>
  post('/api/holder/contact', {
    frames: frames.map((f) => ({ area: areaOf(f.box), strip: f.box.strip, ...f.settings, roll: f.roll.map(areaOf) })),
  }).then((r) => r.blob());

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

/** One frame for Scan: its box, its name, its settings, its roll. */
export interface ScanFrame extends Settings {
  area: Box;
  strip: number;
  name: string;
  roll: { x: number; y: number; w: number; h: number }[];
}

/** Scan the frames and write them; rejects before the lamp moves when a
 *  name is bad or a file is already there. Poll scanner() for progress. */
export const scan = (folder: string, output: Output, format: Format, frames: ScanFrame[]): Promise<unknown> =>
  post('/api/scan', { folder, output, format, frames });
