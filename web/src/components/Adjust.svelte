<!-- The Adjust card (SPEC 5): how the open file converts (film, source
     encoding, film base, contrast, the B&W mix) and the rx-develop tools
     after it. Edits the file's settings in place; App renders on change.
     Double-click a slider to reset it. -->
<script lang="ts">
  import type { Settings } from '../lib/types';
  import { defaultSettings } from '../lib/types';

  let { settings = $bindable() }: { settings: Settings } = $props();

  const fresh = defaultSettings();

  /** The base color as CSS, from linear light (gamma-encoded for the eye). */
  const swatch = $derived.by(() => {
    const b = settings.conversion.base;
    if (!b) return null;
    const [r, g, bl] = b.map((v) => Math.round(255 * Math.pow(Math.min(1, v), 1 / 2.2)));
    return `rgb(${r} ${g} ${bl})`;
  });

  // The rx-develop sliders: [key, label, min, max, step].
  const DEVELOP = [
    ['exposure', 'Exposure', -3, 3, 0.05],
    ['temperature', 'Warmth', -100, 100, 1],
    ['tint', 'Tint', -100, 100, 1],
    ['highlights', 'Highlights', -100, 100, 1],
    ['shadows', 'Shadows', -100, 100, 1],
    ['whites', 'Whites', -100, 100, 1],
    ['blacks', 'Blacks', -100, 100, 1],
  ] as const;

  const MIX = ['Red', 'Green', 'Blue'] as const;

  // One Film control for what used to be three: color and B&W
  // negatives convert with the Density method (rx-film's default; Invert
  // stays in the format, not on screen), slide film is only decoded.
  type FilmKind = 'color' | 'bw' | 'slide';
  const FILMS: [FilmKind, string][] = [
    ['color', 'Color'],
    ['bw', 'B&W'],
    ['slide', 'Slide'],
  ];
  const film = $derived<FilmKind>(
    settings.conversion.film === 'positive' ? 'slide' : settings.conversion.bw ? 'bw' : 'color',
  );
  function setFilm(kind: FilmKind) {
    settings.conversion.film = kind === 'slide' ? 'positive' : 'negative';
    settings.conversion.bw = kind === 'bw';
  }

  const fmt = (v: number, step: number) => (step < 1 ? v.toFixed(2) : String(Math.round(v)));
</script>

<div class="rows">
  <div class="row">
    <span>Film</span>
    <div class="segmented">
      {#each FILMS as [kind, label] (kind)}
        <button class:on={film === kind} onclick={() => setFilm(kind)}>{label}</button>
      {/each}
    </div>
  </div>

  <div class="row">
    <span title="How the file encodes light: Linear for ScanRx's own scans, 1.8 or 2.2 for most other scanning software">Source</span>
    <div class="segmented">
      {#each [[1.0, 'Linear'], [1.8, '1.8'], [2.2, '2.2']] as const as [g, label] (g)}
        <button class:on={settings.conversion.source_gamma === g} onclick={() => (settings.conversion.source_gamma = g)}>{label}</button>
      {/each}
    </div>
  </div>

  {#if settings.conversion.film === 'negative'}
    <div class="row">
      <span>Film base</span>
      <span class="base">
        {#if swatch}
          <span class="swatch" style:background={swatch}></span>
          <button class="link" onclick={() => (settings.conversion.base = null)}>Auto</button>
        {:else}
          <span class="dim">Auto</span>
        {/if}
      </span>
    </div>

    <label class="slider" ondblclick={() => (settings.conversion.contrast = fresh.conversion.contrast)}>
      <span>Contrast</span>
      <input type="range" min="0.5" max="2" step="0.05" bind:value={settings.conversion.contrast} />
      <output>{settings.conversion.contrast.toFixed(2)}</output>
    </label>
  {/if}

  {#if settings.conversion.bw}
    {#each MIX as label, i (label)}
      <label class="slider" ondblclick={() => (settings.conversion.mix[i] = fresh.conversion.mix[i])}>
        <span>{label}</span>
        <input type="range" min="0" max="1" step="0.01" bind:value={settings.conversion.mix[i]} />
        <output>{settings.conversion.mix[i].toFixed(2)}</output>
      </label>
    {/each}
  {/if}
</div>

<div class="rows develop">
  {#each DEVELOP as [key, label, min, max, step] (key)}
    <label class="slider" ondblclick={() => (settings.develop[key] = 0)}>
      <span>{label}</span>
      <input type="range" {min} {max} {step} bind:value={settings.develop[key]} />
      <output>{fmt(settings.develop[key], step)}</output>
    </label>
  {/each}
</div>

<style>
  .rows {
    display: grid;
    gap: 8px;
  }
  .develop {
    margin-top: 12px;
    padding-top: 12px;
    border-top: var(--hairline);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 34px;
    font-size: 0.9rem;
  }
  .segmented button {
    font-size: 0.85rem;
  }
  .base {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .swatch {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .link {
    color: var(--accent);
    font-size: 0.85rem;
  }
  .slider {
    display: grid;
    grid-template-columns: 88px minmax(0, 1fr) 40px;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
  }
  .slider input {
    width: 100%;
  }
  output {
    text-align: right;
    color: var(--fg-dim);
    font-variant-numeric: tabular-nums;
    font-size: 0.85rem;
  }
</style>
