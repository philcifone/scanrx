<!-- Open a negative stored on the server (SPEC 5, Open): browse its folders
     (from the scan folder at first, then where it was left) and tap a
     file's thumbnail to open it. One file at a time, as glitchRx opens one
     picture: opening another closes the one open
     (the page asks first if it has changes not exported). Adapted from
     glitchRx's OpenDialog.svelte: the same head, crumbs, folder list and
     grid of thumbnails, made on the server (thumbs.rs) and shown as the
     files are, so a negative looks like a negative.

     Picking several (the PDF strip's +, SPEC 8): the same dialog, titled
     Add to the PDF, pictures only. A tap ticks a picture instead of
     opening it, its tick its place in the PDF (continuing the strip's
     count); a tap again unticks it and the others close up. Add hands the
     picks over, in that order. -->
<script lang="ts">
  import XMark from './XMark.svelte';
  import DirList from './DirList.svelte';
  import * as api from '../lib/api';
  import { fadeIn } from '../lib/fade';
  import type { Listing } from '../lib/types';

  let {
    onopen,
    start = null,
  }: {
    /** Open this file (its browse path). */
    onopen: (path: string) => void;
    /** Where Open starts on a page load: the scan folder, where new scans
     *  are. Home without one. */
    start?: string | null;
  } = $props();

  let dialog: HTMLDialogElement;
  let listing = $state<Listing | null>(null);
  let browseError = $state<string | null>(null);

  /** The folder last shown, so Open comes back to it. */
  let last = '';

  /** Picking several for the PDF: the pages already in it (their count,
   *  and their paths, which can't go in twice), and what Add does. */
  let picking = $state<{ count: number; taken: Set<string>; onadd: (paths: string[]) => Promise<void> } | null>(null);
  /** The pictures ticked, in the order tapped. */
  let order = $state<string[]>([]);
  let adding = $state(false);
  let addError = $state<string | null>(null);

  /** Show Open, in `folder`, or the folder last shown, or at first the
   *  scan folder. */
  export function show(folder?: string): void {
    picking = null;
    dialog.showModal();
    void go(folder ?? (listing ? listing.path : last || start || ''));
  }

  /** Show Open to pick several pictures for the PDF, where it was last.
   *  `taken`: the stack's paths; `onadd` adds the picks, in order, and
   *  throws to keep the dialog open with its message. */
  export function pick(taken: string[], onadd: (paths: string[]) => Promise<void>): void {
    picking = { count: taken.length, taken: new Set(taken), onadd };
    order = [];
    addError = null;
    dialog.showModal();
    void go(listing ? listing.path : last || start || '');
  }

  function tick(path: string) {
    order = order.includes(path) ? order.filter((p) => p !== path) : [...order, path];
  }

  async function add() {
    if (!picking || !order.length || adding) return;
    adding = true;
    addError = null;
    try {
      await picking.onadd(order);
      dialog.close();
    } catch (e) {
      addError = e instanceof Error ? e.message : String(e);
    } finally {
      adding = false;
    }
  }

  async function go(path: string) {
    try {
      listing = await api.browse(path);
      last = listing.path;
      browseError = null;
    } catch (e) {
      // The scan folder gone (moved, or on a drive not there): home.
      if (path && path === start && !last) return go('');
      browseError = e instanceof Error ? e.message : String(e);
    }
  }

  function open(path: string) {
    dialog.close();
    onopen(path);
  }

  const isProject = (name: string) => /\.snrx$/i.test(name);
  /** Picking for the PDF, pictures only: a project is film. */
  const files = $derived((listing?.files ?? []).filter((f) => !picking || !isProject(f.name)));

  const crumbs = $derived.by(() => {
    if (!listing) return [];
    const parts = listing.path ? listing.path.split('/') : [];
    return parts.map((name, i) => ({ name, path: parts.slice(0, i + 1).join('/') }));
  });

  const mb = (n: number) => `${(n / (1 << 20)).toFixed(1)} MB`;
</script>

<dialog bind:this={dialog} aria-labelledby="open-title">
  <div class="head">
    <h2 id="open-title">{picking ? 'Add to the PDF' : 'Open'}</h2>
    <button class="icon-btn flat" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"
      ><XMark size={20} strokeWidth={1.75} /></button
    >
  </div>

  <div class="body">
    <nav class="crumbs" aria-label="Folder">
      <button class="link" onclick={() => go('')}>~</button>
      {#each crumbs as c (c.path)}
        <span class="dim">/</span>
        <button class="link" onclick={() => go(c.path)}>{c.name}</button>
      {/each}
    </nav>
    {#if browseError}
      <p class="err">{browseError}</p>
    {:else if listing}
      <DirList dirs={listing.dirs} parent={listing.parent} ongo={go} />
      {#if files.length}
        <ul class="files">
          {#each files as f (f.path)}
            {@const at = order.indexOf(f.path)}
            {@const taken = !!picking?.taken.has(f.path)}
            <li>
              <button
                onclick={() => (picking ? tick(f.path) : open(f.path))}
                class:ticked={at >= 0}
                disabled={taken}
                aria-pressed={picking ? at >= 0 : undefined}
                title={taken ? `${f.name} is in the PDF already` : `${f.name}, ${mb(f.size)}`}
              >
                <!-- The picture is the card, in its own shape; a plain 4:3
                     one stands in until it is here. A thumbnail still being
                     made gets a sheen (lib/fade.ts). -->
                <span class="room">
                  <span class="thumb photo">
                    <img
                      src={api.fileThumbUrl(f.path, `${f.size}-${f.modified}`)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      use:fadeIn
                      onload={(e) => e.currentTarget.parentElement?.classList.add('here')}
                    />
                    {#if isProject(f.name)}<span class="badge">Project</span>{/if}
                    {#if picking}
                      <!-- Its place in the PDF once added; empty, a ring to tap. -->
                      <span class="tick" aria-hidden="true">{taken ? '' : at >= 0 ? picking.count + at + 1 : ''}</span>
                      {#if taken}<span class="badge">In the PDF</span>{/if}
                    {/if}
                  </span>
                </span>
                <span class="fname">{f.name}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="dim">{picking ? 'No TIFF, PNG or JPEG pictures in this folder.' : 'No TIFF, PNG, JPEG or project files in this folder.'}</p>
      {/if}
    {/if}
  </div>
  {#if picking}
    <div class="foot">
      <span class="dim line" class:err={!!addError} role={addError ? 'alert' : 'status'}>
        {addError ??
          (order.length === 0
            ? 'Tap pictures in the order they go.'
            : order.length === 1
              ? `1 picked, page ${picking.count + 1}`
              : `${order.length} picked, pages ${picking.count + 1} to ${picking.count + order.length}`)}
      </span>
      <button class="button primary" class:busy={adding} onclick={add} disabled={!order.length || adding}
        >{#if adding}<i class="run"></i>{/if}{order.length ? `Add ${order.length}` : 'Add'}</button
      >
    </div>
  {/if}
</dialog>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 6px 6px var(--pad);
    border-bottom: var(--hairline);
  }
  .head h2 {
    font-size: 1.2rem;
  }

  .body {
    padding: var(--pad);
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    max-height: calc(100dvh - 140px);
  }
  /* Keep each part at its full height so the body scrolls (overflow turns
     off a flex item's min-height: auto). */
  .body > :global(*) {
    flex: none;
  }

  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    font-size: 0.9rem;
  }
  .link {
    padding: 2px 6px;
    min-height: 30px;
    color: var(--accent);
  }

  /* glitchRx's grid: as many columns as fit, two on a phone. */
  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 16px 12px;
    align-items: end;
  }
  .files button {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .files button:hover img {
    filter: brightness(0.9);
  }
  /* What a picture may take: its column's width, and as much in height
     (100cqw). Those in a row stand on one line, their names under it. */
  .files .room {
    container-type: inline-size;
    display: grid;
    justify-items: center;
  }
  .files .thumb {
    position: relative;
    display: block;
    /* The keys' radius: more turns a thin strip into a pill. */
    border-radius: 6px;
    overflow: hidden;
  }
  .files .thumb img {
    display: block;
    max-width: 100%;
    max-height: 100cqw;
  }
  /* Until the picture is here. */
  .files .thumb:not(:global(.here)) {
    width: 100%;
    aspect-ratio: 4 / 3;
    background: var(--stage);
  }
  .files .thumb:not(:global(.here)) img {
    width: 100%;
    height: 100%;
  }
  /* A thumbnail still being made (lib/fade.ts): a soft band of light
     sweeps across it. With reduced motion, a still, faint fill instead. */
  .thumb:global(.coming)::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(100deg, transparent 30%, rgb(255 255 255 / 0.14) 50%, transparent 70%);
    transform: translateX(-100%);
    animation: sheen 1.6s ease-in-out infinite;
  }
  @keyframes sheen {
    to {
      transform: translateX(100%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .thumb:global(.coming)::after {
      animation: none;
      transform: none;
      background: rgb(255 255 255 / 0.05);
    }
  }
  .fname {
    font-size: 0.78rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: center;
  }
  /* A project's tag, on its thumbnail's corner (glitchRx's). */
  .files .badge {
    position: absolute;
    z-index: 2; /* over the photo's edge light */
    top: 6px;
    left: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 0.7rem;
    background: var(--glass);
    backdrop-filter: blur(8px);
    color: var(--accent);
  }

  .err {
    color: var(--danger);
  }

  /* Picking: a ring on each picture, filled green with its page number
     when ticked, the picture outlined. */
  .files .tick {
    position: absolute;
    z-index: 2;
    top: 6px;
    right: 6px;
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    border-radius: 11px;
    display: grid;
    place-items: center;
    font-size: 0.74rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: #ebdbb2;
    background: rgb(29 32 33 / 0.5);
    border: 1.5px solid rgb(235 219 178 / 0.75);
  }
  .files .ticked .tick {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-fg);
  }
  .files .ticked .thumb {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .files button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .files button:disabled .tick {
    display: none;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px var(--pad);
    border-top: var(--hairline);
  }
  .foot .line {
    flex: 1;
    min-width: 0;
    font-size: 0.85rem;
  }
</style>
