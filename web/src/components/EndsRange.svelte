<!-- One channel's ends (SPEC 8, Adjust's Advanced): where the negative's
     clearest part (the scene's shadows, left) and densest part (the
     highlights, right) land, as density above the film base, 0 to 2.5. Two
     handles on one track: drag either, or focus one and use the arrow keys. -->
<script lang="ts">
  let {
    label,
    color,
    clear,
    dense,
    base,
    onchange,
  }: {
    label: string;
    /** The channel's color, for its track. */
    color: string;
    /** The ends as linear light, and the film base they are measured from. */
    clear: number;
    dense: number;
    base: number;
    /** New ends, as linear light. */
    onchange: (clear: number, dense: number) => void;
  } = $props();

  /** The track's span, in density above the base. */
  const SPAN = 2.5;
  /** The least gap between the ends. */
  const GAP = 0.05;

  const density = (t: number) => Math.max(0, -Math.log10(Math.max(1e-6, t) / Math.max(1e-6, base)));
  const light = (d: number) => base * Math.pow(10, -d);
  const dClear = $derived(Math.min(SPAN, density(clear)));
  const dDense = $derived(Math.min(SPAN, density(dense)));

  let track: HTMLDivElement;
  let dragging: 'clear' | 'dense' | null = null;

  function at(e: PointerEvent): number {
    const r = track.getBoundingClientRect();
    return Math.min(SPAN, Math.max(0, ((e.clientX - r.left) / r.width) * SPAN));
  }

  function set(which: 'clear' | 'dense', d: number) {
    if (which === 'clear') onchange(light(Math.min(d, dDense - GAP)), dense);
    else onchange(clear, light(Math.max(d, dClear + GAP)));
  }

  function down(e: PointerEvent) {
    const d = at(e);
    // The nearer handle moves.
    dragging = Math.abs(d - dClear) <= Math.abs(d - dDense) ? 'clear' : 'dense';
    track.setPointerCapture(e.pointerId);
    set(dragging, d);
  }

  function move(e: PointerEvent) {
    if (dragging) set(dragging, at(e));
  }

  function key(which: 'clear' | 'dense', e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.01;
    const d = which === 'clear' ? dClear : dDense;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') set(which, d - step);
    else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') set(which, d + step);
    else return;
    e.preventDefault();
  }

  const pct = (d: number) => `${(d / SPAN) * 100}%`;
</script>

<div class="row">
  <span>{label}</span>
  <div
    class="track"
    bind:this={track}
    style:--c={color}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (dragging = null)}
    onpointercancel={() => (dragging = null)}
    role="group"
    aria-label="{label}: the negative's ends"
  >
    <span class="fill" style:left={pct(dClear)} style:width={pct(dDense - dClear)}></span>
    <button class="end clear" style:left={pct(dClear)} onkeydown={(e) => key('clear', e)}
      aria-label="{label}, clear end: {dClear.toFixed(2)} above the base" title="The clearest film: the scene's shadows"></button>
    <button class="end dense" style:left={pct(dDense)} onkeydown={(e) => key('dense', e)}
      aria-label="{label}, dense end: {dDense.toFixed(2)} above the base" title="The densest film: the scene's highlights"></button>
  </div>
  <span class="v">{dClear.toFixed(2)}&ndash;{dDense.toFixed(2)}</span>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr) 72px;
    align-items: center;
    gap: 10px;
    min-height: 32px;
    font-size: 0.88rem;
  }
  .v {
    text-align: right;
    color: var(--fg-dim);
    font-variant-numeric: tabular-nums;
    font-size: 0.8rem;
  }
  .track {
    position: relative;
    height: 22px;
    touch-action: none;
    cursor: pointer;
  }
  .track::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 9px;
    height: 4px;
    border-radius: 2px;
    background: var(--fill-strong);
  }
  .fill {
    position: absolute;
    top: 9px;
    height: 4px;
    border-radius: 2px;
    background: var(--c);
    opacity: 0.8;
  }
  .end {
    position: absolute;
    top: 3px;
    width: 12px;
    height: 16px;
    margin-left: -6px;
    border-radius: 4px;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.4);
  }
  /* The clear end hollow, the dense end filled: shadows and highlights. */
  .clear {
    background: var(--card);
    border: 2px solid var(--c);
  }
  .dense {
    background: var(--c);
  }
  .end:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
