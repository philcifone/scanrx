<!-- ScanRx's one screen, the Bench (SPEC 8; docs/options/main-screen, option
     A): the open files (or, from slice 5, the holder preview) across the
     top, the frame view below it on a neutral gray stage, and a panel at
     the right for the scanner, naming and Adjust.

     Each open file keeps its own settings here in the page; the server is
     told them with every render, so it holds no state but the previews. -->
<script lang="ts">
  import { ArrowLeftRight, Copy, Pipette, SquareSplitHorizontal, X } from '@lucide/svelte';
  import Adjust from './components/Adjust.svelte';
  import OpenDialog from './components/OpenDialog.svelte';
  import TopBar from './components/TopBar.svelte';
  import * as api from './lib/api';
  import { defaultSettings, type DocInfo, type Settings } from './lib/types';

  /** An open file and its settings. */
  interface Item {
    info: DocInfo;
    settings: Settings;
  }

  let items = $state<Item[]>([]);
  let currentId = $state<number | null>(null);
  const current = $derived(items.find((i) => i.info.id === currentId) ?? null);

  /** Files being read, and the last failure, for the status line. */
  let opening = $state(0);
  let failure = $state<string | null>(null);

  let openDialog: OpenDialog;

  // ---- Opening and closing ------------------------------------------------

  /** Open files one after another, so each shows as soon as it is read.
   *  A new file starts with the settings of the one showing, since a roll
   *  shares its film and base. */
  async function openPaths(paths: string[]) {
    failure = null;
    opening += paths.length;
    for (const path of paths) {
      try {
        const info = await api.open(path);
        const settings = current ? $state.snapshot(current.settings) : defaultSettings();
        items.push({ info, settings });
        currentId ??= info.id;
      } catch (e) {
        failure = `${path.split('/').pop()}: ${e instanceof Error ? e.message : e}`;
      } finally {
        opening -= 1;
      }
    }
  }

  function closeItem(id: number) {
    const i = items.findIndex((it) => it.info.id === id);
    if (i < 0) return;
    items.splice(i, 1);
    void api.close(id);
    if (currentId === id) currentId = items[Math.min(i, items.length - 1)]?.info.id ?? null;
  }

  /** Give every open file the showing file's settings. */
  function applyToAll() {
    if (!current) return;
    const s = $state.snapshot(current.settings);
    for (const it of items) if (it !== current) it.settings = structuredClone(s);
  }

  // ---- Rendering --------------------------------------------------------------

  /** Show the negative as it is, rather than converted. */
  let showNegative = $state(false);
  /** Before and after: the negative on the left half, as a split. */
  let split = $state(false);
  /** Picking the film base: the next click on the frame samples it. */
  let picking = $state(false);

  let frameUrl = $state<string | null>(null);
  let negativeUrl = $state<string | null>(null);
  let rendering = $state(false);

  /** One render in flight at a time; a change while it runs is rendered
   *  when it returns, so a moving slider never queues a backlog. */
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

  function swap(url: string | null, blob: Blob): string {
    if (url) URL.revokeObjectURL(url);
    return URL.createObjectURL(blob);
  }

  // Render the frame whenever the showing file or its settings change.
  $effect(() => {
    if (!current) {
      frameUrl = null;
      return;
    }
    const id = current.info.id;
    const settings = $state.snapshot(current.settings);
    const negative = showNegative;
    schedule(async () => {
      const blob = await api.render(id, settings, negative);
      if (currentId === id) frameUrl = swap(frameUrl, blob);
    });
  });

  // The negative for the split, once per file.
  $effect(() => {
    if (!current || !split) return;
    const id = current.info.id;
    void api.render(id, defaultSettings(), true).then((blob) => {
      if (currentId === id) negativeUrl = swap(negativeUrl, blob);
    });
  });

  async function pickBase(e: MouseEvent) {
    if (!picking || !current) return;
    const img = e.currentTarget as HTMLImageElement;
    const r = img.getBoundingClientRect();
    const x = (e.clientX - r.left) / r.width;
    const y = (e.clientY - r.top) / r.height;
    picking = false;
    const c = current;
    c.settings.conversion.base = await api.sampleBase(c.info.id, x, y, c.settings.conversion.source_gamma);
  }

  // ---- Keys -------------------------------------------------------------------

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest('input, dialog, textarea') || e.metaKey || e.ctrlKey || e.altKey) return;
    const i = items.findIndex((it) => it.info.id === currentId);
    if (e.key === 'ArrowRight' && i < items.length - 1) currentId = items[i + 1].info.id;
    else if (e.key === 'ArrowLeft' && i > 0) currentId = items[i - 1].info.id;
    else if (e.key === 'o') openDialog.show();
    else if (e.key === 'n') showNegative = !showNegative;
    else if (e.key === 'b') picking = !picking;
    else if (e.key === 'Escape') picking = false;
    else return;
    e.preventDefault();
  }

  const status = $derived(
    opening > 0
      ? `Reading ${opening} file${opening > 1 ? 's' : ''}...`
      : failure
        ? failure
        : items.length
          ? `${items.length} open${current ? `: ${current.info.name}, ${current.info.width} x ${current.info.height}` : ''}`
          : 'Open negatives to convert them',
  );
