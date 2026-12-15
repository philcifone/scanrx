<!-- The Frame view's picture, with photoRx's zoom and gestures (its
     editor/components/ZoomStage.svelte, without masks, the full view and
     the sharp patch; the math is lib/view.ts, copied unchanged). The same
     with a finger or the mouse:
       - press and hold: the default look (App's), until released, to see
         what the edits did;
       - double tap (or double click), or Z: to 100% and back;
       - two fingers: pinch to zoom, and pan; Ctrl and the wheel, or a
         trackpad pinch, zoom too;
       - zoomed in, one finger (or the middle mouse button) pans, so does
         the wheel;
       - at fit, a sideways swipe on a touch screen steps to the next frame;
       - with the pipette on, a tap picks the film base.
     The picture is the preview's render (an 800 dpi frame is about 1100 px
     wide), so zoom shows the crop and the composition, not grain. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import {
    FIT,
    geometry,
    isZoomed,
    pan,
    pinch,
    placement,
    spread,
    toggle,
    toPhoto,
    wheelZoom,
    type Point,
    type Spread,
    type View,
  } from '../lib/view';

  let {
    src,
    held: heldSrc = null,
    overlay = null,
    alt,
    picking = false,
    reset,
    onhold,
    onpick,
    onstep,
  }: {
    src: string;
    /** The picture shown while held: the default look (null until it
     *  has come). */
    held?: string | null;
    /** Laid over the picture: where it clips. */
    overlay?: string | null;
    alt: string;
    picking?: boolean;
    /** Changes when another frame shows: the view goes back to fit. */
    reset: unknown;
    /** A hold began (true) or ended (false). */
    onhold: (held: boolean) => void;
    /** A tap with the pipette on, at a point of the picture (0 to 1). */
    onpick: (u: number, v: number) => void;
    /** A sideways swipe at fit: the next (1) or previous (-1) frame. */
    onstep: (by: 1 | -1) => void;
  } = $props();

  let box: HTMLDivElement;
  let boxSize = $state({ w: 0, h: 0 });
  let photo = $state({ w: 0, h: 0 });
  let dpr = $state(window.devicePixelRatio || 1);
  let view = $state<View>(FIT);
  let held = $state(false);

  const g = $derived(geometry(boxSize, photo, dpr));
  const rect = $derived(photo.w ? placement(view, g) : null);
  const zoomed = $derived(isZoomed(view));
  /** Past 100%, the render's pixels show as squares rather than blurred. */
  const pixelated = $derived(view.z > g.z100 * 1.01);

  // Another frame: back to fit.
  $effect(() => {
    void reset;
    view = FIT;
  });

  onMount(() => {
    const ro = new ResizeObserver(([entry]) => {
      boxSize = { w: entry.contentRect.width, h: entry.contentRect.height };
      dpr = window.devicePixelRatio || 1;
    });
    ro.observe(box);
    // Svelte adds wheel listeners as passive; this one must cancel. Safari's
    // own pinch events would zoom the whole page.
    const noPageZoom = (e: Event) => e.preventDefault();
    box.addEventListener('wheel', wheel, { passive: false });
    box.addEventListener('gesturestart', noPageZoom);
    box.addEventListener('gesturechange', noPageZoom);
    return () => {
      ro.disconnect();
      box.removeEventListener('wheel', wheel);
      box.removeEventListener('gesturestart', noPageZoom);
      box.removeEventListener('gesturechange', noPageZoom);
    };
  });

  /** Z, from App: to 100% about the middle, and back. */
  export function toggleZoom() {
    view = toggle(view, { x: boxSize.w / 2, y: boxSize.h / 2 }, g);
  }

  // ---- Gestures (photoRx's). The box captures each pointer, so a drag
  // that leaves it still ends here.

  const HOLD_MS = 250; // press this long for the default look
  const SLOP = 8; // pixels a tap may wander
  const DOUBLE_TAP_MS = 300;
  const SWIPE = 50; // pixels across for a step

  type Gesture =
    | { kind: 'press'; start: Point; timer: number; touch: boolean } // a tap, a hold, or the start of a drag
    | { kind: 'pan'; last: Point }
    | { kind: 'swipe'; start: Point } // at fit, on touch: maybe a step
    | { kind: 'hold' } // showing the default look
    | { kind: 'pinch'; last: Spread }
    | { kind: 'spent' }; // ignored until every finger lifts
  let gesture: Gesture | null = null;
  const points = new Map<number, Point>();
  let lastTap: { t: number; p: Point } | null = null;
  let panning = $state(false);

  const at = (e: PointerEvent | WheelEvent): Point => {
    const b = box.getBoundingClientRect();
    return { x: e.clientX - b.left, y: e.clientY - b.top };
  };

  function setHeld(on: boolean) {
    if (held === on) return;
    held = on;
    onhold(on);
  }

  function stopOne() {
    if (gesture?.kind === 'press') clearTimeout(gesture.timer);
    if (gesture?.kind === 'hold') setHeld(false);
  }

  function down(e: PointerEvent) {
    if (!photo.w || (e.target as HTMLElement).closest('button')) return;
    if (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 1) return;
    // A new touch with stale fingers listed (a lift lost outside the page):
    // forget them, or every later touch would pinch against them.
    if (e.isPrimary && points.size) {
      stopOne();
      points.clear();
      gesture = null;
      panning = false;
    }
    box.setPointerCapture(e.pointerId);
    const p = at(e);
    points.set(e.pointerId, p);
    if (points.size === 2) {
      stopOne();
      const [a, b] = [...points.values()];
      gesture = { kind: 'pinch', last: spread(a, b) };
      return;
    }
    if (points.size > 2) return;
    if (e.button === 1) {
      e.preventDefault(); // no autoscroll
      gesture = { kind: 'pan', last: p };
      panning = true;
      return;
    }
    const timer = window.setTimeout(() => {
      if (gesture?.kind !== 'press' || picking) return;
      gesture = { kind: 'hold' };
      setHeld(true);
    }, HOLD_MS);
    gesture = { kind: 'press', start: p, timer, touch: e.pointerType !== 'mouse' };
  }

  function move(e: PointerEvent) {
    if (!points.has(e.pointerId)) return;
    const p = at(e);
    points.set(e.pointerId, p);
    if (!gesture) return;
    switch (gesture.kind) {
      case 'pinch':
        // Step by step from the last move (photoRx): past the zoom's limits
        // a pinch reverses at once.
        if (points.size >= 2) {
          const [a, b] = [...points.values()];
          const now = spread(a, b);
          view = pinch(view, gesture.last, now, g);
          gesture = { kind: 'pinch', last: now };
        }
        break;
      case 'press':
        if (Math.hypot(p.x - gesture.start.x, p.y - gesture.start.y) <= SLOP) break;
        clearTimeout(gesture.timer);
        // A drag: it pans when zoomed in; at fit, a finger may be swiping.
        if (zoomed) {
          panning = true;
          view = pan(view, p.x - gesture.start.x, p.y - gesture.start.y, g);
          gesture = { kind: 'pan', last: p };
        } else {
          gesture = gesture.touch ? { kind: 'swipe', start: gesture.start } : { kind: 'spent' };
        }
        break;
      case 'pan':
        view = pan(view, p.x - gesture.last.x, p.y - gesture.last.y, g);
        gesture = { kind: 'pan', last: p };
        break;
    }
  }

  function up(e: PointerEvent) {
    if (!points.has(e.pointerId)) return;
    points.delete(e.pointerId);
    const was = gesture;
    if (points.size === 0) {
      gesture = null;
      panning = false;
    } else if (was?.kind === 'pinch') {
      gesture = { kind: 'spent' };
    }
    const cancelled = e.type !== 'pointerup';
    if (was?.kind === 'hold') setHeld(false);
    else if (was?.kind === 'press') {
      clearTimeout(was.timer);
      if (!cancelled) tap(at(e));
    } else if (was?.kind === 'swipe' && !cancelled) {
      // Mostly sideways, and far enough not to be a tap.
      const p = at(e);
      const dx = p.x - was.start.x;
      const dy = p.y - was.start.y;
      if (Math.abs(dx) > SWIPE && Math.abs(dx) > 2 * Math.abs(dy)) onstep(dx < 0 ? 1 : -1);
    }
  }

  /** A tap picks with the pipette on; two close together toggle the zoom. */
  function tap(p: Point) {
    if (picking) {
      const u = toPhoto(p, view, g);
      if (u.x >= 0 && u.x <= 1 && u.y >= 0 && u.y <= 1) onpick(u.x, u.y);
      return;
    }
    const now = performance.now();
    const near = lastTap && now - lastTap.t < DOUBLE_TAP_MS && Math.hypot(p.x - lastTap.p.x, p.y - lastTap.p.y) < 30;
    lastTap = near ? null : { t: now, p };
    if (near) view = toggle(view, p, g);
  }

  /** Ctrl and the wheel (or a trackpad pinch) zoom; zoomed, the wheel pans. */
  function wheel(e: WheelEvent) {
    if (!photo.w) return;
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      view = wheelZoom(view, e.deltaY, at(e), g);
    } else if (zoomed) {
      e.preventDefault();
      view = pan(view, -e.deltaX, -e.deltaY, g);
    }
  }
