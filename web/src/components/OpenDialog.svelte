<!-- Open negatives stored on the server: browse its folders (from home)
     and tick the files to open, a whole roll at once. Adapted from
     glitchRx's OpenDialog.svelte: the same head, crumbs and folder list,
     with a ticked list of files rather than a grid of thumbnails (a 500 MB
     strip scan would take seconds to thumbnail). -->
<script lang="ts">
  import { X } from '@lucide/svelte';
  import DirList from './DirList.svelte';
  import * as api from '../lib/api';
  import type { Listing } from '../lib/types';

  let { onopen }: { onopen: (paths: string[]) => void } = $props();

  let dialog: HTMLDialogElement;
  let listing = $state<Listing | null>(null);
  let browseError = $state<string | null>(null);
  /** The ticked files' paths, in this folder. */
  let ticked = $state<string[]>([]);

  /** The folder last shown, so Open comes back to it. */
  let last = '';

  export function show(): void {
    dialog.showModal();
    void go(listing ? listing.path : last);
  }

  async function go(path: string) {
    try {
      listing = await api.browse(path);
      last = listing.path;
      browseError = null;
      ticked = [];
    } catch (e) {
      browseError = e instanceof Error ? e.message : String(e);
    }
  }

  function toggle(path: string) {
    ticked = ticked.includes(path) ? ticked.filter((p) => p !== path) : [...ticked, path];
  }

  const files = $derived(listing?.files ?? []);
  const all = $derived(files.length > 0 && ticked.length === files.length);

  function openTicked() {
    // In the folder's order, not the order they were ticked.
    const paths = files.map((f) => f.path).filter((p) => ticked.includes(p));
    dialog.close();
    onopen(paths);
  }

  const crumbs = $derived.by(() => {
    if (!listing) return [];
    const parts = listing.path ? listing.path.split('/') : [];
    return parts.map((name, i) => ({ name, path: parts.slice(0, i + 1).join('/') }));
  });

  const mb = (n: number) => `${(n / (1 << 20)).toFixed(1)} MB`;
</script>

<dialog bind:this={dialog} aria-labelledby="open-title">
  <div class="head">
    <h2 id="open-title">Open</h2>
    <button class="icon-btn" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"
      ><X size={20} strokeWidth={1.75} /></button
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
            <li>
              <label>
                <input type="checkbox" checked={ticked.includes(f.path)} onchange={() => toggle(f.path)} />
                <span class="name">{f.name}</span>
                <span class="size dim">{mb(f.size)}</span>
              </label>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="dim">No TIFF, PNG or JPEG files in this folder.</p>
      {/if}
    {/if}
  </div>

  <div class="foot">
    <button
      class="button"
      disabled={!files.length}
      onclick={() => (ticked = all ? [] : files.map((f) => f.path))}>{all ? 'Select none' : 'Select all'}</button
    >
    <button class="button primary" disabled={!ticked.length} onclick={openTicked}>
      Open{ticked.length > 1 ? ` ${ticked.length}` : ''}
    </button>
  </div>
</dialog>

<style>
  .head,
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .head {
    padding: 6px 6px 6px var(--pad);
    border-bottom: var(--hairline);
  }
  .head h2 {
    font-size: 1.2rem;
  }
  .foot {
    padding: 10px var(--pad);
    border-top: var(--hairline);
  }

  .body {
    padding: var(--pad);
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    max-height: calc(100dvh - 200px);
  }
  /* Keep each part at its full height so the body scrolls. A list with
     overflow: hidden (the folders, the files) would otherwise be shrunk
     to fit and clipped: overflow turns off a flex item's min-height: auto. */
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

  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    background: var(--bg);
    border-radius: 12px;
    overflow: hidden;
  }
  .files li + li {
    border-top: var(--hairline);
  }
  .files label {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 0 12px;
    cursor: pointer;
  }
  .files input {
    accent-color: var(--accent);
    width: 18px;
    height: 18px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size {
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
  }

  .err {
    color: var(--danger);
  }
</style>
