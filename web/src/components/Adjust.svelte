<!-- The Adjust card (SPEC 5): how a frame or file converts (film, turn,
     source encoding, film base, contrast, the B&W mix) and the rx-develop tools
     after it. Edits the settings in place (the roll's or one frame's); App
     renders on change. Sliders (Slider.svelte) reset with a double tap and
     show their default while their name is held. A dot marks a setting the
     frame has of its own (`marks`). -->
<script lang="ts">
  import type { Settings } from '../lib/types';
  import { defaultSettings } from '../lib/types';
  import Slider from './Slider.svelte';

  let { settings = $bindable(), marks = [] }: { settings: Settings; marks?: string[] } = $props();

  /** Whether the frame has this setting of its own. */
  const m = (leaf: string) => marks.includes(leaf);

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

</script>

<div class="rows">
  <div class="row" class:own={m('conversion.film') || m('conversion.bw')}>
    <span>Film</span>
    <div class="segmented">
      {#each FILMS as [kind, label] (kind)}
        <button class:on={film === kind} onclick={() => setFilm(kind)}>{label}</button>
      {/each}
    </div>
  </div>

  <!-- Turn: quarter turns clockwise, for the level Adjust edits (the roll,
       a strip, a frame), as everything here. A strip loaded upside down
       in the holder takes 180 on its own; its frames then number from the
       right (lib/names.ts). -->
  <div class="row" class:own={m('turns')}>
    <span title="Turn clockwise. R turns a quarter more">Turn</span>
    <div class="segmented">
      {#each [0, 1, 2, 3] as t (t)}
        <button class:on={settings.turns % 4 === t} onclick={() => (settings.turns = t)} aria-label="Turn {t * 90} degrees">{t * 90}&deg;</button>
      {/each}
    </div>
  </div>

  <div class="row" class:own={m('conversion.source_gamma')}>
    <span title="How the file encodes light: Linear for ScanRx's own scans, 1.8 or 2.2 for most other scanning software">Source</span>
    <div class="segmented">
      {#each [[1.0, 'Linear'], [1.8, '1.8'], [2.2, '2.2']] as const as [g, label] (g)}
        <button class:on={settings.conversion.source_gamma === g} onclick={() => (settings.conversion.source_gamma = g)}>{label}</button>
      {/each}
    </div>
  </div>

  {#if settings.conversion.film === 'negative'}
    <div class="row" class:own={m('conversion.base')}>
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

    <Slider
      label="Contrast"
      bind:value={settings.conversion.contrast}
      min={0.5}
      max={2}
      step={0.05}
      fallback={fresh.conversion.contrast}
      own={m('conversion.contrast')}
    />
  {/if}

  {#if settings.conversion.bw}
    {#each MIX as label, i (label)}
      <Slider
        {label}
        bind:value={settings.conversion.mix[i]}
        min={0}
        max={1}
        step={0.01}
        fallback={fresh.conversion.mix[i]}
        own={m('conversion.mix')}
      />
    {/each}
  {/if}
</div>

<div class="rows develop">
  {#each DEVELOP as [key, label, min, max, step] (key)}
    <Slider {label} bind:value={settings.develop[key]} {min} {max} {step} fallback={0} own={m(`develop.${key}`)} />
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
  /* A setting this frame has of its own. */
  .own > span:first-child::after {
    content: ' \2022';
    color: var(--label-yellow);
  }
</style>