</script>

<div
  class="zoom"
  class:picking
  class:zoomed
  class:panning
  bind:this={box}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onlostpointercapture={up}
  role="img"
  aria-label={alt}
>
  {#if rect}
    <img
      src={held && heldSrc ? heldSrc : src}
      alt=""
      draggable="false"
      class:pixelated
      style:left="{rect.x}px"
      style:top="{rect.y}px"
      style:width="{rect.w}px"
      style:height="{rect.h}px"
    />
    {#if overlay && !held}
      <img
        class="overlay"
        class:pixelated
        src={overlay}
        alt=""
        draggable="false"
        style:left="{rect.x}px"
        style:top="{rect.y}px"
        style:width="{rect.w}px"
        style:height="{rect.h}px"
      />
    {/if}
  {/if}
  <!-- Measures the render; hidden. -->
  <img class="probe" {src} alt="" onload={(e) => {
      const img = e.currentTarget as HTMLImageElement;
      photo = { w: img.naturalWidth, h: img.naturalHeight };
    }} />
  {#if held}<span class="tag">{heldSrc ? 'Default' : 'Default...'}</span>{/if}
</div>

<style>
  .zoom {
    position: absolute;
    inset: 0;
    overflow: hidden;
    /* The gestures are ours: no browser scroll or zoom over the picture. */
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
  }
  .zoom img {
    position: absolute;
    max-width: none;
  }
  .zoom img:first-child {
    box-shadow: 0 4px 18px rgb(0 0 0 / 0.3);
  }
  .overlay {
    pointer-events: none;
  }
  .pixelated {
    image-rendering: pixelated;
  }
  .probe {
    visibility: hidden;
    width: 1px;
    height: 1px;
  }
  .zoomed {
    cursor: grab;
  }
  .panning {
    cursor: grabbing;
  }
  .picking {
    cursor: crosshair;
  }
  .tag {
    position: absolute;
    right: 12px;
    top: 12px;
    padding: 2px 9px;
    border-radius: 99px;
    background: var(--glass);
    color: #eee;
    font-size: 0.8rem;
    pointer-events: none;
  }
</style>
