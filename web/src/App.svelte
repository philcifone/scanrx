<!-- ScanRx's one screen, the Bench (SPEC 8; docs/options/main-screen option
     A, docs/options/frames option A with C's crop): the holder preview or
     the open files across the top, the frame view below on a neutral gray
     stage, and a panel at the right for the scanner and Adjust.

     Settings are the roll's plus each frame's own (lib/roll.ts): Adjust
     edits either the roll, which every frame follows, or one frame. The
     holder's frames and the open files are two rolls. The server is told a
     frame's settings with every render, so it keeps only the pictures. -->
<script lang="ts">
  import {
    ArrowLeftRight,
    Check,
    Crop,
    Pipette,
    RotateCw,
    SquareSplitHorizontal,
    Trash2,
    X,
  } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import Adjust from './components/Adjust.svelte';
  import Boxes, { label, type FrameBox } from './components/Boxes.svelte';
  import OpenDialog from './components/OpenDialog.svelte';
  import ScannerCard from './components/ScannerCard.svelte';
  import TopBar from './components/TopBar.svelte';
  import * as api from './lib/api';
  import { tip } from './lib/hold';
  import { follow, own, unturn } from './lib/roll';
  import { defaultSettings, type DocInfo, type HolderInfo, type ScannerStatus, type Settings } from './lib/types';

  type Source = 'holder' | 'files';

  // ---- The two rolls: the holder's frames and the open files -------------

  let source = $state<Source>('holder');
  let rolls = $state<Record<Source, Settings>>({ holder: defaultSettings(), files: defaultSettings() });

  /** The holder preview, its frames, and each frame's settings by id. */
  let holder = $state<HolderInfo | null>(null);
  let frames = $state<FrameBox[]>([]);
  let frameSettings = $state<Record<number, Settings>>({});
  let currentFrame = $state<number | null>(null);

  /** An open file and its settings. */
  interface FileItem {
    info: DocInfo;
    settings: Settings;
  }
  let files = $state<FileItem[]>([]);
  let currentFile = $state<number | null>(null);

  /** The frames in reading order: by strip, then along it. */
  const ordered = $derived([...frames].sort((a, b) => a.strip - b.strip || a.x - b.x));
  const frame = $derived(frames.find((f) => f.id === currentFrame) ?? null);
  const file = $derived(files.find((f) => f.info.id === currentFile) ?? null);

  /** The settings of what the frame view shows. */
  const shownSettings = $derived(
    source === 'holder' ? (frame ? frameSettings[frame.id] : null) : (file?.settings ?? null),
  );

  // A drawn box starts with the roll's settings.
  $effect(() => {
    for (const f of frames) {
      if (!untrack(() => frameSettings[f.id])) {
        frameSettings[f.id] = structuredClone($state.snapshot(untrack(() => rolls.holder)));
      }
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
        const all = src === 'holder' ? Object.values(frameSettings) : files.map((f) => f.settings);
        for (const s of all) follow(s, before[src], now);
      });
      before[src] = now;
    }
  });

  /** Frames with settings of their own, for the dot on the strip. */
  const marks = $derived(
    Object.fromEntries(
      frames.map((f) => [f.id, frameSettings[f.id] ? own(frameSettings[f.id], rolls.holder).length > 0 : false]),
    ),
  );

  /** Adjust edits the roll or the frame showing. */
  let target = $state<'roll' | 'frame'>('roll');
  const ownLeaves = $derived(shownSettings ? own(shownSettings, rolls[source]) : []);

  function backToRoll() {
    if (source === 'holder' && frame) frameSettings[frame.id] = structuredClone($state.snapshot(rolls.holder));
    else if (file) file.settings = structuredClone($state.snapshot(rolls.files));
  }

  /** The settings Adjust and the deck's keys change now. */
  function edited(): Settings | null {
    if (target === 'roll') return rolls[source];
    return shownSettings;
  }

  // ---- The scanner and the holder -----------------------------------------

  let scan = $state<ScannerStatus | null>(null);
  let failure = $state<string | null>(null);
  let polling = false;

  /** Ask the scanner how it is; keep asking while a job runs. A new holder
   *  preview is fetched when its serial changes. */
  async function poll() {
    if (polling) return;
    polling = true;
    try {
      for (;;) {
        scan = await api.scanner();
        if (scan.holder != null && scan.holder !== holder?.serial) await loadHolder();
        if (!scan.job) break;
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
    frameSettings = Object.fromEntries(frames.map((f) => [f.id, structuredClone($state.snapshot(rolls.holder))]));
    currentFrame = frames[0]?.id ?? null;
    source = 'holder';
  }

  async function startPreview() {
    failure = null;
    try {
      await api.preview();
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
    void poll();
  }

  /** The Film key: the holder's roll takes the film loaded. */
  function setRollFilm(film: 'color' | 'bw' | 'slide') {
    rolls.holder.conversion.film = film === 'slide' ? 'positive' : 'negative';
    rolls.holder.conversion.bw = film === 'bw';
  }

  onMount(() => {
    api.scanSettings().then((s) => setRollFilm(s.film), () => {});
    void poll();
  });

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

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest('input, dialog, textarea') || e.metaKey || e.ctrlKey || e.altKey) return;
    const onHolder = source === 'holder' && frame;
    if (e.key === 'ArrowRight') step(1);
    else if (e.key === 'ArrowLeft') step(-1);
    else if (e.key === 'o') openDialog.show();
    else if (e.key === 'n') showNegative = !showNegative;
    else if (e.key === 'b') picking = !picking;
    else if (e.key === 'r') rotate();
    else if (e.key === 'k' && onHolder) setKeep(true);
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
      ? `Previewing the holder... ${Math.round(scan.progress * 100)}%`
      : opening > 0
        ? `Reading ${opening} file${opening > 1 ? 's' : ''}...`
        : failure
          ? failure
          : source === 'holder' && holder
            ? `${frames.length} frames, ${kept} to scan`
            : files.length
              ? `${files.length} open${file ? `: ${file.info.name}, ${file.info.width} x ${file.info.height}` : ''}`
              : 'Preview the holder, or open negatives to convert them',
  );

  const shownLabel = $derived(
    source === 'holder' ? (frame ? `Frame ${label(frame, frames)}` : '') : (file?.info.name ?? ''),
  );
</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar {status} count={0} onscan={() => {}} onopen={() => openDialog.show()} />

  <main class="bench">
    <!-- The top strip: the holder preview with its frames, or the open files. -->
    <section class="strip stage" aria-label={source === 'holder' ? 'Holder' : 'Open files'}>
      {#if holder && files.length}
        <div class="segmented which">
          <button class:on={source === 'holder'} onclick={() => (source = 'holder')}>Holder</button>
          <button class:on={source === 'files'} onclick={() => (source = 'files')}>Files</button>
        </div>
      {/if}
      {#if source === 'holder' && holder}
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
            onpick={pickOnHolder}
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
    </section>

    <!-- One frame, as large as fits; or, cropping, its box on the holder. -->
    <section class="frame stage" aria-label="Frame" class:busy={rendering}>
      {#if shownSettings && (cropping ? holder && frame : frameUrl)}
        <span class="counter">{shownLabel}{cropping ? ': drag the edges' : ''}</span>
        <div class="pic" class:picking class:crop={cropping}>
          {#if cropping && holder && frame}
            <Boxes
              src={api.holderImageUrl(holder.serial)}
              width={holder.width}
              height={holder.height}
              bind:frames
              bind:current={currentFrame}
              view={cropView}
              only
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
              <button {@attach tip} class="key keep" class:on={frame.keep} onclick={() => setKeep(true)}
                title="Scan this frame (K)" aria-pressed={frame.keep}><Check size={20} strokeWidth={1.75} /></button>
              <button {@attach tip} class="key skip" class:on={!frame.keep} onclick={() => setKeep(false)}
                title="Skip this frame (X)" aria-pressed={!frame.keep}><X size={20} strokeWidth={1.75} /></button>
              <span class="gap"></span>
            {/if}
            <button {@attach tip} class="key" class:on={showNegative} onclick={() => (showNegative = !showNegative)}
              title="Show the negative (N)" aria-pressed={showNegative}><ArrowLeftRight size={20} strokeWidth={1.75} /></button>
            <button {@attach tip} class="key" class:on={split} onclick={() => (split = !split)}
              title="Negative and positive side by side" aria-pressed={split}><SquareSplitHorizontal size={20} strokeWidth={1.75} /></button>
            <span class="gap"></span>
            <button {@attach tip} class="key" onclick={rotate}
              title={target === 'roll' ? 'Turn every frame a quarter (R)' : 'Turn this frame a quarter (R)'}><RotateCw size={20} strokeWidth={1.75} /></button>
            <button {@attach tip} class="key" class:on={picking} onclick={() => (picking = !picking)}
              title="Pick the film base (B)" aria-pressed={picking}><Pipette size={20} strokeWidth={1.75} /></button>
            {#if source === 'holder' && frame}
              <button {@attach tip} class="key" class:on={cropping} onclick={() => (cropping ? (cropping = false) : startCrop())}
                title="Fine-tune the frame's edges (C)" aria-pressed={cropping}><Crop size={20} strokeWidth={1.75} /></button>
              <span class="gap"></span>
              <button {@attach tip} class="key danger" onclick={deleteFrame} title="Remove this box (Delete)"><Trash2 size={20} strokeWidth={1.75} /></button>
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
      <div class="card">
        <h2>Scanner</h2>
        <ScannerCard status={scan} onpreview={startPreview} onfilm={setRollFilm} />
      </div>
      <div class="card">
        <div class="head">
          <h2>Adjust</h2>
          {#if shownSettings}
            <div class="segmented">
              <button class:on={target === 'roll'} onclick={() => (target = 'roll')}>{source === 'holder' ? 'Roll' : 'All files'}</button>
              <button class:on={target === 'frame'} onclick={() => (target = 'frame')}>{source === 'holder' ? shownLabel : 'This file'}</button>
            </div>
          {/if}
        </div>
        {#if shownSettings}
          {#if target === 'roll'}
            <Adjust bind:settings={rolls[source]} />
            <p class="note">Every {source === 'holder' ? 'frame' : 'file'} follows, except settings one has of its own (dot).</p>
          {:else if source === 'holder' && frame}
            <Adjust bind:settings={frameSettings[frame.id]} marks={ownLeaves} />
          {:else if file}
            <Adjust bind:settings={file.settings} marks={ownLeaves} />
          {/if}
          {#if target === 'frame'}
            <p class="note">
              {#if ownLeaves.length}
                {ownLeaves.length === 1 ? '1 setting differs' : `${ownLeaves.length} settings differ`} from the roll (dot).
                <button class="link" onclick={backToRoll}>Back to the roll</button>
              {:else}
                Same as the roll. A change here is for this {source === 'holder' ? 'frame' : 'file'} only.
              {/if}
            </p>
          {/if}
        {:else}
          <p class="dim">Preview the holder or open a negative to adjust it.</p>
        {/if}
      </div>
    </aside>
  </main>
</div>

<OpenDialog bind:this={openDialog} onopen={openPaths} />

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
    min-height: 0;
    margin: 16px;
    container-type: size;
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
  .key.keep.on {
    color: var(--accent);
  }
  .key.skip {
    --tint: var(--label-red);
  }
  .key.skip.on,
  .key.danger {
    color: var(--label-red);
  }
  /* A render under way: the frame dims a touch, so a slow one is noticed. */
  .busy .pic img {
    opacity: 0.92;
    transition: opacity 0.2s 0.3s;
  }

  /* ---- The panel ---- */
  .panel {
    grid-area: panel;
    overflow-y: auto;
    padding: 0 12px 12px;
    display: grid;
    gap: 12px;
    align-content: start;
    border-left: var(--hairline);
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

  /* Phones, narrow windows and short ones (a phone on its side): one
     column that scrolls as a whole, the panel under the frame. The frame
     view gets a height of its own, since the page no longer sets one. */
  @media (max-width: 820px), (max-height: 560px) {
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
    .strip {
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
    /* Nine keys don't fit a phone's width in one row. */
    .keys {
      flex-wrap: wrap;
      justify-content: center;
      padding: 8px 10px 10px;
    }
    .keys .gap {
      width: 4px;
    }
  }
  /* Upright phones and narrow windows: the frame view as tall as its
     picture (measured by width only), so a landscape frame leaves no empty
     stage under it. */
  @media (max-width: 820px) and (min-height: 561px) {
    .frame {
      height: auto;
      min-height: 240px;
      grid-template-rows: auto auto;
    }
    .pic {
      container-type: inline-size;
    }
    .pic img {
      max-height: 70dvh;
    }
    .split img {
      max-height: 70dvh;
    }
  }
  /* A phone on its side: the frame view nearly fills the screen. */
  @media (max-height: 560px) and (min-width: 561px) {
    .frame {
      height: calc(100dvh - 24px);
    }
  }
</style>
