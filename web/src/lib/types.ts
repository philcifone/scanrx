// Shapes the server sends and takes (crates/scanrx/src/api.rs, docs.rs,
// browse.rs, and rx-film's Conversion). Keep in step with the Rust.

export interface Entry {
  name: string;
  path: string;
  size: number;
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
}

/** rx-film's Conversion. */
export interface Conversion {
  film: 'negative' | 'positive';
  method: 'density' | 'invert';
  source_gamma: number;
  /** The film base as linear light; null to estimate it. */
  base: [number, number, number] | null;
  contrast: number;
  bw: boolean;
  mix: [number, number, number];
}

/** The rx-develop tools after conversion (docs.rs, Develop). */
export interface Develop {
  exposure: number;
  temperature: number;
  tint: number;
  highlights: number;
  shadows: number;
  whites: number;
  blacks: number;
}

/** A frame's or file's settings: how it converts, develops and turns. */
export interface Settings {
  conversion: Conversion;
  develop: Develop;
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
}

/** settings.toml (settings.rs): what the hardware keys set. */
export interface ScanSettings {
  version: number;
  film: 'color' | 'bw' | 'slide';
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
}

export type Output = 'as-is' | 'positive' | 'both';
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
    },
    develop: { exposure: 0, temperature: 0, tint: 0, highlights: 0, shadows: 0, whites: 0, blacks: 0 },
    turns: 0,
    flip: false,
  };
}
