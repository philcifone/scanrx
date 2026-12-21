<!-- Settings, kept in settings.toml: whether frames are found by
     themselves, after a preview and as a file opens (Auto, a hardware key:
     off, the holder starts with no boxes, a file opens whole, and the + key
     adds boxes), and naming (SPEC 6): the sheet's strips and
     frames as ranges (a 35 mm sleeve page: strips 1-7, frames 1-5), and the
     sheet strip the next holder load starts at. A sheet then scans in
     sequential batches: each load takes the next strips; after the last
     strip, the prefix's number goes one up (MB1068 to MB1069) and the strips
     start again. Then Documents (SPEC 4.2): a page's naming, the prefix
     and the next page's number. Above them, the theme (this browser's).
     Laid out as photoRx's settings: a light head, grouped cards on the
     page's own color, small labels; each mode headed in the heading
     face. -->
<script lang="ts">
  import { FileText, Film } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import * as api from '../lib/api';
  import { parseRange } from '../lib/names';
  import type { ScanSettings } from '../lib/types';
  import { setTheme, theme, type ThemeChoice } from '../lib/theme.svelte';

  /** Appearance, as photoRx's settings offer it. */
  const THEMES: { id: ThemeChoice; label: string }[] = [
    { id: 'light', label: 'Light' },
    { id: 'dark', label: 'Dark' },
    { id: 'system', label: 'System' },
  ];

  let { onsaved }: { onsaved: (s: ScanSettings) => void } = $props();

  let dialog: HTMLDialogElement;
  let settings = $state<ScanSettings | null>(null);
  let strips = $state('');
  let frames = $state('');
  let next = $state(1);
  let prefix = $state('');
  let auto = $state(true);
  let pagePrefix = $state('');
  let pageNext = $state(1);
  let error = $state<string | null>(null);

  export async function show() {
    error = null;
    settings = await api.scanSettings();
    ({ strips, frames, prefix } = settings);
    next = settings.next_strip;
    auto = settings.auto_find;
    pagePrefix = settings.page_prefix;
    pageNext = settings.page_next;
    dialog.showModal();
  }

  const sr = $derived(parseRange(strips));
  const fr = $derived(parseRange(frames));
  const ok = $derived(!!sr && !!fr && next >= 1 && pageNext >= 1);

  async function save() {
    if (!settings || !ok) return;
    try {
      const s = await api.saveScanSettings({ ...settings, strips, frames, next_strip: next, prefix: prefix.trim(), auto_find: auto,
        page_prefix: pagePrefix.trim(), page_next: pageNext });
      dialog.close();
      onsaved(s);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
</script>

<dialog bind:this={dialog} class="settings" aria-labelledby="naming-title">
  <div class="head">
    <button class="icon-btn" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"><XMark size={20} strokeWidth={1.75} /></button>
    <h2 id="naming-title">Settings</h2>
    <button class="button primary" onclick={save} disabled={!ok}>Save</button>
  </div>
  <div class="body">
    <!-- Applied at once, as the top bar's toggle is; not saved with the
         rest, as it belongs to this browser. -->
    <h4 class="section-label">Appearance</h4>
    <div class="segmented" role="radiogroup" aria-label="Appearance">
      {#each THEMES as t (t.id)}
        <button role="radio" aria-checked={theme.choice === t.id} class:on={theme.choice === t.id} onclick={() => setTheme(t.id)}>{t.label}</button>
      {/each}
    </div>
    <p class="dim note">This device only.</p>

    <!-- Film and Documents, each headed as the top bar's toggle names it. -->
    <h3 id="settings-film"><Film size={20} strokeWidth={1.75} />Film</h3>
    <h4 class="section-label">Frames</h4>
    <section class="group" aria-labelledby="settings-film">
      <div class="row">
        <span class="text">
          <span>Find frames</span>
          <span class="dim small">After a preview, and as a file opens</span>
        </span>
        <button class="hk" class:on={auto} aria-pressed={auto} onclick={() => (auto = !auto)}>Auto</button>
      </div>
    </section>
    <p class="dim note">Off, a preview starts with no boxes and a file opens whole: add boxes with +, or press Find frames.</p>

    <h4 class="section-label">Naming</h4>
    <section class="group" aria-label="Film naming">
      <label class="row">
        <span>Prefix</span>
        <input bind:value={prefix} placeholder="MB1068" autocapitalize="off" autocomplete="off" spellcheck="false" />
      </label>
      <label class="row">
        <span>Strips</span>
        <input bind:value={strips} placeholder="1-7" class:bad={!sr} inputmode="numeric" />
      </label>
      <label class="row">
        <span>Frames</span>
        <input bind:value={frames} placeholder="1-5" class:bad={!fr} inputmode="numeric" />
      </label>
      <label class="row">
        <span>Next strip</span>
        <input type="number" min="1" bind:value={next} />
      </label>
    </section>
    <p class="dim note">
      A frame's name is the prefix, the sheet's strip and the frame along it: <b>{prefix.trim() || 'MB1068'}-{next}-{fr?.[0] ?? 1}</b>.
      Each holder load takes the next strips{sr ? ` (${sr[0]} to ${sr[1]})` : ''}; after the last, the prefix's number goes one up and
      the strips start again. Frames count from {fr?.[0] ?? 1} along each strip, from the right when the strip is turned upside down.
    </p>

    <h3 id="settings-documents"><FileText size={20} strokeWidth={1.75} />Documents</h3>
    <h4 class="section-label">Naming</h4>
    <section class="group" aria-label="Documents naming">
      <label class="row">
        <span>Prefix</span>
        <input bind:value={pagePrefix} placeholder="page" autocapitalize="off" autocomplete="off" spellcheck="false" />
      </label>
      <label class="row">
        <span>Next page</span>
        <input type="number" min="1" bind:value={pageNext} class:bad={pageNext < 1} />
      </label>
    </section>
    <p class="dim note">A page's name is the prefix and its number: <b>{pagePrefix.trim() || 'page'}-{pageNext}</b>. Each scan's pages take the next numbers.</p>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
</dialog>

<style>
  /* photoRx's settings (SettingsDialog.svelte): the head on the card's
     color, the body on the page's, its groups cards again. */
  .head {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-bottom: var(--hairline);
  }
  .head h2 {
    font-size: 1.2rem;
    text-align: center;
  }
  .body {
    padding: 8px var(--pad) var(--pad);
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-y: auto;
    max-height: calc(100dvh - 120px);
    background: var(--bg);
  }
  .section-label {
    margin: 10px 4px 0;
  }
  /* Film, Documents: the media, in the heading face with the mode's icon. */
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 18px 4px -2px;
    font-family: var(--font-head);
    font-size: 1.25rem;
    font-weight: 400;
  }
  h3 :global(svg) {
    color: var(--accent);
  }
  .group {
    background: var(--card);
    border-radius: 12px;
    padding: 4px 14px;
    display: flex;
    flex-direction: column;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 52px;
    min-width: 0;
  }
  .row + .row {
    border-top: var(--hairline);
  }
  .row input {
    width: 9rem;
    text-align: right;
  }
  .text {
    display: flex;
    flex-direction: column;
    line-height: 1.25;
    min-width: 0;
  }
  .small {
    font-size: 0.8rem;
  }
  .note {
    margin: 0 4px;
    font-size: 0.8rem;
  }
  .note b {
    color: var(--fg);
    font-weight: 600;
  }
  .bad {
    outline: 2px solid var(--label-red);
  }
  .err {
    margin: 0 4px;
    color: var(--label-red);
  }
</style>
