<!-- The holder preview with its frame boxes (SPEC 8; docs/options/frames,
     option A). Shows `view`, a part of the holder (all of it on the strip,
     one frame and its margin in the Crop view), scaled to fit `fit` tall.

     Click a box to choose it. The chosen box moves by dragging and resizes
     by its corners (keeping its shape with `lock`), and carries a trash
     button (`ondelete`); with `draw`, dragging on empty film draws a new
     one. With `include`, each box has a checkbox: ticked, Scan takes it.
     A double click opens the frame (`onopen`).
     Boxes are in the holder's own terms (shares of its width and height),
     so the same frames show on the strip and zoomed in. -->
<script lang="ts" module>
  /** A frame box on the page: its place, and whether it is scanned. */
  export interface FrameBox {
    id: number;
    x: number;
    y: number;
    w: number;
    h: number;
    strip: number;
    keep: boolean;
  }

  /** "2-3": the strip, then the frame's place along it, from the left, or
   *  from the right on a strip lying reversed in the holder (`reversed`,
   *  by strip: turned 180 degrees), as the Scan sheet numbers them. */
  export function label(f: FrameBox, all: FrameBox[], reversed: Record<number, boolean> = {}): string {
    const same = all
      .filter((g) => g.strip === f.strip)
      .sort((a, b) => (reversed[f.strip] ? b.x - a.x : a.x - b.x));
    return `${f.strip}-${same.indexOf(f) + 1}`;
  }
</script>

