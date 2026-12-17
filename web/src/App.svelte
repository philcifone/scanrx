<!-- ScanRx's one screen, the Bench (SPEC 8; the lab bench,
     docs/options/lab option A): a view bar, one stage, and Adjust.

     Two places (SPEC 8): the scanner's, and an open file's, one file at a
     time. Three views of the holder: Holder (every frame as its positive,
     in place), Strip (one strip, larger) and Frame (one frame, with Crop
     and per-frame fixes). The view is what Adjust edits: the roll, the
     strip, the frame. A file has two: File (the whole of it, or its frames
     on it) and Frame (one frame cut from it).

     Over the picture, Original | Converted | Both: a file opens as it is
     and the person converts it; the holder's frames show converted.

     Settings come in levels (lib/roll.ts): the roll, each strip, each
     frame. Each level follows the one above it, except for settings it has
     of its own. A file's frames follow the file. The server is told a
     frame's settings with every render, so it keeps only the pictures.
     Every change to boxes and settings can be undone. -->
<script lang="ts">
  import { ChevronLeft, ChevronRight, Crop, FlipHorizontal2, Redo2, RotateCcw, RotateCw, Save, Trash2, Undo2 } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import Adjust from './components/Adjust.svelte';
  import AskDialog from './components/AskDialog.svelte';
  import Boxes, { label, type FrameBox } from './components/Boxes.svelte';
  import LiveScan from './components/LiveScan.svelte';
  import NamingDialog from './components/NamingDialog.svelte';
  import WarmBulb from './components/WarmBulb.svelte';
  import ZoomFrame from './components/ZoomFrame.svelte';
  import SaveDialog from './components/SaveDialog.svelte';
  import ScanSheet from './components/ScanSheet.svelte';
  import ExportSheet, { type ExportFile } from './components/ExportSheet.svelte';
  import OpenDialog from './components/OpenDialog.svelte';
  import TopBar from './components/TopBar.svelte';
  import * as api from './lib/api';
  import { shapeOf, type FilmFormat } from './lib/formats';
  import { analyse, clipMask, type Histogram } from './lib/histogram';
  import { tip } from './lib/hold';
  import { advance, parseRange } from './lib/names';
  import { follow, own, unturn } from './lib/roll';
  import {
    defaultSettings,
    type DocInfo,
    type Entry,
    type HolderInfo,
    type ScannerStatus,
    type ScanSettings,
    type Settings,
    type Profile,
    type Used,
  } from './lib/types';

  type Source = 'holder' | 'files';
  type View = 'holder' | 'strip' | 'frame';

  // ---- The two rolls: the holder's frames and the open files -------------

  let source = $state<Source>('holder');
  /** Holder (or Files), Strip (or File), Frame. */
  let view = $state<View>('holder');
  let rolls = $state<Record<Source, Settings>>({ holder: defaultSettings(), files: defaultSettings() });

  /** The holder preview, its frames, and each frame's settings by id. */
  let holder = $state<HolderInfo | null>(null);
  let frames = $state<FrameBox[]>([]);
  let frameSettings = $state<Record<number, Settings>>({});
  /** Each strip's settings, by its number (1 at the top). */
  let stripSettings = $state<Record<number, Settings>>({});
  let currentFrame = $state<number | null>(null);

  /** The open file and its settings. A strip scan may be cut into frames
   *  (boxes on it, as the holder's), each with settings of its own that
   *  follow the file's, as a holder frame's follow its strip's. One file is
   *  open at a time: `files` holds it, or nothing. */
  interface FileItem {
    info: DocInfo;
    /** Where it is, as the browse listing gave it: for previous and next. */
    path: string;
    settings: Settings;
    /** The film Converted gives it, kept while it shows Original. */
    convertAs: { film: Settings['conversion']['film']; bw: boolean };
    /** Its state when opened or last exported, to ask before losing
     *  changes (sigOf). */
    baseline: string;
    /** Saves so far, for the thumbnail's address. */
    rev: number;
    /** Include: Export takes it. */
    keep: boolean;
    /** The frames cut from it; none: the file is one picture. */
    frames: FrameBox[];
    partSettings: Record<number, Settings>;
  }
  let files = $state<FileItem[]>([]);
  let currentFile = $state<number | null>(null);
  /** The chosen frame of the shown file, when it has frames. */
  let currentPart = $state<number | null>(null);

  /** Strips lying reversed in the holder (turned 180 degrees, or flipped):
   *  their frames count from the right, on the holder's labels, in the
   *  Scan sheet's names and for Previous and Next. */
  const reversed = $derived(
    Object.fromEntries(Object.entries(stripSettings).map(([n, st]) => [Number(n), st.turns % 4 === 2 !== st.flip])),
  );
  /** The frames in reading order: by strip, then by number along it. */
  const ordered = $derived(
    [...frames].sort((a, b) => a.strip - b.strip || (reversed[a.strip] ? b.x - a.x : a.x - b.x)),
  );
  const frame = $derived(frames.find((f) => f.id === currentFrame) ?? null);
  const file = $derived(files.find((f) => f.info.id === currentFile) ?? null);

  /** A file's frames in order along it: across a wide file, down a tall one. */
  function partsOf(it: FileItem): FrameBox[] {
    const wide = it.info.width >= it.info.height;
    return [...it.frames].sort((a, b) => (wide ? a.x - b.x : a.y - b.y));
  }
  const part = $derived(file?.frames.find((f) => f.id === currentPart) ?? null);
  // Another file, or its frames changed: choose its first frame.
  $effect(() => {
    const it = file;
    void it?.frames.length;
    untrack(() => {
      if (it && !it.frames.some((f) => f.id === currentPart)) currentPart = partsOf(it)[0]?.id ?? null;
    });
  });

  /** The settings of the chosen frame (or file). */
  const shownSettings = $derived(
    source === 'holder'
      ? frame
        ? frameSettings[frame.id]
        : null
      : file
        ? view === 'frame' && part
          ? (file.partSettings[part.id] ?? null)
          : file.settings
        : null,
  );

  /** What a frame's settings follow: its strip's, or the roll's. */
  function parentOf(f: FrameBox): Settings {
    return stripSettings[f.strip] ?? rolls.holder;
  }

  // A drawn box starts with its strip's settings (a new strip, the roll's).
  $effect(() => {
    for (const f of frames) {
      untrack(() => {
        stripSettings[f.strip] ??= structuredClone($state.snapshot(rolls.holder));
        frameSettings[f.id] ??= structuredClone($state.snapshot(stripSettings[f.strip]));
      });
    }
  });

  // A change to a roll reaches its frames (lib/roll.ts, follow). The roll
  // as it was is kept here, outside the page's state.
  let before: Record<Source, Settings> = { holder: defaultSettings(), files: defaultSettings() };
  $effect(() => {
    for (const src of ['holder', 'files'] as const) {
      const now = $state.snapshot(rolls[src]);
      if (JSON.stringify(now) === JSON.stringify(before[src])) continue;
      untrack(() => {
        // The holder's roll reaches its strips, and they their frames (below).
        const all = src === 'holder' ? Object.values(stripSettings) : files.map((f) => f.settings);
        for (const s of all) follow(s, before[src], now);
      });
      before[src] = now;
    }
  });

  // A file's frames start with its settings; a change to the file reaches
  // them, as a strip's reaches its frames.
  $effect(() => {
    for (const it of files) {
      for (const p of it.frames) {
        untrack(() => {
          it.partSettings[p.id] ??= structuredClone($state.snapshot(it.settings));
        });
      }
    }
  });
  let beforeFile: Record<number, Settings> = {};
  $effect(() => {
    for (const it of files) {
      const id = it.info.id;
      const now = $state.snapshot(it.settings);
      const prev = beforeFile[id];
      if (prev && JSON.stringify(prev) !== JSON.stringify(now)) {
        untrack(() => {
          for (const p of it.frames) if (it.partSettings[p.id]) follow(it.partSettings[p.id], prev, now);
        });
      }
      beforeFile[id] = now;
    }
  });

  // A change to a strip reaches its frames, the same way.
  let beforeStrip: Record<number, Settings> = {};
  $effect(() => {
    for (const [key, st] of Object.entries(stripSettings)) {
      const n = Number(key);
      const now = $state.snapshot(st);
      const prev = beforeStrip[n];
      if (prev && JSON.stringify(prev) !== JSON.stringify(now)) {
        untrack(() => {
          for (const f of frames) if (f.strip === n && frameSettings[f.id]) follow(frameSettings[f.id], prev, now);
        });
      }
      beforeStrip[n] = now;
    }
  });

  /** Frames with settings of their own, for the dot on the holder. */
  const marks = $derived(
    Object.fromEntries(
      frames.map((f) => [f.id, frameSettings[f.id] ? own(frameSettings[f.id], parentOf(f)).length > 0 : false]),
    ),
  );

  /** The shown file's frames with settings of their own, for their dots. */
  const partMarks = $derived(
    file
      ? Object.fromEntries(
          file.frames.map((p) => [p.id, file.partSettings[p.id] ? own(file.partSettings[p.id], file.settings).length > 0 : false]),
        )
      : {},
  );

  /** Ratio: resizing a box keeps its shape; remembered in this browser. On
   *  until turned off, since a frame's shape is the camera's. */
  let lock = $state(localStorage.getItem('scanrx.ratio') !== 'free');
  $effect(() => {
    if (lock) localStorage.removeItem('scanrx.ratio');
    else localStorage.setItem('scanrx.ratio', 'free');
  });

  // ---- Views ------------------------------------------------------------------


  /** The view is what Adjust edits: the roll, the strip, the frame. For
   *  open files: all files, one file (as a strip, when cut into frames),
   *  one frame of it. */
  const target = $derived<'roll' | 'strip' | 'frame'>(view === 'holder' ? 'roll' : view === 'strip' ? 'strip' : 'frame');

  /** The picture view (zoomable): a frame, or a file not cut into frames. */
  const pictureView = $derived(view === 'frame' || (source === 'files' && view === 'strip' && !!file && !file.frames.length));
  /** The File view of a file cut into frames: its boxes on it. */
  const onFileBoxes = $derived(source === 'files' && view === 'strip' && !!file && file.frames.length > 0);

  function setView(v: View) {
    if (v === 'frame' && source === 'files' && !part) return;
    // A file has no view of all files: its first view is the file.
    if (v === 'holder' && source === 'files') v = 'strip';
    view = v;
    picking = false;
    cropping = false;
  }

  /** The settings Adjust and the deck's keys change now. */
  function edited(): Settings | null {
    if (target === 'roll') return rolls[source];
    if (target === 'strip') {
      if (source === 'files') return file?.settings ?? null;
      return frame ? (stripSettings[frame.strip] ?? null) : null;
    }
    return shownSettings;
  }

  /** What the edited level follows, for its dots. */
  const parent = $derived(
    target === 'roll'
      ? null
      : target === 'strip'
        ? source === 'holder'
          ? rolls.holder
          : null
        : source === 'holder'
          ? frame
            ? parentOf(frame)
            : null
          : (file?.settings ?? null),
  );
  const ownLeaves = $derived.by(() => {
    const s = edited();
    return s && parent ? own(s, parent) : [];
  });

  // The Strip view: the chosen frame's strip, with a little film around it.
  const strips = $derived([...new Set(frames.map((f) => f.strip))].sort((a, b) => a - b));
  const stripNo = $derived(frame?.strip ?? strips[0] ?? null);
  /** The strip's part of the holder: set when the strip is chosen, and
   *  held while its boxes move, so the view doesn't jump. */
  let stripRect = $state({ x: 0, y: 0, w: 1, h: 1 });
  $effect(() => {
    if (view !== 'strip' || stripNo === null) return;
    const n = stripNo;
    void holder?.serial;
    untrack(() => {
      const fs = frames.filter((f) => f.strip === n);
      if (!fs.length) return;
      const x0 = Math.min(...fs.map((f) => f.x));
      const x1 = Math.max(...fs.map((f) => f.x + f.w));
      const y0 = Math.min(...fs.map((f) => f.y));
      const y1 = Math.max(...fs.map((f) => f.y + f.h));
      const mx = 0.012;
      const my = (y1 - y0) * 0.1;
      const x = Math.max(0, x0 - mx);
      const y = Math.max(0, y0 - my);
      stripRect = { x, y, w: Math.min(1, x1 + mx) - x, h: Math.min(1, y1 + my) - y };
    });
  });

  /** The strip before or after: its first frame is chosen. */
  function stepStrip(by: number) {
    if (stripNo === null) return;
    const next = strips[strips.indexOf(stripNo) + by];
    const first = ordered.find((f) => f.strip === next);
    if (first) currentFrame = first.id;
  }

  // ---- Rolls, for Balance Roll ----------------------------------------------

  /** Same film: a mixed holder's B&W strip is a roll of its own. */
  const sameFilm = (a: Settings, b: Settings) =>
    a.conversion.film === b.conversion.film && a.conversion.bw === b.conversion.bw;

  /** The frames whose statistics set the ends under Balance Roll: the
   *  included frames of the same film (all of them when none is included);
   *  none under Balance Frame. */
  function rollOf(s: Settings): FrameBox[] {
    if (s.conversion.balance !== 'roll') return [];
    const same = frames.filter((g) => frameSettings[g.id] && sameFilm(frameSettings[g.id], s));
    const kept = same.filter((g) => g.keep);
    return $state.snapshot(kept.length ? kept : same);
  }

  /** The same for open files: the included files and frames of the same
   *  film (all of them when none is included). */
  function fileRollOf(s: Settings): api.RollPart[] {
    if (s.conversion.balance !== 'roll') return [];
    const all: { part: api.RollPart; keep: boolean }[] = [];
    for (const it of files) {
      if (!it.frames.length) {
        if (sameFilm(it.settings, s)) all.push({ part: it.info.id, keep: it.keep });
        continue;
      }
      for (const p of it.frames) {
        const ps = it.partSettings[p.id];
        if (ps && sameFilm(ps, s)) all.push({ part: { id: it.info.id, area: api.areaOf(p) }, keep: it.keep && p.keep });
      }
    }
    const kept = all.filter((a) => a.keep);
    return $state.snapshot((kept.length ? kept : all).map((a) => a.part));
  }

  // ---- The scanner and the holder -----------------------------------------

  let scan = $state<ScannerStatus | null>(null);
  let failure = $state<string | null>(null);
  let polling = false;
  /** A preview's boxes landing, just after it finished here. */
  let landing = $state(false);
  /** Whether this page saw the scanner working (so a new holder is news). */
  let sawJob = false;

  /** Ask the scanner how it is; keep asking while a job runs. A new holder
   *  preview is fetched when its serial changes. */
  async function poll() {
    if (polling) return;
    polling = true;
    try {
      for (;;) {
        scan = await api.scanner();
        if (scan.job) sawJob = true;
        if (scan.holder != null && scan.holder !== holder?.serial) {
          await loadHolder();
          if (sawJob) {
            landing = true;
            setTimeout(() => (landing = false), 2000);
          }
        }
        if (!scan.job) {
          await finishScan(scan);
          break;
        }
        await new Promise((r) => setTimeout(r, 400));
      }
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    } finally {
      polling = false;
    }
  }

  let nextId = 1;

  /** A new preview: its frames replace the old ones, and start with the roll. */
  async function loadHolder() {
    const info = await api.holder();
    if (!info) return;
    holder = info;
    frames = info.frames.map((b) => ({ ...b, id: nextId++, keep: true }));
    // Every strip and frame starts as the roll.
    beforeStrip = {};
    const roll = $state.snapshot(rolls.holder);
    stripSettings = Object.fromEntries([...new Set(frames.map((f) => f.strip))].map((n) => [n, structuredClone(roll)]));
    frameSettings = Object.fromEntries(frames.map((f) => [f.id, structuredClone(roll)]));
    currentFrame = frames[0]?.id ?? null;
    source = 'holder';
    view = 'holder';
    // Undo doesn't reach back past a new preview: the old boxes were on
    // another holder.
    forget();
  }

  /** Find the frames on the holder again (another format, or a first try
   *  that missed): new boxes in place of these, each frame starting as its
   *  strip. Undo brings the old ones back. */
  async function findHolderFrames() {
    if (!holder || scan?.job) return;
    failure = null;
    try {
      const found = await api.findHolderFrames(filmFormat);
      const roll = $state.snapshot(rolls.holder);
      const boxes = found.frames.map((b) => ({ ...b, id: nextId++, keep: true }));
      for (const n of new Set(boxes.map((f) => f.strip))) stripSettings[n] ??= structuredClone(roll);
      frameSettings = Object.fromEntries(boxes.map((f) => [f.id, structuredClone($state.snapshot(stripSettings[f.strip]))]));
      frames = boxes;
      currentFrame = frames[0]?.id ?? null;
      notice = frames.length ? `Found ${frames.length} frame${frames.length === 1 ? '' : 's'}` : 'No frames found: draw them by hand';
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  async function startPreview() {
    if (scan?.job) return;
    failure = null;
    source = 'holder';
    view = 'holder';
    cropping = false;
    picking = false;
    try {
      await api.preview();
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
    void poll();
  }

  // ---- Scan ---------------------------------------------------------------------

  let sheet: ScanSheet;
  let naming: NamingDialog;
  /** The last sheet strip of the scan under way, to move naming on after it. */
  let scanning: number | null = null;
  /** What the last scan did, for the status line. */
  let notice = $state<string | null>(null);

  function openSheet() {
    if (!holder || scan?.job) return;
    void sheet.show(
      frames.map((f) => ({ ...f, settings: frameSettings[f.id], roll: rollOf(frameSettings[f.id]) })),
      reversed,
    );
  }

  function scanStarted(lastStrip: number) {
    scanning = lastStrip;
    notice = null;
    failure = null;
    cropping = false;
    picking = false;
    void poll();
  }

  /** A scan ended: say what it wrote, and move naming to the next batch
   *  when it finished whole. */
  async function finishScan(st: ScannerStatus) {
    if (scanning === null) return;
    const last = scanning;
    scanning = null;
    const n = st.files.length;
    notice = st.error ? null : `Wrote ${n} file${n === 1 ? '' : 's'}`;
    if (st.error) return;
    try {
      const s = await api.scanSettings();
      const next = advance(s.prefix, last, parseRange(s.strips) ?? [1, 7]);
      await api.saveScanSettings({ ...s, prefix: next.prefix, next_strip: next.next });
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  /** The scanner's settings (settings.toml): the Scan tab shows the DPI. */
  let scanCfg = $state<ScanSettings | null>(null);

  /** The film settings.toml remembers, as the holder's roll takes it. */
  function setRollFilm(film: ScanSettings['film']) {
    rolls.holder.conversion.film = film === 'slide' ? 'positive' : 'negative';
    rolls.holder.conversion.bw = film === 'bw';
  }

  // The roll's Film in Adjust is the one film control: the scanner reads
  // every film the same way, so film only changes the conversion. It is
  // remembered in settings.toml for the next start.
  const rollFilm = $derived<ScanSettings['film']>(
    rolls.holder.conversion.film === 'positive' ? 'slide' : rolls.holder.conversion.bw ? 'bw' : 'color',
  );
  $effect(() => {
    const film = rollFilm;
    const cfg = untrack(() => scanCfg);
    if (!cfg || cfg.film === film) return;
    scanCfg = { ...cfg, film };
    api.saveScanSettings({ ...cfg, film }).then(
      (s) => (scanCfg = s),
      () => {},
    );
  });

  /** The film's format (Adjust, on the holder's roll): the next preview's
   *  frame finding and Ratio's shape; remembered in settings.toml. */
  let filmFormat = $state<FilmFormat>('35mm');
  $effect(() => {
    const f = filmFormat;
    const cfg = untrack(() => scanCfg);
    if (!cfg || cfg.film_format === f) return;
    scanCfg = { ...cfg, film_format: f };
    api.saveScanSettings({ ...cfg, film_format: f }).then(
      (s) => (scanCfg = s),
      () => {},
    );
  });
  const formatLabel = $derived(filmFormat === '35mm' ? '35 mm' : filmFormat);

  /** The scanner profile (model, resolutions), once fetched. */
  let profile = $state<Profile | null>(null);

  onMount(() => {
    api.profile().then(
      (p) => (profile = p),
      () => {},
    );
    api.scanSettings().then(
      (s) => {
        setRollFilm(s.film);
        filmFormat = s.film_format;
        scanCfg = s;
      },
      () => {},
    );
    void poll();
  });

  // ---- Undo -------------------------------------------------------------------
  //
  // Every change to the boxes and the settings is a step back. The state is
  // kept as JSON after each change settles (a slider's drag is one step),
  // and a step back puts the last one back. A new preview starts afresh.

  /** What undo puts back. */
  function snapshot() {
    return {
      frames: $state.snapshot(frames),
      frameSettings: $state.snapshot(frameSettings),
      stripSettings: $state.snapshot(stripSettings),
      rolls: $state.snapshot(rolls),
      files: Object.fromEntries(
        files.map((f) => [
          f.info.id,
          {
            settings: $state.snapshot(f.settings),
            keep: f.keep,
            frames: $state.snapshot(f.frames),
            partSettings: $state.snapshot(f.partSettings),
          },
        ]),
      ),
    };
  }
  type Snapshot = ReturnType<typeof snapshot>;

  let past = $state<string[]>([]);
  let future = $state<string[]>([]);
  /** The state as it last settled, and what it held (the open files and
   *  the holder): a change of those starts a new history, not a step. */
  let settled = '';
  let settledOf = '';
  let settling: ReturnType<typeof setTimeout> | undefined;
  /** The most steps kept. */
  const DEPTH = 100;

  $effect(() => {
    const now = JSON.stringify(snapshot());
    const of = `${holder?.serial ?? 0}:${files.map((f) => f.info.id).join(',')}`;
    untrack(() => {
      if (now === settled) return;
      // Nothing to undo before there is anything to work on, or when the
      // holder or the open files changed.
      if (!settled || of !== settledOf || (!holder && !files.length)) {
        settled = now;
        settledOf = of;
        return;
      }
      clearTimeout(settling);
      settling = setTimeout(() => {
        past = [...past.slice(1 - DEPTH), settled];
        future = [];
        settled = now;
      }, 350);
    });
  });

  /** Make a change still settling a step of its own, now. */
  function flush() {
    if (settling === undefined) return;
    clearTimeout(settling);
    settling = undefined;
    const now = JSON.stringify(snapshot());
    if (now !== settled) {
      past = [...past.slice(1 - DEPTH), settled];
      future = [];
      settled = now;
    }
  }

  function forget() {
    clearTimeout(settling);
    settling = undefined;
    past = [];
    future = [];
    settled = '';
  }

  /** Put a kept state back, and choose a box it brings back. */
  function restore(json: string) {
    const s = JSON.parse(json) as Snapshot;
    const had = new Set(frames.map((f) => f.id));
    frames = s.frames;
    frameSettings = s.frameSettings;
    stripSettings = s.stripSettings;
    rolls = s.rolls;
    for (const f of files) {
      const k = s.files[f.info.id];
      if (!k) continue;
      f.settings = k.settings;
      f.keep = k.keep;
      f.frames = k.frames;
      f.partSettings = k.partSettings;
      beforeFile[f.info.id] = structuredClone(k.settings);
    }
    // The follow effects see no change: what they compare with is put back
    // too, so nothing spreads from the old values.
    before = structuredClone(s.rolls);
    beforeStrip = structuredClone(s.stripSettings);
    settled = json;
    const back = frames.find((f) => !had.has(f.id));
    if (back) currentFrame = back.id;
    else if (!frames.some((f) => f.id === currentFrame)) currentFrame = ordered[0]?.id ?? null;
  }

  function undo() {
    flush();
    const prev = past.at(-1);
    if (prev === undefined) return;
    future = [...future, settled];
    past = past.slice(0, -1);
    restore(prev);
    toast = null;
  }

  function redo() {
    flush();
    const next = future.at(-1);
    if (next === undefined) return;
    past = [...past, settled];
    future = future.slice(0, -1);
    restore(next);
  }

  /** A short notice at the stage's foot, with Undo (a box removed). */
  let toast = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string) {
    // A box removed takes its render's failure with it.
    if (failure !== null && failure === renderFailure) failure = null;
    toast = text;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 6000);
  }

  // ---- The phone's bottom sheet ----------------------------------------------
  //
  // glitchRx's (App.svelte there): on an upright phone the panel is a sheet
  // under the stage. Its grabber follows the finger, the stage growing or
  // shrinking with it; on release it eases to the nearest of three places:
  // pulled up, resting, or down to just its grabber. A tap pulls it up or
  // lets it back down; from down, it brings it back.
  //
  // Places are the stage's share of the stage and sheet together, in fr out
  // of 100, which is how the rows are written in the styles.

  type Place = 'expanded' | 'normal' | 'down';
  const SHARE: Record<Place, number> = { expanded: 30, normal: 56, down: 100 };
  const ORDER: Place[] = ['expanded', 'normal', 'down'];
  const SWIPE = 36;
  const TAP = 6;
  let place = $state<Place>('normal');
  let grab: { y: number; from: Place; share: number; span: number } | null = null;
  /** The stage's share while a finger drags the sheet. */
  let dragShare = $state<number | null>(null);

  function grabDown(e: PointerEvent) {
    const handle = e.currentTarget as HTMLElement;
    const stageBox = document.querySelector('.bench > .stage')?.getBoundingClientRect();
    const sheetBox = handle.closest('.panel')?.getBoundingClientRect();
    if (!stageBox || !sheetBox) return;
    const span = stageBox.height + sheetBox.height;
    grab = { y: e.clientY, from: place, share: (stageBox.height / span) * 100, span };
    handle.setPointerCapture(e.pointerId);
  }

  function grabMove(e: PointerEvent) {
    if (!grab) return;
    const dy = e.clientY - grab.y;
    if (dragShare === null && Math.abs(dy) < TAP) return;
    dragShare = Math.min(100, Math.max(12, grab.share + (dy / grab.span) * 100));
  }

  function grabUp(e: PointerEvent) {
    if (!grab) return;
    const dy = e.clientY - grab.y;
    const from = grab.from;
    const at = dragShare;
    grab = null;
    dragShare = null;
    if (at === null) return tapHandle(from);
    // The nearest place; a real swipe that would land back where it
    // started goes one place on, in its direction.
    let to = ORDER.reduce((a, b) => (Math.abs(SHARE[b] - at) < Math.abs(SHARE[a] - at) ? b : a));
    if (to === from && Math.abs(dy) > SWIPE) {
      const i = ORDER.indexOf(from) + Math.sign(dy);
      to = ORDER[Math.min(ORDER.length - 1, Math.max(0, i))];
    }
    place = to;
  }

  /** A tap on the grabber: up from resting, back to resting otherwise. */
  function tapHandle(from: Place) {
    place = from === 'normal' ? 'expanded' : 'normal';
  }

  /** The rows while dragging; otherwise the place's class decides. */
  const dragRows = $derived(
    dragShare === null ? undefined : `auto minmax(0, ${dragShare}fr) minmax(var(--peek), ${100 - dragShare}fr)`,
  );

  // ---- Open files -----------------------------------------------------------

  let opening = $state(0);
  let openDialog: OpenDialog;
  let ask!: AskDialog;

  /** What a file's state is, to tell whether it changed since it was opened
   *  or last exported. */
  function sigOf(it: FileItem): string {
    return JSON.stringify([
      $state.snapshot(it.settings),
      it.keep,
      $state.snapshot(it.frames),
      $state.snapshot(it.partSettings),
    ]);
  }
  /** The open file has changes not exported (or saved). */
  const changed = $derived(!!file && sigOf(file) !== file.baseline);

  /** Before the open file is closed: true to go on. Asks only when it has
   *  changes not exported. */
  async function mayClose(): Promise<boolean> {
    if (!file || !changed) return true;
    return ask.show(
      'Close this file?',
      `${file.info.name} has changes that aren't exported. Opening another file closes it.`,
      'Close it',
    );
  }

  /** The film Converted gives a file at first: the roll's, as settings.toml
   *  remembers it (Color unless chosen). */
  function firstFilm(): FileItem['convertAs'] {
    const f = scanCfg?.film ?? 'color';
    return { film: f === 'slide' ? 'positive' : 'negative', bw: f === 'bw' };
  }

  /** Open one file in place of the one open (SPEC 5, Open). It starts as it
   *  is (Original), never converted on its own; a project starts as it was
   *  saved. From previous or next, `carry` is the file before's settings:
   *  the next strip of a roll starts as the last one was left. */
  async function openPath(path: string, carry: FileItem | null = null) {
    if (!(await mayClose())) return;
    failure = null;
    notice = null;
    opening += 1;
    try {
      const info = await api.open(path);
      const settings = carry ? structuredClone($state.snapshot(carry.settings)) : structuredClone($state.snapshot(rolls.files));
      let convertAs = carry ? { ...carry.convertAs } : firstFilm();
      if (!carry) settings.conversion.film = 'as-is';
      // How it stores light, when the file says.
      if (info.source !== null) settings.conversion.source_gamma = info.source;
      // A project starts as it was saved: converted, its negative turned.
      if (info.project) {
        settings.conversion = structuredClone(info.project.conversion);
        settings.turns = 0;
        settings.flip = false;
        if (settings.conversion.film !== 'as-is') convertAs = { film: settings.conversion.film, bw: settings.conversion.bw };
      }
      // The file before closes: one open at a time.
      for (const old of files) void api.close(old.info.id);
      const it: FileItem = { info, path, settings, convertAs, baseline: '', rev: 0, keep: true, frames: [], partSettings: {} };
      // Cut into frames on opening (a project is one picture). None found,
      // it stays whole; a failure here is no failure of the opening.
      let found = 0;
      if (!info.project) {
        try {
          const boxes = await framesAlong(it);
          cutInto(it, boxes);
          found = boxes.length;
        } catch {
          /* Find frames, by hand, says why. */
        }
      }
      it.baseline = sigOf(it);
      files = [it];
      currentFile = info.id;
      currentPart = partsOf(it)[0]?.id ?? null;
      if (found) notice = `Found ${found} frame${found === 1 ? '' : 's'}`;
      split = false;
      setSource('files');
      view = 'strip';
      void findSiblings(path);
    } catch (e) {
      failure = `${path.split('/').pop()}: ${e instanceof Error ? e.message : e}`;
    } finally {
      opening -= 1;
    }
  }

  // ---- Previous and next file in the folder -------------------------------

  /** The open file's folder's files, for previous and next. */
  let siblings = $state<Entry[]>([]);

  async function findSiblings(path: string) {
    const folder = path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '';
    try {
      siblings = (await api.browse(folder)).files;
    } catch {
      siblings = [];
    }
  }
  const siblingAt = $derived(file ? siblings.findIndex((f) => f.path === file.path) : -1);
  const prevFile = $derived(siblingAt > 0 ? siblings[siblingAt - 1] : null);
  const nextFile = $derived(siblingAt >= 0 && siblingAt < siblings.length - 1 ? siblings[siblingAt + 1] : null);

  /** The file before or after in its folder, starting as this one is. */
  function stepFile(e: Entry | null) {
    if (e && file) void openPath(e.path, file);
  }

  // ---- Export ---------------------------------------------------------------

  let exportSheet: ExportSheet;
  /** An export under way (the sheet runs it). */
  let exporting = $state(false);

  /** A file's name without its extension: what its pictures are called. */
  const stem = (name: string) => name.replace(/\.[^.]+$/, '');

  /** Export the included files: each whole one under its own name, the
   *  included frames of one cut into frames as NAME-1, NAME-2 (numbered
   *  along the strip, skipped ones keeping their numbers). */
  function openExport() {
    if (exporting) return;
    flush();
    const list: ExportFile[] = [];
    for (const it of files) {
      if (!it.keep) continue;
      const base = stem(it.info.name);
      const items = it.frames.length
        ? partsOf(it)
            .map((p, i) => ({ p, i }))
            .filter(({ p }) => p.keep && it.partSettings[p.id])
            .map(({ p, i }) => ({
              name: `${base}-${i + 1}`,
              area: api.areaOf(p),
              settings: $state.snapshot(it.partSettings[p.id]),
              roll: fileRollOf(it.partSettings[p.id]),
            }))
        : [{ name: base, area: null, settings: $state.snapshot(it.settings), roll: fileRollOf(it.settings) }];
      if (items.length) list.push({ id: it.info.id, file: it.info.name, items });
    }
    if (list.length) void exportSheet.show(list);
  }

  /** How the sheet's export goes: running, files written, its error. */
  function exported(running: boolean, written: number, error: string | null) {
    exporting = running;
    const n = `${written} file${written === 1 ? '' : 's'}`;
    failure = error;
    notice = running ? `Exporting... ${n} written` : error ? null : `Wrote ${n}`;
    // Exported: nothing to lose by closing it now.
    if (!running && !error && file) file.baseline = sigOf(file);
  }

  // ---- Saving a project -----------------------------------------------------

  let saveDialog: SaveDialog;

  /** Ask, then save the shown project over itself (Ctrl+S). */
  function askSave() {
    if (source === 'files' && file?.info.project && !file.frames.length) saveDialog.show(file.info.name);
  }

  /** Save the shown project: the server makes it again at full size and
   *  reads it back. Its negative now carries the turn, so the file starts
   *  again from no turn and the conversion it was saved with. */
  async function saveFile() {
    const it = file;
    if (!it) return;
    const info = await api.save(it.info.id, $state.snapshot(it.settings), fileRollOf(it.settings));
    it.info = info;
    if (info.project) it.settings.conversion = structuredClone(info.project.conversion);
    it.settings.turns = 0;
    it.settings.flip = false;
    it.rev += 1;
    it.baseline = sigOf(it);
    notice = `Saved ${info.name}`;
    // Undo can't reach back past a save: the file changed under it.
    forget();
  }

  /** Each place's view, kept while the other is shown. */
  const views: Record<Source, View> = { holder: 'holder', files: 'strip' };

  /** Go to the scanner's page or the file's, each in the view it was left in. */
  function setSource(s: Source) {
    if (s === source) return;
    views[source] = view;
    source = s;
    view = views[s];
    if (s === 'files' && view === 'frame' && !part) view = 'strip';
    picking = false;
    split = false;
  }

  // ---- Frames cut from open files -------------------------------------------

  /** Find the frames along the shown file (a strip scan): boxes on it, as
   *  on the holder, each starting with the file's settings. None found: one
   *  box to move and resize, or draw more. */
  /** The frames along a file. A negative's gaps are clear film, a
   *  positive's dark. In Original the film isn't set: the film it converts
   *  as says, and if nothing is found that way, the other is tried (a scan
   *  converted elsewhere). */
  async function framesAlong(it: FileItem) {
    const film = it.settings.conversion.film === 'as-is' ? it.convertAs.film : it.settings.conversion.film;
    const positive = film !== 'negative';
    const found = await api.findFrames(it.info.id, filmFormat, positive);
    if (found.length || it.settings.conversion.film !== 'as-is') return found;
    return api.findFrames(it.info.id, filmFormat, !positive);
  }

  /** Cut the file into these frames, each starting as the file. */
  function cutInto(it: FileItem, boxes: { x: number; y: number; w: number; h: number }[]) {
    it.frames = boxes.map((b) => ({ ...api.areaOf(b), strip: 1, id: nextId++, keep: true }));
    it.partSettings = Object.fromEntries(it.frames.map((p) => [p.id, structuredClone($state.snapshot(it.settings))]));
  }

  /** Find frames, by hand: none found, one box is left to fit. */
  async function findFileFrames() {
    const it = file;
    if (!it) return;
    failure = null;
    try {
      const found = await framesAlong(it);
      cutInto(it, found.length ? found : [{ x: 0.05, y: 0.05, w: 0.9, h: 0.9 }]);
      currentPart = partsOf(it)[0]?.id ?? null;
      notice = found.length ? `Found ${found.length} frame${found.length === 1 ? '' : 's'}` : 'No frames found: one box to fit by hand';
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  /** Remove the chosen frame of the shown file; the last gone, it is one
   *  picture again. */
  function deletePart() {
    const it = file;
    const p = part;
    if (!it || !p) return;
    const list = partsOf(it);
    const i = list.findIndex((f) => f.id === p.id);
    it.frames = it.frames.filter((f) => f.id !== p.id);
    delete it.partSettings[p.id];
    const rest = partsOf(it);
    currentPart = rest[Math.min(i, rest.length - 1)]?.id ?? null;
    if (!rest.length && view === 'frame') view = 'strip';
    say(`Frame ${i + 1} removed`);
  }

  /** The film base from a point of the shown file (shares of it). */
  async function pickOnFile(x: number, y: number) {
    picking = false;
    const s = edited();
    if (!s || !file) return;
    s.conversion.base = await api.sampleBase(file.info.id, x, y, s.conversion.source_gamma);
  }

  // ---- Frame keys -------------------------------------------------------------

  /** Picking the film base: the next click on the frame or the holder. */
  let picking = $state(false);
  /** The Crop view: the frame's box, zoomed in on the holder. */
  let cropping = $state(false);
  let zoomFrame = $state<ZoomFrame>();
  /** The Crop view's part of the holder, fixed while it is open so the
   *  view holds still as the box's edges move. */
  let cropView = $state({ x: 0, y: 0, w: 1, h: 1 });

  // ---- Original | Converted | Both, over the picture (SPEC 8) -------------
  //
  // A file opens as it is (its film "as-is", which Export copies exactly)
  // and the person converts it: Converted gives it the film it converts as
  // (FileItem.convertAs). The holder's frames are always converted: their
  // Original is a view of the scan, not a setting. Both shows Original and
  // Converted side by side, where there is one picture to show.

  /** The holder's frames shown as scanned. */
  let showNegative = $state(false);
  /** Both: Original and Converted side by side. */
  let split = $state(false);

  /** The shown file, or frame of it, is its Original. */
  const fileOriginal = $derived(source === 'files' && shownSettings?.conversion.film === 'as-is');
  /** Both needs one picture: the Frame view, or a file not cut into frames. */
  const bothOk = $derived(pictureView && !cropping);
  /** What the control over the picture shows. */
  const mode = $derived<'original' | 'converted' | 'both'>(
    (source === 'holder' ? showNegative : fileOriginal) ? 'original' : split && bothOk ? 'both' : 'converted',
  );
  /** Original shown through the eye's gamma (a "negative" render): the
   *  holder's scans and a linear file, or they show nearly black. A file
   *  that is gamma-encoded already shows its own pixels (an as-is render). */
  const negativeView = $derived(
    source === 'holder' ? showNegative : fileOriginal && shownSettings?.conversion.source_gamma === 1,
  );

  function setMode(m: 'original' | 'converted' | 'both') {
    split = m === 'both';
    if (source === 'holder') {
      showNegative = m === 'original';
      return;
    }
    const it = file;
    if (!it) return;
    // The file and every frame cut from it: converting is the file's.
    const all = [it.settings, ...Object.values(it.partSettings)];
    if (m === 'original') {
      const c = it.settings.conversion;
      if (c.film !== 'as-is') it.convertAs = { film: c.film, bw: c.bw };
      for (const st of all) st.conversion.film = 'as-is';
    } else {
      for (const st of all) {
        if (st.conversion.film !== 'as-is') continue;
        st.conversion.film = it.convertAs.film;
        st.conversion.bw = it.convertAs.bw;
      }
    }
  }


  function startCrop() {
    if (!frame) return;
    // A quarter of the frame's size around it.
    const m = 0.25;
    const x = Math.max(0, frame.x - frame.w * m);
    const y = Math.max(0, frame.y - frame.h * m);
    cropView = {
      x,
      y,
      w: Math.min(1 - x, frame.w * (1 + 2 * m)),
      h: Math.min(1 - y, frame.h * (1 + 2 * m)),
    };
    picking = false;
    view = 'frame';
    cropping = true;
  }

  // Another frame, or another source, ends the crop.
  $effect(() => {
    void currentFrame;
    void source;
    untrack(() => (cropping = false));
  });

  /** A quarter turn right (R) or left (Shift+R), for the level the view edits. */
  function rotate(by: 1 | -1) {
    const s = edited();
    if (s) s.turns = (s.turns + 4 + by) % 4;
  }

  /** The Strip view's Turn: end over end, for a strip loaded upside down. */
  function turnStrip() {
    const s = frame ? stripSettings[frame.strip] : null;
    if (s) s.turns = (s.turns + 2) % 4;
  }

  /** The Strip view's Flip: left to right, for a strip loaded emulsion up. */
  function flipStrip() {
    const s = frame ? stripSettings[frame.strip] : null;
    if (s) s.flip = !s.flip;
  }

  /** What Include acts on: the chosen frame on the holder; for open
   *  files, the chosen frame of a file cut into frames, else the file. */
  const includeTarget = $derived<{ keep: boolean } | null>(
    source === 'holder' ? frame : view !== 'holder' && file?.frames.length ? part : file,
  );

  function setKeep(keep: boolean) {
    if (includeTarget) includeTarget.keep = keep;
  }

  /** Include (or skip) every frame on the holder; every open file, or every
   *  frame of the shown file. */
  function includeAll(keep: boolean) {
    const all = source === 'holder' ? frames : view !== 'holder' && file?.frames.length ? file.frames : files;
    for (const f of all) f.keep = keep;
  }
  /** How many includeAll would reach, and how many are included. */
  const includeCount = $derived.by(() => {
    const all: { keep: boolean }[] =
      source === 'holder' ? frames : view !== 'holder' && file?.frames.length ? file.frames : files;
    return { all: all.length, kept: all.filter((f) => f.keep).length };
  });

  function deleteFrame() {
    if (!frame) return;
    const name = label(frame, frames, reversed);
    const i = ordered.findIndex((f) => f.id === frame.id);
    const id = frame.id;
    frames = frames.filter((f) => f.id !== id);
    delete frameSettings[id];
    const rest = ordered.filter((f) => f.id !== id);
    currentFrame = rest[Math.min(i, rest.length - 1)]?.id ?? null;
    cropping = false;
    say(`Box ${name} removed`);
  }

  /** The film base from a point of the holder (shares of it). */
  async function pickOnHolder(x: number, y: number) {
    picking = false;
    const s = edited();
    if (!s) return;
    s.conversion.base = await api.holderBase(x, y);
  }

  /** The film base from a tap on the Frame view's picture, at a point of
   *  it (0 to 1, as shown: turned and flipped). */
  async function pickOnFrame(x: number, y: number) {
    if (!picking || !shownSettings) return;
    const [u, v] = unturn(x, y, shownSettings.turns, shownSettings.flip);
    if (source === 'holder' && frame) {
      await pickOnHolder(frame.x + u * frame.w, frame.y + v * frame.h);
    } else if (file) {
      picking = false;
      const s = edited();
      // A frame of the file: its point on the whole file.
      const p = view === 'frame' ? part : null;
      const [x, y] = p ? [p.x + u * p.w, p.y + v * p.h] : [u, v];
      if (s) s.conversion.base = await api.sampleBase(file.info.id, x, y, s.conversion.source_gamma);
    }
  }

  // ---- Rendering --------------------------------------------------------------

  let frameUrl = $state<string | null>(null);
  /** The shown render itself, for its histogram. */
  let frameBlob = $state.raw<Blob | null>(null);
  let negativeUrl = $state<string | null>(null);
  let rendering = $state(false);
  /** What the shown frame's conversion used: its base and channel ends. */
  let used = $state<Used | null>(null);

  /** One job in flight at a time per queue; a change while it runs is
   *  done when it returns, so a moving slider or box never queues a
   *  backlog. */
  /** The last render's failure, so a render that works can clear it. */
  let renderFailure: string | null = null;

  function queue(busy: (b: boolean) => void) {
    let inFlight = false;
    let pending: (() => Promise<void>) | null = null;
    async function drain() {
      while (pending) {
        const job = pending;
        pending = null;
        inFlight = true;
        busy(true);
        try {
          await job();
          // A render that works clears the last one's failure ("That frame
          // is too small to show" goes once the box is redrawn).
          if (failure !== null && failure === renderFailure) failure = null;
        } catch (e) {
          failure = renderFailure = e instanceof Error ? e.message : String(e);
        }
        inFlight = false;
      }
      busy(false);
    }
    return (job: () => Promise<void>) => {
      pending = job;
      if (!inFlight) void drain();
    };
  }
  const schedule = queue((b) => (rendering = b));
  const scheduleContact = queue(() => {});

  /** What the latest render was for, so a late one for another frame is dropped. */
  let shownKey: string | null = null;

  function swap(url: string | null, blob: Blob): string {
    if (url) URL.revokeObjectURL(url);
    return URL.createObjectURL(blob);
  }

  // Render the chosen frame (or file) whenever it or its settings change:
  // shown in the Frame view, and its histogram and ends in Adjust.
  $effect(() => {
    const negative = negativeView;
    if (source === 'holder' && frame && shownSettings) {
      const box = $state.snapshot(frame);
      const s = $state.snapshot(shownSettings);
      const roll = rollOf(shownSettings);
      const key = `f${box.id}`;
      shownKey = key;
      schedule(async () => {
        const r = await api.renderFrame(box, s, negative, roll);
        if (shownKey !== key) return;
        frameUrl = swap(frameUrl, r.blob);
        frameBlob = r.blob;
        if (r.used) used = r.used;
      });
    } else if (source === 'files' && file && shownSettings) {
      const id = file.info.id;
      // A frame of the file, in the Frame view; else the whole file. With
      // its boxes on it, the file shows unturned, as the holder does.
      const p = view === 'frame' ? part : null;
      const area = p ? api.areaOf(p) : null;
      const s = $state.snapshot(shownSettings);
      if (onFileBoxes) {
        s.turns = 0;
        s.flip = false;
      }
      const roll = fileRollOf(shownSettings);
      const key = `d${id}:${p ? p.id : onFileBoxes ? 'boxes' : ''}`;
      shownKey = key;
      schedule(async () => {
        const r = await api.render(id, s, negative, roll, area);
        if (shownKey !== key) return;
        frameUrl = swap(frameUrl, r.blob);
        frameBlob = r.blob;
        if (r.used) used = r.used;
      });
    } else {
      shownKey = null;
      frameUrl = null;
      frameBlob = null;
      used = null;
    }
  });

  // The negative, for the side-by-side view: rendered when it is on and
  // the negative isn't the current one. It depends only on the box, the
  // turn and how the file stores light.
  const scheduleNegative = queue(() => {});
  let negativeFor = '';
  const negativeSig = $derived(
    source === 'holder' && frame && shownSettings
      ? JSON.stringify(['f', frame.id, frame.x, frame.y, frame.w, frame.h, shownSettings.turns, shownSettings.flip])
      : source === 'files' && file && shownSettings
        ? JSON.stringify([
            'd',
            file.info.id,
            view === 'frame' && part ? api.areaOf(part) : null,
            shownSettings.turns,
            shownSettings.flip,
            shownSettings.conversion.source_gamma,
          ])
        : null,
  );
  $effect(() => {
    const sig = negativeSig;
    if (!sig || mode !== 'both' || sig === negativeFor) return;
    const box = frame && source === 'holder' ? $state.snapshot(frame) : null;
    const s = $state.snapshot(shownSettings!);
    const id = file?.info.id;
    const area = source === 'files' && view === 'frame' && part ? api.areaOf(part) : null;
    // A gamma-encoded file's Original is its own pixels; a linear one's,
    // as the eye would see it.
    const own = !box && s.conversion.source_gamma !== 1;
    if (own) s.conversion.film = 'as-is';
    scheduleNegative(async () => {
      const r = box ? await api.renderFrame(box, s, true, []) : await api.render(id!, s, !own, [], area);
      if (negativeSig !== sig) return;
      negativeUrl = swap(negativeUrl, r.blob);
      negativeFor = sig;
    });
  });
  /** The negative, when it is the shown frame's. */
  const currentNegative = $derived(negativeUrl && negativeFor === negativeSig ? negativeUrl : null);

  // The default look, while the picture is held: the same film, base, turn
  // and Balance, with the look's settings (Density, Contrast, C/M/Y, the
  // ends, the B&W mix) at their defaults. So a hold shows what the edits did.
  let holding = $state(false);
  let defaultUrl = $state<string | null>(null);
  const scheduleDefault = queue(() => {});
  let defaultFor = '';
  /** Settings with the look at its defaults. */
  function defaultLook(s: Settings): Settings {
    const d = defaultSettings().conversion;
    return {
      ...s,
      conversion: { ...s.conversion, density: d.density, contrast: d.contrast, cmy: [...d.cmy], ends: null, mix: [...d.mix] },
    };
  }
  const defaultSig = $derived(
    source === 'holder' && frame && shownSettings
      ? JSON.stringify(['f', $state.snapshot(frame), defaultLook($state.snapshot(shownSettings)), rollOf(shownSettings)])
      : source === 'files' && file && shownSettings
        ? JSON.stringify([
            'd',
            file.info.id,
            view === 'frame' && part ? api.areaOf(part) : null,
            defaultLook($state.snapshot(shownSettings)),
            fileRollOf(shownSettings),
          ])
        : null,
  );
  $effect(() => {
    const sig = defaultSig;
    if (!sig || !holding || sig === defaultFor) return;
    untrack(() => {
      const box = frame && source === 'holder' ? $state.snapshot(frame) : null;
      const s = defaultLook($state.snapshot(shownSettings!));
      const roll = box ? rollOf(shownSettings!) : [];
      const fileRoll = file && shownSettings ? fileRollOf(shownSettings) : [];
      const id = file?.info.id;
      const area = source === 'files' && view === 'frame' && part ? api.areaOf(part) : null;
      scheduleDefault(async () => {
        const r = box ? await api.renderFrame(box, s, false, roll) : await api.render(id!, s, false, fileRoll, area);
        if (defaultSig !== sig) return;
        defaultUrl = swap(defaultUrl, r.blob);
        defaultFor = sig;
      });
    });
  });
  /** The default look, when it is the shown frame's. */
  const currentDefault = $derived(defaultUrl && defaultFor === defaultSig ? defaultUrl : null);

  // The Holder and Strip views show every frame as its positive, in place
  // (the contact render), whenever the boxes or their settings change.
  let contactUrl = $state<string | null>(null);
  let contactSerial = 0;
  $effect(() => {
    if (source !== 'holder' || !holder || view === 'frame' || showNegative || scan?.job) return;
    const serial = holder.serial;
    const list = frames
      .filter((f) => frameSettings[f.id])
      .map((f) => ({ box: $state.snapshot(f), settings: $state.snapshot(frameSettings[f.id]), roll: rollOf(frameSettings[f.id]) }));
    scheduleContact(async () => {
      const blob = await api.contact(list);
      if (holder?.serial !== serial) return;
      contactUrl = swap(contactUrl, blob);
      contactSerial = serial;
    });
  });
  /** The holder's picture for the Holder and Strip views. */
  const holderSrc = $derived(
    holder
      ? !showNegative && contactUrl && contactSerial === holder.serial
        ? contactUrl
        : api.holderImageUrl(holder.serial)
      : '',
  );

  // The shown frame's histogram, from its render.
  let hist = $state<Histogram | null>(null);
  $effect(() => {
    const blob = frameBlob;
    if (!blob || mode === 'original') {
      hist = null;
      return;
    }
    analyse(blob).then(
      (h) => {
        if (frameBlob === blob) hist = h;
      },
      () => {},
    );
  });

  // Where the frame clips, over the picture in the Frame view, while the
  // histogram's corners say so.
  let showClipped = $state(false);
  let clipUrl = $state<string | null>(null);
  $effect(() => {
    const blob = frameBlob;
    const on = showClipped && pictureView && mode === 'converted' && !cropping;
    untrack(() => {
      if (!on || !blob) {
        if (clipUrl) URL.revokeObjectURL(clipUrl);
        clipUrl = null;
        return;
      }
      clipMask(blob).then(
        (mask) => {
          if (frameBlob !== blob || !showClipped) return URL.revokeObjectURL(mask);
          if (clipUrl) URL.revokeObjectURL(clipUrl);
          clipUrl = mask;
        },
        () => {},
      );
    });
  });

  // ---- Keys -------------------------------------------------------------------

  function step(by: number) {
    if (source === 'holder') {
      const i = ordered.findIndex((f) => f.id === currentFrame);
      const next = ordered[i + by];
      if (next) currentFrame = next.id;
    } else if (view === 'frame' && file) {
      // The frames of the shown file.
      const list = partsOf(file);
      const next = list[list.findIndex((f) => f.id === currentPart) + by];
      if (next) currentPart = next.id;
    } else {
      // The File view: the file before or after in its folder.
      stepFile(by < 0 ? prevFile : nextFile);
    }
  }

  /** Whether there is a frame before and after the one shown, for the
   *  arrows on its edges (a file's own neighbours are in the caption box). */
  const neighbours = $derived.by(() => {
    if (source === 'files' && view !== 'frame') return { prev: false, next: false };
    const list = source === 'holder' ? ordered.map((f) => f.id) : file ? partsOf(file).map((f) => f.id) : [];
    const i = list.indexOf((source === 'holder' ? currentFrame : currentPart) ?? -1);
    return { prev: i > 0, next: i >= 0 && i < list.length - 1 };
  });

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    // Text fields and dialogs keep their own keys, undo included.
    if (t.closest('input:not([type=range]), dialog, textarea')) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && (e.key === 'z' || e.key === 'Z')) {
      if (e.shiftKey) redo();
      else undo();
      e.preventDefault();
      return;
    }
    if (mod && !e.altKey && e.key === 's') {
      askSave();
      e.preventDefault();
      return;
    }
    if (mod && !e.altKey && e.key === 'y') {
      redo();
      e.preventDefault();
      return;
    }
    if (mod || e.altKey || t.closest('input')) return;
    const onHolder = source === 'holder' && frame;
    // A frame of an open file, chosen on it or shown.
    const onPart = source === 'files' && view !== 'holder' && !!part;
    if (e.key === 'ArrowRight') step(1);
    else if (e.key === 'ArrowLeft') step(-1);
    else if (e.key === '1') setView('holder');
    else if (e.key === '2') setView('strip');
    else if (e.key === '3') setView('frame');
    else if (e.key === 'o') openDialog.show();
    else if (e.key === 'p' && source === 'holder') void startPreview();
    else if (e.key === 'n') setMode(mode === 'original' ? 'converted' : 'original');
    else if (e.key === 'b') picking = !picking;
    else if (e.key === 'z' && view === 'frame') zoomFrame?.toggleZoom();
    else if (e.key === 'r') rotate(1);
    else if (e.key === 'R') rotate(-1);
    else if (e.key === 'k' && includeTarget) setKeep(true);
    else if (e.key === 'K' && (holder || files.length)) includeAll(true);
    else if (e.key === 'X' && (holder || files.length)) includeAll(false);
    else if (e.key === 'l' && (onHolder || onPart)) lock = !lock;
    else if (e.key === 'x' && includeTarget) setKeep(false);
    else if ((e.key === 'Delete' || e.key === 'Backspace') && onPart) deletePart();
    else if (e.key === 'c' && onHolder) cropping ? (cropping = false) : startCrop();
    else if ((e.key === 'Delete' || e.key === 'Backspace') && onHolder) deleteFrame();
    else if (e.key === 'Escape') {
      picking = false;
      cropping = false;
    } else return;
    e.preventDefault();
  }

  // ---- The caption box --------------------------------------------------------
  //
  // At the stage's top left (SPEC 8): what is shown, then what is going on.
  // Each place says its own: the scanner's page the scanner's news, a
  // file's page the file's.

  const kept = $derived(frames.filter((f) => f.keep).length);
  /** Pictures Export takes: the file, or its included frames. */
  const toExport = $derived(
    files.filter((f) => f.keep).reduce((n, f) => n + (f.frames.length ? f.frames.filter((p) => p.keep).length : 1), 0),
  );

  /** What is going on, and whether it is a failure. */
  const caption = $derived.by((): { line: string; bad: boolean } => {
    if (source === 'holder') {
      // A job's news has its own home: the lamp chip (LiveScan) in the
      // Holder and Strip views, the words in the Frame view. Not here too.
      if (scan?.job) return { line: '', bad: false };
      if (scan?.error) return { line: scan.error, bad: true };
      if (failure) return { line: failure, bad: true };
      if (notice) return { line: notice, bad: false };
      return { line: holder ? `${frames.length} frames, ${kept} to scan` : '', bad: false };
    }
    if (opening > 0) return { line: 'Reading the file...', bad: false };
    if (failure) return { line: failure, bad: true };
    if (notice) return { line: notice, bad: false };
    if (!file) return { line: '', bad: false };
    return {
      line: file.frames.length
        ? `${file.frames.length} frame${file.frames.length === 1 ? '' : 's'}, ${toExport} to export`
        : `${file.info.width} x ${file.info.height}`,
      bad: false,
    };
  });

  // A notice is news: it goes after a while, a failure stays until the next.
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (!notice) return;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = null), 8000);
  });

  const shownLabel = $derived(
    source === 'holder'
      ? view === 'holder'
        ? 'Holder'
        : view === 'strip' && stripNo !== null
          ? `Strip ${stripNo}`
          : frame
            ? `Frame ${label(frame, frames, reversed)}`
            : ''
      : file
        ? view === 'frame' && part
          ? `${file.info.name}, frame ${partsOf(file).indexOf(part) + 1}`
          : file.info.name
        : '',
  );

  /** The deck turns the picture where there is one (the Frame view, a file
   *  not cut into frames); elsewhere Adjust keeps its Turn row. */
  const deckTurns = $derived(view === 'frame' || (source === 'files' && view === 'strip' && !!file && !file.frames.length));

  /** The caption box shows, over the stage's top: there is something there. */
  const topped = $derived((source === 'holder' && (!!holder || !!scan?.job)) || (source === 'files' && (!!file || opening > 0)));

  /** What the scope chip in Adjust says. */
  const scopeLabel = $derived(
    target === 'roll'
      ? source === 'holder'
        ? 'Roll'
        : 'All files'
      : target === 'strip'
        ? source === 'holder'
          ? `Strip ${frame?.strip ?? ''}`
          : 'This file'
        : source === 'holder' || !file
          ? frame
            ? `Frame ${label(frame, frames, reversed)}`
            : ''
          : `Frame ${part ? partsOf(file).indexOf(part) + 1 : ''}`,
  );
