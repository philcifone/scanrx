<!-- The Adjust card (SPEC 8): a film lab's controls for the level it
     edits (the roll, a strip, a frame; a file, or a frame cut from it).

     The film: its kind (a file's may be As is), its turn (a strip's: end
     over end, and Flip), its base, and (for the roll) whose
     statistics set each channel's ends. The print: a histogram of the frame
     shown, Density, Contrast, and Cyan, Magenta and Yellow. Advanced, folded
     away: each channel's ends set by hand, and the B&W mix.

     Edits the settings in place; App renders on change. Sliders
     (Slider.svelte) reset with a double tap and show their reset value
     while their name is held: the level above's (a frame's strip, a
     strip's roll), so a reset also follows it again, or the default on the
     roll. A dot marks a setting this level has of its own (`marks`). -->
<script lang="ts">
  import { ChevronDown, FlipHorizontal2, Info, Pipette, RotateCcw, RotateCw } from '@lucide/svelte';
  import { FORMATS, type FilmFormat } from '../lib/formats';
  import type { Histogram } from '../lib/histogram';
  import type { RGB, Settings, Used } from '../lib/types';
  import { defaultSettings } from '../lib/types';
  import EndsRange from './EndsRange.svelte';
  import Slider from './Slider.svelte';

  let {
    settings = $bindable(),
    parent = null,
    marks = [],
    level,
    files = false,
    told = undefined,
    used = null,
    hist = null,
    showClipped = $bindable(false),
    picking = $bindable(false),
    format = $bindable(null),
    balance = false,
  }: {
    settings: Settings;
    /** The level above's settings: what a reset goes back to. None on the roll. */
    parent?: Settings | null;
    marks?: string[];
    /** Which level this is: the roll's controls include Balance. */
    level: 'roll' | 'strip' | 'frame';
    /** An open file rather than the scanner's: Source shows. */
    files?: boolean;
    /** What the file itself says its Source is (null: it doesn't say);
     *  undefined where that doesn't apply. */
    told?: number | null;
    /** What the shown frame's last render used: its base and ends. */
    used?: Used | null;
    /** The shown frame's histogram. */
    hist?: Histogram | null;
    /** The frame view marks where the picture clips. */
    showClipped?: boolean;
    /** The pipette is on: the next tap on the film picks the base. */
    picking?: boolean;
    /** The film's format, for the holder's roll (null: not shown). */
    format?: FilmFormat | null;
    /** Balance shows here too: a file cut into frames, whose frames are a
     *  roll of their own. */
    balance?: boolean;
  } = $props();

  /** Whether this level has the setting of its own. */
  const m = (leaf: string) => marks.includes(leaf);
  /** What a reset goes back to: the level above, or the default. */
  const fresh = defaultSettings();
  const reset = $derived(parent ?? fresh);

  /** One lab point: a density step of 0.025 (about a twelfth of a stop). */
  const POINT = 0.025;
  const points = (v: number) => {
    const p = Math.round(v / POINT);
    return p > 0 ? `+${p}` : String(p);
  };

  /** The base color as CSS, from linear light (gamma-encoded for the eye):
   *  picked, or what the last render found. */
  const swatch = $derived.by(() => {
    const b = settings.conversion.base ?? used?.base;
    if (!b) return null;
    const [r, g, bl] = b.map((v) => Math.round(255 * Math.pow(Math.min(1, v), 1 / 2.2)));
    return `rgb(${r} ${g} ${bl})`;
  });

  // One Film control for what used to be three: color and B&W negatives
  // convert with the Density method (rx-film's default; Invert stays in the
  // format, not on screen), slide film is only decoded. A file may also be
  // As is (film "as-is": its own pixels, copied exactly), where it starts:
  // the person converts it. The holder's frames are always converted.
  type FilmKind = 'color' | 'bw' | 'slide' | 'as-is';
  const FILMS = $derived<[FilmKind, string][]>([
    ...(files ? [['as-is', 'As is'] as [FilmKind, string]] : []),
    ['color', 'Color'],
    ['bw', 'B&W'],
    ['slide', 'Slide'],
  ]);
  /** A strip of the holder: its Turn is end over end, with Flip. */
  const strip = $derived(level === 'strip' && !files);
  const film = $derived<FilmKind>(
    settings.conversion.film === 'as-is'
      ? 'as-is'
      : settings.conversion.film === 'positive'
        ? 'slide'
        : settings.conversion.bw
          ? 'bw'
          : 'color',
  );
  function setFilm(kind: FilmKind) {
    settings.conversion.film = kind === 'as-is' ? 'as-is' : kind === 'slide' ? 'positive' : 'negative';
    settings.conversion.bw = kind === 'bw';
  }
  const negative = $derived(settings.conversion.film === 'negative');
  /** As is: nothing to convert, so nothing to set but the turn. */
  const asIs = $derived(settings.conversion.film === 'as-is');

  const COLORS = [
    ['Cyan', '#689d6a'],
    ['Magenta', '#b16286'],
    ['Yellow', '#d79921'],
  ] as const;
  const MIX = ['Red', 'Green', 'Blue'] as const;
  const CHANNELS = [
    ['Red', '#fb4934'],
    ['Green', '#b8bb26'],
    ['Blue', '#83a598'],
  ] as const;

  /** Source's explanation, behind its info button. */
  let explain = $state(false);

  /** Advanced, open or folded; remembered in this browser. */
  let advanced = $state(localStorage.getItem('scanrx.advanced') === '1');
  $effect(() => {
    if (advanced) localStorage.setItem('scanrx.advanced', '1');
    else localStorage.removeItem('scanrx.advanced');
  });

  // The ends shown: set by hand, or what the last render found.
  const ends = $derived(settings.conversion.ends ?? used?.ends ?? null);
  const base = $derived(settings.conversion.base ?? used?.base ?? null);

  /** One channel's ends set by hand: the others keep what they showed. */
  function setEnds(c: number, clear: number, dense: number) {
    if (!ends) return;
    const next = { clear: [...ends.clear] as RGB, dense: [...ends.dense] as RGB };
    next.clear[c] = clear;
    next.dense[c] = dense;
    settings.conversion.ends = next;
  }

  /** The histogram as three filled curves, in a 64 by 40 box. */
  function curve(bins: number[]): string {
    const step = 64 / (bins.length - 1);
    return `M0,40 ${bins.map((v, i) => `L${(i * step).toFixed(2)},${(40 - v * 36).toFixed(2)}`).join(' ')} L64,40 Z`;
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
  <!-- Format: the frame's size, on the holder's roll: frame finding looks
       for frames of it, and Ratio keeps its shape. -->
  {#if format}
    <div class="row">
      <span title="The frame's size: frame finding looks for it, and Ratio keeps its shape">Format</span>
      <select bind:value={format} aria-label="Format">
        {#each FORMATS as f (f.id)}
          <option value={f.id}>{f.label}</option>
        {/each}
      </select>
    </div>
  {/if}
  <!-- Turn: a quarter turn either way, for the level Adjust edits (the
       roll, a frame, a file), as everything here. Stored as quarter turns
       clockwise. A strip of the holder turns end over end instead (loaded
       upside down) and flips (loaded emulsion up); either way its frames
       then number from the right (lib/names.ts). -->
  {#if strip}
    <div class="row" class:own={m('turns') || m('flip')}>
      <span>Turn</span>
      <div class="turns">
        <button class="key" class:on={settings.turns % 4 === 2} onclick={() => (settings.turns = (settings.turns + 2) % 4)}
          aria-pressed={settings.turns % 4 === 2} title="Turn the strip end over end: loaded upside down (R)" aria-label="Turn end over end"
          ><RotateCw size={20} strokeWidth={1.75} /></button
        >
        <button class="key" class:on={settings.flip} onclick={() => (settings.flip = !settings.flip)} aria-pressed={settings.flip}
          title="Flip the strip left to right: loaded emulsion side up" aria-label="Flip"><FlipHorizontal2 size={20} strokeWidth={1.75} /></button
        >
      </div>
    </div>
  {:else}
    <div class="row" class:own={m('turns')}>
      <span>Turn</span>
      <div class="turns">
        <button class="key" onclick={() => (settings.turns = (settings.turns + 3) % 4)}
          title="Turn left (Shift+R)" aria-label="Turn left"><RotateCcw size={20} strokeWidth={1.75} /></button
        >
        <button class="key" onclick={() => (settings.turns = (settings.turns + 1) % 4)}
          title="Turn right (R)" aria-label="Turn right"><RotateCw size={20} strokeWidth={1.75} /></button
        >
      </div>
    </div>
  {/if}
  <!-- Source: only for open files (ScanRx's own scans are always linear).
       Shown As is too: the file's own pixels show for the eye by it. -->
  {#if files}
    <div class="row" class:own={m('conversion.source_gamma')}>
      <span class="name">
        Source
        <button class="info" class:on={explain} onclick={() => (explain = !explain)} aria-expanded={explain}
          aria-label="What Source means" title="What Source means"><Info size={15} strokeWidth={1.75} /></button>
      </span>
      <div class="segmented">
        {#each [[1.0, 'Linear'], [1.8, '1.8'], [2.2, '2.2']] as const as [g, label] (g)}
          <button class:on={settings.conversion.source_gamma === g} onclick={() => (settings.conversion.source_gamma = g)}>{label}</button>
        {/each}
      </div>
    </div>
    {#if told === null}
      <p class="explain">The file doesn't say how it stores light: choose, and check the picture.</p>
    {:else if told !== undefined && told !== settings.conversion.source_gamma}
      <p class="explain">The file says {told === 1 ? 'Linear' : told}.</p>
    {/if}
    {#if explain}
      <p class="explain">
        How the file stores light. A scanner counts light directly (linear); most scanning software bends
        the numbers with a gamma curve before saving. ScanRx's own negatives are Linear. A file from Epson Scan,
        VueScan or SilverFast is usually 2.2 (1.8 on older Macs). The wrong choice shows as odd contrast and
        color.
      </p>
    {/if}
  {/if}
  {#if negative}
    <!-- Film base: the clear film's color, the zero every density is
         measured from. Auto: from the clear film between the strip's frames
         (the clearest part of a file). Picked: with the pipette. -->
    <div class="row" class:own={m('conversion.base')}>
      <span title="The color of clear film, where no light reached it: every density is measured from it">Film base</span>
      <span class="base">
        {#if swatch}<span class="swatch" style:background={swatch}></span>{/if}
        {#if settings.conversion.base}
          <span>Picked</span>
          <button class="link" onclick={() => (settings.conversion.base = null)} title="Measure it again from clear film">Use auto</button>
        {:else}
          <span class="dim" title={files ? 'From the clearest part of the picture' : "From the clear film between the strip's frames"}>Auto</span>
        {/if}
        <button class="key" class:on={picking} onclick={() => (picking = !picking)} aria-pressed={picking}
          title="Pick the film base: tap clear film, between frames or on the rebate (B)" aria-label="Pick the film base"
          ><Pipette size={20} strokeWidth={1.75} /></button
        >
      </span>
    </div>
  {/if}
  {#if (level === 'roll' || balance) && negative}
    <div class="row" class:own={m('conversion.balance')}>
      <span title="Whose film sets each channel's ends: each frame's own, or the whole roll's, so frames match">Balance</span>
      <div class="segmented">
        <button class:on={settings.conversion.balance === 'frame'} onclick={() => (settings.conversion.balance = 'frame')}
          >Each frame</button
        >
        <button class:on={settings.conversion.balance === 'roll'} onclick={() => (settings.conversion.balance = 'roll')}
          >{files ? 'Whole strip' : 'Whole roll'}</button
        >
      </div>
    </div>
  {/if}
</div>

<div class="rows print">
  {#if hist}
    <!-- The shown frame's histogram. The corners light when the picture
         clips; a tap on either shows where, on the frame. -->
    <div class="hist">
      <svg viewBox="0 0 64 40" preserveAspectRatio="none" aria-hidden="true">
        <path d={curve(hist.bins[0])} fill="#fb4934" />
        <path d={curve(hist.bins[1])} fill="#b8bb26" />
        <path d={curve(hist.bins[2])} fill="#458588" />
      </svg>
      <button class="clip lo" class:lit={hist.low} class:on={showClipped} onclick={() => (showClipped = !showClipped)}
        title={hist.low ? 'Shadows clip to black. Show where' : 'No shadows clip'} aria-pressed={showClipped}
        aria-label="Show where the shadows clip"></button>
      <button class="clip hi" class:lit={hist.high} class:on={showClipped} onclick={() => (showClipped = !showClipped)}
        title={hist.high ? 'Highlights clip to white. Show where' : 'No highlights clip'} aria-pressed={showClipped}
        aria-label="Show where the highlights clip"></button>
    </div>
  {/if}
  {#if asIs}
    <p class="explain">As is: the file as it is, exported exactly so. Choose its film above to convert it.</p>
  {:else}
    <Slider
      label="Density"
      bind:value={settings.conversion.density}
      min={-1}
      max={1}
      step={POINT}
      fallback={reset.conversion.density}
      format={points}
      own={m('conversion.density')}
    />
    {#if negative}
      <Slider
        label="Contrast"
        bind:value={settings.conversion.contrast}
        min={0.5}
        max={2}
        step={0.05}
        fallback={reset.conversion.contrast}
        own={m('conversion.contrast')}
      />
    {/if}
    {#if !settings.conversion.bw}
      {#each COLORS as [label, color], i (label)}
        <div class="tinted" style:--c={color}>
          <Slider
            {label}
            bind:value={settings.conversion.cmy[i]}
            min={-0.5}
            max={0.5}
            step={POINT}
            fallback={reset.conversion.cmy[i]}
            format={points}
            own={m('conversion.cmy')}
          />
        </div>
      {/each}
    {/if}
  {/if}
</div>

{#if (negative || settings.conversion.bw) && !asIs}
  <button class="fold" class:open={advanced} onclick={() => (advanced = !advanced)} aria-expanded={advanced}>
    <span>Advanced</span>
    <ChevronDown size={18} strokeWidth={1.75} />
  </button>
  {#if advanced}
    <div class="rows">
      {#if negative && ends && base}
        <div class="row head" class:own={m('conversion.ends')}>
          <span>Channel ends</span>
          {#if settings.conversion.ends}
            <button class="link" onclick={() => (settings.conversion.ends = null)}>Auto</button>
          {:else}
            <span class="dim">Auto</span>
          {/if}
        </div>
        {#each CHANNELS as [label, color], c (label)}
          <EndsRange
            {label}
            {color}
            clear={ends.clear[c]}
            dense={ends.dense[c]}
            base={base[c]}
            onchange={(cl, de) => setEnds(c, cl, de)}
          />
        {/each}
        <p class="explain">
          Where the film's clearest part (shadows) and densest part (highlights) land, as density above the
          base. Auto finds them on each frame, or on the whole roll with Balance.
        </p>
      {/if}
      {#if settings.conversion.bw}
        {#each MIX as label, i (label)}
          <Slider
            {label}
            bind:value={settings.conversion.mix[i]}
            min={0}
            max={1}
            step={0.01}
            fallback={reset.conversion.mix[i]}
            own={m('conversion.mix')}
          />
        {/each}
      {/if}
    </div>
  {/if}
{/if}

<style>
  .rows {
    display: grid;
    gap: 8px;
  }
  .print {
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
    white-space: nowrap;
  }
  /* Seven formats in the panel's width. */
  .turns {
    display: flex;
    gap: 7px;
    /* Room under and beside the keys for their edge. */
    padding: 0 var(--key-dx) var(--key-dy) 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .info {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    color: var(--fg-dim);
  }
  .info.on,
  .info:hover {
    color: var(--accent);
  }
  .explain {
    margin: 0;
    font-size: 0.8rem;
    color: var(--fg-dim);
    line-height: 1.45;
  }
  .base {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .base .key {
    margin: 0 0 3px 4px;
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
  .dim {
    color: var(--fg-dim);
    font-size: 0.85rem;
  }
  /* The histogram: three channels over each other on a dark ground. */
  .hist {
    position: relative;
    height: 64px;
    border-radius: 8px;
    overflow: hidden;
    background: #1d2021;
  }
  .hist svg {
    display: block;
    width: 100%;
    height: 100%;
  }
  .hist path {
    mix-blend-mode: screen;
    opacity: 0.75;
  }
  /* The clipping corners: dim triangles that light when the picture clips
     (blue for shadows, red for highlights), ringed while shown. */
  .clip {
    position: absolute;
    top: 0;
    width: 22px;
    height: 22px;
  }
  .clip::after {
    content: '';
    position: absolute;
    top: 4px;
    border: 6px solid transparent;
    opacity: 0.35;
  }
  .clip.lo {
    left: 0;
  }
  .clip.lo::after {
    left: 4px;
    border-top-color: var(--fg-dim);
    border-left-color: var(--fg-dim);
  }
  .clip.hi {
    right: 0;
  }
  .clip.hi::after {
    right: 4px;
    border-top-color: var(--fg-dim);
    border-right-color: var(--fg-dim);
  }
  .clip.lo.lit::after {
    border-top-color: #4585ff;
    border-left-color: #4585ff;
    opacity: 1;
  }
  .clip.hi.lit::after {
    border-top-color: #fb4934;
    border-right-color: #fb4934;
    opacity: 1;
  }
  .clip.on {
    background: rgb(235 219 178 / 0.12);
  }
  /* C, M and Y: a dot of the color before each name. */
  .tinted :global(.name)::before,
  .tinted :global(label)::before {
    content: '';
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 7px;
    border-radius: 50%;
    background: var(--c);
    vertical-align: middle;
  }
  .fold {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    margin-top: 12px;
    padding-top: 10px;
    border-top: var(--hairline);
    font-size: 0.9rem;
    color: var(--fg);
  }
  .fold :global(svg) {
    color: var(--fg-dim);
    transition: transform 0.2s;
  }
  .fold.open :global(svg) {
    transform: rotate(180deg);
  }
  .fold + .rows {
    margin-top: 8px;
  }
  .head {
    min-height: 26px;
  }
  /* A setting this level has of its own. */
  .own > span:first-child::after {
    content: ' \2022';
    color: var(--label-yellow);
  }
</style>
