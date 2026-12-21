<!-- The lamp warming up, as a light bulb (SPEC 8): the bulb's glass fills
     with solid yellow and pulses, no glow around it. The pulse's low point
     rises as the warm-up goes on, so the bulb is fuller by the time the
     V600 is ready. Pointing at it (or a tap) makes it pulse quickly for a
     moment. -->
<script lang="ts">
  import { Lightbulb } from '@lucide/svelte';
  import { onMount } from 'svelte';

  let {
    size = 40,
    seconds = 25,
  }: {
    /** The bulb's size in pixels. */
    size?: number;
    /** About how long the warm-up takes. */
    seconds?: number;
  } = $props();

  /** How far along the warm-up is, 0 to 1, from when the bulb appeared. */
  let warmth = $state(0);
  let flare = $state(false);

  onMount(() => {
    const start = performance.now();
    const tick = setInterval(() => {
      warmth = Math.min(1, (performance.now() - start) / 1000 / seconds);
    }, 250);
    return () => clearInterval(tick);
  });

  function poke() {
    flare = true;
    setTimeout(() => (flare = false), 700);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class="bulb" class:flare style:--warmth={warmth} onpointerenter={poke} onpointerdown={poke} aria-hidden="true">
  <Lightbulb {size} strokeWidth={1.75} />
</span>

<style>
  .bulb {
    display: inline-grid;
    place-items: center;
    flex: none;
    color: var(--label-yellow);
    /* The pulse's low point: a quarter full at first, most of the way by
       the end of the warm-up. */
    --low: calc(0.25 + var(--warmth) * 0.45);
  }
  /* The glass: Lucide's bulb outline is an open path, and a fill closes it
     across the base, so filling the icon fills just the glass. */
  .bulb :global(svg) {
    fill: var(--label-yellow);
    fill-opacity: var(--low);
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    0%,
    100% {
      fill-opacity: var(--low);
    }
    50% {
      fill-opacity: 1;
    }
  }
  .flare :global(svg) {
    animation-duration: 0.35s;
  }
  @media (prefers-reduced-motion: reduce) {
    .bulb :global(svg) {
      animation: none;
      fill-opacity: 0.8;
    }
  }
</style>
