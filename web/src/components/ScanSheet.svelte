<!-- The Scan sheet (SPEC 6), in the shape of glitchRx's Export sheet: the
     folder (with the folder picker and New folder), the names, the output,
     then Scan. A name is the prefix and two numbers: the sheet's strip
     (one per holder strip) and the frame along it, both filled in from the
     naming settings (lib/names.ts) and both editable. The server checks
     every name before the lamp moves, and never replaces a file. -->
<script lang="ts" module>
  import type { Box, Settings } from '../lib/types';

  /** A box on the holder, as the sheet needs it. */
  export interface SheetFrame extends Box {
    id: number;
    keep: boolean;
    settings: Settings;
    /** The frames of its roll, for Balance Roll. */
    roll: Box[];
  }
</script>

<script lang="ts">
  import { Folder } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import FolderPicker from './FolderPicker.svelte';
  import * as api from '../lib/api';
  import { frameNumbers, nameOf, parseRange, stripNumbers } from '../lib/names';
  import type { ScanSettings } from '../lib/types';

  let {
    onstarted,
    onnaming,
    onsettings,
    dpis,
  }: {
    /** The scan started; the last sheet strip this holder used. */
    onstarted: (lastStrip: number) => void;
    /** Open the naming settings. */
    onnaming: () => void;
    /** DPI, Output or File changed (saved at once, as hardware keys are). */
    onsettings?: (s: ScanSettings) => void;
    /** The scanner profile's resolutions. */
    dpis?: number[];
  } = $props();

  const DPIS = $derived(dpis ?? [1600, 2400, 3200, 6400]);
  const OUTPUTS: [ScanSettings['output'], string, string][] = [
    ['project', 'Project', 'NAME.snrx: the negative, its conversion and the positive in one file, to convert again later'],
    ['picture', 'Picture', 'The positive alone, as a TIFF or JPEG (File)'],
    ['both', 'Both', 'The project, and the positive beside it as a picture'],
  ];
  const FORMATS: [ScanSettings['format'], string, string][] = [
    ['tiff', 'TIFF', '16-bit TIFF: every bit the scanner gives, to keep'],
    ['jpeg', 'JPEG', '8-bit JPEG: small, to look at and share. No 16-bit file is kept'],
    ['both', 'Both', 'A 16-bit TIFF and a JPEG of each picture'],
  ];

  /** A hardware key: saved at once, kept in settings.toml. */
  async function setKey(change: Partial<ScanSettings>) {
    if (!settings) return;
    const before = settings;
    settings = { ...settings, ...change };
    try {
      const saved = await api.saveScanSettings({ ...before, ...change });
      settings = { ...settings, dpi: saved.dpi, output: saved.output, format: saved.format };
      onsettings?.(saved);
      error = null;
    } catch (e) {
      settings = before;
      error = e instanceof Error ? e.message : String(e);
    }
  }

  let dialog: HTMLDialogElement;
  let picker: FolderPicker;

  let settings = $state<ScanSettings | null>(null);
  /** Every box on the holder: skipped ones keep their frame numbers. */
  let all = $state<SheetFrame[]>([]);
  /** Which strips lie upside down (numbered from the right). */
  let upside: Record<number, boolean> = {};
  let stripNo = $state<Record<number, number>>({});
  let frameNo = $state<Record<number, number>>({});
  let prefix = $state('');
  let folder = $state<string | null>(null);
  let folderShown = $state<string | null>(null);
  let error = $state<string | null>(null);
  let starting = $state(false);

  const kept = $derived(all.filter((f) => f.keep));
  const strips = $derived([...new Set(kept.map((f) => f.strip))].sort((a, b) => a - b));
  const inStrip = (s: number) => kept.filter((f) => f.strip === s).sort((a, b) => frameNo[a.id] - frameNo[b.id]);

  export async function show(frames: SheetFrame[], upsideDown: Record<number, boolean>) {
    error = null;
    all = frames;
    upside = upsideDown;
    settings = await api.scanSettings();
    prefix = settings.prefix;
    folder = settings.folder;
    renumber(settings);
    await findFolder();
    dialog.showModal();
  }

  /** Fill in the numbers from the naming settings (again, after they change). */
  export function renumber(s: ScanSettings) {
    settings = { ...s, prefix, folder };
    const sr = parseRange(s.strips) ?? [1, 7];
    const fr = parseRange(s.frames) ?? [1, 5];
    stripNo = stripNumbers(
      all.map((f) => f.strip),
      s.next_strip,
      sr,
    );
    const fn: Record<number, number> = {};
    for (const st of new Set(all.map((f) => f.strip))) {
      Object.assign(fn, frameNumbers(all.filter((f) => f.strip === st), fr[0], !!upside[st]));
    }
    frameNo = fn;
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
    const f = await picker.pick('Scan into', folder);
    if (f === null) return;
    folder = f;
    await findFolder();
  }

  const name = (f: SheetFrame) => nameOf(prefix, stripNo[f.strip], frameNo[f.id]);

  /** What each frame makes, in words: NAME.snrx, and the picture as a
   *  TIFF, a JPEG or both. */
  const outputWords = $derived.by(() => {
    if (!settings) return '';
    const f = settings.format;
    const pic =
      f === 'tiff' ? 'NAME.tif (16-bit TIFF)' : f === 'jpeg' ? 'NAME.jpg (8-bit JPEG)' : 'NAME.tif and NAME.jpg';
    return settings.output === 'project'
      ? 'Project: NAME.snrx, the negative, its conversion and the positive in one file'
      : settings.output === 'picture'
        ? `Picture: the positive, ${pic}`
        : `Both: the project NAME.snrx, and the positive as ${pic}`;
  });

  /** About how big a 35 mm frame is at a resolution: 48 bits a pixel. */
  const mbAt = (dpi: number) => Math.round(((36 / 25.4) * dpi * (24 / 25.4) * dpi * 6) / 1e6);
  const frameMb = $derived(settings ? mbAt(settings.dpi) : 0);
  /** The size line: TIFFs by their bits; a JPEG is about a tenth of its
   *  pixels' 8-bit size, too varied to say more. */
  const sizeWords = $derived.by(() => {
    if (!settings) return '';
    const project = settings.output !== 'picture' ? 2 * frameMb : 0;
    const picture = settings.output === 'project' ? 0 : settings.format === 'jpeg' ? 0 : frameMb;
    const jpeg = settings.output !== 'project' && settings.format !== 'tiff';
    const mb = project + picture;
    // What 6400's warning light said: the V600 resolves about 2300 to
    // 2600 dpi (SPEC 4), so past that a scan grows, not sharpens.
    const slow = settings.dpi > 3200 ? ' Slow, and larger without more detail: the V600 resolves about 2400 dpi.' : '';
    return mb
      ? `${settings.dpi} dpi, 16 bits a channel: about ${mb} MB a frame${jpeg ? ', and a JPEG' : ''}.${slow}`
      : `${settings.dpi} dpi, 8-bit JPEG: a few MB a frame.${slow}`;
  });

  async function start() {
    if (!settings || folder === null || starting) return;
    starting = true;
    error = null;
    try {
      settings = await api.saveScanSettings({ ...settings, prefix: prefix.trim(), folder });
      await api.scan(
        folder,
        settings.output,
        settings.format,
        kept.map((f) => ({
          area: { x: f.x, y: f.y, w: f.w, h: f.h, strip: f.strip },
          strip: f.strip,
          name: name(f),
          ...$state.snapshot(f.settings),
          roll: f.roll.map(api.areaOf),
        })),
      );
      dialog.close();
      // The last strip down the holder: the batch's end, for the next one.
      const holderStrips = [...new Set(all.map((f) => f.strip))].sort((a, b) => a - b);
      onstarted(stripNo[holderStrips[holderStrips.length - 1]]);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      starting = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="scan-title">
  <div class="head">
    <button class="icon-btn flat" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"><XMark size={20} strokeWidth={1.75} /></button>
    <h2 id="scan-title">Scan {kept.length} frame{kept.length === 1 ? '' : 's'}</h2>
    <button class="button primary" onclick={start} disabled={folder === null || !kept.length || starting}>Scan</button>
  </div>
  <div class="body">
    {#if settings}
      <section>
        <!-- DPI, Output and File as glitchRx's Export dialog has its
             choices: segmented controls on a card, saved at once to
             settings.toml. 6400's warning is in the size line below. -->
        <div class="card">
          <div class="seg-row">
            <span>DPI</span>
            <div class="segmented" role="radiogroup" aria-label="DPI">
              {#each DPIS as d (d)}
                <button
                  role="radio"
                  aria-checked={settings.dpi === d}
                  class:on={settings.dpi === d}
                  title="About {mbAt(d)} MB a 35 mm frame"
                  onclick={() => setKey({ dpi: d })}>{d}</button
                >
              {/each}
            </div>
          </div>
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
        </div>
        <p class="dim">{outputWords}.</p>
        <p class="dim">{sizeWords} One pass of the lamp over all of them.</p>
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
      <div class="title">
        <h3>Names</h3>
        <button class="link" onclick={onnaming}>Naming settings</button>
      </div>
      <label class="prefix">
        <span>Prefix</span>
        <input bind:value={prefix} placeholder="MB1068" autocapitalize="off" autocomplete="off" spellcheck="false" />
      </label>
      {#each strips as s (s)}
        <div class="strip">
          <label class="stripno">
            <span>Holder strip {s} is sheet strip</span>
            <input type="number" min="1" bind:value={stripNo[s]} aria-label="Sheet strip for holder strip {s}" />
          </label>
          <ul>
            {#each inStrip(s) as f (f.id)}
              <li>
                <span class="mono">{prefix.trim() ? `${prefix.trim()}-` : ''}{stripNo[s]}-</span><input
                  type="number"
                  min="1"
                  bind:value={frameNo[f.id]}
                  aria-label="Frame number"
                /><span class="mono dim">{settings?.output !== 'picture' ? '.snrx' : settings?.format === 'jpeg' ? '.jpg' : '.tif'}</span>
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
  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  /* DPI, Output and File on one card, as glitchRx's Export dialog. */
  .card {
    display: grid;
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
  /* Four DPIs fit a phone's width with narrower segments. */
  .seg-row .segmented button {
    padding: 4px 6px;
  }
  /* File, while Project alone is chosen: it has nothing to set. */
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
  .link {
    color: var(--accent);
    font-size: 0.85rem;
  }
  .prefix,
  .stripno {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 0.9rem;
  }
  .prefix input {
    flex: 1;
    min-width: 0;
  }
  input[type='number'] {
    width: 52px;
    min-height: 30px;
    padding: 4px 8px;
    text-align: center;
  }
  .strip {
    display: grid;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 12px;
    --under: var(--bg);
    background: var(--bg);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 2px;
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
