<!-- The Export sheet (SPEC 6, Export), the Scan sheet's twin for open
     files: Output and File (the same settings, kept in settings.toml, as
     segmented controls like glitchRx's Export dialog), the
     folder (Scan's, with the folder picker), and each picture's name,
     editable: a whole file's own name, or NAME-1, NAME-2 for frames cut
     from it. Every name is checked before anything is written, and no file
     is ever replaced. Each file is read once, then its pictures written. -->
<script lang="ts" module>
  import type { Area, RollPart } from '../lib/api';
  import type { Settings } from '../lib/types';

  /** One open file's pictures to export. */
  export interface ExportFile {
    id: number;
    /** The file's name, as Open showed it. */
    file: string;
    items: { name: string; area: Area | null; settings: Settings; roll: RollPart[] }[];
  }
</script>

<script lang="ts">
  import { Folder } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import FolderPicker from './FolderPicker.svelte';
  import * as api from '../lib/api';
  import type { ScanSettings } from '../lib/types';

  let {
    onstatus,
  }: {
    /** How the export goes: running, files written so far, and its error. */
    onstatus: (running: boolean, written: number, error: string | null) => void;
  } = $props();

  const OUTPUTS: [ScanSettings['output'], string, string][] = [
    ['project', 'Project', 'NAME.snrx: the picture as it came, its conversion and the positive in one file, to convert again later'],
    ['picture', 'Picture', 'The positive alone, as a TIFF or JPEG (File)'],
    ['both', 'Both', 'The project, and the positive beside it as a picture'],
  ];
  const FORMATS: [ScanSettings['format'], string, string][] = [
    ['tiff', 'TIFF', '16-bit TIFF: every bit there is, to keep'],
    ['jpeg', 'JPEG', '8-bit JPEG: small, to look at and share. No 16-bit file is kept'],
    ['both', 'Both', 'A 16-bit TIFF and a JPEG of each picture'],
  ];

  let dialog: HTMLDialogElement;
  let picker: FolderPicker;

  let settings = $state<ScanSettings | null>(null);
  let list = $state<ExportFile[]>([]);
  let folder = $state<string | null>(null);
  let folderShown = $state<string | null>(null);
  let error = $state<string | null>(null);
  let starting = $state(false);

  const count = $derived(list.reduce((n, f) => n + f.items.length, 0));

  export async function show(files: ExportFile[]) {
    error = null;
    list = files;
    settings = await api.scanSettings();
    folder = settings.folder;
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
      settings = { ...settings, output: saved.output, format: saved.format };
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
    const f = await picker.pick('Export into', folder);
    if (f === null) return;
    folder = f;
    await findFolder();
  }

  /** What each picture makes, in words. */
  const outputWords = $derived.by(() => {
    if (!settings) return '';
    const f = settings.format;
    const pic = f === 'tiff' ? 'NAME.tif (16-bit TIFF)' : f === 'jpeg' ? 'NAME.jpg (8-bit JPEG)' : 'NAME.tif and NAME.jpg';
    return settings.output === 'project'
      ? 'Project: NAME.snrx, the picture as it came, its conversion and the positive in one file'
      : settings.output === 'picture'
        ? `Picture: the positive, ${pic}`
        : `Both: the project NAME.snrx, and the positive as ${pic}`;
  });

  const ext = $derived(settings?.output !== 'picture' ? '.snrx' : settings?.format === 'jpeg' ? '.jpg' : '.tif');

  /** Check every name, then export file by file; the page hears how it goes. */
  async function start() {
    if (!settings || folder === null || starting) return;
    starting = true;
    error = null;
    const { output, format } = settings;
    const to = folder;
    const jobs = $state.snapshot(list).map((f) => ({ ...f, items: f.items.map((i) => ({ ...i, name: i.name.trim() })) }));
    try {
      await api.exportCheck(
        to,
        output,
        format,
        jobs.flatMap((f) => f.items.map((i) => i.name)),
      );
      settings = await api.saveScanSettings({ ...settings, folder: to });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      starting = false;
      return;
    }
    dialog.close();
    starting = false;
    onstatus(true, 0, null);
    let written = 0;
    for (const f of jobs) {
      try {
        const files = await api.exportDoc(
          f.id,
          to,
          output,
          format,
          f.items.map((i) => ({ ...i.settings, name: i.name, area: i.area, roll: i.roll })),
        );
        written += files.length;
        onstatus(true, written, null);
      } catch (e) {
        onstatus(false, written, `${f.file}: ${e instanceof Error ? e.message : e}`);
        return;
      }
    }
    onstatus(false, written, null);
  }
</script>

<dialog bind:this={dialog} aria-labelledby="export-title">
  <div class="head">
    <button class="icon-btn flat" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"><XMark size={20} strokeWidth={1.75} /></button>
    <h2 id="export-title">Export {count} picture{count === 1 ? '' : 's'}</h2>
    <button class="button primary" onclick={start} disabled={folder === null || !count || starting}>Export</button>
  </div>
  <div class="body">
    {#if settings}
      <!-- Output and File as glitchRx's Export dialog has them: segmented
           controls on a card. Still saved at once to settings.toml. -->
      <section class="card">
        <div class="seg-row">
          <span>Output</span>
          <div class="segmented" role="radiogroup" aria-label="Output">
            {#each OUTPUTS as [o, label, title] (o)}
              <button role="radio" aria-checked={settings.output === o} class:on={settings.output === o} {title} onclick={() => setKey({ output: o })}
                >{label}</button
              >
            {/each}
          </div>
        </div>
        <!-- File: the picture's type. A project always holds 16-bit
             TIFFs, so with Project alone the control rests. -->
        <div class="seg-row" class:resting={settings.output === 'project'}>
          <span>File</span>
          <div class="segmented" role="radiogroup" aria-label="File">
            {#each FORMATS as [f, label, title] (f)}
              <button
                role="radio"
                aria-checked={settings.format === f}
                class:on={settings.format === f}
                disabled={settings.output === 'project'}
                title={settings.output === 'project' ? 'For the picture: a project holds 16-bit TIFFs' : title}
                onclick={() => setKey({ format: f })}>{label}</button
              >
            {/each}
          </div>
        </div>
        <p class="dim">{outputWords}. At each file's own size; each file is read once.</p>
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
      {#each list as f (f.id)}
        <div class="file">
          <span class="from">{f.file}</span>
          <ul>
            {#each f.items as it, i (i)}
              <li>
                <input bind:value={it.name} aria-label="Name" autocapitalize="off" autocomplete="off" spellcheck="false" /><span
                  class="mono dim">{ext}</span
                >
              </li>
            {/each}
          </ul>
        </div>
      {/each}
    </section>

    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
</dialog>

<FolderPicker bind:this={picker} />

<style>
  /* The Scan sheet's (ScanSheet.svelte), for its twin. */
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
  /* Output and File on one card, as glitchRx's Export dialog. */
  .card {
    gap: 12px;
    padding: 12px;
    border-radius: 12px;
    --under: var(--bg);
    background: var(--bg);
  }
  /* A label, then its segmented control filling the rest of the row. */
  .seg-row {
    display: grid;
    grid-template-columns: 4.5em 1fr;
    align-items: center;
    gap: 10px;
  }
  .seg-row.resting {
    opacity: 0.45;
  }
  .where {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* One open file's pictures. */
  .file {
    display: grid;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 12px;
    --under: var(--bg);
    background: var(--bg);
  }
  .from {
    font-size: 0.8rem;
    color: var(--fg-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  li input {
    flex: 1;
    min-width: 0;
    min-height: 30px;
    padding: 4px 8px;
    font-family: var(--font-mono);
    font-size: 0.9rem;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 0.9rem;
  }
  p {
    margin: 0;
    font-size: 0.88rem;
  }
  .err {
    color: var(--label-red);
  }
</style>
