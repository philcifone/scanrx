<!-- Settings, kept in settings.toml: whether frames are found by
     themselves, after a preview and as a file opens (Auto, a hardware key:
     off, the holder starts with no boxes, a file opens whole, and the + key
     adds boxes), and naming (SPEC 6): the sheet's strips and
     frames as ranges (a 35 mm sleeve page: strips 1-7, frames 1-5), and the
     sheet strip the next holder load starts at. A sheet then scans in
     sequential batches: each load takes the next strips; after the last
     strip, the prefix's number goes one up (MB1068 to MB1069) and the strips
     start again. -->
<script lang="ts">
  import { X } from '@lucide/svelte';
  import * as api from '../lib/api';
  import { parseRange } from '../lib/names';
  import type { ScanSettings } from '../lib/types';

  let { onsaved }: { onsaved: (s: ScanSettings) => void } = $props();

  let dialog: HTMLDialogElement;
  let settings = $state<ScanSettings | null>(null);
  let strips = $state('');
  let frames = $state('');
  let next = $state(1);
  let prefix = $state('');
  let auto = $state(true);
  let error = $state<string | null>(null);

  export async function show() {
    error = null;
    settings = await api.scanSettings();
    ({ strips, frames, prefix } = settings);
    next = settings.next_strip;
    auto = settings.auto_find;
    dialog.showModal();
  }

  const sr = $derived(parseRange(strips));
  const fr = $derived(parseRange(frames));
  const ok = $derived(!!sr && !!fr && next >= 1);

  async function save() {
    if (!settings || !ok) return;
    try {
      const s = await api.saveScanSettings({ ...settings, strips, frames, next_strip: next, prefix: prefix.trim(), auto_find: auto });
      dialog.close();
      onsaved(s);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="naming-title">
  <div class="head">
    <button class="icon-btn" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"><X size={20} strokeWidth={1.75} /></button>
    <h2 id="naming-title">Settings</h2>
    <button class="button primary" onclick={save} disabled={!ok}>Save</button>
  </div>
  <div class="body">
    <h3>Frames</h3>
    <div class="row">
      <span>Find frames after a preview, and as a file opens</span>
      <button class="hk" class:on={auto} aria-pressed={auto} onclick={() => (auto = !auto)}>Auto</button>
    </div>
    <p class="dim">Off, a preview starts with no boxes and a file opens whole: add boxes with +, or press Find frames.</p>
    <h3>Naming</h3>
    <p class="dim">
      A frame's name is the prefix, the sheet's strip and the frame along it: {prefix.trim() || 'MB1068'}-{next}-{fr?.[0] ?? 1}.
    </p>
    <label>
      <span>Prefix</span>
      <input bind:value={prefix} placeholder="MB1068" autocapitalize="off" autocomplete="off" spellcheck="false" />
    </label>
    <label>
      <span>Strips</span>
      <input bind:value={strips} placeholder="1-7" class:bad={!sr} inputmode="numeric" />
    </label>
    <label>
      <span>Frames</span>
      <input bind:value={frames} placeholder="1-5" class:bad={!fr} inputmode="numeric" />
    </label>
    <label>
      <span>Next strip</span>
      <input type="number" min="1" bind:value={next} />
    </label>
    <p class="dim">
      Each holder load takes the next strips{sr ? ` (${sr[0]} to ${sr[1]})` : ''}; after the last, the prefix's number goes one up and
      the strips start again. Frames count from {fr?.[0] ?? 1} along each strip, from the right when the strip is turned upside down.
    </p>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
</dialog>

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
    display: grid;
    gap: 12px;
  }
  h3 {
    margin: 4px 0 0;
    font-size: 0.95rem;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 0.9rem;
  }
  label {
    display: grid;
    grid-template-columns: 100px minmax(0, 1fr);
    align-items: center;
    gap: 10px;
    font-size: 0.9rem;
  }
  .bad {
    outline: 2px solid var(--label-red);
  }
  p {
    margin: 0;
    font-size: 0.88rem;
  }
  .err {
    color: var(--label-red);
  }
</style>
