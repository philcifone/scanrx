<!-- Open a negative stored on the server (SPEC 5, Open): browse its folders
     (from home) and tap a file's thumbnail to open it. One file at a time,
     as glitchRx opens one picture: opening another closes the one open
     (the page asks first if it has changes not exported). Adapted from
     glitchRx's OpenDialog.svelte: the same head, crumbs, folder list and
     grid of thumbnails, made on the server (thumbs.rs) and shown as the
     files are, so a negative looks like a negative.

     Back to: on the scanner's page, the file still open behind it. -->
<script lang="ts">
  import { ChevronRight, X } from '@lucide/svelte';
  import DirList from './DirList.svelte';
  import * as api from '../lib/api';
  import { fadeIn } from '../lib/fade';
  import type { Listing } from '../lib/types';

  let {
    onopen,
    back = null,
    onback,
  }: {
    /** Open this file (its browse path). */
    onopen: (path: string) => void;
    /** The file open behind the scanner's page, to go back to; none when
     *  no file is open, or it is already shown. */
    back?: { name: string; thumb: string } | null;
    onback?: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let listing = $state<Listing | null>(null);
  let browseError = $state<string | null>(null);

  /** The folder last shown, so Open comes back to it. */
  let last = '';

  /** Show Open, in the folder last shown, or in `folder`. */
  export function show(folder?: string): void {
    dialog.showModal();
    void go(folder ?? (listing ? listing.path : last));
  }

  async function go(path: string) {
    try {
      listing = await api.browse(path);
      last = listing.path;
      browseError = null;
    } catch (e) {
      browseError = e instanceof Error ? e.message : String(e);
    }
  }

  function open(path: string) {
    dialog.close();
    onopen(path);
  }

  function goBack() {
    dialog.close();
    onback?.();
  }

  const files = $derived(listing?.files ?? []);

  const crumbs = $derived.by(() => {
    if (!listing) return [];
    const parts = listing.path ? listing.path.split('/') : [];
    return parts.map((name, i) => ({ name, path: parts.slice(0, i + 1).join('/') }));
  });

  const mb = (n: number) => `${(n / (1 << 20)).toFixed(1)} MB`;
  const isProject = (name: string) => /\.snrx$/i.test(name);
</script>

<dialog bind:this={dialog} aria-labelledby="open-title">
  <div class="head">
    <h2 id="open-title">Open</h2>
    <button class="icon-btn" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"
      ><X size={20} strokeWidth={1.75} /></button
    >
  </div>

  <div class="body">
    {#if back}
      <button class="back" onclick={goBack} title="Back to the file still open">
        <img src={back.thumb} alt="" />
        <span class="name">Back to {back.name}</span>
        <ChevronRight size={18} strokeWidth={1.75} />
      </button>
    {/if}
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
            <li>
              <button onclick={() => open(f.path)} title="{f.name}, {mb(f.size)}">
                <!-- A thumbnail still being made gets a sheen (lib/fade.ts). -->
                <span class="thumb"
                  ><img src={api.fileThumbUrl(f.path, `${f.size}-${f.modified}`)} alt="" loading="lazy" decoding="async" use:fadeIn /></span
                >
                {#if isProject(f.name)}<span class="badge">Project</span>{/if}
                <span class="fname">{f.name}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="dim">No TIFF, PNG, JPEG or project files in this folder.</p>
      {/if}
    {/if}
  </div>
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

  /* Back to the file open behind the scanner's page. */
  .back {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 12px;
    background: var(--fill);
    text-align: left;
  }
  .back:hover {
    background: var(--fill-strong);
  }
  .back img {
    width: 52px;
    height: 34px;
    object-fit: contain;
    border-radius: 4px;
    background: var(--stage);
    flex: none;
  }
  .back .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    gap: 12px;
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
  /* The whole picture on the neutral gray, a strip letterboxed. */
  .files .thumb {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 4 / 3;
    border-radius: 10px;
    background: var(--stage);
    overflow: hidden;
  }
  .files img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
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
</style>
