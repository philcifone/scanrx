<!-- The PDF sheet (SPEC 4.2; docs/options/documents, section 3): the
     stack's pages in order, each with up, down and x (out of the stack:
     its picture stays on disk); the folder and the name; Export writes
     NAME.pdf, a page a picture, and the stack empties. The stack is the
     server's, so every change is sent at once. -->
<script lang="ts">
  import { ChevronDown, ChevronUp, Folder } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import FolderPicker from './FolderPicker.svelte';
  import * as api from '../lib/api';
  import type { StackEntry } from '../lib/types';

  let {
    stack = $bindable(),
    onmade,
  }: {
    /** The pages waiting, in order (the server's; kept in step). */
    stack: StackEntry[];
    /** The PDF was written: its file name. */
    onmade: (file: string) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let picker: FolderPicker;

  let folder = $state<string | null>(null);
  let folderShown = $state<string | null>(null);
  let name = $state('');
  let error = $state<string | null>(null);
  let making = $state(false);

  /** Open on the folder and prefix the pages were scanned with. */
  export async function show() {
    error = null;
    const s = await api.scanSettings();
    folder = s.folder;
    name ||= s.page_prefix;
    await findFolder();
    dialog.showModal();
  }

  async function findFolder() {
    folderShown = null;
    if (folder === null) return;
    try {
      folderShown = (await api.folders(folder)).shown;
    } catch {
      folder = null;
    }
  }

  async function changeFolder() {
    const f = await picker.pick('Export into', folder);
    if (f === null) return;
    folder = f;
    await findFolder();
  }

  /** Send the stack's new order (or a page left out) to the server. */
  async function reorder(paths: string[]) {
    error = null;
    try {
      stack = await api.setStack(paths);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  function move(i: number, by: number) {
    const paths = stack.map((p) => p.path);
    [paths[i], paths[i + by]] = [paths[i + by], paths[i]];
    void reorder(paths);
  }

  const remove = (i: number) => reorder(stack.filter((_, j) => j !== i).map((p) => p.path));

  /** About the PDF's size: its pictures' (a JPEG goes in as it is; a TIFF
   *  is made a JPEG, smaller, so this is the most). */
  const mb = $derived(Math.max(1, Math.round(stack.reduce((n, p) => n + p.bytes, 0) / 1e6)));

  const ok = $derived(folder !== null && !!name.trim() && stack.length > 0 && !making);

  async function make() {
    if (folder === null || !ok) return;
    making = true;
    error = null;
    try {
      const file = await api.stackPdf(folder, name.trim());
      stack = await api.stack();
      name = '';
      dialog.close();
      onmade(file);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      making = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="pdf-title">
  <div class="head">
    <button class="icon-btn flat" onclick={() => dialog.close()} title="Close" aria-label="Close"><XMark size={20} strokeWidth={1.75} /></button>
    <h2 id="pdf-title">PDF of {stack.length} page{stack.length === 1 ? '' : 's'}</h2>
    <button class="button primary" onclick={make} disabled={!ok}>Export</button>
  </div>
  <div class="body">
    <section>
      <ol class="pages">
        {#each stack as p, i (p.path)}
          <li>
            <img src={api.fileThumbUrl(p.path, `${p.bytes}`)} alt="" loading="lazy" />
            <span class="name">{p.name}</span>
            <button class="icon-btn" onclick={() => move(i, -1)} disabled={i === 0} title="Earlier in the PDF" aria-label="Move up"
              ><ChevronUp size={20} strokeWidth={1.75} /></button
            >
            <button class="icon-btn" onclick={() => move(i, 1)} disabled={i === stack.length - 1} title="Later in the PDF" aria-label="Move down"
              ><ChevronDown size={20} strokeWidth={1.75} /></button
            >
            <button class="icon-btn danger" onclick={() => remove(i)} title="Take it out of the PDF (its picture stays)" aria-label="Remove"
              ><XMark size={18} strokeWidth={1.75} /></button
            >
          </li>
        {/each}
      </ol>
      <p class="dim">About {mb} MB.</p>
    </section>

    <section>
      <h3>Folder</h3>
      <div class="row">
        <Folder size={18} strokeWidth={1.75} />
        <span class="where">{folderShown ?? 'None chosen yet'}</span>
        <button class="button" onclick={changeFolder}>{folder === null ? 'Choose' : 'Change'}</button>
      </div>
    </section>

    <section>
      <h3>Name</h3>
      <div class="row">
        <input class="grow" bind:value={name} placeholder="letter" aria-label="Name" autocapitalize="off" autocomplete="off" spellcheck="false" />
        <span class="dim mono">.pdf</span>
      </div>
    </section>

    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
</dialog>

<FolderPicker bind:this={picker} />

<style>
  /* As the Scan sheets. */
  .head {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-bottom: var(--hairline);
  }
  .head h2 {
    font-size: 1.1rem;
    text-align: center;
  }
  .body {
    padding: var(--pad);
    display: flex;
    flex-direction: column;
    gap: 18px;
    overflow-y: auto;
    max-height: calc(100dvh - 120px);
  }
  .body > :global(*) {
    flex: none;
  }
  section {
    display: grid;
    /* The sheet's width, whatever is inside: a plain grid column grows to
       a long folder's path and pushes Change off the side. */
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
  h3 {
    margin: 0;
    font-size: 0.75rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--fg-dim);
    font-family: var(--font);
    font-weight: 600;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .where,
  .grow {
    flex: 1;
    min-width: 0;
  }
  .where {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The pages: a thumbnail, the name, then up, down and out. */
  .pages {
    list-style: none;
    margin: 0;
    padding: 6px;
    display: grid;
    gap: 2px;
    border-radius: 12px;
    --under: var(--bg);
    background: var(--bg);
  }
  .pages li {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .pages img {
    width: 30px;
    height: 40px;
    object-fit: contain;
    flex: none;
    margin-right: 6px;
    background: var(--stage);
    border-radius: 2px;
  }
  .pages .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.9rem;
  }
  .pages .icon-btn {
    color: var(--fg);
  }
  .pages .danger {
    color: var(--label-red);
  }
  .mono {
    font-family: var(--font-mono);
  }
  p {
    margin: 0;
    font-size: 0.88rem;
  }
  .dim {
    color: var(--fg-dim);
  }
  .err {
    color: var(--label-red);
  }
</style>