<script lang="ts">
  import { Check, Trash2 } from '@lucide/svelte';

  interface View {
    x: number;
    y: number;
    w: number;
    h: number;
  }

  let {
    src,
    width,
    height,
    frames = $bindable(),
    current = $bindable(),
    view = { x: 0, y: 0, w: 1, h: 1 },
    only = false,
    draw = false,
    fit,
    marks = {},
    onchange,
    onpick,
    picking = false,
    landing = false,
    reversed = {},
    lock = false,
    shape = 1.5,
    ondelete,
    include = false,
    verb = 'Scan',
    oneStrip = false,
    onopen,
  }: {
    src: string;
    /** The preview's size in pixels, for its shape. */
    width: number;
    height: number;
    frames: FrameBox[];
    current: number | null;
    view?: View;
    /** Show only the chosen box (the Crop view). */
    only?: boolean;
    /** Dragging on empty film draws a box. */
    draw?: boolean;
    /** The most height to take, as CSS (32vh, 100cqh). */
    fit: string;
    /** Frames with settings of their own get a dot. */
    marks?: Record<number, boolean>;
    /** A box was drawn, moved or resized (on release). */
    onchange?: () => void;
    /** With `picking`, a click samples the film base here instead
     *  (shares of the holder). */
    onpick?: (x: number, y: number) => void;
    picking?: boolean;
    /** Just found: the boxes land one after another, in reading order. */
    landing?: boolean;
    /** Strips lying reversed in the holder: their frames count from the right. */
    reversed?: Record<number, boolean>;
    /** Resizing keeps the film format's shape, and a new box takes it. */
    lock?: boolean;
    /** The film format's shape, width over height along the film: what
     *  `lock` keeps (turned, for a box standing the other way). */
    shape?: number;
    /** The chosen box's trash button; none without this. */
    ondelete?: () => void;
    /** A checkbox on each box: Include (ticked) or skip. */
    include?: boolean;
    /** What takes an included box, for its tooltip: Scan, or Export. */
    verb?: string;
    /** One strip (a file cut into frames): boxes are numbered 1, 2, 3. */
    oneStrip?: boolean;
    /** A double click on a box: open it in the Frame view. */
    onopen?: () => void;
  } = $props();

  /** Each box's place in reading order (strip, then along it). */
  const order = $derived(
    new Map(
      [...frames]
        .sort((a, b) => a.strip - b.strip || (reversed[a.strip] ? b.x - a.x : a.x - b.x) || a.y - b.y)
        .map((f, i) => [f.id, i]),
    ),
  );

  const aspect = $derived((view.w * width) / (view.h * height));

  /** A box's name on its tag: "2-3", or "3" on one strip. */
  const tag = (f: FrameBox) => (oneStrip ? String((order.get(f.id) ?? 0) + 1) : label(f, frames, reversed));
  const shown = $derived(only ? frames.filter((f) => f.id === current) : frames);

  // ---- Dragging ---------------------------------------------------------------

  let el: HTMLDivElement;
  let nextId = 1e6;
  /** The holder's height on screen, to see where the trash button fits. */
  let shownHeight = $state(0);

  /** Where the chosen box's trash button goes: in the gap below the box
   *  (above it, for a box in the lower half), on the other side when that
   *  gap is too narrow, and inside the box's top-right corner when neither
   *  fits, as on a strip whose frames fill it. Outside the holder it
   *  would be cut off. */
  function trashAt(f: FrameBox): 'below' | 'above' | 'inside' {
    const px = (v: number) => (v / view.h) * shownHeight;
    const above = px(f.y - view.y);
    const below = px(view.y + view.h - f.y - f.h);
    const room = 28;
    const first = f.y + f.h / 2 > 0.5 ? 'above' : 'below';
    if ((first === 'above' ? above : below) >= room) return first;
    if ((first === 'above' ? below : above) >= room) return first === 'above' ? 'below' : 'above';
    return 'inside';
  }

  type Handle = 'move' | 'nw' | 'ne' | 'sw' | 'se';
  let drag: {
    f: FrameBox;
    handle: Handle;
    start: { x: number; y: number; w: number; h: number };
    px: number;
    py: number;
    fresh: boolean;
    /** The shape to keep, width over height in pixels, with `lock`. */
    ratio: number;
  } | null = null;

  /** A pointer position as a point of the holder. */
  function at(e: PointerEvent): [number, number] {
    const r = el.getBoundingClientRect();
    return [view.x + ((e.clientX - r.left) / r.width) * view.w, view.y + ((e.clientY - r.top) / r.height) * view.h];
  }

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    const [hx, hy] = at(e);
    if (picking) {
      onpick?.(hx, hy);
      return;
    }
    const t = e.target as HTMLElement;
    // The trash button and the checkbox take their own clicks.
    if (t.closest('.del, .inc')) return;
    const boxEl = t.closest<HTMLElement>('[data-id]');
    let f: FrameBox | undefined;
    let handle: Handle = 'move';
    let fresh = false;
    if (boxEl) {
      f = frames.find((g) => g.id === Number(boxEl.dataset.id));
      if (!f) return;
      if (f.id !== current) {
        // The first click only chooses; drags start on the chosen box.
        current = f.id;
        return;
      }
      handle = (t.dataset.h as Handle) ?? 'move';
    } else if (draw) {
      // A new box from here, on the strip nearest the pointer.
      const near = frames.reduce<FrameBox | null>(
        (b, g) => (!b || Math.abs(g.y + g.h / 2 - hy) < Math.abs(b.y + b.h / 2 - hy) ? g : b),
        null,
      );
      f = { id: nextId++, x: hx, y: hy, w: 0, h: 0, strip: near?.strip ?? 1, keep: true };
      frames.push(f);
      f = frames[frames.length - 1];
      current = f.id;
      handle = 'se';
      fresh = true;
    } else return;
    // The format's shape, lying or standing as the box is (a new box lies
    // along the film).
    const now = f.w && f.h ? (f.w * width) / (f.h * height) : shape;
    const ratio = Math.abs(Math.log(now / shape)) <= Math.abs(Math.log(now * shape)) ? shape : 1 / shape;
    drag = { f, handle, start: { x: f.x, y: f.y, w: f.w, h: f.h }, px: hx, py: hy, fresh, ratio };
    el.setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  function move(e: PointerEvent) {
    if (!drag) return;
    const [hx, hy] = at(e);
    const dx = hx - drag.px;
    const dy = hy - drag.py;
    const { f, start: s, handle: k } = drag;
    let { x, y, w, h } = s;
    if (k === 'move') {
      x += dx;
      y += dy;
    }
    if (k === 'nw' || k === 'sw') {
      x += dx;
      w -= dx;
    }
    if (k === 'ne' || k === 'se') w += dx;
    if (k === 'nw' || k === 'ne') {
      y += dy;
      h -= dy;
    }
    if (k === 'sw' || k === 'se') h += dy;
    if (lock && k !== 'move') {
      // Keep the shape: whichever side the pointer pulled further sets the
      // size, and the corner across from the one dragged stays put.
      const [x1, y1] = [k === 'nw' || k === 'sw' ? s.x + s.w : s.x, k === 'nw' || k === 'ne' ? s.y + s.h : s.y];
      const wpx = Math.max(Math.abs(w) * width, Math.abs(h) * height * drag.ratio, 1);
      w = wpx / width;
      h = wpx / drag.ratio / height;
      x = k === 'nw' || k === 'sw' ? x1 - w : x1;
      y = k === 'nw' || k === 'ne' ? y1 - h : y1;
    }
    // A box dragged past its far corner turns inside out: keep it upright.
    if (w < 0) [x, w] = [x + w, -w];
    if (h < 0) [y, h] = [y + h, -h];
    // Inside the holder.
    x = Math.max(0, Math.min(x, 1 - w));
    y = Math.max(0, Math.min(y, 1 - h));
    Object.assign(f, { x, y, w: Math.min(w, 1), h: Math.min(h, 1) });
  }

  function up() {
    if (!drag) return;
    const { f, fresh } = drag;
    drag = null;
    // A click on empty film, not a drag: no box.
    if (fresh && (f.w * width < 40 || f.h * height < 40)) {
      frames = frames.filter((g) => g !== f);
      current = frames[0]?.id ?? null;
      return;
    }
    onchange?.();
  }

  const pct = (v: number) => `${v * 100}%`;