</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar
    side={source === 'files' ? 'file' : 'scanner'}
    count={source === 'holder' ? (holder && !scan?.job ? kept : 0) : exporting ? 0 : toExport}
    action={source === 'files' ? 'export' : 'scan'}
    dpi={scanCfg?.dpi ?? null}
    onscan={source === 'files' ? openExport : openSheet}
    onsettings={() => naming.show()}
    onopen={() => openDialog.show()}
    onscanner={() => setSource('holder')}
    onpreview={startPreview}
    oncancel={() => api.cancel()}
    busy={!!scan?.job}
    progress={scan?.progress ?? 0}
  />

  <main
    class="bench"
    class:expanded={place === 'expanded'}
    class:down={place === 'down'}
    class:grabbing={dragShare !== null}
    style:grid-template-rows={dragRows}
  >
    <!-- The view bar: which view, where in it, the input, and undo. -->
    <nav class="viewbar" aria-label="Views">
      <div class="segmented views">
        {#if source === 'holder'}
          <button class:on={view === 'holder'} onclick={() => setView('holder')}
            title="The whole holder: choose frames, set the roll (1)">Holder</button
          >
          <button class:on={view === 'strip'} onclick={() => setView('strip')} disabled={!frame}
            title="One strip: turn or flip it, set its frames (2)">Strip</button
          >
        {:else}
          <button class:on={view === 'strip'} onclick={() => setView('strip')} disabled={!file}
            title="The file: the whole picture, or its frames on it (1)">File</button
          >
        {/if}
        <button class:on={view === 'frame'} onclick={() => setView('frame')} disabled={source === 'holder' ? !frame : !part}
          title={source === 'holder' ? 'One frame: crop and fix it (3)' : 'One frame cut from the file (3)'}>Frame</button
        >
      </div>
      {#if view === 'strip' && source === 'holder' && stripNo !== null}
        <span class="ctx">
          <button class="icon-btn" onclick={() => stepStrip(-1)} disabled={strips.indexOf(stripNo) <= 0}
            title="The strip above" aria-label="The strip above"><ChevronLeft size={18} strokeWidth={1.75} /></button
          >
          <b>Strip {stripNo}</b><span class="of">&nbsp;of {strips.length}</span>
          <button class="icon-btn" onclick={() => stepStrip(1)} disabled={strips.indexOf(stripNo) >= strips.length - 1}
            title="The strip below" aria-label="The strip below"><ChevronRight size={18} strokeWidth={1.75} /></button
          >
        </span>
      {/if}
      <span class="grow"></span>
      <button {@attach tip} class="icon-btn" onclick={undo} disabled={!past.length} title="Undo (Ctrl+Z)" aria-label="Undo"
        ><Undo2 size={20} strokeWidth={1.75} /></button
      >
      <button {@attach tip} class="icon-btn" onclick={redo} disabled={!future.length} title="Redo (Ctrl+Shift+Z)" aria-label="Redo"
        ><Redo2 size={20} strokeWidth={1.75} /></button
      >
    </nav>

    <section
      class="stage"
      class:topped
      class:controlled={topped && !!shownSettings && !cropping}
      aria-label={view === 'frame' ? 'Frame' : view === 'strip' ? (source === 'holder' ? 'Strip' : 'File') : 'Holder'}
    >
      {#if topped}
        <!-- The caption box: what is shown, then what is going on; a file's
             previous and next in its folder. Over the picture, frosted. -->
        <div class="caption" class:narrow={!!shownSettings}>
          {#if source === 'files' && file && view !== 'frame'}
            <button class="step" onclick={() => stepFile(prevFile)} disabled={!prevFile}
              title={prevFile ? `The file before: ${prevFile.name}` : 'No file before this one'} aria-label="The file before"
              ><ChevronLeft size={16} strokeWidth={1.75} /></button
            >
          {/if}
          <span class="words">
            <b>{shownLabel || (source === 'files' ? 'Opening' : 'Holder')}{#if rendering}<i class="working" title="Rendering"></i>{/if}</b>
            {#if toast}
              <span class="said" role="status">{toast}</span>
            {:else if caption.line}<span class:bad={caption.bad} role={caption.bad ? 'alert' : undefined}>{caption.line}</span>{/if}
          </span>
          {#if toast}
            <!-- A box removed: Undo beside the words that say so. -->
            <button class="undo" onclick={undo}>Undo</button>
          {/if}
          {#if source === 'files' && file && view !== 'frame'}
            <button class="step" onclick={() => stepFile(nextFile)} disabled={!nextFile}
              title={nextFile ? `The file after: ${nextFile.name}` : 'No file after this one'} aria-label="The file after"
              ><ChevronRight size={16} strokeWidth={1.75} /></button
            >
          {/if}
        </div>
        {#if shownSettings && !cropping}
          <!-- Original | Converted | Both: who converts is the person. -->
          <div class="segmented over" role="radiogroup" aria-label="Original or converted">
            <button role="radio" aria-checked={mode === 'original'} class:on={mode === 'original'} onclick={() => setMode('original')}
              title={source === 'holder' ? 'The scan as it is, not converted (N)' : 'The file as it is (N)'}>Original</button
            >
            <button role="radio" aria-checked={mode === 'converted'} class:on={mode === 'converted'} onclick={() => setMode('converted')}
              title={source === 'holder' ? 'Converted (N)' : 'Convert it, as the Film in Adjust says (N)'}>Converted</button
            >
            {#if bothOk}
              <button role="radio" aria-checked={mode === 'both'} class:on={mode === 'both'} onclick={() => setMode('both')}
                title="Original and Converted side by side">Both</button
              >
            {/if}
          </div>
        {/if}
      {/if}
      {#if !pictureView}
        <!-- The Holder (or Files) and Strip (or File) views. -->
        {#if source === 'holder' && scan?.job}
          <div class="fit">
            <LiveScan status={scan} fit="100cqh" areaMm={profile?.film_area_mm} oncancel={() => api.cancel()} />
          </div>
          <div class="under words">
            {#if scan.job === 'scan' && scan.phase !== 'warming'}
              <p class="say">{scan.phase === 'writing' ? 'Writing the files' : 'Scanning the frames'}</p>
              {#if scan.files.length}<p class="dim">{scan.files[scan.files.length - 1]}</p>{/if}
            {:else if scan.phase === 'warming'}
              <p class="say warm"><WarmBulb size={24} /> The lamp is warming up</p>
              <p class="dim">About 25 seconds before it starts to move. The {profile?.model ?? 'scanner'} does this before every scan.</p>
            {/if}
          </div>
        {:else if source === 'holder' && holder}
          <div class="fit">
            <Boxes
              src={holderSrc}
              width={holder.width}
              height={holder.height}
              bind:frames
              bind:current={currentFrame}
              view={view === 'strip' ? stripRect : undefined}
              draw
              include
              fit="100cqh"
              {marks}
              {picking}
              {landing}
              {reversed}
              {lock}
              shape={shapeOf(filmFormat)}
              onpick={pickOnHolder}
              ondelete={deleteFrame}
              onopen={() => setView('frame')}
            />
          </div>
          {#if picking}<p class="hint">Click clear film: between frames, or the rebate</p>{/if}
          <div class="under">
            <div class="deck keys">
              {#if view === 'strip'}
                <!-- A strip's own keys: loaded upside down, or emulsion up. -->
                <button {@attach tip} class="key" class:on={frame ? stripSettings[frame.strip]?.turns % 4 === 2 : false} onclick={turnStrip}
                  title="Turn the strip end over end (upside down in the holder)"><RotateCw size={20} strokeWidth={1.75} /></button
                >
                <button {@attach tip} class="key" class:on={frame ? stripSettings[frame.strip]?.flip : false} onclick={flipStrip}
                  title="Flip the strip left to right (emulsion side up)"><FlipHorizontal2 size={20} strokeWidth={1.75} /></button
                >
              {:else if frame}
                <button class="hk include" class:on={frame.keep} onclick={() => setKeep(!frame.keep)} aria-pressed={frame.keep}
                  title={frame.keep ? 'Included: Scan takes this frame. Press to skip it (X)' : 'Skipped. Press to include it (K)'}
                  >Include</button
                >
                <!-- Every frame at once: soft keys, as they act rather than hold a state. -->
                <button class="key text" onclick={() => includeAll(true)} disabled={kept === frames.length}
                  title="Include every frame (Shift+K)">All</button
                >
                <button class="key text" onclick={() => includeAll(false)} disabled={kept === 0}
                  title="Skip every frame (Shift+X)">None</button
                >
              {/if}
              {#if view === 'holder'}
                <span class="gap"></span>
                <button class="key text" onclick={findHolderFrames} disabled={!!scan?.job}
                  title="Find the frames again, in place of these (for the Format in Adjust)">Find frames</button
                >
                <button class="hk ratio" class:on={lock} onclick={() => (lock = !lock)} aria-pressed={lock}
                  title={lock ? `Resizing keeps the ${formatLabel} shape. Press to resize freely (L)` : `Resizing is free. Press to keep the ${formatLabel} shape (L)`}
                  >Ratio</button
                >
                {#if frame}
                  <span class="gap"></span>
                  <button {@attach tip} class="key danger" onclick={deleteFrame} title="Remove this box (Delete)"
                    ><Trash2 size={20} strokeWidth={1.75} /></button
                  >
                {/if}
              {/if}
            </div>
          </div>
        {:else if onFileBoxes && file}
          <!-- The File view of a file cut into frames: its boxes on it, as
               on the holder (draw, move, resize, include, remove). -->
          {#if frameUrl}
            <div class="fit">
              <Boxes
                src={frameUrl}
                width={file.info.width}
                height={file.info.height}
                bind:frames={file.frames}
                bind:current={currentPart}
                draw
                include
                verb="Export"
                oneStrip
                fit="100cqh"
                marks={partMarks}
                {picking}
                {lock}
                shape={shapeOf(filmFormat)}
                onpick={pickOnFile}
                ondelete={deletePart}
                onopen={() => setView('frame')}
              />
            </div>
          {:else}
            <p class="empty">Rendering...</p>
          {/if}
          {#if picking}<p class="hint">Click clear film: between frames, or the rebate</p>{/if}
          <div class="under">
            <div class="deck keys">
              {#if part}
                <button class="hk include" class:on={part.keep} onclick={() => setKeep(!part.keep)} aria-pressed={part.keep}
                  title={part.keep ? 'Included: Export takes this frame. Press to skip it (X)' : 'Skipped. Press to include it (K)'}
                  >Include</button
                >
              {/if}
              <button class="key text" onclick={() => includeAll(true)} disabled={includeCount.kept === includeCount.all}
                title="Include every frame of the file (Shift+K)">All</button
              >
              <button class="key text" onclick={() => includeAll(false)} disabled={includeCount.kept === 0}
                title="Skip every frame of the file (Shift+X)">None</button
              >
              <span class="gap"></span>
              <button class="key text" onclick={findFileFrames} title="Find the frames again, in place of these">Find frames</button>
              <button class="hk ratio" class:on={lock} onclick={() => (lock = !lock)} aria-pressed={lock}
                title={lock ? `Resizing keeps the ${formatLabel} shape. Press to resize freely (L)` : `Resizing is free. Press to keep the ${formatLabel} shape (L)`}
                >Ratio</button
              >
              {#if part}
                <span class="gap"></span>
                <button {@attach tip} class="key danger" onclick={deletePart} title="Remove this box (Delete)"
                  ><Trash2 size={20} strokeWidth={1.75} /></button
                >
              {/if}
            </div>
          </div>
        {:else}
          <div class="empty">
            {#if scan?.job || opening}<p class="say">{scan?.job ? 'Previewing...' : 'Reading the file...'}</p>{/if}
            {#if failure && source === 'holder'}<p class="err" role="alert">{failure}</p>{/if}
            <div class="actions">
              {#if source === 'holder'}
                <button class="button primary" onclick={startPreview} disabled={!!scan?.job}>Preview the holder</button>
              {/if}
              <button class="button" class:primary={source === 'files'} onclick={() => openDialog.show()}>Open a negative</button>
            </div>
          </div>
        {/if}
      {:else if source === 'holder' && scan?.job}
        <!-- The Frame view while the scanner works. -->
        <div class="empty">
          {#if scan.job === 'scan' && scan.phase !== 'warming'}
            <p class="say">{scan.phase === 'writing' ? 'Writing the files' : 'Scanning the frames'}</p>
            {#if scan.files.length}<p class="dim">{scan.files[scan.files.length - 1]}</p>{/if}
          {:else if scan.phase === 'warming'}
            <p class="say warm"><WarmBulb size={28} /> The lamp is warming up</p>
            <p class="dim">About 25 seconds before it starts to move. The {profile?.model ?? 'scanner'} does this before every scan.</p>
          {:else}
            <p class="say">The frames show here once they are found</p>
          {/if}
        </div>
      {:else if shownSettings && (cropping ? holder && frame : frameUrl)}
        <!-- The Frame view: one frame, as large as fits; or, cropping, its
             box on the holder. -->
        <div class="pic" class:crop={cropping}>
          <!-- Previous and next, on the frame's edges (also the arrow keys,
               and a swipe on a touch screen). Not while cropping. -->
          {#if !cropping}
            {#if neighbours.prev}
              <button class="nav prev" onclick={() => step(-1)} title="Previous frame (Left arrow)" aria-label="Previous frame"
                ><ChevronLeft size={24} strokeWidth={1.75} /></button
              >
            {/if}
            {#if neighbours.next}
              <button class="nav next" onclick={() => step(1)} title="Next frame (Right arrow)" aria-label="Next frame"
                ><ChevronRight size={24} strokeWidth={1.75} /></button
              >
            {/if}
          {/if}
          {#if cropping && holder && frame}
            <Boxes
              src={api.holderImageUrl(holder.serial)}
              width={holder.width}
              height={holder.height}
              bind:frames
              bind:current={currentFrame}
              view={cropView}
              only
              {lock}
              shape={shapeOf(filmFormat)}
              fit="100cqh"
            />
          {:else if mode === 'both' && currentNegative}
            <div class="split">
              <img src={currentNegative} alt="Original" />
              <img src={frameUrl} alt="Converted" />
            </div>
          {:else if frameUrl}
            <!-- The picture, zoomable; held, it shows before the adjustments.
                 Over it, where it clips (from the histogram). -->
            <ZoomFrame
              bind:this={zoomFrame}
              src={frameUrl}
              held={mode === 'converted' ? currentDefault : null}
              overlay={clipUrl}
              alt={shownLabel}
              {picking}
              reset={source === 'holder' ? currentFrame : `${currentFile}:${view === 'frame' ? currentPart : ''}`}
              onhold={(on) => (holding = on && mode === 'converted')}
              onpick={pickOnFrame}
              onstep={step}
            />
          {/if}
        </div>
        {#if picking && !cropping}<p class="hint">Click the film base: clear film between frames, or the rebate</p>{/if}
        <div class="under">
          <div class="deck keys">
            {#if source === 'holder' && frame}
              <!-- Include is a hardware key (style C): its light is on while
                   Scan takes the frame. K includes, X skips. -->
              <button class="hk include" class:on={frame.keep} onclick={() => setKeep(!frame.keep)}
                title={frame.keep ? 'Included: Scan takes this frame. Press to skip it (X)' : 'Skipped. Press to include it (K)'}
                aria-pressed={frame.keep}>Include</button
              >
              <span class="gap"></span>
            {:else if source === 'files' && includeTarget}
              <!-- Export takes the file, or this frame of it. -->
              <button class="hk include" class:on={includeTarget.keep} onclick={() => setKeep(!includeTarget!.keep)}
                title={includeTarget.keep ? 'Included: Export takes it. Press to skip it (X)' : 'Skipped. Press to include it (K)'}
                aria-pressed={includeTarget.keep}>Include</button
              >
              <span class="gap"></span>
            {/if}
            {#if !cropping}
              <!-- Turn, a quarter either way, on the picture it turns (R,
                   Shift+R): the level Adjust edits. -->
              <button {@attach tip} class="key" onclick={() => rotate(-1)} title="Turn left (Shift+R)" aria-label="Turn left"
                ><RotateCcw size={20} strokeWidth={1.75} /></button
              >
              <button {@attach tip} class="key" onclick={() => rotate(1)} title="Turn right (R)" aria-label="Turn right"
                ><RotateCw size={20} strokeWidth={1.75} /></button
              >
              <span class="gap"></span>
            {/if}
            {#if source === 'files' && file && !file.frames.length}
              <!-- A strip scan: cut it into frames, on it in the File view. -->
              <button class="key text" onclick={findFileFrames} title="Find the frames along this strip, to cut it into pictures"
                >Find frames</button
              >
              {#if file.info.project}
                <!-- A project saves over itself, after asking. -->
                <button {@attach tip} class="key" onclick={askSave} title="Save the project (Ctrl+S)" aria-label="Save the project"
                  ><Save size={20} strokeWidth={1.75} /></button
                >
              {/if}
            {/if}
            {#if source === 'files' && view === 'frame' && part}
              <button {@attach tip} class="key danger" onclick={deletePart} title="Remove this frame (Delete)"><Trash2 size={20} strokeWidth={1.75} /></button>
            {/if}
            {#if source === 'holder' && frame}
              <button {@attach tip} class="key" class:on={cropping} onclick={() => (cropping ? (cropping = false) : startCrop())}
                title="Fine-tune the frame's edges (C)" aria-pressed={cropping}><Crop size={20} strokeWidth={1.75} /></button
              >
              <!-- Ratio: a hardware key, its light on while resizing keeps
                   the frame's shape (L). -->
              <button class="hk ratio" class:on={lock} onclick={() => (lock = !lock)} aria-pressed={lock}
                title={lock ? `Resizing keeps the ${formatLabel} shape. Press to resize freely (L)` : `Resizing is free. Press to keep the ${formatLabel} shape (L)`}>Ratio</button>
              <span class="gap"></span>
              <button {@attach tip} class="key danger" onclick={deleteFrame} title="Remove this box (Delete)"><Trash2 size={20} strokeWidth={1.75} /></button>
            {/if}
          </div>
        </div>
      {:else}
        <p class="empty">
          {source === 'holder' ? (holder ? 'Choose a frame in the Holder view' : 'The preview shows here') : file ? 'Rendering...' : 'Open a negative to see it here'}
        </p>
      {/if}

    </section>

    <aside class="panel">
      <!-- Phones: the sheet's grabber (hidden on wider screens). -->
      <button
        class="handle"
        aria-label={place === 'down' ? 'Show the Adjust panel' : place === 'expanded' ? 'Lower the Adjust panel' : 'Raise the Adjust panel'}
        aria-expanded={place === 'expanded'}
        onpointerdown={grabDown}
        onpointermove={grabMove}
        onpointerup={grabUp}
        onpointercancel={() => {
          grab = null;
          dragShare = null;
        }}
        onclick={(e) => {
          // Pointer taps are handled on pointerup; this is the keyboard.
          if (e.detail === 0) tapHandle(place);
        }}><span></span></button
      >
      <div class="panel-body">
        <div class="card">
          <div class="head">
            <h2>Adjust</h2>
            {#if shownSettings || (target === 'roll' && holder)}
              <span class="scope" class:roll={target === 'roll'}>{scopeLabel}</span>
            {/if}
          </div>
          {#if shownSettings || (target === 'roll' && holder)}
            {#if target === 'roll'}
              <p class="sub">Every strip and frame; carries to the next holder load</p>
              <Adjust turn={!deckTurns} bind:settings={rolls.holder} level="roll" {used} {hist} bind:showClipped bind:picking bind:format={filmFormat} />
            {:else if source === 'holder'}
              {@const above = target === 'strip' ? 'the roll' : 'the strip'}
              <p class="sub">
                <span>
                  {#if ownLeaves.length}
                    {ownLeaves.length === 1 ? '1 setting differs' : `${ownLeaves.length} settings differ`} (dot)
                  {:else if target === 'strip'}
                    Its frames; same as {above}
                  {:else}
                    This frame only; same as {above}
                  {/if}
                </span>
              </p>
              {#if target === 'strip' && frame && stripSettings[frame.strip]}
                <Adjust turn={!deckTurns} bind:settings={stripSettings[frame.strip]} {parent} marks={ownLeaves} level="strip" {used} {hist} bind:showClipped bind:picking />
              {:else if frame}
                <Adjust turn={!deckTurns} bind:settings={frameSettings[frame.id]} {parent} marks={ownLeaves} level="frame" {used} {hist} bind:showClipped bind:picking />
              {/if}
            {:else if target === 'frame' && file && part && file.partSettings[part.id]}
              <p class="sub">
                <span>
                  {#if ownLeaves.length}
                    {ownLeaves.length === 1 ? '1 setting differs' : `${ownLeaves.length} settings differ`} (dot)
                  {:else}
                    This frame only; same as the file
                  {/if}
                </span>
              </p>
              <Adjust turn={!deckTurns} bind:settings={file.partSettings[part.id]} {parent} marks={ownLeaves} level="frame" files {used} {hist} bind:showClipped bind:picking />
            {:else if file}
              <!-- The file: the whole of it, or every frame cut from it. Its
                   Format is the frames' size, for Find frames and Ratio. -->
              <p class="sub">{file.frames.length ? 'The file and its frames' : 'The whole file'}</p>
              <Adjust turn={!deckTurns}
                bind:settings={file.settings}
                level="strip"
                files
                told={file.info.source}
                balance={file.frames.length > 1}
                {used}
                {hist}
                bind:showClipped
                bind:picking
                bind:format={filmFormat}
              />
            {/if}
          {:else}
            <p class="dim">Preview the holder or open a negative to adjust it.</p>
          {/if}
        </div>
      </div>
    </aside>
  </main>
</div>

<OpenDialog
  bind:this={openDialog}
  onopen={(path) => void openPath(path)}
  back={source === 'holder' && file ? { name: file.info.name, thumb: api.thumbUrl(file.info.id, file.rev) } : null}
  onback={() => setSource('files')}
/>
<AskDialog bind:this={ask} />
<ScanSheet bind:this={sheet} dpis={profile?.dpis} onstarted={scanStarted} onnaming={() => naming.show()} onsettings={(s) => (scanCfg = s)} />
<NamingDialog bind:this={naming} onsaved={(s) => sheet.renumber(s)} />
<SaveDialog bind:this={saveDialog} onsave={saveFile} />
<ExportSheet bind:this={exportSheet} onstatus={exported} />

<style>
  .app {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-areas: 'bar' 'body';
  }

  /* The view bar and the stage on the left, the panel at the right; the
     panel scrolls on its own. */
  .bench {
    grid-area: body;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-areas:
      'views panel'
      'stage panel';
    gap: 10px 12px;
    padding: 12px 0 0 12px;
  }

  /* ---- The view bar ---- */
  .viewbar {
    grid-area: views;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  /* Each as wide as its word: shared equally, a short word (File) took
     room a longer one (Frame) needed, which then sat off center. */
  .views button {
    flex: none;
    min-width: 64px;
    font-size: 0.92rem;
  }
  .views button:disabled {
    opacity: 0.45;
  }
  .ctx {
    display: flex;
    align-items: center;
    white-space: nowrap;
    font-size: 0.9rem;
  }
  .ctx .of {
    color: var(--fg-dim);
  }
  .grow {
    flex: 1;
  }

  /* ---- The stage ---- */
  /* Pictures sit on neutral gray, never on the warm Gruvbox background. */
  .stage {
    grid-area: stage;
    margin-bottom: 12px;
    background: var(--stage);
    color: var(--stage-fg);
    border-radius: var(--radius-lg);
    min-height: 0;
    overflow: hidden;
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
  }
  .empty {
    margin: auto;
    display: grid;
    justify-items: center;
    gap: 10px;
    opacity: 0.8;
    grid-row: 1 / -1;
  }
  .empty p,
  .words p {
    margin: 0;
  }
  .say {
    font-family: var(--font-head);
    font-size: 1.2rem;
  }
  .say.warm {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .dim {
    font-size: 0.88rem;
    max-width: 36ch;
    text-align: center;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  /* The holder or a strip, as large as the stage allows: a size container,
     so the boxes can measure it (100cqh). */
  .fit {
    min-height: 0;
    margin: 16px;
    container-type: size;
    display: grid;
    place-items: center;
  }
  .words {
    flex-direction: column;
    align-items: center;
    gap: 4px;
    opacity: 0.85;
  }

  /* ---- The caption box and Original | Converted, over the stage ---- */
  /* Frosted glass at the top corners (the family's controls on a photo).
     Taps pass through it to the boxes below, except on its buttons. */
  .caption {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 3;
    max-width: calc(100% - 20px);
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px 8px;
    border-radius: var(--radius);
    background: var(--glass);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    color: #eee;
    font-size: 0.8rem;
    line-height: 1.3;
    pointer-events: none;
  }
  /* Room for the control at the right. */
  .caption.narrow {
    max-width: calc(100% - 290px);
  }
  .caption .words {
    display: grid;
    min-width: 0;
    padding: 0 4px;
  }
  .caption .words > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .caption b {
    font-weight: 600;
  }
  .caption .words span {
    opacity: 0.75;
  }
  .caption .words .bad {
    opacity: 1;
    color: #fb4934;
    white-space: normal;
  }
  .caption .words .said {
    opacity: 1;
  }
  .caption .undo {
    pointer-events: auto;
    flex: none;
    margin-left: 6px;
    padding: 4px 10px;
    border-radius: 8px;
    background: rgb(255 255 255 / 0.14);
    color: var(--accent);
    font-weight: 600;
  }
  .caption .step {
    pointer-events: auto;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    color: #eee;
    flex: none;
  }
  .caption .step:disabled {
    opacity: 0.3;
  }
  .over {
    position: absolute;
    top: 10px;
    right: 10px;
    z-index: 3;
    background: var(--glass);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }
  .over button {
    color: #eee;
    padding: 4px 10px;
  }
  .over button.on {
    background: rgb(255 255 255 / 0.18);
  }
  /* A phone: the control takes the top row, the caption sits under it. */
  @media (max-width: 599px) {
    .caption.narrow {
      top: 52px;
      max-width: calc(100% - 20px);
    }
    .over {
      left: 10px;
    }
  }
  /* The picture starts below them, so they never cover it. */
  .stage.topped .fit,
  .stage.topped .pic {
    margin-top: 64px;
  }
  @media (max-width: 599px) {
    .stage.controlled .fit,
    .stage.controlled .pic {
      margin-top: 104px;
    }
  }

  /* The picture fits the room there is: a size container, so the image
     and the Crop view can measure it (100cqw, 100cqh). */
  .pic {
    position: relative;
    min-height: 0;
    margin: 16px;
    container-type: size;
    display: grid;
    place-items: center;
  }
  /* Previous and next: round glass buttons on the frame's edges, faint
     until pointed at, so they don't sit on the picture too hard. */
  .nav {
    position: absolute;
    top: 50%;
    z-index: 2;
    width: 40px;
    height: 40px;
    margin-top: -20px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--glass);
    color: #eee;
    opacity: 0.75;
    transition: opacity 0.15s;
  }
  .nav:hover,
  .nav:focus-visible {
    opacity: 1;
  }
  .nav.prev {
    left: 4px;
  }
  .nav.next {
    right: 4px;
  }
  .split {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    align-items: center;
  }
  .split img {
    max-width: 100%;
    max-height: 100cqh;
  }
  .hint {
    position: absolute;
    left: 50%;
    top: 12px;
    transform: translateX(-50%);
    z-index: 3;
    margin: 0;
    padding: 4px 12px;
    border-radius: 99px;
    background: var(--glass);
    color: #eee;
    font-size: 0.85rem;
    white-space: nowrap;
  }
  .under {
    display: flex;
    justify-content: center;
    padding: 0 12px 14px;
  }
  /* The soft keys' deck (app.css .deck and .key, photoRx's style B). */
  .keys {
    display: flex;
    gap: 7px;
    padding: 9px 14px 11px;
    border-radius: 18px;
  }
  .keys .gap {
    width: 11px;
  }
  /* Include and Ratio sit level with the soft keys: the hardware key's
     4 px edge takes the place of their 2 px one. */
  .hk.include,
  .hk.ratio {
    min-width: 52px;
    height: 40px;
    margin-top: -2px;
  }
  /* All and None: soft keys with a word rather than an icon. */
  .key.text {
    width: auto;
    padding: 0 11px;
    font-size: 0.82rem;
    font-weight: 600;
  }
  .key.text:disabled {
    opacity: 0.45;
  }
  .key.danger {
    color: var(--label-red);
  }
  /* A removal's notice, with Undo, above the deck. */
  /* A render under way: a dot in the label pulses (after a moment, so a
     quick render shows nothing). Never the picture itself: dimming it
     would change the tones being judged. */
  .working {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-left: 7px;
    vertical-align: middle;
    border-radius: 50%;
    background: var(--label-yellow);
    opacity: 0;
    animation: working 1s ease-in-out 0.3s infinite;
  }
  @keyframes working {
    0%,
    100% {
      opacity: 0.25;
    }
    50% {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .working {
      animation: none;
      opacity: 0.8;
    }
  }

  /* ---- The panel ---- */
  .panel {
    grid-area: panel;
    overflow-y: auto;
    padding: 0 12px 12px;
    border-left: var(--hairline);
  }
  .panel-body {
    display: grid;
    gap: 12px;
    align-content: start;
  }
  /* The sheet's grabber: phones only. */
  .handle {
    display: none;
  }
  .card {
    background: var(--card);
    border-radius: var(--radius-lg);
    padding: 12px 14px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 4px;
  }
  .head h2 {
    margin: 0;
    font-size: 1rem;
  }
  /* The level Adjust edits, as the view chose it. */
  .scope {
    padding: 3px 10px;
    border-radius: 99px;
    background: var(--fill);
    font-size: 0.8rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .scope.roll {
    background: color-mix(in srgb, var(--accent) 20%, transparent);
  }
  .sub {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin: 0 0 8px;
    font-size: 0.8rem;
    color: var(--fg-dim);
  }
  .card p.dim {
    margin: 0;
    font-size: 0.9rem;
    text-align: left;
  }

  /* Short windows (a phone on its side): one column that scrolls as a
     whole, the panel under the stage, which gets a height of its own. */
  @media (max-height: 560px) {
    .bench {
      display: flex;
      flex-direction: column;
      overflow-y: auto;
      overscroll-behavior: contain;
      -webkit-overflow-scrolling: touch;
      padding: 10px 10px 0;
      gap: 10px;
    }
    .viewbar,
    .stage,
    .panel {
      flex: none;
    }
    .stage {
      height: clamp(340px, 78dvh, 680px);
      margin-bottom: 0;
    }
    .pic,
    .fit {
      margin: 10px;
    }
    .panel {
      overflow: visible;
      border-left: 0;
      padding: 0 0 calc(12px + env(safe-area-inset-bottom));
    }
  }

  /* Upright phones and narrow windows: the panel is a bottom sheet under
     the stage (glitchRx's), resting, pulled up, or down to its grabber.
     The rows animate between places; the drag sets them inline. */
  @media (max-width: 820px) and (min-height: 561px) {
    .bench {
      --peek: calc(22px + env(safe-area-inset-bottom));
      --ease: cubic-bezier(0.32, 0.72, 0, 1); /* an iOS sheet's settle */
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 56fr) minmax(var(--peek), 44fr);
      grid-template-areas: 'views' 'stage' 'panel';
      gap: 8px;
      padding: 8px 8px 0;
      transition: grid-template-rows 0.38s var(--ease);
    }
    .bench.expanded {
      grid-template-rows: auto minmax(0, 30fr) minmax(var(--peek), 70fr);
    }
    .bench.down {
      grid-template-rows: auto minmax(0, 100fr) minmax(var(--peek), 0fr);
    }
    .bench.grabbing {
      transition: none;
    }
    .views button {
      min-width: 0;
      padding-inline: 12px;
    }
    .ctx .of {
      display: none;
    }
    /* The sheet's rounded top overlaps the stage by its radius; the keys
       stay clear of it. */
    .stage {
      margin-bottom: 0;
      padding-bottom: var(--radius-lg);
    }
    .pic,
    .fit {
      margin: 8px;
    }
    .panel {
      position: relative;
      z-index: 2;
      display: flex;
      flex-direction: column;
      overflow: hidden;
      border-left: 0;
      margin: calc(-8px - var(--radius-lg)) -8px 0;
      padding: 0;
      border-radius: var(--radius-lg) var(--radius-lg) 0 0;
      background: var(--bg);
      box-shadow: 0 -4px 20px rgb(0 0 0 / 0.25);
    }
    .handle {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: center;
      width: 100%;
      min-height: 22px;
      padding: 0;
      background: none;
      /* The drag is ours, not a scroll. */
      touch-action: none;
      cursor: grab;
    }
    .handle span {
      width: 36px;
      height: 5px;
      border-radius: 3px;
      background: var(--fill-strong);
    }
    .panel-body {
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      overscroll-behavior: contain;
      padding: 0 8px calc(12px + env(safe-area-inset-bottom));
      transition: opacity 0.25s;
    }
    /* Down to its grabber: the body fades away. */
    .bench.down .panel-body {
      opacity: 0;
      pointer-events: none;
    }
    .keys {
      padding: 7px 9px 9px;
      gap: 5px;
    }
    .keys .gap {
      width: 4px;
    }
  }
</style>