</script>

<svelte:window {onkeydown} />

<div class="app">
  <TopBar {status} count={0} onscan={() => {}} onopen={() => openDialog.show()} />

  <main class="bench">
    <!-- The top strip: the open files (from slice 5, also the holder preview). -->
    <section class="strip stage" aria-label="Open files">
      {#if items.length}
        <ul>
          {#each items as it (it.info.id)}
            <li class:cur={it.info.id === currentId}>
              <button class="thumb" onclick={() => (currentId = it.info.id)} title={it.info.name}>
                <img src={api.thumbUrl(it.info.id)} alt="" />
                <span class="name">{it.info.name}</span>
              </button>
              <button class="close" onclick={() => closeItem(it.info.id)} aria-label="Close {it.info.name}" title="Close">
                <X size={14} strokeWidth={2} />
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <div class="empty">
          <p>{opening ? 'Reading...' : 'No files open'}</p>
          <button class="button" onclick={() => openDialog.show()}>Open negatives</button>
        </div>
      {/if}
    </section>

    <!-- One frame, as large as fits. -->
    <section class="frame stage" aria-label="Frame" class:busy={rendering}>
      {#if current && frameUrl}
        <div class="pic" class:picking>
          {#if split && negativeUrl && !showNegative}
            <div class="split">
              <img src={negativeUrl} alt="The negative" />
              <img src={frameUrl} alt="The positive" />
            </div>
          {:else}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <img src={frameUrl} alt={current.info.name} onclick={pickBase} />
          {/if}
        </div>
        {#if picking}<p class="hint">Click the film base: clear film between frames, or the rebate</p>{/if}
        <div class="under">
          <div class="deck keys">
            <button class="key" class:on={showNegative} onclick={() => (showNegative = !showNegative)}
              title="Show the negative (N)" aria-pressed={showNegative}><ArrowLeftRight size={20} strokeWidth={1.75} /></button>
            <button class="key" class:on={split} onclick={() => (split = !split)}
              title="Negative and positive side by side" aria-pressed={split}><SquareSplitHorizontal size={20} strokeWidth={1.75} /></button>
            <span class="gap"></span>
            <button class="key" class:on={picking} onclick={() => (picking = !picking)}
              title="Pick the film base (B)" aria-pressed={picking}><Pipette size={20} strokeWidth={1.75} /></button>
            <button class="key" onclick={applyToAll} disabled={items.length < 2}
              title="Give every open file these settings"><Copy size={20} strokeWidth={1.75} /></button>
          </div>
        </div>
      {:else}
        <p class="empty">{items.length ? 'Rendering...' : 'Pick a frame to see it here'}</p>
      {/if}
    </section>

    <aside class="panel">
      <div class="card">
        <h2>Scanner</h2>
        <p class="dim">Scanner settings arrive in slice 4.</p>
      </div>
      <div class="card">
        <h2>Name</h2>
        <p class="dim">Export and naming arrive in slice 3.</p>
      </div>
      <div class="card">
        <h2>Adjust</h2>
        {#if current}
          <Adjust bind:settings={current.settings} />
        {:else}
          <p class="dim">Open a negative to adjust it.</p>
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
    grid-template-rows: 172px minmax(0, 1fr);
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
  }
  .empty {
    margin: auto;
    display: grid;
    justify-items: center;
    gap: 10px;
    opacity: 0.75;
  }
  .empty p {
    margin: 0;
  }

  /* ---- The strip ---- */
  .strip {
    grid-area: strip;
    display: grid;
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
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
  }
  .pic {
    min-height: 0;
    display: grid;
    place-items: center;
    padding: 16px;
  }
  .pic img {
    max-width: 100%;
    max-height: 100%;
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
    max-height: 100%;
    min-height: 0;
  }
  .split img {
    max-height: 100%;
    object-fit: contain;
  }
  .hint {
    position: absolute;
    left: 50%;
    top: 12px;
    transform: translateX(-50%);
    margin: 0;
    padding: 4px 12px;
    border-radius: 99px;
    background: var(--glass);
    color: #eee;
    font-size: 0.85rem;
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
  .key:disabled {
    opacity: 0.4;
    cursor: default;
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
  .card p {
    margin: 0;
    font-size: 0.9rem;
  }

  /* Phones and narrow windows: one column, the panel under the frame. */
  @media (max-width: 820px) {
    .bench {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: 172px minmax(320px, 60vh) auto;
      grid-template-areas: 'strip' 'frame' 'panel';
      overflow-y: auto;
      padding-right: 12px;
    }
    .panel {
      overflow: visible;
      border-left: 0;
      padding: 0 0 12px;
    }
  }
</style>
