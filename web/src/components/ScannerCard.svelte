<!-- The Scanner card (SPEC 8): the persistent scanner settings as hardware
     keys (kept in settings.toml), and Preview with its progress. -->
<script lang="ts">
  import * as api from '../lib/api';
  import type { ScannerStatus, ScanSettings } from '../lib/types';

  let {
    status,
    onpreview,
    onfilm,
  }: {
    status: ScannerStatus | null;
    onpreview: () => void;
    /** The Film key changed: the roll takes the new film. */
    onfilm: (film: ScanSettings['film']) => void;
  } = $props();

  let settings = $state<ScanSettings | null>(null);
  let failure = $state<string | null>(null);

  $effect(() => {
    api.scanSettings().then(
      (s) => (settings = s),
      (e) => (failure = String(e.message ?? e)),
    );
  });

  async function save(change: Partial<ScanSettings>) {
    if (!settings) return;
    const before = settings;
    settings = { ...settings, ...change };
    try {
      settings = await api.saveScanSettings(settings);
      failure = null;
    } catch (e) {
      settings = before;
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  const FILMS: [ScanSettings['film'], string][] = [
    ['color', 'Color'],
    ['bw', 'B&W'],
    ['slide', 'Slide'],
  ];
  const DPIS = [1600, 2400, 3200, 6400];

  /** Rough size of one 35 mm frame at this resolution: 48 bits a pixel. */
  const frameMb = (dpi: number) => Math.round((((36 / 25.4) * dpi * (24 / 25.4) * dpi) * 6) / 1e6);

  const busy = $derived(status?.job != null);
</script>

<div class="scanner">
  {#if settings}
    <div class="hwdeck">
      <div class="set">
        <span>Film</span>
        <div class="row">
          {#each FILMS as [f, label] (f)}
            <button
              class="hk"
              class:on={settings.film === f}
              aria-pressed={settings.film === f}
              onclick={() => {
                void save({ film: f });
                onfilm(f);
              }}>{label}</button
            >
          {/each}
        </div>
      </div>
      <div class="set">
        <span>DPI</span>
        <div class="row">
          {#each DPIS as d (d)}
            <button
              class="hk"
              class:on={settings.dpi === d}
              class:warn={d === 6400}
              aria-pressed={settings.dpi === d}
              title="About {frameMb(d)} MB a 35 mm frame"
              onclick={() => save({ dpi: d })}>{d}</button
            >
          {/each}
        </div>
      </div>
    </div>
  {/if}

  <div class="go">
    {#if busy}
      <div class="progress" aria-label="Scanning">
        <span style:width="{Math.round((status?.progress ?? 0) * 100)}%"></span>
      </div>
      <button class="button" onclick={() => api.cancel()}>Cancel</button>
    {:else}
      <button class="button primary" onclick={onpreview}>Preview</button>
      <span class="dim small">The whole holder, at 800 dpi: under a minute.</span>
    {/if}
  </div>
  {#if status?.error}<p class="error">{status.error}</p>{/if}
  {#if failure}<p class="error">{failure}</p>{/if}
</div>

<style>
  .scanner {
    display: grid;
    gap: 12px;
  }
  .hwdeck {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 20px;
  }
  .set {
    display: grid;
    gap: 6px;
  }
  .set > span {
    font-size: 0.7rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--fg-dim);
  }
  .row {
    display: flex;
    gap: 7px;
  }
  .go {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .small {
    font-size: 0.8rem;
  }
  .progress {
    flex: 1;
    height: 8px;
    border-radius: 99px;
    background: var(--fill);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.3s;
  }
  .error {
    margin: 0;
    font-size: 0.85rem;
    color: var(--label-red);
  }
</style>