</script>

<div
  class="holder"
  class:picking
  class:draw
  class:landing
  bind:this={el}
  bind:clientHeight={shownHeight}
  style:aspect-ratio={aspect}
  style:width="min(100%, calc({fit} * {aspect}))"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  role="application"
  aria-label="Holder preview: frames"
>
  <img
    {src}
    alt=""
    draggable="false"
    style:width={pct(1 / view.w)}
    style:height={pct(1 / view.h)}
    style:left={pct(-view.x / view.w)}
    style:top={pct(-view.y / view.h)}
  />
  {#each shown as f (f.id)}
    <!-- A double click opens the frame: a mouse shortcut for the Frame
         view's button and the 3 key. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="box"
      class:cur={f.id === current}
      class:skip={!f.keep}
      data-id={f.id}
      style:left={pct((f.x - view.x) / view.w)}
      style:top={pct((f.y - view.y) / view.h)}
      style:width={pct(f.w / view.w)}
      style:height={pct(f.h / view.h)}
      style:--dim={only ? 'rgb(0 0 0 / 0.5)' : 'transparent'}
      style:--i={order.get(f.id) ?? 0}
      ondblclick={() => onopen?.()}
    >
      {#if include && !only}
        <button class="inc" class:on={f.keep} onclick={() => (f.keep = !f.keep)} aria-pressed={f.keep}
          title={f.keep ? `Included: ${verb} takes this frame (K). Click to skip it (X)` : 'Skipped (X). Click to include it (K)'}
          aria-label="Include {tag(f)}">{#if f.keep}<Check size={13} strokeWidth={3} />{/if}</button
        >
      {/if}
      {#if !only}
        <span class="tag">{tag(f)}{#if marks[f.id]}<i class="own" title="Has settings of its own"></i>{/if}</span>
      {/if}
      {#if f.id === current && ondelete && !only}
        {@const where = trashAt(f)}
        <button class="del" class:above={where === 'above'} class:inside={where === 'inside'} onclick={ondelete} title="Remove this box (Delete)" aria-label="Remove this box"
          ><Trash2 size={13} strokeWidth={2} /></button
        >
      {/if}
      {#if f.id === current}
        <i class="h nw" data-h="nw"></i><i class="h ne" data-h="ne"></i>
        <i class="h sw" data-h="sw"></i><i class="h se" data-h="se"></i>
      {/if}
    </div>
  {/each}
</div>

<style>
  .holder {
    position: relative;
    overflow: hidden;
    margin: auto;
    user-select: none;
    /* A finger swiping up or down over the strip scrolls the page; across,
       it draws a box. The chosen box and its handles take every touch
       (below), so they drag rather than scroll. */
    touch-action: pan-y;
    background: #000;
  }
  .draw {
    cursor: crosshair;
  }
  img {
    position: absolute;
    max-width: none;
    pointer-events: none;
  }
  .box {
    position: absolute;
    border: 2px solid rgb(184 187 38 / 0.55);
    border-radius: 2px;
    cursor: pointer;
    /* The Crop view dims the film around the frame. */
    box-shadow: 0 0 0 9999px var(--dim);
  }
  /* Found by a preview: each box lands in turn. */
  .landing .box {
    animation: land 0.28s ease-out both;
    animation-delay: calc(var(--i) * 110ms);
  }
  @keyframes land {
    from {
      opacity: 0;
      transform: scale(1.06);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .landing .box {
      animation: none;
    }
  }
  .box.cur {
    border-color: var(--label-green);
    cursor: move;
    touch-action: none;
  }
  .box.skip {
    border-style: dashed;
    border-color: rgb(235 219 178 / 0.35);
    background: rgb(0 0 0 / 0.5);
  }
  .tag {
    position: absolute;
    left: 4px;
    top: 2px;
    display: flex;
    gap: 4px;
    align-items: center;
    font-size: 0.72rem;
    font-weight: 600;
    color: #fff;
    text-shadow: 0 1px 2px #000;
    pointer-events: none;
  }
  .own {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--label-yellow);
    box-shadow: 0 0 4px var(--label-yellow);
  }
  /* The chosen box's trash button: a small round one just outside the box,
     in the gap between the strips (under a box in the upper half, over one
     in the lower), so it never covers the frame or its label. */
  /* Include: a checkbox in the box's top-left corner, green when ticked. */
  .inc {
    position: absolute;
    left: 4px;
    top: 4px;
    z-index: 2;
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    background: rgb(29 32 33 / 0.8);
    border: 1.5px solid rgb(235 219 178 / 0.7);
    color: var(--accent-fg, #1d2021);
    cursor: pointer;
    touch-action: manipulation;
  }
  .inc.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .del {
    position: absolute;
    left: 50%;
    top: calc(100% + 3px);
    width: 22px;
    height: 22px;
    margin-left: -11px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: rgb(29 32 33 / 0.8);
    color: var(--label-red);
    cursor: pointer;
  }
  .del.above {
    top: auto;
    bottom: calc(100% + 3px);
  }
  .del.inside {
    top: 4px;
    left: auto;
    right: 4px;
    margin-left: 0;
  }
  .del:hover {
    background: #1d2021;
  }
  /* Corner handles, big enough for a finger on the Crop view. */
  .h {
    position: absolute;
    touch-action: none;
    width: 14px;
    height: 14px;
    background: var(--label-green);
    border: 2px solid #1d2021;
    border-radius: 3px;
  }
  .nw {
    left: -8px;
    top: -8px;
    cursor: nwse-resize;
  }
  .ne {
    right: -8px;
    top: -8px;
    cursor: nesw-resize;
  }
  .sw {
    left: -8px;
    bottom: -8px;
    cursor: nesw-resize;
  }
  .se {
    right: -8px;
    bottom: -8px;
    cursor: nwse-resize;
  }
  .picking,
  .picking .box {
    cursor: crosshair;
  }
</style>
