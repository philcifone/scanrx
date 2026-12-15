<!-- ScanRx's one screen, the Bench (SPEC 8; docs/options/main-screen option
     A, docs/options/frames option A with C's crop): the holder preview or
     the open files across the top, the frame view below on a neutral gray
     stage, and a panel at the right for the scanner and Adjust.

     Settings come in levels (lib/roll.ts): the roll, each strip, each
     frame. Each level follows the one above it, except for settings it has
     of its own; Adjust edits any of them. The holder's frames and the open
     files are two rolls (files have no strips). The server is told a
     frame's settings with every render, so it keeps only the pictures. -->
<script lang="ts">
  import {
    ArrowLeftRight,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Crop,
    Pipette,
    SquareSplitHorizontal,
    Trash2,
    X,
  } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import Adjust from './components/Adjust.svelte';
  import Boxes, { label, type FrameBox } from './components/Boxes.svelte';
  import LiveScan from './components/LiveScan.svelte';
  import NamingDialog from './components/NamingDialog.svelte';
  import WarmBulb from './components/WarmBulb.svelte';
  import ScanSheet from './components/ScanSheet.svelte';
  import OpenDialog from './components/OpenDialog.svelte';
  import TopBar from './components/TopBar.svelte';
  import * as api from './lib/api';
  import { tip } from './lib/hold';
  import { advance, parseRange } from './lib/names';
  import { follow, own, unturn } from './lib/roll';
  import { defaultSettings, type DocInfo, type HolderInfo, type ScannerStatus, type ScanSettings, type Settings } from './lib/types';

  type Source = 'holder' | 'files';

  // ---- The two rolls: the holder's frames and the open files -------------

  let source = $state<Source>('holder');
  let rolls = $state<Record<Source, Settings>>({ holder: defaultSettings(), files: defaultSettings() });

  /** The holder preview, its frames, and each frame's settings by id. */
  let holder = $state<HolderInfo | null>(null);
  let frames = $state<FrameBox[]>([]);
  let frameSettings = $state<Record<number, Settings>>({});
  /** Each strip's settings, by its number (1 at the top). */
  let stripSettings = $state<Record<number, Settings>>({});
  let currentFrame = $state<number | null>(null);

  /** An open file and its settings. */
  interface FileItem {
    info: DocInfo;
    settings: Settings;
  }
  let files = $state<FileItem[]>([]);
  let currentFile = $state<number | null>(null);

  /** The frames in reading order: by strip, then along it. */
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

  /** The settings of what the frame view shows. */
  const shownSettings = $derived(
    source === 'holder' ? (frame ? frameSettings[frame.id] : null) : (file?.settings ?? null),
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
  const before: Record<Source, Settings> = { holder: defaultSettings(), files: defaultSettings() };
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

  /** Frames with settings of their own, for the dot on the strip. */
  const marks = $derived(
    Object.fromEntries(
      frames.map((f) => [f.id, frameSettings[f.id] ? own(frameSettings[f.id], parentOf(f)).length > 0 : false]),
    ),
  );

  /** The holder (or files) view folded away to a bar, to give the frame
   *  view its room; remembered in this browser. */
  let folded = $state(localStorage.getItem('scanrx.folded') === '1');
  $effect(() => {
    if (folded) localStorage.setItem('scanrx.folded', '1');
    else localStorage.removeItem('scanrx.folded');
  });

  /** Ratio: resizing a box keeps its shape; remembered in this browser. On
   *  until turned off, since a frame's shape is the camera's. */
  let lock = $state(localStorage.getItem('scanrx.ratio') !== 'free');
  $effect(() => {
    if (lock) localStorage.removeItem('scanrx.ratio');
    else localStorage.setItem('scanrx.ratio', 'free');
  });

  /** Adjust edits the roll, the showing frame's strip, or the frame.
   *  Open files have no strips: there, Strip means the file. */
  let chosenTarget = $state<'roll' | 'strip' | 'frame'>('roll');
  const target = $derived(source === 'files' && chosenTarget === 'strip' ? 'frame' : chosenTarget);

  /** The settings Adjust and the deck's keys change now. */
  function edited(): Settings | null {
    if (target === 'roll') return rolls[source];
    if (target === 'strip') return frame ? (stripSettings[frame.strip] ?? null) : null;
    return shownSettings;
  }

  /** What the edited level follows, for its dots and "Back to". */
  const parent = $derived(
    target === 'roll'
      ? null
      : target === 'strip'
        ? rolls.holder
        : source === 'holder'
          ? frame
            ? parentOf(frame)
            : null
          : rolls.files,
  );
  const ownLeaves = $derived.by(() => {
    const s = edited();
    return s && parent ? own(s, parent) : [];
  });

  /** Drop the edited level's own settings: it follows its parent again. */
  function backToParent() {
    if (!parent) return;
    const copy = structuredClone($state.snapshot(parent));
    if (target === 'strip' && frame) stripSettings[frame.strip] = copy;
    else if (source === 'holder' && frame) frameSettings[frame.id] = copy;
    else if (file) file.settings = copy;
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
  }

  async function startPreview() {
    if (scan?.job) return;
    failure = null;
    source = 'holder';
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
      frames.map((f) => ({ ...f, settings: frameSettings[f.id] })),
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

  onMount(() => {
    api.scanSettings().then(
      (s) => {
        setRollFilm(s.film);
        scanCfg = s;
      },
      () => {},
    );
    void poll();
  });

  // ---- The phone's bottom sheet ----------------------------------------------
  //
  // glitchRx's (App.svelte there): on an upright phone the panel is a sheet
  // under the frame view. Its grabber follows the finger, the frame view
  // growing or shrinking with it; on release it eases to the nearest of
  // three places: pulled up, resting, or down to just its grabber. A tap
  // pulls it up or lets it back down; from down, it brings it back.
  //
  // Places are the frame view's share of the frame view and sheet together,
  // in fr out of 100, which is how the rows are written in the styles.

  type Place = 'expanded' | 'normal' | 'down';
  // With the holder folded away there is more room, and the frame keeps a
  // good part of it even with the sheet pulled up.
  const SHARES: Record<'open' | 'folded', Record<Place, number>> = {
    open: { expanded: 22, normal: 52, down: 100 },
    folded: { expanded: 40, normal: 58, down: 100 },
  };
  const SHARE = $derived(SHARES[folded ? 'folded' : 'open']);
  const ORDER: Place[] = ['expanded', 'normal', 'down'];
  const SWIPE = 36;
  const TAP = 6;
  let place = $state<Place>('normal');
  let grab: { y: number; from: Place; share: number; span: number } | null = null;
  /** The frame view's share while a finger drags the sheet. */
  let dragShare = $state<number | null>(null);

  function grabDown(e: PointerEvent) {
    const handle = e.currentTarget as HTMLElement;
    const frameBox = document.querySelector('.bench > .frame')?.getBoundingClientRect();
    const sheetBox = handle.closest('.panel')?.getBoundingClientRect();
    if (!frameBox || !sheetBox) return;
    const span = frameBox.height + sheetBox.height;
    grab = { y: e.clientY, from: place, share: (frameBox.height / span) * 100, span };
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

  /** Open files one after another, so each shows as soon as it is read.
   *  Each starts with the files' roll. */
  async function openPaths(paths: string[]) {
    failure = null;
    opening += paths.length;
    source = 'files';
    for (const path of paths) {
      try {
        const info = await api.open(path);
        files.push({ info, settings: structuredClone($state.snapshot(rolls.files)) });
        currentFile ??= info.id;
      } catch (e) {
        failure = `${path.split('/').pop()}: ${e instanceof Error ? e.message : e}`;
      } finally {
        opening -= 1;
      }
    }
  }

  function closeFile(id: number) {
    const i = files.findIndex((it) => it.info.id === id);
    if (i < 0) return;
    files.splice(i, 1);
    void api.close(id);
    if (currentFile === id) currentFile = files[Math.min(i, files.length - 1)]?.info.id ?? null;
  }

  // ---- Frame keys -------------------------------------------------------------

  /** Show the negative as it is, rather than converted. */
  let showNegative = $state(false);
  /** Negative and positive side by side. */
  let split = $state(false);
  /** Picking the film base: the next click on the frame or the holder. */
  let picking = $state(false);
  /** The Crop view: the frame's box, zoomed in on the holder. */
  let cropping = $state(false);
  /** The Crop view's part of the holder, fixed while it is open so the
   *  view holds still as the box's edges move. */
  let cropView = $state({ x: 0, y: 0, w: 1, h: 1 });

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
    cropping = true;
  }

  // Another frame, or another source, ends the crop.
  $effect(() => {
    void currentFrame;
    void source;
    untrack(() => (cropping = false));
  });

  function rotate() {
    const s = edited();
    if (s) s.turns = (s.turns + 1) % 4;
  }

  function setKeep(keep: boolean) {
    if (frame) frame.keep = keep;
  }

  function deleteFrame() {
    if (!frame) return;
    const i = ordered.findIndex((f) => f.id === frame.id);
    const id = frame.id;
    frames = frames.filter((f) => f.id !== id);
    delete frameSettings[id];
    const rest = ordered.filter((f) => f.id !== id);
    currentFrame = rest[Math.min(i, rest.length - 1)]?.id ?? null;
  }

  /** The film base from a point of the holder (shares of it). */
  async function pickOnHolder(x: number, y: number) {
    picking = false;
    const s = edited();
    if (!s) return;
    s.conversion.base = await api.holderBase(x, y);
  }

  /** The film base from a click on the frame view's picture. */
  async function pickOnFrame(e: MouseEvent) {
    if (!picking || !shownSettings) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const [u, v] = unturn(
      (e.clientX - r.left) / r.width,
      (e.clientY - r.top) / r.height,
      shownSettings.turns,
      shownSettings.flip,
    );
    if (source === 'holder' && frame) {
      await pickOnHolder(frame.x + u * frame.w, frame.y + v * frame.h);
    } else if (file) {
      picking = false;
      const s = edited();
      if (s) s.conversion.base = await api.sampleBase(file.info.id, u, v, file.settings.conversion.source_gamma);
    }
  }

  // ---- Rendering --------------------------------------------------------------

  let frameUrl = $state<string | null>(null);
  let negativeUrl = $state<string | null>(null);
  let rendering = $state(false);

  /** One render in flight at a time; a change while it runs is rendered
   *  when it returns, so a moving slider or box never queues a backlog. */
  let inFlight = false;
  let pending: (() => Promise<void>) | null = null;

  function schedule(job: () => Promise<void>) {
    pending = job;
    if (!inFlight) void drain();
  }

  async function drain() {
    while (pending) {
      const job = pending;
      pending = null;
      inFlight = true;
      rendering = true;
      try {
        await job();
      } catch (e) {
        failure = e instanceof Error ? e.message : String(e);
      }
      inFlight = false;
    }
    rendering = false;
  }

  /** What the latest render was for, so a late one for another frame is dropped. */
  let shownKey: string | null = null;

  function swap(url: string | null, blob: Blob): string {
    if (url) URL.revokeObjectURL(url);
    return URL.createObjectURL(blob);
  }

  // Render what the frame view shows whenever it or its settings change:
  // a frame (its box too, as it is dragged) or an open file.
  $effect(() => {
    const negative = showNegative;
    const both = split && !negative;
    if (source === 'holder' && frame && shownSettings) {
      const box = $state.snapshot(frame);
      const s = $state.snapshot(shownSettings);
      const key = `f${box.id}`;
      shownKey = key;
      schedule(async () => {
        const blob = await api.renderFrame(box, s, negative);
        const neg = both ? await api.renderFrame(box, s, true) : null;
        if (shownKey !== key) return;
        frameUrl = swap(frameUrl, blob);
        if (neg) negativeUrl = swap(negativeUrl, neg);
      });
    } else if (source === 'files' && file) {
      const id = file.info.id;
      const s = $state.snapshot(file.settings);
      const key = `d${id}`;
      shownKey = key;
      schedule(async () => {
        const blob = await api.render(id, s, negative);
        const neg = both ? await api.render(id, s, true) : null;
        if (shownKey !== key) return;
        frameUrl = swap(frameUrl, blob);
        if (neg) negativeUrl = swap(negativeUrl, neg);
      });
    } else {
      shownKey = null;
      frameUrl = null;
    }
  });

  // ---- Keys -------------------------------------------------------------------

  function step(by: number) {
    if (source === 'holder') {
      const i = ordered.findIndex((f) => f.id === currentFrame);
      const next = ordered[i + by];
      if (next) currentFrame = next.id;
    } else {
      const i = files.findIndex((f) => f.info.id === currentFile);
      const next = files[i + by];
      if (next) currentFile = next.info.id;
    }
  }

  /** Whether there is a frame (or file) before and after the one shown. */
  const neighbours = $derived.by(() => {
    const list = source === 'holder' ? ordered.map((f) => f.id) : files.map((f) => f.info.id);
    const i = list.indexOf((source === 'holder' ? currentFrame : currentFile) ?? -1);
    return { prev: i > 0, next: i >= 0 && i < list.length - 1 };
  });

  // A swipe across the frame on a touch screen steps, as the arrows do:
  // mostly sideways, and far enough not to be a tap.
  let swipeFrom: { x: number; y: number } | null = null;
  function swipeDown(e: PointerEvent) {
    swipeFrom = e.pointerType === 'mouse' || picking || cropping ? null : { x: e.clientX, y: e.clientY };
  }
  function swipeUp(e: PointerEvent) {
    if (!swipeFrom) return;
    const dx = e.clientX - swipeFrom.x;
    const dy = e.clientY - swipeFrom.y;
    swipeFrom = null;
    if (Math.abs(dx) > 50 && Math.abs(dx) > 2 * Math.abs(dy)) step(dx < 0 ? 1 : -1);
  }

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest('input, dialog, textarea') || e.metaKey || e.ctrlKey || e.altKey) return;
    const onHolder = source === 'holder' && frame;
    if (e.key === 'ArrowRight') step(1);
    else if (e.key === 'ArrowLeft') step(-1);
    else if (e.key === 'o') openDialog.show();
    else if (e.key === 'p') void startPreview();
    else if (e.key === 'n') showNegative = !showNegative;
    else if (e.key === 'b') picking = !picking;
    else if (e.key === 'r') rotate();
    else if (e.key === 'k' && onHolder) setKeep(true);
    else if (e.key === 'l' && onHolder) lock = !lock;
    else if (e.key === 'x' && onHolder) setKeep(false);
    else if (e.key === 'c' && onHolder) cropping ? (cropping = false) : startCrop();
    else if ((e.key === 'Delete' || e.key === 'Backspace') && onHolder) deleteFrame();
    else if (e.key === 'Escape') {
      picking = false;
      cropping = false;
    } else return;
    e.preventDefault();
  }

  // ---- The status line --------------------------------------------------------

  const kept = $derived(frames.filter((f) => f.keep).length);
  const status = $derived(
    scan?.job
      ? scan.phase === 'warming'
        ? 'Warming up the lamp...'
        : scan.phase === 'finding'
          ? 'Finding frames...'
          : scan.phase === 'writing'
            ? `Writing the files... ${Math.round(scan.progress * 100)}%`
            : `${scan.job === 'scan' ? 'Scanning the frames' : 'Previewing the holder'}... ${Math.round(scan.progress * 100)}%`
      : scan?.error
        ? scan.error
      : opening > 0
        ? `Reading ${opening} file${opening > 1 ? 's' : ''}...`
        : failure
          ? failure
          : notice
            ? notice
            : source === 'holder' && holder
            ? `${frames.length} frames, ${kept} to scan`
            : files.length
              ? `${files.length} open${file ? `: ${file.info.name}, ${file.info.width} x ${file.info.height}` : ''}`
              : 'Preview the holder, or open negatives to convert them',
  );

  const shownLabel = $derived(
    source === 'holder' ? (frame ? `Frame ${label(frame, frames, reversed)}` : '') : (file?.info.name ?? ''),
  );
