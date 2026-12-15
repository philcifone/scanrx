<!-- One slider row of Adjust, with photoRx's and glitchRx's gestures
     (photoRx: editor/components/RangeInput.svelte and ParamField.svelte):
       - a small tick under the track marks the default;
       - dragging near it snaps onto it (within 1.2% of the track);
       - a double tap (or double click) puts it back on the default;
       - holding the name shows the picture at the default, and letting go
         brings the value back (a peek, not a change).
     It deals in the setting's own values, not slider positions. -->
<script lang="ts">
  import { hold } from '../lib/hold';

  let {
    label,
    value = $bindable(),
    min,
    max,
    step,
    fallback,
    own = false,
    format = (v: number) => (step < 1 ? v.toFixed(2) : String(Math.round(v))),
  }: {
    label: string;
    value: number;
    min: number;
    max: number;
    step: number;
    /** The reset value (the level above's, or the default): where the tick
     *  sits, and what reset and peek show. */
    fallback: number;
    /** The frame has this setting of its own (a dot by the name). */
    own?: boolean;
    format?: (v: number) => string;
  } = $props();

  /** How close counts as "on" the default: 1.2% of the track. */
  const SNAP = 0.012;
  /** Two taps this close in time (ms) and space (px) make a double tap. */
  const DOUBLE_MS = 300;
  const DOUBLE_PX = 24;

  const fraction = (v: number) => Math.min(1, Math.max(0, (v - min) / (max - min)));

  /**
   * Set by a double tap until that finger lifts: the second tap still
   * moves the thumb under it, which would undo the reset.
   */
  let resetting = false;

  function input(e: Event & { currentTarget: HTMLInputElement }) {
    if (resetting) {
      e.currentTarget.value = String(value);
      return;
    }
    let v = Number(e.currentTarget.value);
    if (Math.abs(fraction(v) - fraction(fallback)) <= SNAP) {
      v = fallback;
      e.currentTarget.value = String(v); // the thumb sits on the tick
    }
    value = v;
  }

  // Our own double-tap detection: iOS does not reliably send dblclick to a
  // range input, and the first tap moves the thumb anyway, so a reset on
  // the second one is what the finger expects.
  let lastTap = { t: 0, x: 0, y: 0 };
  function pointerdown(e: PointerEvent) {
    const now = e.timeStamp;
    const near = Math.hypot(e.clientX - lastTap.x, e.clientY - lastTap.y) <= DOUBLE_PX;
    if (now - lastTap.t <= DOUBLE_MS && near) {
      lastTap = { t: 0, x: 0, y: 0 };
      e.preventDefault();
      resetting = true;
      value = fallback;
      return;
    }
    lastTap = { t: now, x: e.clientX, y: e.clientY };
  }

  // After the lifting finger's own change event, which comes first.
  const release = () => setTimeout(() => (resetting = false), 0);

  // ---- Peek: the default while the name is held -----------------------------

  /** The value waiting while the default shows; null when not peeking. */
  let peeked = $state<number | null>(null);

  function peek() {
    if (value === fallback) return;
    peeked = value;
    value = fallback;
  }

  function unpeek() {
    if (peeked === null) return;
    value = peeked;
    peeked = null;
  }

  const moved = $derived(value !== fallback || peeked !== null);
</script>

<div class="slider">
  <span
    class="name"
    class:own
    class:moved
    class:peeking={peeked !== null}
    title="Hold to see the reset value"
    {@attach hold(peek, { onend: unpeek })}>{label}</span
  >
  <span class="wrap">
    <input
      type="range"
      {min}
      {max}
      {step}
      {value}
      style:--pct="{fraction(value) * 100}%"
      oninput={input}
      onchange={(e) => {
        if (resetting) e.currentTarget.value = String(value);
      }}
      onpointerdown={pointerdown}
      onpointerup={release}
      onpointercancel={release}
      aria-label={label}
      title="Double tap to reset"
    />
    <!-- The thumb is 22 px wide, so its centre runs from 11 px to 100% - 11 px. -->
    <span class="tick" style:left="calc(11px + (100% - 22px) * {fraction(fallback)})" aria-hidden="true"></span>
  </span>
  <output>{format(value)}</output>
</div>

<style>
  .slider {
    display: grid;
    grid-template-columns: 88px minmax(0, 1fr) 40px;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
  }
  .name {
    /* Held for a peek: no text selection or callout under the finger. */
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    transition: color 0.15s ease;
  }
  /* A setting away from its default can be held for a peek. */
  .name.moved {
    cursor: pointer;
  }
  .name.peeking {
    color: var(--accent);
  }
  /* A setting this frame has of its own. */
  .name.own::after {
    content: ' \2022';
    color: var(--label-yellow);
  }
  .wrap {
    position: relative;
    min-width: 0;
    display: flex;
    align-items: center;
  }
  input {
    width: 100%;
    /* No double-tap zoom on touch screens: double tap resets instead. */
    touch-action: manipulation;
  }
  .tick {
    position: absolute;
    top: calc(50% + 5px);
    width: 2px;
    height: 6px;
    margin-left: -1px;
    border-radius: 1px;
    background: var(--fg-dim);
    opacity: 0.7;
    pointer-events: none;
  }
  output {
    text-align: right;
    color: var(--fg-dim);
    font-variant-numeric: tabular-nums;
    font-size: 0.85rem;
  }
</style>
