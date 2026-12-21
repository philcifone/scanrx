// Shapes the server sends and takes (crates/scanrx/src/api.rs, docs.rs,
// browse.rs, and rx-film's Conversion). Keep in step with the Rust.

import type { FilmFormat } from './formats';

export interface Entry {
  name: string;
  path: string;
  size: number;
  /** When it last changed, in seconds since 1970. */
  modified: number;
}

export interface Listing {
  path: string;
  /** How the folder reads to a person: ~/Pictures. */
  shown: string;
  parent: string | null;
  dirs: Entry[];
  files: Entry[];
}

export interface DocInfo {
  id: number;
  name: string;
  width: number;
  height: number;
  /** A project (.snrx): what it was saved with (dpi: its scan's, none for
   *  one made from a file). */
  project: { conversion: Conversion; dpi: number | null } | null;
  /** How the file stores light (Source), when it says. */
  source: number | null;
  /** Its resolution, when the file says (a page's size in a PDF). */
  dpi: number | null;
}

export type RGB = [number, number, number];

/** Each channel's ends, as linear light (rx-film's Ends): the negative's
 *  clearest part (the scene's shadows) and its densest (the highlights). */
export interface Ends {
  clear: RGB;
  dense: RGB;
}

/** rx-film's Conversion: the lab's controls. */
export interface Conversion {
  /** As is: a finished positive, copied exactly (open files only). */
  film: 'negative' | 'positive' | 'as-is';
  method: 'density' | 'invert';
  source_gamma: number;
  /** The film base as linear light; null to estimate it. */
  base: RGB | null;
  contrast: number;
  bw: boolean;
  mix: RGB;
  /** Whose statistics set the ends: each frame's own, or the roll's. */
  balance: 'frame' | 'roll';
  /** Each channel's ends set by hand; null to find them. */
  ends: Ends | null;
  /** The print's density, in density units: plus is darker, 0.3 a stop. */
  density: number;
  /** The print's cyan, magenta and yellow, in density units. */
  cmy: RGB;
}

/** What a render's conversion used (the X-Conversion header). */
export interface Used {
  base: RGB | null;
  ends: Ends | null;
}

/** A frame's or file's settings: how it converts and turns. */
export interface Settings {
  conversion: Conversion;
  /** Quarter turns clockwise, 0 to 3, then a left-right flip. */
  turns: number;
  flip: boolean;
}

/** A frame on the holder (frames.rs, Frame): shares of the preview. */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
  /** Which strip, from 1 at the top. */
  strip: number;
}

/** The last holder preview (api.rs, HolderInfo). */
export interface HolderInfo {
  serial: number;
  width: number;
  height: number;
  dpi: number;
  frames: Box[];
  /** Each strip's film base from its gaps, as linear light. */
  bases: ([number, number, number] | null)[];
}

/** The scanner's job (holder.rs, Status). */
/** The scanner profile (GET /api/profile). */
export interface Profile {
  model: string;
  dpis: number[];
  default_dpi: number;
  preview_dpi: number;
  /** The film area, landscape: width, height. */
  film_area_mm: [number, number];
  /** The flatbed's glass, portrait: width, height. */
  flatbed_mm: [number, number];
  /** A page's resolutions, and the default. */
  page_dpis: number[];
  page_default_dpi: number;
}

/** The last preview of the flatbed's glass (GET /api/flatbed). */
export interface GlassInfo {
  serial: number;
  width: number;
  height: number;
  dpi: number;
  /** The glass it covers: width, height. */
  mm: [number, number];
}

/** A page waiting in the stack for a PDF (GET /api/stack). */
export interface StackEntry {
  /** The picture, as browse gives paths. */
  path: string;
  name: string;
  dpi: number;
  /** Its size on disk. */
  bytes: number;
}

export interface ScannerStatus {
  job: string | null;
  /** warming (no rows yet), scanning, finding (frames, after a preview). */
  phase: 'warming' | 'scanning' | 'finding' | 'writing' | null;
  /** 0 to 1: the share of rows scanned. */
  progress: number;
  /** The live picture's size (landscape), once rows come. */
  live: [number, number] | null;
  /** The files the last scan wrote, as they are written. */
  files: string[];
  error: string | null;
  holder: number | null;
  /** The glass preview's serial, if any. */
  flatbed: number | null;
}

/** settings.toml (settings.rs): what the hardware keys set. */
export interface ScanSettings {
  version: number;
  film: 'color' | 'bw' | 'slide';
  /** The film's format (lib/formats.ts). */
  film_format: FilmFormat;
  dpi: number;
  /** What a scan writes. */
  output: Output;
  /** What each picture is written as: 16-bit TIFF, 8-bit JPEG, or both. */
  format: Format;
  /** Where Scan writes (as browse gives paths); null until chosen. */
  folder: string | null;
  /** The name before the strip and frame numbers. */
  prefix: string;
  /** The sheet's strips and frames, as ranges: "1-7", "1-5". */
  strips: string;
  frames: string;
  /** The sheet strip the next holder's first strip takes. */
  next_strip: number;
  /** Find frames by themselves, after a preview and as a file opens. */
  auto_find: boolean;
  /** Document mode: the scanner's page shows the flatbed's glass. */
  document: boolean;
  page_tone: 'color' | 'gray';
  /** Paper white: each page balanced to its own paper. */
  page_paper: boolean;
  page_dpi: number;
  page_format: Format;
  /** A page's name before its number. */
  page_prefix: string;
  /** The number the next page takes. */
  page_next: number;
  /** The desktop app's server listens on the network; changed only from
   *  its window (api.setOpen), kept as it is by a save. */
  open_to_other_devices: boolean;
}

export type Output = 'project' | 'picture' | 'both';
export type Format = 'tiff' | 'jpeg' | 'both';

export function defaultSettings(): Settings {
  return {
    conversion: {
      film: 'negative',
      method: 'density',
      source_gamma: 1.0,
      base: null,
      contrast: 1.0,
      bw: false,
      mix: [0.2126, 0.7152, 0.0722],
      balance: 'frame',
      ends: null,
      density: 0,
      cmy: [0, 0, 0],
    },
    turns: 0,
    flip: false,
  };
}
