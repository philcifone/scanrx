<!-- The lamp warming up, as a light bulb (SPEC 8): a soft yellow glow
     behind it breathes in and out, and grows brighter as the warm-up goes
     on, from faint to full over about the time the V600 takes. Pointing at
     it (or a tap) makes it flare for a moment. -->
<script lang="ts">
  import { Lightbulb } from '@lucide/svelte';
  import { onMount } from 'svelte';

  let {
    size = 40,
    seconds = 25,
  }: {
    /** The bulb's size in pixels; the glow is about twice that. */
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
<span class="bulb" class:flare style:--size="{size}px" style:--warmth={warmth} onpointerenter={poke} onpointerdown={poke} aria-hidden="true">
  <i class="glow"></i>
  <Lightbulb size={size} strokeWidth={1.75} />
</span>

<style>
  .bulb {
    position: relative;
    display: inline-grid;
    place-items: center;
    width: var(--size);
    height: var(--size);
    /* The bulb itself warms from the text color to the lamp's yellow. */
    color: color-mix(in srgb, var(--label-yellow) calc(40% + var(--warmth) * 60%), currentColor);
    flex: none;
  }
  .bulb :global(svg) {
    position: relative;
    transition: filter 0.3s;
  }
  /* The glow: a soft yellow disc behind the bulb, breathing. Its strength
     rises with the warmth; the breath rides on top. */
  .glow {
    position: absolute;
    inset: -50%;
    border-radius: 50%;
    background: radial-gradient(
      circle,
      rgb(250 189 47 / 0.65) 0%,
      rgb(250 189 47 / 0.28) 35%,
      rgb(250 189 47 / 0) 70%
    );
    opacity: calc(0.5 + var(--warmth) * 0.5);
    animation: breathe 2.4s ease-in-out infinite;
    transition: opacity 0.4s;
  }
  @keyframes breathe {
    0%,
    100% {
      transform: scale(0.8);
      filter: brightness(0.7);
    }
    50% {
      transform: scale(1.1);
      filter: brightness(1.15);
    }
  }
  .flare .glow {
    opacity: 1;
    animation-duration: 0.7s;
  }
  .flare :global(svg) {
    filter: drop-shadow(0 0 6px rgb(250 189 47 / 0.9));
  }
  @media (prefers-reduced-motion: reduce) {
    .glow {
      animation: none;
    }
  }
</style>