</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar
    {status}
    count={source === 'holder' && holder && !scan?.job ? kept : 0}
    dpi={scanCfg?.dpi ?? null}
    onscan={openSheet}
    onsettings={() => naming.show()}
    onopen={() => openDialog.show()}
    onpreview={startPreview}
    oncancel={() => api.cancel()}
    busy={!!scan?.job}
    progress={scan?.progress ?? 0}
  />

  <main
    class="bench"
    class:expanded={place === 'expanded'}
    class:down={place === 'down'}
    class:folded
    class:grabbing={dragShare !== null}
    style:grid-template-rows={dragRows}
  >
    <!-- The top strip: the holder preview with its frames, or the open files. -->
    <section class="strip stage" class:folded aria-label={source === 'holder' ? 'Holder' : 'Open files'}>
      {#if folded}
        <!-- Folded: a bar that says what is there; a tap opens it again. -->
        <button class="unfold" onclick={() => (folded = false)} aria-expanded="false">
          <span
            >{source === 'holder'
              ? scan?.job
                ? 'Holder: the scanner is working'
                : holder
                  ? `Holder: ${frames.length} frame${frames.length === 1 ? '' : 's'}`
                  : 'Holder: no preview yet'
              : `Files: ${files.length} open`}</span
          >
          <ChevronDown size={18} strokeWidth={1.75} />
        </button>
      {:else}
      <!-- Fold the view away (a tab on its bottom edge). -->
      <button class="fold" onclick={() => (folded = true)} aria-expanded="true" aria-label="Hide the {source === 'holder' ? 'holder' : 'files'}"
        title="Hide the {source === 'holder' ? 'holder' : 'files'}"><ChevronUp size={16} strokeWidth={2} /></button>
      {#if holder && files.length}
        <div class="segmented which">
          <button class:on={source === 'holder'} onclick={() => (source = 'holder')}>Holder</button>
          <button class:on={source === 'files'} onclick={() => (source = 'files')}>Files</button>
        </div>
      {/if}
      {#if source === 'holder' && scan?.job}
        <div class="holder-wrap">
          <LiveScan status={scan} fit="26vh" oncancel={() => api.cancel()} />
        </div>
      {:else if source === 'holder' && holder}
        <div class="holder-wrap">
          <Boxes
            src={api.holderImageUrl(holder.serial)}
            width={holder.width}
            height={holder.height}
            bind:frames
            bind:current={currentFrame}
            draw
            fit="26vh"
            {marks}
            {picking}
            {landing}
            {reversed}
            {lock}
            onpick={pickOnHolder}
            ondelete={deleteFrame}
          />
        </div>
        {#if picking}<p class="hint">Click clear film: between frames, or the rebate</p>{/if}
      {:else if source === 'files' && files.length}
        <ul>
          {#each files as it (it.info.id)}
            <li class:cur={it.info.id === currentFile}>
              <button class="thumb" onclick={() => (currentFile = it.info.id)} title={it.info.name}>
                <img src={api.thumbUrl(it.info.id)} alt="" />
                <span class="name">{it.info.name}</span>
              </button>
              <button class="close" onclick={() => closeFile(it.info.id)} aria-label="Close {it.info.name}" title="Close">
                <X size={14} strokeWidth={2} />
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <div class="empty">
          <p>{scan?.job ? 'Previewing...' : opening ? 'Reading...' : 'No preview yet'}</p>
          <div class="actions">
            <button class="button primary" onclick={startPreview} disabled={!!scan?.job}>Preview the holder</button>
            <button class="button" onclick={() => openDialog.show()}>Open negatives</button>
          </div>
        </div>
      {/if}
      {/if}
    </section>

    <!-- One frame, as large as fits; or, cropping, its box on the holder. -->
    <section class="frame stage" aria-label="Frame">
      {#if source === 'holder' && scan?.job}
        <div class="empty">
          {#if scan.job === 'scan' && scan.phase !== 'warming'}
            <p class="say">{scan.phase === 'writing' ? 'Writing the files' : 'Scanning the frames'}</p>
            {#if scan.files.length}<p class="dim">{scan.files[scan.files.length - 1]}</p>{/if}
          {:else if scan.phase === 'warming'}
            <p class="say warm"><WarmBulb size={28} /> The lamp is warming up</p>
            <p class="dim">About 25 seconds before it starts to move. The V600 does this before every scan.</p>
          {:else}
            <p class="say">The frames show here once they are found</p>
          {/if}
        </div>
      {:else if shownSettings && (cropping ? holder && frame : frameUrl)}
        <span class="counter">{shownLabel}{cropping ? ': drag the edges' : ''}{#if rendering}<i class="working" title="Rendering"></i>{/if}</span>
        <!-- The swipe is a touch shortcut; the arrows and keys are the way in. -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="pic" class:picking class:crop={cropping} onpointerdown={swipeDown} onpointerup={swipeUp} onpointercancel={() => (swipeFrom = null)}>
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
              fit="100cqh"
            />
          {:else if split && negativeUrl && !showNegative}
            <div class="split">
              <img src={negativeUrl} alt="The negative" />
              <img src={frameUrl} alt="The positive" />
            </div>
          {:else}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <img src={frameUrl} alt={shownLabel} onclick={pickOnFrame} />
          {/if}
        </div>
        {#if picking && !cropping}<p class="hint">Click the film base: clear film between frames, or the rebate</p>{/if}
        <div class="under">
          <div class="deck keys">
            {#if source === 'holder' && frame}
              <!-- Keep is a hardware key (style C): its light is on while the
                   frame is kept, a setting the frame holds. K keeps, X skips. -->
              <button class="hk keep" class:on={frame.keep} onclick={() => setKeep(!frame.keep)}
                title={frame.keep ? 'Kept: Scan takes this frame. Press to skip it (X)' : 'Skipped. Press to keep it (K)'}
                aria-pressed={frame.keep}>Keep</button>
              <span class="gap"></span>
            {/if}
            <!-- The view keys: not while cropping, which shows the holder. -->
            {#if !cropping}
              <button {@attach tip} class="key" class:on={showNegative} onclick={() => (showNegative = !showNegative)}
                title="Show the negative (N)" aria-pressed={showNegative}><ArrowLeftRight size={20} strokeWidth={1.75} /></button>
              <button {@attach tip} class="key" class:on={split} onclick={() => (split = !split)}
                title="Negative and positive side by side" aria-pressed={split}><SquareSplitHorizontal size={20} strokeWidth={1.75} /></button>
              <span class="gap"></span>
            {/if}
            <button {@attach tip} class="key" class:on={picking} onclick={() => (picking = !picking)}
              title="Pick the film base (B)" aria-pressed={picking}><Pipette size={20} strokeWidth={1.75} /></button>
            {#if source === 'holder' && frame}
              <button {@attach tip} class="key" class:on={cropping} onclick={() => (cropping ? (cropping = false) : startCrop())}
                title="Fine-tune the frame's edges (C)" aria-pressed={cropping}><Crop size={20} strokeWidth={1.75} /></button>
              <!-- Ratio: a hardware key, its light on while resizing keeps
                   the frame's shape (L). -->
              <button class="hk ratio" class:on={lock} onclick={() => (lock = !lock)} aria-pressed={lock}
                title={lock ? "Resizing keeps the frame's shape. Press to resize freely (L)" : "Resizing is free. Press to keep the frame's shape (L)"}>Ratio</button>
              <!-- Remove the box: while cropping, where the box is being edited. -->
              {#if cropping}
                <span class="gap"></span>
                <button {@attach tip} class="key danger" onclick={deleteFrame} title="Remove this box (Delete)"><Trash2 size={20} strokeWidth={1.75} /></button>
              {/if}
            {/if}
          </div>
        </div>
      {:else}
        <p class="empty">
          {source === 'holder' ? (holder ? 'Drag on the film to add a frame' : 'The preview shows here') : files.length ? 'Rendering...' : 'Pick a file to see it here'}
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
          {#if shownSettings}
            <div class="segmented">
              <button class:on={target === 'roll'} onclick={() => (chosenTarget = 'roll')}>{source === 'holder' ? 'Roll' : 'All files'}</button>
              {#if source === 'holder' && frame}
                <button class:on={target === 'strip'} onclick={() => (chosenTarget = 'strip')}>Strip {frame.strip}</button>
              {/if}
              <button class:on={target === 'frame'} onclick={() => (chosenTarget = 'frame')}>{source === 'holder' ? shownLabel : 'This file'}</button>
            </div>
          {/if}
        </div>
        {#if shownSettings}
          {#if target === 'roll'}
            <Adjust bind:settings={rolls[source]} />
            <p class="note">
              Every {source === 'holder' ? 'strip and frame' : 'file'} follows, except settings one has of its own (dot).
            </p>
          {:else if target === 'strip' && frame && stripSettings[frame.strip]}
            <Adjust bind:settings={stripSettings[frame.strip]} marks={ownLeaves} />
          {:else if source === 'holder' && frame}
            <Adjust bind:settings={frameSettings[frame.id]} marks={ownLeaves} />
          {:else if file}
            <Adjust bind:settings={file.settings} marks={ownLeaves} />
          {/if}
          {#if target !== 'roll'}
            {@const above = target === 'strip' || source === 'files' ? 'roll' : 'strip'}
            <p class="note">
              {#if ownLeaves.length}
                {ownLeaves.length === 1 ? '1 setting differs' : `${ownLeaves.length} settings differ`} from the {above} (dot).
                <button class="link" onclick={backToParent}>Back to the {above}</button>
              {:else if target === 'strip'}
                Same as the roll. A change here is for this strip's frames.
              {:else}
                Same as the {above}. A change here is for this {source === 'holder' ? 'frame' : 'file'} only.
              {/if}
            </p>
          {/if}
        {:else}
          <p class="dim">Preview the holder or open a negative to adjust it.</p>
        {/if}
      </div>
      </div>
    </aside>
  </main>
</div>

<OpenDialog bind:this={openDialog} onopen={openPaths} />
<ScanSheet bind:this={sheet} onstarted={scanStarted} onnaming={() => naming.show()} onsettings={(s) => (scanCfg = s)} />
<NamingDialog bind:this={naming} onsaved={(s) => sheet.renumber(s)} />

<style>
  .app {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-areas: 'bar' 'body';
  }

  /* The strip and frame on the left, the panel at the right; the panel
     scrolls on its own. */
  .bench {
    grid-area: body;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-areas:
      'strip panel'
      'frame panel';
    gap: 12px;
    padding: 12px 0 0 12px;
  }

  /* Pictures sit on neutral gray, never on the warm Gruvbox background. */
  .stage {
    background: var(--stage);
    color: var(--stage-fg);
    border-radius: var(--radius-lg);
    min-height: 0;
    overflow: hidden;
    position: relative;
  }
  .empty {
    margin: auto;
    display: grid;
    justify-items: center;
    gap: 10px;
    opacity: 0.8;
  }
  .empty p {
    margin: 0;
  }
  .empty .say {
    font-family: var(--font-head);
    font-size: 1.2rem;
  }
  .empty .say.warm {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .empty .dim {
    font-size: 0.88rem;
    max-width: 36ch;
    text-align: center;
  }
  .actions {
    display: flex;
    gap: 8px;
  }

  /* ---- The strip ---- */
  .strip {
    grid-area: strip;
    display: grid;
    min-height: 172px;
  }
  .holder-wrap {
    padding: 12px;
    display: grid;
  }
  /* Folded: only the bar, so the frame view below takes the room. */
  .strip.folded {
    min-height: 0;
  }
  .unfold {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 36px;
    width: 100%;
    color: var(--stage-fg);
    font-size: 0.85rem;
    opacity: 0.85;
  }
  .unfold:hover {
    opacity: 1;
  }
  /* The fold tab: a small glass pill on the view's bottom edge, in the
     padding under the film. */
  .fold {
    position: absolute;
    left: 50%;
    bottom: 0;
    z-index: 3;
    width: 56px;
    height: 18px;
    margin-left: -28px;
    display: grid;
    place-items: center;
    border-radius: 9px 9px 0 0;
    background: var(--glass);
    color: #eee;
    opacity: 0.8;
  }
  .fold:hover,
  .fold:focus-visible {
    opacity: 1;
  }
  .which {
    position: absolute;
    right: 10px;
    top: 8px;
    z-index: 2;
  }
  .strip ul {
    list-style: none;
    margin: 0;
    padding: 12px;
    display: flex;
    gap: 10px;
    overflow-x: auto;
  }
  .strip li {
    position: relative;
    flex: none;
  }
  .thumb {
    display: grid;
    gap: 4px;
    width: 160px;
  }
  .thumb img {
    width: 160px;
    height: 120px;
    object-fit: contain;
    background: rgb(0 0 0 / 0.25);
    border-radius: 4px;
    outline: 2px solid transparent;
    outline-offset: 2px;
  }
  .cur .thumb img {
    outline-color: var(--accent);
  }
  .thumb .name {
    font-size: 0.75rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--glass);
    color: #eee;
    opacity: 0;
  }
  li:hover .close,
  .close:focus-visible {
    opacity: 1;
  }

  /* ---- The frame ---- */
  .frame {
    grid-area: frame;
    margin-bottom: 12px;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
  }
  .counter {
    position: absolute;
    left: 14px;
    top: 12px;
    z-index: 2;
    padding: 2px 9px;
    border-radius: 99px;
    background: var(--glass);
    color: #eee;
    font-size: 0.8rem;
  }
  /* The picture fits the room there is: a size container, so the image
     and the Crop view can measure it (100cqw, 100cqh). */
  .pic {
    position: relative;
    min-height: 0;
    margin: 16px;
    container-type: size;
    /* Sideways swipes are the app's (they step); up and down still scroll. */
    touch-action: pan-y pinch-zoom;
    display: grid;
    place-items: center;
  }
  .pic img {
    max-width: 100cqw;
    max-height: 100cqh;
    display: block;
    box-shadow: 0 4px 18px rgb(0 0 0 / 0.3);
  }
  .picking img {
    cursor: crosshair;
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
  /* Keep sits level with the soft keys: the hardware key's 4 px edge
     takes the place of their 2 px one. */
  .hk.keep,
  .hk.ratio {
    min-width: 52px;
    height: 40px;
    margin-top: -2px;
  }
  .key.danger {
    color: var(--label-red);
  }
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
  .card h2 {
    font-size: 1rem;
    margin-bottom: 8px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }
  .head h2 {
    margin: 0;
  }
  .head .segmented button {
    font-size: 0.85rem;
    white-space: nowrap;
  }
  .card p {
    margin: 0;
    font-size: 0.9rem;
  }
  .note {
    margin-top: 10px !important;
    font-size: 0.8rem !important;
    color: var(--fg-dim);
  }
  .link {
    color: var(--accent);
  }

  /* Short windows (a phone on its side): one column that scrolls as a
     whole, the panel under the frame, which gets a height of its own. */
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
    .strip,
    .frame,
    .panel {
      flex: none;
    }
    .strip:not(.folded) {
      min-height: 120px;
    }
    .holder-wrap {
      padding: 8px;
    }
    .frame {
      height: clamp(340px, 72dvh, 680px);
      margin-bottom: 0;
    }
    .pic {
      margin: 10px;
    }
    .panel {
      overflow: visible;
      border-left: 0;
      padding: 0 0 calc(12px + env(safe-area-inset-bottom));
    }
  }

  /* Upright phones and narrow windows: the panel is a bottom sheet under
     the frame view (glitchRx's), resting, pulled up, or down to its
     grabber. The rows animate between places; the drag sets them inline. */
  @media (max-width: 820px) and (min-height: 561px) {
    .bench {
      --peek: calc(22px + env(safe-area-inset-bottom));
      --ease: cubic-bezier(0.32, 0.72, 0, 1); /* an iOS sheet's settle */
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 52fr) minmax(var(--peek), 48fr);
      grid-template-areas: 'strip' 'frame' 'panel';
      gap: 8px;
      padding: 8px 8px 0;
      transition: grid-template-rows 0.38s var(--ease);
    }
    .bench.expanded {
      grid-template-rows: auto minmax(0, 22fr) minmax(var(--peek), 78fr);
    }
    .bench.down {
      grid-template-rows: auto minmax(0, 100fr) minmax(var(--peek), 0fr);
    }
    /* The holder folded away: the same places, the frame keeping more
       (SHARES in the script). */
    .bench.folded {
      grid-template-rows: auto minmax(0, 58fr) minmax(var(--peek), 42fr);
    }
    .bench.folded.expanded {
      grid-template-rows: auto minmax(0, 40fr) minmax(var(--peek), 60fr);
    }
    .bench.folded.down {
      grid-template-rows: auto minmax(0, 100fr) minmax(var(--peek), 0fr);
    }
    .bench.grabbing {
      transition: none;
    }
    .strip:not(.folded) {
      min-height: 96px;
    }
    .holder-wrap {
      padding: 8px;
    }
    /* The sheet's rounded top overlaps the frame view by its radius; the
       keys stay clear of it. */
    .frame {
      margin-bottom: 0;
      padding-bottom: var(--radius-lg);
    }
    .pic {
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

  /* A phone on its side: the frame view nearly fills the screen. */
  @media (max-height: 560px) and (min-width: 561px) {
    .frame {
      height: calc(100dvh - 24px);
    }
  }
</style>
