<!-- A scan as it happens (SPEC 8; docs/options/preview-loading, option A):
     while the lamp warms up it glows at the left edge, breathing; then it
     sweeps across and the holder appears behind it, row by row, from the
     server's live picture (GET /api/live). A chip says where the scan is,
     with about how long is left (Cancel is the view bar's Preview key). With `upright` (a page on
     the flatbed) the scan is shown as the glass lies, and the lamp sweeps
     down it. -->
<script lang="ts">
  import type { ScannerStatus } from '../lib/types';
  import WarmBulb from './WarmBulb.svelte';

  let {
    status,
    fit,
    areaMm = [242, 68],
    upright = false,
  }: {
    status: ScannerStatus;
    /** The scanner's film area, landscape, in mm (the profile's). */
    areaMm?: [number, number];
    /** The most height to take, as CSS. */
    fit: string;
    /** The glass as it lies: the lamp moves down, not across. */
    upright?: boolean;
  } = $props();

  /** The holder's shape before the first rows say it: the film area. */
  const aspect = $derived(status.live ? status.live[0] / status.live[1] : areaMm[0] / areaMm[1]);
  const warming = $derived(status.phase === 'warming');

  // The live picture, fetched again as rows come. Loaded off screen and
  // swapped in once decoded, so the strip never flashes empty.
  let src = $state<string | null>(null);
  let asked = -1;
  $effect(() => {
    const p = status.progress;
    if (!status.live || p === asked) return;
    asked = p;
    const url = `/api/live?v=${Math.round(p * 1e4)}`;
    const img = new Image();
    img.onload = () => {
      if (asked === p) src = url;
    };
    img.src = url;
  });

  // About how long is left, from the pace since the lamp started moving.
  let started = 0;
  let left = $state<number | null>(null);
  $effect(() => {
    const p = status.progress;
    if (status.phase !== 'scanning' || p <= 0) {
      left = null;
      return;
    }
    const now = performance.now();
    if (!started) started = now;
    if (p > 0.05) left = Math.max(1, Math.round(((now - started) / 1000) * ((1 - p) / p)));
  });

  const words = $derived(
    warming
      ? 'Warming up the lamp'
      : status.phase === 'finding'
        ? 'Finding frames'
        : status.phase === 'writing'
          ? `Writing the files ${Math.round(status.progress * 100)}%`
          : `Scanning ${Math.round(status.progress * 100)}%`,
  );
</script>

<div class="live" style:aspect-ratio={aspect} style:width="min(100%, calc({fit} * {aspect}))">
  {#if src}<img {src} alt="The scan so far" />{/if}
  <i
    class="lamp"
    class:upright
    class:warm={warming}
    class:on={status.phase === 'scanning'}
    style:left={upright ? null : `${status.phase === 'writing' ? 100 : status.progress * 100}%`}
    style:top={upright ? `${status.phase === 'writing' ? 100 : status.progress * 100}%` : null}
  ></i>
</div>
<div class="chip" role="status">
  <span class="words">{#if warming}<WarmBulb size={16} />{/if}{words}{left ? ` · about ${left} s` : ''}</span>
</div>

<style>
  .live {
    position: relative;
    margin: auto;
    overflow: hidden;
    background: #0b0b0b;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  /* The lamp: a soft bright line at the scan's edge. */
  .lamp {
    position: absolute;
    top: -4%;
    bottom: -4%;
    width: 3px;
    margin-left: -1px;
    background: #fffbe6;
    box-shadow:
      0 0 10px 4px rgb(255 248 220 / 0.55),
      0 0 40px 12px rgb(255 240 200 / 0.18);
    opacity: 0;
    transition:
      opacity 0.3s,
      left 0.4s linear;
  }
  /* Down the glass: the same lamp, lying across. */
  .lamp.upright {
    top: 0;
    bottom: auto;
    left: -4%;
    right: -4%;
    width: auto;
    height: 3px;
    margin: -1px 0 0;
    transition:
      opacity 0.3s,
      top 0.4s linear;
  }
  .lamp.on {
    opacity: 1;
  }
  /* Warming up: the lamp glows at the start, breathing. */
  .lamp.warm {
    opacity: 1;
    animation: breathe 1.8s ease-in-out infinite;
  }
  @keyframes breathe {
    0%,
    100% {
      opacity: 0.35;
    }
    50% {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .lamp.warm {
      animation: none;
      opacity: 0.7;
    }
  }
  .chip {
    position: absolute;
    left: 50%;
    top: 10px;
    transform: translateX(-50%);
    z-index: 3;
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 4px 12px;
    border-radius: 99px;
    background: var(--glass);
    color: #eee;
    font-size: 0.82rem;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .words {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
</style>
