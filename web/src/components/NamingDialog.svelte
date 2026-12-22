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
     face. In the desktop app's window only, Other devices last (slice 14,
     photoRx's card): Keep running, Open to other devices, the address
     with its QR code, and the token; each acts at once, without Save. -->
<script lang="ts">
  import { FileText, Film } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import * as api from '../lib/api';
  import { inDesktop, keepRunning, setKeepRunning, type KeepRunning } from '../lib/desktop';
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

  // The desktop app's server (photoRx's card): Keep running (the systemd
  // service) and Open to other devices, with the address, its QR code and
  // the token below them. Null outside the window.
  let serving = $state<api.Serving | null>(null);
  let keep = $state<KeepRunning | null>(null);
  /** What the server is doing while a switch takes effect, if anything. */
  let serverBusy = $state<string | null>(null);
  let serverError = $state<string | null>(null);
  /** The address whose QR code shows (the LAN's, unless another is tapped). */
  let qrAddress = $state<string | null>(null);
  let qrUrl = $state<string | null>(null);
  let tokenCopied = $state(false);
  let confirmNewToken = $state(false);
  const failed = (e: unknown) => (e instanceof Error ? e.message : String(e));

  /** The address whose code shows: the one tapped, else the first. */
  const qrShown = $derived(
    serving?.open && serving.addresses.length
      ? serving.addresses.includes(qrAddress ?? '')
        ? qrAddress
        : serving.addresses[0]
      : null,
  );

  // The QR code for the address shown, fetched as the window (it needs the
  // window's key); the old image's object URL let go.
  $effect(() => {
    const address = qrShown;
    let url: string | null = null;
    let gone = false;
    if (address) {
      api
        .addressQr(address)
        .then((u) => {
          if (gone) URL.revokeObjectURL(u);
          else qrUrl = url = u;
        })
        .catch(() => (qrUrl = null));
    } else {
      qrUrl = null;
    }
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  });

  async function changeKeepRunning(on: boolean) {
    serverError = null;
    serverBusy = on ? 'Handing ScanRx over to the service...' : 'Bringing ScanRx back into the app...';
    try {
      await setKeepRunning(on);
      keep = await keepRunning();
    } catch (e) {
      serverError = failed(e);
      keep = await keepRunning().catch(() => keep);
    } finally {
      serverBusy = null;
    }
  }

  async function changeOpen(open: boolean) {
    serverError = null;
    try {
      const r = await api.setOpen(open);
      if (r.restarting) {
        serverBusy = open ? 'Opening to other devices...' : 'Closing to other devices...';
        if (!(await api.waitForServer())) {
          serverError = 'ScanRx did not come back. Check its log; the change applies at the next start.';
        }
      }
      serving = await api.serving();
    } catch (e) {
      serverError = failed(e);
    } finally {
      serverBusy = null;
    }
  }

  async function copyToken() {
    if (!serving?.token) return;
    try {
      await navigator.clipboard.writeText(serving.token);
      tokenCopied = true;
      setTimeout(() => (tokenCopied = false), 1500);
    } catch (e) {
      serverError = failed(e);
    }
  }

  /** A new token: the server starts again with it, and this window signs
   *  itself back in with it (`?token=` sets the cookie). */
  async function makeNewToken() {
    confirmNewToken = false;
    serverError = null;
    try {
      const { token } = await api.newToken();
      serverBusy = 'Starting again with the new token...';
      await new Promise((ok) => setTimeout(ok, 900)); // let it stop first
      const until = Date.now() + 30_000;
      while (Date.now() < until) {
        try {
          // Unauthenticated, so any answer means it is back.
          await fetch('/favicon.svg', { cache: 'no-store' });
          location.replace(`/?token=${encodeURIComponent(token)}`);
          return;
        } catch {
          await new Promise((ok) => setTimeout(ok, 400));
        }
      }
      serverError = 'ScanRx did not come back. Check its log.';
    } catch (e) {
      serverError = failed(e);
    }
    serverBusy = null;
  }

  export async function show() {
    error = null;
    serverError = null;
    confirmNewToken = false;
    if (inDesktop()) {
      api
        .serving()
        .then((s) => (serving = s))
        .catch((e) => (serverError = failed(e)));
      keepRunning()
        .then((k) => (keep = k))
        .catch(() => (keep = null));
    }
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
    <button class="icon-btn flat" onclick={() => dialog.close()} title="Cancel" aria-label="Cancel"><XMark size={20} strokeWidth={1.75} /></button>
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
        <button class="hk" class:on={auto} aria-pressed={auto} onclick={() => (auto = !auto)}><i class="led"></i>Auto</button>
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

    {#if serving}
      <h4 class="section-label">Other devices</h4>
      <section class="group" aria-label="Other devices">
        {#if keep?.available}
          <div class="row">
            <span class="text">
              <span>Keep running</span>
              <span class="dim small">Serves with the window closed, and from login</span>
            </span>
            <button class="hk" class:on={keep.on} aria-pressed={keep.on} disabled={serverBusy !== null}
              onclick={() => changeKeepRunning(!keep!.on)}><i class="led"></i>On</button>
          </div>
        {/if}
        <div class="row">
          <span class="text">
            <span>Open to other devices</span>
            <span class="dim small">Phones and browsers on this network</span>
          </span>
          <button class="hk" class:on={serving.open} aria-pressed={serving.open} disabled={serverBusy !== null}
            onclick={() => changeOpen(!serving!.open)}><i class="led"></i>On</button>
        </div>
        {#if serving.open}
          {#each serving.addresses as address (address)}
            {@const shown = qrShown === address}
            <button class="row address" onclick={() => (qrAddress = address)} aria-pressed={shown}>
              {#if shown}
                {#if qrUrl}
                  <img class="qr" src={qrUrl} alt={`QR code for http://${address}:${serving.port}`} />
                {:else}
                  <span class="qr"></span>
                {/if}
              {/if}
              <span class="text">
                <span class="mono">http://{address}:{serving.port}</span>
                {#if shown}
                  <span class="dim small">Scan, or type it, then the token</span>
                {/if}
              </span>
            </button>
          {:else}
            <div class="row">
              <span class="dim small">No network address on this computer.</span>
            </div>
          {/each}
          {#if serving.token}
            <div class="row">
              <span class="text">
                <span>Token</span>
                <span class="dim small mono">{'\u2022'.repeat(16)}</span>
              </span>
              <span class="actions">
                <button class="button" onclick={copyToken} disabled={serverBusy !== null}>{tokenCopied ? 'Copied' : 'Copy'}</button>
                <button class="button" onclick={() => (confirmNewToken = true)} disabled={serverBusy !== null || confirmNewToken}>New</button>
              </span>
            </div>
            {#if confirmNewToken}
              <div class="row">
                <span class="dim small">Every other device signs in again with the new token.</span>
                <span class="actions">
                  <button class="button" onclick={() => (confirmNewToken = false)}>Cancel</button>
                  <button class="button" onclick={makeNewToken}>New token</button>
                </span>
              </div>
            {/if}
          {/if}
        {/if}
      </section>
      {#if serverBusy}<p class="dim note" role="status">{serverBusy}</p>{/if}
      {#if serverError}<p class="err" role="alert">{serverError}</p>{/if}
    {/if}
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
    --under: var(--bg);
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
    --under: var(--card);
    background: var(--card);
    box-shadow: var(--raised-low);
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
  /* Other devices (photoRx's card): an address, with its QR code when
     chosen. */
  .address {
    justify-content: flex-start;
    width: 100%;
    text-align: left;
    color: inherit;
    padding: 8px 0;
  }
  .qr {
    flex: none;
    width: 96px;
    height: 96px;
    border-radius: 6px;
    background: var(--fill);
  }
  .actions {
    flex: none;
    display: flex;
    gap: 10px;
  }
  .mono {
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
  }
</style>
