<!-- The Scan sheet for pages on the flatbed (SPEC 4.2, Document mode;
     docs/options/documents, section 3): the film one's twin, minus Output
     (a page is always a picture). DPI and File, saved at once as hardware
     keys are; the folder; the names, a prefix and a number that keeps
     counting across passes (letter-4, letter-5). The server checks every
     name before the lamp moves, and never replaces a file.

     The same sheet exports the pages of a file opened as a page (`from`):
     Export in place of Scan. Its pixels are the file's, so the resolution
     is the file's own; a file that doesn't say it gets the DPI row, which
     only says what to record (a page's size in a PDF), and isn't kept. -->
<script lang="ts" module>
  /** A page to scan: its box on the glass (shares), and its quarter turns. */
  export interface SheetPage {
    x: number;
    y: number;
    w: number;
    h: number;
    turns: number;
  }

  /** A file opened as a page, to export from. */
  export interface SheetFrom {
    id: number;
    width: number;
    height: number;
    /** Its resolution, when the file says. */
    dpi: number | null;
  }
</script>

<script lang="ts">
  import { FileDown, Folder } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import FolderPicker from './FolderPicker.svelte';
  import * as api from '../lib/api';
  import type { Format, ScanSettings } from '../lib/types';

  let {
    onstarted,
    onexported,
    onsettings,
    dpis,
  }: {
    /** The scan started: how many pages it writes. */
    onstarted: (pages: number) => void;
    /** The pages were exported from a file: the files written. */
    onexported: (files: string[], pages: number) => void;
    /** DPI, File, folder or names changed (saved in settings.toml). */
    onsettings?: (s: ScanSettings) => void;
    /** The profile's page resolutions. */
    dpis?: number[];
  } = $props();

  const DPIS = $derived(dpis ?? [200, 400, 600]);
  const FORMATS: [Format, string, string][] = [
    ['tiff', 'TIFF', '16-bit TIFF: every bit the scanner gives, to keep'],
    ['jpeg', 'JPEG', '8-bit JPEG: small, to read and share; goes into a PDF as it is'],
    ['both', 'Both', 'A 16-bit TIFF and a JPEG of each page'],
  ];

  let dialog: HTMLDialogElement;
  let picker: FolderPicker;

  let settings = $state<ScanSettings | null>(null);
  let pages = $state<SheetPage[]>([]);
  /** The glass's size in mm, for the size line. */
  let glassMm: [number, number] = [215.9, 297.18];
  let prefix = $state('');
  let first = $state(1);
  let folder = $state<string | null>(null);
  let folderShown = $state<string | null>(null);
  let error = $state<string | null>(null);
  let starting = $state(false);
  /** Exporting from a file, not scanning; and the resolution chosen for
   *  one that doesn't say. */
  let from = $state<SheetFrom | null>(null);
  let chosen = $state(600);

  /** Open for a scan of `boxes` on the glass (`mm`), or with `source`, an
   *  export of them from that file. */
  export async function show(boxes: SheetPage[], mm: [number, number], source: SheetFrom | null = null) {
    error = null;
    pages = boxes;
    glassMm = mm;
    from = source;
    settings = await api.scanSettings();
    prefix = settings.page_prefix;
    first = settings.page_next;
    folder = settings.folder;
    chosen = settings.page_dpi;
    await findFolder();
    dialog.showModal();
  }

  /** A hardware key: saved at once, kept in settings.toml. */
  async function setKey(change: Partial<ScanSettings>) {
    if (!settings) return;
    const before = settings;
    settings = { ...settings, ...change };
    try {
      const saved = await api.saveScanSettings({ ...before, ...change });
      settings = { ...settings, page_dpi: saved.page_dpi, page_format: saved.page_format };
      onsettings?.(saved);
      error = null;
    } catch (e) {
      settings = before;
      error = e instanceof Error ? e.message : String(e);
    }
  }

  /** The remembered folder as a person reads it; gone, none. */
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
    const f = await picker.pick(from ? 'Export into' : 'Scan into', folder);
    if (f === null) return;
    folder = f;
    await findFolder();
  }

  /** Page `i`'s name: the prefix and its number. */
  const nameAt = (i: number) => (prefix.trim() ? `${prefix.trim()}-${first + i}` : String(first + i));

  /** The names, as a line: one, two, or the first to the last. */
  const namesLine = $derived(
    pages.length === 1 ? nameAt(0) : pages.length === 2 ? `${nameAt(0)}, ${nameAt(1)}` : `${nameAt(0)} to ${nameAt(pages.length - 1)}`,
  );

  /** About how big the pages are: a TIFF by its bits (6 bytes a pixel in
   *  color, 2 in gray); a JPEG about a byte a pixel (printed pages are all
   *  detail: the magazine scans came out 0.8 to 1.0). */
  const sizeWords = $derived.by(() => {
    if (!settings) return '';
    const px = from
      ? pages.reduce((n, p) => n + p.w * from!.width * p.h * from!.height, 0)
      : pages.reduce((n, p) => n + ((p.w * glassMm[0]) / 25.4) * ((p.h * glassMm[1]) / 25.4), 0) * settings.page_dpi ** 2;
    const tiff = px * (settings.page_tone === 'gray' ? 2 : 6);
    const bytes = (settings.page_format !== 'jpeg' ? tiff : 0) + (settings.page_format !== 'tiff' ? px : 0);
    const mb = Math.max(1, Math.round(bytes / 1e6));
    const size = `About ${mb} MB${pages.length > 1 ? ' in all' : ''}.`;
    return from?.dpi ? `${from.dpi} dpi, as the file says. ${size}` : size;
  });

  const ok = $derived(folder !== null && pages.length > 0 && first >= 1 && !starting);

  /** Scan or export the pages; `toPdf`, they also join the PDF strip. */
  async function start(toPdf = false) {
    if (!settings || folder === null || !ok) return;
    starting = true;
    error = null;
    try {
      settings = await api.saveScanSettings({ ...settings, page_prefix: prefix.trim(), page_next: first, folder });
      onsettings?.(settings);
      const items = pages.map((p, i) => ({ name: nameAt(i), area: api.areaOf(p), turns: p.turns }));
      if (from) {
        const files = await api.exportPages(from.id, {
          folder,
          format: settings.page_format,
          dpi: from.dpi ?? chosen,
          tone: settings.page_tone,
          paper: settings.page_paper,
          stack: toPdf,
          pages: items,
        });
        dialog.close();
        onexported(files, pages.length);
        return;
      }
      await api.flatbedScan({
        folder,
        format: settings.page_format,
        dpi: settings.page_dpi,
        tone: settings.page_tone,
        paper: settings.page_paper,
        stack: toPdf,
        pages: pages.map((p, i) => ({ name: nameAt(i), area: api.areaOf(p), turns: p.turns })),
      });
      dialog.close();
      onstarted(pages.length);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      starting = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="page-scan-title">
  <div class="head">
    <button class="icon-btn flat" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"><XMark size={20} strokeWidth={1.75} /></button>
    <h2 id="page-scan-title">{from ? 'Export' : 'Scan'} {pages.length} page{pages.length === 1 ? '' : 's'}</h2>
    <button class="button primary" onclick={() => start()} disabled={!ok || starting}>{from ? (starting ? 'Exporting...' : 'Export') : 'Scan'}</button>
  </div>
  <div class="body">
    {#if settings}
      <section>
        <div class="card">
          {#if !from}
            <div class="seg-row">
              <span>DPI</span>
              <div class="segmented" role="radiogroup" aria-label="DPI">
                {#each DPIS as d (d)}
                  <button role="radio" aria-checked={settings.page_dpi === d} class:on={settings.page_dpi === d} onclick={() => setKey({ page_dpi: d })}
                    >{d}</button
                  >
                {/each}
              </div>
            </div>
          {:else if from.dpi === null}
            <!-- The file doesn't say: what it was scanned at, to record. -->
            <div class="seg-row">
              <span>DPI</span>
              <div class="segmented" role="radiogroup" aria-label="DPI">
                {#each DPIS as d (d)}
                  <button role="radio" aria-checked={chosen === d} class:on={chosen === d} onclick={() => (chosen = d)}
                    title="What it was scanned at: its pages' size in a PDF">{d}</button
                  >
                {/each}
              </div>
            </div>
          {/if}
          <div class="seg-row">
            <span>File</span>
            <div class="segmented" role="radiogroup" aria-label="File">
              {#each FORMATS as [f, label, title] (f)}
                <button role="radio" aria-checked={settings.page_format === f} class:on={settings.page_format === f} {title}
                  onclick={() => setKey({ page_format: f })}>{label}</button
                >
              {/each}
            </div>
          </div>
        </div>
        {#if from && from.dpi === null}<p class="dim">The file doesn't say its resolution: choose what it was scanned at, for its size in a PDF.</p>{/if}
        <p class="dim">{sizeWords}</p>
      </section>
    {/if}

    <section>
      <h3>Folder</h3>
      <div class="row">
        <Folder size={18} strokeWidth={1.75} />
        <span class="where">{folderShown ?? 'None chosen yet'}</span>
        <button class="button" onclick={changeFolder}>{folder === null ? 'Choose' : 'Change'}</button>
      </div>
    </section>

    <section>
      <h3>Names</h3>
      <div class="row">
        <input class="prefix" bind:value={prefix} placeholder="page" aria-label="Prefix" autocapitalize="off" autocomplete="off" spellcheck="false" />
        <input type="number" min="1" bind:value={first} aria-label="First number" />
      </div>
      <p class="dim mono">{namesLine}</p>
    </section>

    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
  <!-- The same, and the pages join the PDF strip: they slide into it as
       the sheet closes (a scan's, as the scan ends). -->
  <div class="foot">
    <button class="button topdf" onclick={() => start(true)} disabled={!ok || starting}
      ><FileDown size={18} strokeWidth={1.75} />{from ? 'Export, and add to the PDF' : 'Scan, and add to the PDF'}</button
    >
  </div>
</dialog>

<FolderPicker bind:this={picker} />

<style>
  .foot {
    padding: 10px var(--pad) 14px;
    border-top: var(--hairline);
  }
  .topdf {
    width: 100%;
  }
  .topdf :global(svg) {
    color: var(--accent);
  }
  /* As the film's Scan sheet (ScanSheet.svelte). */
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
  .card {
    display: grid;
    gap: 12px;
    padding: 12px;
    border-radius: 12px;
    --under: var(--bg);
    background: var(--bg);
  }
  .seg-row {
    display: grid;
    grid-template-columns: 4.5em 1fr;
    align-items: center;
    gap: 10px;
  }
  .seg-row .segmented button {
    padding: 4px 6px;
  }
  .where {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .prefix {
    flex: 1;
    min-width: 0;
  }
  input[type='number'] {
    width: 64px;
    min-height: 30px;
    padding: 4px 8px;
    text-align: center;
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
