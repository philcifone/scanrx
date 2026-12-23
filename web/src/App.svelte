<!-- ScanRx's one screen, the Bench (SPEC 8; the lab bench,
     docs/options/lab option A): a view bar, one stage, and Adjust.

     Two places (SPEC 8): the scanner's, and an open file's, one file at a
     time. Each has two views (docs/options/two-pages): Split, where the
     frames are found, fixed and converted as a roll (the holder, or the
     file with its frames on it), and Frame, one frame at a time. On the
     split page Adjust edits the roll or one strip of it (a file: the file);
     on Frame, the frame. A file that is one frame opens on Frame.

     Settings come in levels (lib/roll.ts): the roll, each strip, each
     frame. Each level follows the one above it, except for settings it has
     of its own. A file's frames follow the file. The server is told a
     frame's settings with every render, so it keeps only the pictures.
     Every change to boxes and settings can be undone. -->
<script lang="ts">
  import { ChevronLeft, ChevronRight, Crop, FileText, Film, FolderOpen, Redo2, Save, Trash2, Undo2 } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import { launchFile } from './lib/desktop';
  import Adjust from './components/Adjust.svelte';
  import AskDialog from './components/AskDialog.svelte';
  import Boxes, { extentOf, label, type FrameBox } from './components/Boxes.svelte';
  import LiveScan from './components/LiveScan.svelte';
  import NamingDialog from './components/NamingDialog.svelte';
  import WarmBulb from './components/WarmBulb.svelte';
  import ZoomFrame from './components/ZoomFrame.svelte';
  import SaveDialog from './components/SaveDialog.svelte';
  import ScanSheet from './components/ScanSheet.svelte';
  import ExportSheet, { type ExportFile } from './components/ExportSheet.svelte';
  import DocumentStage from './components/DocumentStage.svelte';
  import PreviewKey from './components/PreviewKey.svelte';
  import OpenDialog from './components/OpenDialog.svelte';
  import TopBar from './components/TopBar.svelte';
  import * as api from './lib/api';
  import { FORMATS, acrossMm, shapeOf, type FilmFormat } from './lib/formats';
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
  /** The two pages: Split (the holder, or the file) and Frame. */
  type View = 'split' | 'frame';

  // ---- The two rolls: the holder's frames and the open files -------------

  let source = $state<Source>('holder');
  let view = $state<View>('split');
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
    /** The Turn it opened in (a standing strip: 3, lying down). Its frames
     *  number along it as it lay then; turned end over end from it, from
     *  the other end. */
    rest: number;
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

  /** Turned end over end from how it opened: its frames number from the
   *  other end, as a strip lying reversed in the holder does. */
  const endOver = (it: FileItem) => (((it.settings.turns - it.rest) % 4) + 4) % 4 === 2;

  /** A file's frames in order along it, as it lay when it opened: across a
   *  wide file, down a tall one (whose first frame was then at the left);
   *  from the other end when it is turned end over end. */
  function partsOf(it: FileItem): FrameBox[] {
    const wide = it.info.width >= it.info.height;
    const along = [...it.frames].sort((a, b) => (wide ? a.x - b.x : a.y - b.y));
    return endOver(it) ? along.reverse() : along;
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

  /** The part of the holder the split page shows: the film, from the
   *  frames found (and a frame's room either end), not the empty holder.
   *  Set when frames are found, held still while boxes move. */
  let filmView = $state({ x: 0, y: 0, w: 1, h: 1 });

  /** A file standing upright (a strip scanned along its height) lies down
   *  on its split page, its first frame at the left. */
  const tall = $derived(!!file && file.info.height > file.info.width);

  /** The holder's strips, by number. */
  const strips = $derived([...new Set(frames.map((f) => f.strip))].sort((a, b) => a - b));
  /** What Adjust edits on the holder's split page: the roll (0), or one
   *  strip by its number (its own film, turn and flip). */
  let scope = $state(0);
  const scopeStrip = $derived(source === 'holder' && view === 'split' && strips.includes(scope) ? scope : null);

  // Adjusting a strip, a box chosen on another strip: Adjust follows it.
  $effect(() => {
    const n = frame?.strip;
    untrack(() => {
      if (scope && n !== undefined && n !== scope) scope = n;
    });
  });

  /** The level Adjust edits: on the split page the roll or a strip (a
   *  file: the file, which stands where a strip stands); on Frame, the frame. */
  const target = $derived<'roll' | 'strip' | 'frame'>(
    view === 'frame' ? 'frame' : source === 'files' || scopeStrip !== null ? 'strip' : 'roll',
  );

  /** The picture view (zoomable): a frame, or a file not cut into frames. */
  const pictureView = $derived(view === 'frame' || (source === 'files' && !!file && !!file.info.project));
  /** The split page of a file cut into frames: its boxes on it. */
  /** A file's split page: its boxes on it (none yet, for + and Find
   *  frames). A project is one picture, shown whole there. */
  const onFileBoxes = $derived(source === 'files' && view === 'split' && !!file && !file.info.project);

  function setView(v: View) {
    // A file's Frame: one of its frames, or the file when it is one picture.
    if (v === 'frame' && (source === 'holder' ? !frame : !file || (file.frames.length > 0 && !part))) return;
    view = v;
    picking = false;
    cropping = false;
  }

  /** The settings Adjust and the keys change now. */
  function edited(): Settings | null {
    if (target === 'roll') return rolls[source];
    if (target === 'strip') {
      if (source === 'files') return file?.settings ?? null;
      return scopeStrip !== null ? (stripSettings[scopeStrip] ?? null) : null;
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
    // Find frames after a preview (Settings), or start with no boxes.
    const auto = scanCfg?.auto_find ?? true;
    frames = auto ? info.frames.map((b) => ({ ...b, id: nextId++, keep: true })) : [];
    // Every strip and frame starts as the roll.
    beforeStrip = {};
    const roll = $state.snapshot(rolls.holder);
    stripSettings = Object.fromEntries([...new Set(frames.map((f) => f.strip))].map((n) => [n, structuredClone(roll)]));
    frameSettings = Object.fromEntries(frames.map((f) => [f.id, structuredClone(roll)]));
    currentFrame = frames[0]?.id ?? null;
    filmView = extentOf(frames);
    scope = 0;
    // The holder shows it; a file's page stays as it is (a preview that
    // lands while a file is open doesn't close the file under the person).
    views.holder = 'split';
    if (source === 'holder') view = 'split';
    // Undo doesn't reach back past a new preview: the old boxes were on
    // another holder.
    forget();
    // Nothing found with the Format: the others are tried.
    if (auto && !frames.length) void findHolderFrames();
  }

  /** The frames on the holder for this Format; none found, for each other
   *  Format in turn, until one finds some (a Format left set for another
   *  roll finds nothing on this one). Says which Format found them. */
  async function holderFramesTrying(format: FilmFormat) {
    const first = await api.findHolderFrames(format);
    if (first.frames.length) return { frames: first.frames, format };
    for (const f of FORMATS) {
      if (f.id === format) continue;
      const found = await api.findHolderFrames(f.id);
      if (found.frames.length) return { frames: found.frames, format: f.id };
    }
    return { frames: [], format };
  }

  /** Find the frames on the holder again (another format, or a first try
   *  that missed): new boxes in place of these, each frame starting as its
   *  strip. None found with the Format, another that finds them is set,
   *  and the caption says so. Undo brings the old boxes, and the Format,
   *  back. */
  async function findHolderFrames() {
    if (!holder || scan?.job) return;
    failure = null;
    try {
      flush();
      const found = await holderFramesTrying(filmFormat);
      const switched = found.format !== filmFormat;
      filmFormat = found.format;
      const roll = $state.snapshot(rolls.holder);
      const boxes = found.frames.map((b) => ({ ...b, id: nextId++, keep: true }));
      for (const n of new Set(boxes.map((f) => f.strip))) stripSettings[n] ??= structuredClone(roll);
      frameSettings = Object.fromEntries(boxes.map((f) => [f.id, structuredClone($state.snapshot(stripSettings[f.strip]))]));
      frames = boxes;
      currentFrame = frames[0]?.id ?? null;
      filmView = extentOf(frames);
      const n = `${frames.length} frame${frames.length === 1 ? '' : 's'}`;
      notice = !frames.length
        ? 'No frames found with any Format: draw them by hand'
        : switched
          ? `Found ${n} as ${formatLabel}: Format set to it`
          : `Found ${n}`;
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  async function startPreview() {
    if (scan?.job) return;
    failure = null;
    source = 'holder';
    view = 'split';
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

  // ---- Document mode (SPEC 4.2) ------------------------------------------------
  //
  // The scanner's page shows the flatbed's glass (DocumentStage) in place
  // of the holder; the file's page is as it was. Kept in settings.toml.

  const doc = $derived(!!scanCfg?.document);
  /** The glass is what the page shows. */
  const docStage = $derived(doc && source === 'holder');
  let docEl = $state<DocumentStage>();
  /** The pages the tab takes, for the top bar; and whether it exports
   *  them (a page opened from a file) rather than scans. */
  let docCount = $state(0);
  let docExport = $state(false);

  /** Film | Document in the top bar: the scanner's mode (and the start's
   *  pick). */
  async function setDoc(on: boolean) {
    if (!scanCfg || scan?.job) return;
    picked = true;
    if (scanCfg.document !== on) {
      try {
        scanCfg = await api.saveScanSettings({ ...scanCfg, document: on });
      } catch (e) {
        failure = e instanceof Error ? e.message : String(e);
        return;
      }
    }
    // Switched on from a file: to the scanner's page, where the glass is.
    if (on && source === 'files') await toScanner();
  }

  /** Whether the start's choice was made since the page loaded (a tile,
   *  or the top bar's toggle): the empty page then offers its preview. */
  let picked = $state(false);

  /** The start, its tiles alone on the page: no Adjust beside them, as
   *  there is nothing yet to adjust. Also while the settings are on their
   *  way, so the panel doesn't show for a moment and go. */
  /** Document mode's page shows the glass or an opened page. */
  let docShown = $state(false);
  const atStart = $derived(source === 'holder' && !scan?.job && (!picked || !scanCfg) && (doc ? !docShown : !holder));

  /** The start choice (an empty scanner page): Document mode on or off as
   *  picked. The scanner can't tell a holder from the mat, so the person
   *  says; the preview is theirs to start, so a wrong tile costs nothing. */
  async function startWith(document: boolean) {
    if (!scanCfg) return;
    if (scanCfg.document !== document) {
      try {
        scanCfg = await api.saveScanSettings({ ...scanCfg, document });
      } catch (e) {
        failure = e instanceof Error ? e.message : String(e);
        return;
      }
    }
    picked = true;
  }

  onMount(() => {
    api.profile().then(
      (p) => (profile = p),
      () => {},
    );
    api
      .scanSettings()
      .then(
        (s) => {
          setRollFilm(s.film);
          filmFormat = s.film_format;
          scanCfg = s;
        },
        () => {},
      )
      // Then a project the desktop app was started with, once settings
      // say whether frames are found by themselves.
      .then(openLaunched);
    // macOS tells a running app about a double-clicked file with an event.
    window.addEventListener('scanrx-launch', openLaunched);
    void poll();
    return () => window.removeEventListener('scanrx-launch', openLaunched);
  });

  /** The desktop app: a `.snrx` it was started with (a double click in
   *  the file manager), opened as Open would. Nothing in a browser. */
  async function openLaunched() {
    const file = await launchFile().catch(() => null);
    if (!file) return;
    try {
      const { path } = await api.launched(file);
      await openPath(path);
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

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
      format: filmFormat,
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
    filmFormat = s.format;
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
    return ask.show('Close this file?', `${file.info.name} has changes that aren't exported.`, 'Close it');
  }

  /** Close the open file, on the server too. */
  function closeFiles() {
    for (const old of files) void api.close(old.info.id);
    files = [];
    currentFile = null;
    currentPart = null;
  }

  /** Scanner, from a file's page: the file closes (asking first when it has
   *  changes) and the scanner's page shows as it was left. */
  async function toScanner() {
    if (!(await mayClose())) return;
    closeFiles();
    // The file's news ("Found 5 frames") isn't the holder's.
    notice = null;
    failure = null;
    setSource('holder');
  }

  /** The film a file is most likely, before the person says: the roll's,
   *  as settings.toml remembers it (Color unless chosen). Frame finding
   *  looks for its kind of gaps first in a file still As is. */
  function likelyFilm(): Settings['conversion']['film'] {
    return scanCfg?.film === 'slide' ? 'positive' : 'negative';
  }

  /** Found boxes that are really one picture: a single frame filling the
   *  file (a frame cut and scanned on its own). */
  const onePicture = (boxes: { w: number; h: number }[]) => boxes.length === 1 && boxes[0].w * boxes[0].h > 0.8;

  /** Open one file in place of the one open (SPEC 5, Open). It starts As
   *  is, never converted on its own; a project starts as it was saved. A
   *  strip is cut into frames and opens on the split page; one frame (or a
   *  project) opens on Frame. From previous or next, `carry` is the file
   *  before's settings: the next strip of a roll starts as the last one
   *  was left. */
  async function openPath(path: string, carry: FileItem | null = null) {
    // A project is film's, whatever shows; any other file opens where it
    // is: on Document's page as a page to cut up, else as a negative.
    const project = path.toLowerCase().endsWith('.snrx');
    if (doc && project) await setDoc(false);
    if (!(await mayClose())) return;
    failure = null;
    notice = null;
    if (docStage && !project) {
      if (await docEl?.openPage(path)) closeFiles();
      return;
    }
    opening += 1;
    try {
      const info = await api.open(path);
      // The server holds one file: an opened page went with it.
      docEl?.dropPage();
      const settings = carry ? structuredClone($state.snapshot(carry.settings)) : structuredClone($state.snapshot(rolls.files));
      if (!carry) settings.conversion.film = 'as-is';
      // How it stores light, when the file says.
      if (info.source !== null) settings.conversion.source_gamma = info.source;
      // A project starts as it was saved: converted, its negative turned.
      if (info.project) {
        settings.conversion = structuredClone(info.project.conversion);
        settings.turns = 0;
        settings.flip = false;
      }
      const it: FileItem = { info, path, settings, baseline: '', rev: 0, keep: true, frames: [], partSettings: {}, rest: 0 };
      // Cut into frames on opening (a project is one picture), with Auto
      // in Settings. None found, or one filling it, it stays whole; a
      // failure here is no failure of the opening.
      const auto = scanCfg?.auto_find ?? true;
      let found = 0;
      let strip = false;
      if (!info.project && auto) {
        try {
          const boxes = await framesAlong(it);
          if (!onePicture(boxes)) {
            cutInto(it, boxes);
            found = boxes.length;
            strip = true;
          }
        } catch {
          /* Find frames, by hand, says why. */
        }
      }
      // With Auto off, a strip is told by its shape: one side at least
      // 1.8 times the other (two 6x6 frames are about 2).
      const long = Math.max(info.width, info.height);
      if (!info.project && !auto) strip = long >= Math.min(info.width, info.height) * 1.8;
      // A standing strip lies down, as on the holder, and its frames (now
      // or later) start turned so. Turn then turns it from there.
      if (strip && info.height > info.width) {
        it.settings.turns = 3;
        for (const p of it.frames) it.partSettings[p.id].turns = 3;
      }
      it.rest = it.settings.turns;
      it.baseline = sigOf(it);
      // The file before closes: one open at a time.
      closeFiles();
      files = [it];
      currentFile = info.id;
      currentPart = partsOf(it)[0]?.id ?? null;
      if (found) notice = `Found ${found} frame${found === 1 ? '' : 's'}`;
      setSource('files');
      // A strip to split (with or without its boxes); one picture to adjust.
      view = strip ? 'split' : 'frame';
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
  const views: Record<Source, View> = { holder: 'split', files: 'split' };

  /** Go to the scanner's page or the file's, each in the view it was left in. */
  function setSource(s: Source) {
    if (s === source) return;
    views[source] = view;
    source = s;
    view = views[s];
    if (s === 'files' && view === 'frame' && file?.frames.length && !part) view = 'split';
    picking = false;
  }

  // ---- Frames cut from open files -------------------------------------------

  /** Find the frames along the shown file (a strip scan): boxes on it, as
   *  on the holder, each starting with the file's settings. None found: one
   *  box to move and resize, or draw more. */
  /** The frames along a file. A negative's gaps are clear film, a
   *  positive's dark. As is, the film isn't set: the likely one says, and
   *  if nothing is found that way, the other is tried (a scan converted
   *  elsewhere). */
  async function framesAlong(it: FileItem) {
    const film = it.settings.conversion.film === 'as-is' ? likelyFilm() : it.settings.conversion.film;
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
    // The last gone, the file is one picture again: Frame shows it whole.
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

  /** A file As is (its own pixels), as shown: nothing converted, so no
   *  histogram, no default look to hold, nothing clipped to mark. */
  const asIs = $derived(source === 'files' && shownSettings?.conversion.film === 'as-is');
  /** As is, a linear file is shown through the eye's gamma (a "negative"
   *  render), or it would look nearly black; a gamma-encoded one shows its
   *  own pixels. */
  const negativeView = $derived(asIs && shownSettings?.conversion.source_gamma === 1);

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

  /** A quarter turn right (R) or left (Shift+R), for the level Adjust
   *  edits; a strip of the holder turns end over end either way. */
  function rotate(by: 1 | -1) {
    const s = edited();
    if (!s) return;
    s.turns = (s.turns + 4 + (target === 'strip' && source === 'holder' ? 2 : by)) % 4;
  }

  /** What Include acts on: the chosen frame on the holder; for a file, its
   *  chosen frame, or the file when it is one picture. */
  const includeTarget = $derived<{ keep: boolean } | null>(source === 'holder' ? frame : file?.frames.length ? part : file);

  function setKeep(keep: boolean) {
    if (includeTarget) includeTarget.keep = keep;
  }

  /** Include (or skip) every frame on the holder, or of the file. */
  function includeAll(keep: boolean) {
    const all = source === 'holder' ? frames : file?.frames.length ? file.frames : files;
    for (const f of all) f.keep = keep;
  }
  /** How many includeAll would reach, and how many are included. */
  const includeCount = $derived.by(() => {
    const all: { keep: boolean }[] = source === 'holder' ? frames : file?.frames.length ? file.frames : files;
    return { all: all.length, kept: all.filter((f) => f.keep).length };
  });

  /** Add a box of the Format's size: beside the chosen box, as large as
   *  it (it shows how big a frame is on this scan), or with none, in the
   *  middle of the film at the Format's size. Inside `area`, the part of
   *  the picture on screen. Shares of the picture; the strip runs along
   *  `x`, or along `y` on a standing file. */
  function placeBox(
    boxes: { x: number; y: number; w: number; h: number }[],
    near: { x: number; y: number; w: number; h: number } | undefined,
    first: { w: number; h: number },
    alongY: boolean,
    area: { x: number; y: number; w: number; h: number },
  ) {
    const size = near ?? boxes[boxes.length - 1] ?? first;
    const w = Math.min(size.w, area.w);
    const h = Math.min(size.h, area.h);
    const fitX = (x: number) => Math.max(area.x, Math.min(area.x + area.w - w, x));
    const fitY = (y: number) => Math.max(area.y, Math.min(area.y + area.h - h, y));
    if (!near && !boxes.length) {
      return { x: fitX(area.x + area.w / 2 - w / 2), y: fitY(area.y + area.h / 2 - h / 2), w, h };
    }
    const ref = near ?? boxes[boxes.length - 1];
    const free = (x: number, y: number) =>
      x >= area.x &&
      y >= area.y &&
      x + w <= area.x + area.w + 1e-9 &&
      y + h <= area.y + area.h + 1e-9 &&
      !boxes.some((b) => x < b.x + b.w && x + w > b.x && y < b.y + b.h && y + h > b.y);
    // Along the strip from the chosen box, after it, then before it.
    const step = (alongY ? h : w) * 1.03;
    for (let k = 1; k < 40; k++) {
      for (const d of [k, -k]) {
        const x = alongY ? ref.x : ref.x + d * step;
        const y = alongY ? ref.y + d * step : ref.y;
        if (free(x, y)) return { x, y, w, h };
      }
    }
    // The strip full: over the chosen box, half off it, to move by hand.
    return { x: fitX(ref.x + w / 2), y: fitY(ref.y + h / 2), w, h };
  }

  /** The + key on the split page: a new box, chosen. */
  function addFrame() {
    if (source === 'holder' && holder) {
      const across = acrossMm(filmFormat);
      const px = holder.dpi / 25.4;
      const first = { w: (across * shapeOf(filmFormat) * px) / holder.width, h: (across * px) / holder.height };
      const near = frame ?? undefined;
      const b = placeBox(frames, near, first, false, filmView);
      frames.push({ ...b, id: nextId++, strip: near?.strip ?? frames[frames.length - 1]?.strip ?? 1, keep: true });
      currentFrame = frames[frames.length - 1].id;
    } else if (source === 'files' && file) {
      const it = file;
      // No resolution: as tall as most of the strip, the Format's shape.
      const { width: W, height: H } = it.info;
      const short = Math.min(W, H) * 0.9;
      const along = short * shapeOf(filmFormat);
      const first = tall ? { w: short / W, h: along / H } : { w: along / W, h: short / H };
      const b = placeBox(it.frames, part ?? undefined, first, tall, { x: 0, y: 0, w: 1, h: 1 });
      it.frames.push({ ...b, id: nextId++, strip: 1, keep: true });
      currentPart = it.frames[it.frames.length - 1].id;
    }
  }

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
      // A frame of the file, on Frame; else the whole file. With its boxes
      // on it (its split page), at its own Turn: lying down as it opened,
      // and turning with Turn.
      const p = view === 'frame' ? part : null;
      const area = p ? api.areaOf(p) : null;
      const s = $state.snapshot(shownSettings);
      if (onFileBoxes) s.flip = false;
      const roll = fileRollOf(shownSettings);
      const key = `d${id}:${p ? p.id : onFileBoxes ? `boxes${s.turns}` : ''}`;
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

  // The holder's split page shows every frame as its positive, in place
  // (the contact render), whenever the boxes or their settings change.
  let contactUrl = $state<string | null>(null);
  let contactSerial = 0;
  $effect(() => {
    if (source !== 'holder' || !holder || view === 'frame' || scan?.job) return;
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
  /** The holder's picture for its split page: the contact render once
   *  there is one, the scan until then. */
  const holderSrc = $derived(
    holder ? (contactUrl && contactSerial === holder.serial ? contactUrl : api.holderImageUrl(holder.serial)) : '',
  );

  // The shown frame's histogram, from its render.
  let hist = $state<Histogram | null>(null);
  $effect(() => {
    const blob = frameBlob;
    if (!blob || asIs) {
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
    const on = showClipped && pictureView && !asIs && !cropping;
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
    } else if (view === 'frame' && file?.frames.length) {
      // The frames of the shown file.
      const list = partsOf(file);
      const next = list[list.findIndex((f) => f.id === currentPart) + by];
      if (next) currentPart = next.id;
    } else {
      // The file's page, or a file that is one picture: the file before
      // or after in its folder.
      stepFile(by < 0 ? prevFile : nextFile);
    }
  }

  /** Whether there is a frame before and after the one shown, for the
   *  arrows on its edges (a file's own neighbours are in the caption box). */
  const neighbours = $derived.by(() => {
    if (source === 'files' && (view === 'split' || !file?.frames.length)) return { prev: false, next: false };
    const list = source === 'holder' ? ordered.map((f) => f.id) : file ? partsOf(file).map((f) => f.id) : [];
    const i = list.indexOf((source === 'holder' ? currentFrame : currentPart) ?? -1);
    return { prev: i > 0, next: i >= 0 && i < list.length - 1 };
  });

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    // Text fields and dialogs keep their own keys, undo included.
    if (t.closest('input:not([type=range]), dialog, textarea')) return;
    const mod = e.ctrlKey || e.metaKey;
    // Document mode has its own few keys, and no undo.
    if (docStage) {
      if (mod || e.altKey) return;
      if (e.key === 'o') openDialog.show();
      else if (!docEl?.key(e.key)) return;
      e.preventDefault();
      return;
    }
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
    const onPart = source === 'files' && !!part;
    if (e.key === 'ArrowRight') step(1);
    else if (e.key === 'ArrowLeft') step(-1);
    else if (e.key === '1') setView('split');
    else if (e.key === '2') setView('frame');
    else if (e.key === 'o') openDialog.show();
    else if (e.key === 'p' && source === 'holder' && (picked || holder)) void startPreview();
    else if (e.key === 'b') picking = !picking;
    else if (e.key === 'a' && (holderSplit || onFileBoxes)) addFrame();
    else if (e.key === 'z' && view === 'frame') zoomFrame?.toggleZoom();
    else if (e.key === 'r') rotate(1);
    else if (e.key === 'R') rotate(-1);
    else if (e.key === 'k' && includeTarget) setKeep(true);
    else if (e.key === 'K' && (holder || files.length)) includeAll(true);
    else if (e.key === 'X' && (holder || files.length)) includeAll(false);
    else if (e.key === 'l' && cropping) lock = !lock;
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
      return { line: holder ? `${frames.length} frame${frames.length === 1 ? '' : 's'}, ${kept} to scan` : '', bad: false };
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
      ? view === 'split'
        ? scopeStrip !== null
          ? `Strip ${scopeStrip}`
          : 'Holder'
        : frame
          ? `Frame ${label(frame, frames, reversed)}`
          : ''
      : file
        ? view === 'frame' && part
          ? `${file.info.name}, frame ${partsOf(file).indexOf(part) + 1}`
          : file.info.name
        : '',
  );

  /** The holder's split page: Adjust edits the roll, or one strip chosen
   *  by the tabs at its top (when there is more than one). */
  const holderSplit = $derived(source === 'holder' && view === 'split' && !!holder);
  const tabs = $derived(holderSplit && strips.length > 1);

  /** Previous and next file, in the caption box: a file's page, except
   *  among the frames cut from it (they have their own, on the frame). */
  const fileSteps = $derived(source === 'files' && !!file && (view === 'split' || !file.frames.length));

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
          ? `Strip ${scopeStrip ?? ''}`
          : 'This file'
        : source === 'holder' || !file
          ? frame
            ? `Frame ${label(frame, frames, reversed)}`
            : ''
          : part
            ? `Frame ${partsOf(file).indexOf(part) + 1}`
            : 'This file',
  );
</script>

<!-- Add's mark: a plus inside four rounded corner marks (Lucide's
     "scan" corners, as the top bar's Scan key and the icon), so it reads as
     "add a frame". -->
<!-- The start: an empty scanner page, film or glass, first asks what is
     on the scanner, or for a file: three tiles, alike. A scanner tile sets
     Document mode as picked; then the page offers its preview, and Open
     File stays under it. -->
{#snippet start()}
  {#if !picked}
    <div class="start">
      <button class="choice raised" onclick={() => startWith(false)} title="Film in the holder">
        <Film size={32} strokeWidth={1.75} /><span>Film holder</span>
      </button>
      <button class="choice raised" onclick={() => startWith(true)} title="Pages and prints on the glass">
        <FileText size={32} strokeWidth={1.75} /><span>Document</span>
      </button>
      <!-- A file is the third way in, as much as a scan is. -->
      <button class="choice raised" onclick={() => openDialog.show()} title="Open a negative, a picture or a project (O)">
        <FolderOpen size={32} strokeWidth={1.75} /><span>Open File</span>
      </button>
    </div>
  {:else if doc}
    <button class="button primary" onclick={() => docEl?.preview()} disabled={!!scan?.job}>Preview the glass</button>
  {:else}
    <button class="button primary" onclick={startPreview} disabled={!!scan?.job}>Preview the holder</button>
  {/if}
  {#if picked}
    <button class="button open" onclick={() => openDialog.show()} title="Open a negative, a picture or a project (O)"
      ><FolderOpen size={18} strokeWidth={1.75} />Open File</button
    >
  {/if}
{/snippet}

{#snippet addMark()}
  <svg width="48" height="48" viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"
    stroke-linecap="round" aria-hidden="true">
    <path d="M10 16v-3a3 3 0 0 1 3-3h3M32 10h3a3 3 0 0 1 3 3v3M38 32v3a3 3 0 0 1-3 3h-3M16 38h-3a3 3 0 0 1-3-3v-3" />
    <path d="M24 18v12M18 24h12" stroke-width="2" />
  </svg>
{/snippet}

<svelte:window {onkeydown} />

<div class="app">
  <TopBar
    side={source === 'files' ? 'file' : 'scanner'}
    count={docStage ? docCount : source === 'holder' ? (holder && !scan?.job ? kept : 0) : exporting ? 0 : toExport}
    action={source === 'files' || (docStage && docExport) ? 'export' : 'scan'}
    onscan={docStage ? () => docEl?.openSheet() : source === 'files' ? openExport : openSheet}
    onsettings={() => naming.show()}
    onopen={() => openDialog.show()}
    onscanner={toScanner}
    busy={!!scan?.job}
    progress={scan?.progress ?? 0}
    {doc}
    picked={!atStart}
    ondoc={setDoc}
  />

  <main
    class="bench"
    class:expanded={place === 'expanded'}
    class:down={place === 'down'}
    class:grabbing={dragShare !== null}
    class:doc={docStage}
    class:bare={atStart}
    style:grid-template-rows={docStage || atStart ? null : dragRows}
  >
    <!-- Always there, drawn only in Document mode: its boxes, and a page
         opened in it, wait while Film shows. -->
    <DocumentStage bind:this={docEl} active={docStage} {scan} {profile} bind:cfg={scanCfg} bind:count={docCount} bind:exporting={docExport} bind:shown={docShown}
      onstarted={() => void poll()} {addMark} {start} {picked} onpick={(taken, onadd) => openDialog.pick(taken, onadd)} />
    {#if !docStage}
    <!-- The view bar: the two pages, and undo. -->
    <nav class="viewbar" aria-label="Views">
      <!-- At the start only Preview shows (resting): the rest means
           nothing yet. -->
      {#if !atStart}
      <div class="segmented views">
        <button class:on={view === 'split'} onclick={() => setView('split')} disabled={source === 'files' && !file}
          title={source === 'holder' ? 'The holder: find, fix and convert the frames (1)' : 'The file: find, fix and convert its frames (1)'}
          >{source === 'holder' ? 'Holder' : 'File'}</button
        >
        <button class:on={view === 'frame'} onclick={() => setView('frame')}
          disabled={source === 'holder' ? !frame : !file || (file.frames.length > 0 && !part)}
          title="One frame: adjust it (2)">Frame</button
        >
      </div>
      {/if}
      {#if source === 'holder'}
        <PreviewKey off={!picked && !holder} busy={!!scan?.job} writing={scan?.phase === 'writing'} progress={scan?.progress ?? 0} onpreview={startPreview} oncancel={() => api.cancel()}
          title="Preview the holder (P)" />
      {:else}
        <span class="grow"></span>
      {/if}
      {#if !atStart}
      <button {@attach tip} class="icon-btn" onclick={undo} disabled={!past.length} title="Undo (Ctrl+Z)" aria-label="Undo"
        ><Undo2 size={20} strokeWidth={1.75} /></button
      >
      <button {@attach tip} class="icon-btn" onclick={redo} disabled={!future.length} title="Redo (Ctrl+Shift+Z)" aria-label="Redo"
        ><Redo2 size={20} strokeWidth={1.75} /></button
      >
      {/if}
    </nav>

    <section
      class="stage"
      class:topped
      aria-label={view === 'frame' ? 'Frame' : source === 'holder' ? 'Holder' : 'File'}
    >
      {#if topped}
        <!-- The caption box: what is shown, then what is going on; a file's
             previous and next in its folder. Over the picture, frosted. -->
        <div class="caption">
          {#if fileSteps}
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
          {#if fileSteps}
            <button class="step" onclick={() => stepFile(nextFile)} disabled={!nextFile}
              title={nextFile ? `The file after: ${nextFile.name}` : 'No file after this one'} aria-label="The file after"
              ><ChevronRight size={16} strokeWidth={1.75} /></button
            >
          {/if}
        </div>
      {/if}
      {#if !pictureView}
        <!-- The split page: the holder, or a file cut into frames. -->
        {#if source === 'holder' && scan?.job}
          <div class="fit">
            <LiveScan status={scan} fit="100cqh" areaMm={profile?.film_area_mm} />
          </div>
          <div class="under words">
            {#if scan.job === 'scan' && scan.phase !== 'warming'}
              <p class="say">{scan.phase === 'writing' ? 'Writing the files' : 'Scanning the frames'}</p>
              {#if scan.files.length}<p class="dim">{scan.files[scan.files.length - 1]}</p>{/if}
            {:else if scan.phase === 'warming'}
              <!-- The lamp chip says it is warming up; here, how long. -->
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
              view={filmView}
              zoomable
              resetKey={holder.serial}
              draw
              include
              fit="100cqh"
              {marks}
              {picking}
              {landing}
              {reversed}
              lock
              shape={shapeOf(filmFormat)}
              onpick={pickOnHolder}
              onopen={() => setView('frame')}
            />
          </div>
          {#if picking}<p class="hint">Click clear film: between frames, or the rebate</p>{/if}
          <div class="under">
            <!-- Every frame at once (soft keys: they act rather than hold a
                 state); each box's badge is its own Include. -->
            <div class="deck keys">
              <button class="key text" onclick={() => includeAll(true)} disabled={kept === frames.length}
                title="Include every frame (Shift+K)">All</button
              >
              <button class="key text" onclick={() => includeAll(false)} disabled={kept === 0}
                title="Skip every frame (Shift+X)">None</button
              >
              <span class="gap"></span>
              <button class="key text" onclick={findHolderFrames} disabled={!!scan?.job}
                title="Find the frames again, in place of these (for the Format in Adjust)">Find frames</button
              >
              <span class="gap"></span>
              <button {@attach tip} class="key danger" onclick={deleteFrame} disabled={!frame} title="Remove the chosen box (Delete)"
                aria-label="Remove the chosen box"><Trash2 size={20} strokeWidth={1.75} /></button
              >
            </div>
            <!-- Add, apart from the deck and green: the way to make a box. -->
            <button {@attach tip} class="key call add" onclick={addFrame} title="Add a frame box, the Format's size (A)"
              aria-label="Add a frame box">{@render addMark()}</button
            >
          </div>
        {:else if onFileBoxes && file}
          <!-- A file's split page: its frames on it, as on the holder
               (draw, move, resize, include, remove). -->
          {#if frameUrl}
            <div class="fit">
              <Boxes
                src={frameUrl}
                width={file.info.width}
                height={file.info.height}
                bind:frames={file.frames}
                bind:current={currentPart}
                zoomable
                resetKey={file.info.id}
                turns={file.settings.turns}
                numberTurns={file.rest}
                reversed={{ 1: endOver(file) }}
                draw
                include
                verb="Export"
                oneStrip
                fit="100cqh"
                marks={partMarks}
                {picking}
                lock
                shape={shapeOf(filmFormat)}
                onpick={pickOnFile}
                onopen={() => setView('frame')}
              />
            </div>
          {:else}
            <p class="empty">Rendering...</p>
          {/if}
          {#if picking}<p class="hint">Click clear film: between frames, or the rebate</p>{/if}
          <div class="under">
            <div class="deck keys">
              <button class="key text" onclick={() => includeAll(true)} disabled={includeCount.kept === includeCount.all}
                title="Include every frame of the file (Shift+K)">All</button
              >
              <button class="key text" onclick={() => includeAll(false)} disabled={includeCount.kept === 0}
                title="Skip every frame of the file (Shift+X)">None</button
              >
              <span class="gap"></span>
              <button class="key text" onclick={findFileFrames} title="Find the frames again, in place of these">Find frames</button>
              <span class="gap"></span>
              <button {@attach tip} class="key danger" onclick={deletePart} disabled={!part} title="Remove the chosen box (Delete)"
                aria-label="Remove the chosen box"><Trash2 size={20} strokeWidth={1.75} /></button
              >
            </div>
            <!-- Add, apart from the deck and green: the way to make a box. -->
            <button {@attach tip} class="key call add" onclick={addFrame} title="Add a frame box, the Format's size (A)"
              aria-label="Add a frame box">{@render addMark()}</button
            >
          </div>
        {:else}
          <div class="empty">
            {#if scan?.job || opening}<p class="say">{scan?.job ? 'Previewing...' : 'Reading the file...'}</p>{/if}
            {#if failure && source === 'holder'}<p class="err" role="alert">{failure}</p>{/if}
            {#if source === 'holder'}
              {@render start()}
            {:else}
              <div class="actions">
                <button class="button primary" onclick={() => openDialog.show()}>Open a negative</button>
              </div>
            {/if}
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
        <!-- The Frame page: one frame, as large as fits; or, cropping, its
             box on the holder. (A file that is one picture shows here on
             its split page too, to find frames in.) -->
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
          {:else if frameUrl}
            <!-- The picture, zoomable; held, it shows before the adjustments.
                 Over it, where it clips (from the histogram). -->
            <ZoomFrame
              bind:this={zoomFrame}
              src={frameUrl}
              held={asIs ? null : currentDefault}
              overlay={clipUrl}
              alt={shownLabel}
              {picking}
              reset={source === 'holder' ? currentFrame : `${currentFile}:${view === 'frame' ? currentPart : ''}`}
              onhold={(on) => (holding = on && !asIs)}
              onpick={pickOnFrame}
              onstep={step}
            />
          {/if}
        </div>
        {#if picking && !cropping}<p class="hint">Click the film base: clear film between frames, or the rebate</p>{/if}
        <div class="under">
          <div class="deck keys">
            {#if view === 'split'}
              <!-- A file that is one picture, on its split page: cut it. -->
              <button class="key text" onclick={findFileFrames} title="Find the frames along this strip, to cut it into pictures"
                >Find frames</button
              >
            {:else}
              {#if includeTarget}
                <!-- Include is a hardware key (style C): its light is on while
                     Scan (or Export) takes the frame. K includes, X skips. -->
                <button class="hk include" class:on={includeTarget.keep} onclick={() => setKeep(!includeTarget!.keep)}
                  title={includeTarget.keep
                    ? `Included: ${source === 'holder' ? 'Scan' : 'Export'} takes it. Press to skip it (X)`
                    : 'Skipped. Press to include it (K)'}
                  aria-pressed={includeTarget.keep}><i class="led"></i>Include</button
                >
                <span class="gap"></span>
              {/if}
              {#if source === 'holder' && frame}
                {#if cropping}
                  <!-- Ratio, only while cropping: its light on while resizing
                       keeps the Format's shape (L). Done ends the crop. -->
                  <button class="hk ratio" class:on={lock} onclick={() => (lock = !lock)} aria-pressed={lock}
                    title={lock ? `Resizing keeps the ${formatLabel} shape. Press to resize freely (L)` : `Resizing is free. Press to keep the ${formatLabel} shape (L)`}
                    ><i class="led"></i>Ratio</button
                  >
                  <button class="key text call" onclick={() => (cropping = false)} title="Done cropping (C, Escape)">Done</button>
                {:else}
                  <button {@attach tip} class="key" onclick={startCrop} title="Fine-tune the frame's edges (C)"><Crop size={20} strokeWidth={1.75} /></button>
                {/if}
                <span class="gap"></span>
                <button {@attach tip} class="key danger" onclick={deleteFrame} title="Remove this box (Delete)"><Trash2 size={20} strokeWidth={1.75} /></button>
              {/if}
              {#if source === 'files' && file?.info.project}
                <!-- A project saves over itself, after asking. -->
                <button {@attach tip} class="key" onclick={askSave} title="Save the project (Ctrl+S)" aria-label="Save the project"
                  ><Save size={20} strokeWidth={1.75} /></button
                >
              {/if}
              {#if source === 'files' && part}
                <button {@attach tip} class="key danger" onclick={deletePart} title="Remove this frame (Delete)"><Trash2 size={20} strokeWidth={1.75} /></button>
              {/if}
            {/if}
          </div>
        </div>
      {:else}
        <p class="empty">
          {source === 'holder' ? (holder ? 'Choose a frame on the holder' : 'The preview shows here') : file ? 'Rendering...' : 'Open a negative to see it here'}
        </p>
      {/if}

    </section>
    {/if}

    <!-- A well (depth.css): its header and the frame's foot cast the shade
         over what scrolls. -->
    <aside class="panel well-frame">
      <!-- RX-UI: in rx-ui 0.2.3 as Handle.svelte and rx-ui/pane; replace
           this and grabDown, grabMove, grabUp, tapHandle. -->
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
      <!-- Its header stays put, as photoRx's Raw toolbox's: what Adjust edits
           is always in sight. On the holder's split page, the roll or one
           strip: tabs when the holder has more than one; elsewhere the
           level's chip. -->
      <div class="head lip">
        <h2 class="section-label">Adjust</h2>
        {#if tabs}
          <div class="segmented scopes" role="radiogroup" aria-label="What Adjust edits">
            <button role="radio" aria-checked={scopeStrip === null} class:on={scopeStrip === null} onclick={() => (scope = 0)}
              title="Every strip and frame">Roll</button
            >
            {#each strips as n (n)}
              <button role="radio" aria-checked={scopeStrip === n} class:on={scopeStrip === n} onclick={() => (scope = n)}
                title="Strip {n} and its frames: its own film, turn and flip">Strip {n}</button
              >
            {/each}
          </div>
        {:else if shownSettings || holderSplit}
          <span class="scope" class:roll={target === 'roll'}>{scopeLabel}</span>
        {/if}
      </div>
      <div class="panel-body scroll-well">
        <div class="card">
          {#if shownSettings || holderSplit}
            {#if target === 'roll'}
              <p class="sub">Every strip and frame; carries to the next holder load</p>
              <Adjust bind:settings={rolls.holder} level="roll" {used} {hist} bind:showClipped bind:picking bind:format={filmFormat} />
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
              {#if target === 'strip' && scopeStrip !== null && stripSettings[scopeStrip]}
                <Adjust bind:settings={stripSettings[scopeStrip]} {parent} marks={ownLeaves} level="strip" {used} {hist} bind:showClipped bind:picking />
              {:else if frame}
                <Adjust bind:settings={frameSettings[frame.id]} {parent} marks={ownLeaves} level="frame" {used} {hist} bind:showClipped bind:picking />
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
              <Adjust bind:settings={file.partSettings[part.id]} {parent} marks={ownLeaves} level="frame" files {used} {hist} bind:showClipped bind:picking />
            {:else if file}
              <!-- The file: the whole of it, or every frame cut from it. Its
                   Format is the frames' size, for Find frames. -->
              <p class="sub">{file.frames.length ? 'The file and its frames' : 'The whole file'}</p>
              <Adjust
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
  start={scanCfg?.folder}
  onopen={(path) => void openPath(path)}
/>
<AskDialog bind:this={ask} />
<ScanSheet bind:this={sheet} dpis={profile?.dpis} onstarted={scanStarted} onnaming={() => naming.show()} onsettings={(s) => (scanCfg = s)} />
<NamingDialog
  bind:this={naming}
  onsaved={(s) => {
    scanCfg = s;
    sheet.renumber(s);
  }}
/>
<SaveDialog bind:this={saveDialog} onsave={saveFile} />
<ExportSheet bind:this={exportSheet} onstatus={exported} />

<style>
  .app {
    height: 100%;
    display: grid;
    /* The bar's row includes the status bar's height in a home-screen app.
       The bar itself is fixed (TopBar.svelte); the row holds its place. */
    grid-template-rows: calc(var(--bar-h) + env(safe-area-inset-top)) minmax(0, 1fr);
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
    margin: var(--row-room) 0;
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
  .grow {
    flex: 1;
  }

  /* ---- The stage ---- */
  /* Pictures sit on neutral gray, never on the warm Gruvbox background. */
  .stage {
    grid-area: stage;
    margin-bottom: 12px;
    --under: var(--stage);
    background: var(--stage);
    box-shadow: var(--raised);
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
  /* The start isn't dimmed as the empty page's words are. */
  .empty:has(.start) {
    opacity: 1;
  }
  /* The start: three tiles, what is on the scanner or a file. */
  .start {
    display: flex;
    justify-content: center;
    gap: 12px;
    /* Three 140px tiles; on a phone they share the stage's width (the
       empty page shrinks to its content, so a percentage can't say it). */
    width: 444px;
    max-width: calc(100vw - 40px);
    margin-bottom: 4px;
  }
  .choice {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 10px;
    flex: 0 1 140px;
    min-width: 0;
    height: 120px;
    padding: 0 6px;
    text-align: center;
    border-radius: var(--radius-lg);
    color: var(--fg);
    font-weight: 600;
  }
  /* A big key (.raised), lighter than the stage: the deck's color, bare. */
  .choice {
    --under: var(--deck);
    --face: transparent;
  }
  .choice :global(svg) {
    color: var(--accent);
  }
  @media (hover: hover) {
    .choice:not(:disabled):hover {
      --face: transparent;
      outline: 2px solid var(--accent);
    }
  }
  .choice:focus-visible {
    --face: transparent;
    outline: 2px solid var(--accent);
  }
  .button.open {
    display: inline-flex;
    align-items: center;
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
  /* The picture starts below the caption box, so it never covers it. */
  .stage.topped .fit,
  .stage.topped .pic {
    margin-top: 64px;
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
    align-items: center;
    gap: 10px;
    padding: 0 12px 14px;
  }
  /* Add, a green key on its own beside the deck, a little larger. */
  .key.add {
    width: 48px;
    height: 48px;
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
  /* Include and Ratio, as tall as the soft keys beside them. */
  .hk.include,
  .hk.ratio {
    min-width: 52px;
    height: 40px;
  }
  /* All and None: soft keys with a word rather than an icon. */
  .key.text {
    width: auto;
    padding: 0 11px;
    font-size: 0.82rem;
    font-weight: 600;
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
    position: relative;
    min-height: 0;
    margin-top: -12px; /* up to the bar, through the bench's padding */
    border-left: var(--hairline);
    display: flex;
    flex-direction: column;
  }
  /* The header casts the upper shade, not the frame. */
  .panel::before {
    content: none;
  }
  .panel-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--fill-strong) transparent;
    padding: 12px;
    display: grid;
    gap: 12px;
    align-content: start;
  }
  /* The sheet's grabber: phones only. */
  .handle {
    display: none;
  }
  .card {
    --under: var(--card);
    background: var(--card);
    box-shadow: var(--raised);
    border-radius: var(--radius-lg);
    padding: 12px 14px;
  }
  /* As photoRx's Raw toolbox's. The tabs share its row, or take their own
     when there are too many strips for it. */
  .head {
    flex: none;
    position: relative; /* its shade falls over the settings */
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 12px;
    min-height: 38px;
    padding: 12px 12px 8px 16px;
    --under: var(--bg);
    background: var(--bg);
  }
  .head h2 {
    font-family: var(--font);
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
  /* Roll | Strip 1 | Strip 2, at Adjust's top on the holder's split page. */
  .scopes {
    flex: 1 1 auto;
    max-width: 100%;
  }
  .scopes button {
    font-size: 0.85rem;
    white-space: nowrap;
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

  /* Phones and narrow windows, by width alone as in photoRx and glitchRx (a
     phone on its side has the desktop's layout): the panel is a bottom
     sheet under the stage (glitchRx's), resting, pulled up, or down to its grabber.
     The rows animate between places; the drag sets them inline. */
  @media (max-width: 760px) {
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
      z-index: 2;
      display: flex;
      flex-direction: column;
      overflow: hidden;
      border-left: 0;
      margin: calc(-8px - var(--radius-lg)) -8px 0;
      padding: 0;
      border-radius: var(--radius-lg) var(--radius-lg) 0 0;
      background: var(--bg);
      /* Over the stage: the raised rim, its shadow falling up. */
      box-shadow:
        var(--rims),
        0 -4px 20px rgb(0 0 0 / 0.25);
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
      padding: 8px 8px calc(12px + env(safe-area-inset-bottom));
      transition: opacity 0.25s;
    }
    /* Under the grabber, whose height is room enough. */
    .head {
      padding: 0 8px 8px 12px;
    }
    /* Down to its grabber: the rest fades away, the shades with it. */
    .head,
    .panel::after {
      transition: opacity 0.25s;
    }
    .bench.down .panel::after {
      opacity: 0;
    }
    .bench.down .head,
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

  /* The narrowest phones: the deck and + give up a little, so both fit. */
  @media (max-width: 359px) {
    .under {
      gap: 6px;
      padding-inline: 6px;
    }
    .keys {
      padding-inline: 7px;
      gap: 4px;
    }
    .keys .gap {
      width: 0;
    }
    .key.text {
      padding: 0 6px;
      white-space: nowrap;
    }
  }

  /* Document mode, and the start: the stage takes the panel's room
     (nothing to adjust). */
  .bench.doc,
  .bench.bare {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-areas: 'views' 'stage';
    padding-right: 12px;
  }
  .bench.doc .panel,
  .bench.bare .panel {
    display: none;
  }
  @media (max-width: 760px) {
    .bench.doc,
    .bench.bare {
      padding: 8px 8px 0;
    }
  }
</style>
