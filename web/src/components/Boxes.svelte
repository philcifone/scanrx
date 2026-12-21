<!-- The holder preview with its frame boxes (SPEC 8; docs/options/frames,
     option A, and docs/options/two-pages). Shows `view`, a part of the
     picture (the film on the holder, one frame and its margin in the Crop
     view), scaled to fit `fit` tall.

     Click a box to choose it. The chosen box moves by dragging and resizes
     by its corners (keeping its shape with `lock`), never smaller than a
     third of the others; with `draw`, dragging on empty film with a mouse
     draws a new one. A finger never draws: the page's + key adds a box,
     and its trash key removes the chosen one. Each box's number ("1-3") is a badge in its
     corner; with `include` the badge is the Include toggle: green, Scan
     takes the frame; gray and struck through, it is skipped. A double
     click opens the frame (`onopen`). A press near the chosen box's corner
     takes the corner (GRAB), and only the film is clipped: a box at the
     edge keeps its handles.

     With `zoomable`, the picture zooms: a pinch, Ctrl and the wheel, or a
     double tap on empty film (about two frames of the strip there across
     the view; again, back to fit). Zoomed, a swipe or the wheel pans. Handles and badges keep
     their size on screen. A zoomable picture has the whole stage (`fit`
     tall, the width there is): at fit it sits in the middle as it would
     otherwise, and zoomed in it grows past its own shape into the stage.

     Boxes are in the picture's own terms (shares of its width and height).
     With `turns`, the picture is shown that many quarter turns clockwise
     (rendered so by the page: a standing strip lies down with 3, and Turn
     turns it on), and every drag is worked out in those display terms,
     then turned back. One strip's boxes number along it as it lies in
     `numberTurns`, from the right with `reversed`. -->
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

  /** The part of the holder its film is on: along the strips, from the
   *  first box to the last, with a frame's width to spare at either end
   *  (for a frame missed there); across, all of it, so a strip missed
   *  whole still shows. The whole holder with no boxes. */
  export function extentOf(boxes: { x: number; w: number }[]) {
    if (!boxes.length) return { x: 0, y: 0, w: 1, h: 1 };
    const room = Math.max(...boxes.map((b) => b.w));
    const x = Math.max(0, Math.min(...boxes.map((b) => b.x)) - room);
    const x1 = Math.min(1, Math.max(...boxes.map((b) => b.x + b.w)) + room);
    return { x, y: 0, w: x1 - x, h: 1 };
  }
</script>

<script lang="ts">

  interface Rect {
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
    include = false,
    verb = 'Scan',
    oneStrip = false,
    onopen,
    zoomable = false,
    resetKey = null,
    turns = 0,
    numberTurns = null,
    order = null,
  }: {
    src: string;
    /** The picture's size in pixels, for its shape (as it is, not turned). */
    width: number;
    height: number;
    frames: FrameBox[];
    current: number | null;
    /** The part of the picture shown, in display terms. */
    view?: Rect;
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
     *  (shares of the picture, as it is). */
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
    /** The number badge toggles Include (green) or skip (gray). */
    include?: boolean;
    /** What takes an included box, for its tooltip: Scan, or Export. */
    verb?: string;
    /** One strip (a file cut into frames): boxes are numbered 1, 2, 3. */
    oneStrip?: boolean;
    /** A double click on a box: open it on the Frame page. */
    onopen?: () => void;
    /** Pinch, wheel and double tap zoom; zoomed, a swipe pans. */
    zoomable?: boolean;
    /** Another picture (a new preview, another file): back to fit. */
    resetKey?: unknown;
    /** The picture is shown a quarter turn counter-clockwise. */
    turns?: number;
    /** One strip: the turn its boxes number in, left to right (the
     *  turn it opened lying in); `turns` when not given. */
    numberTurns?: number | null;
    /** The boxes' ids in the order to number them, given by the page
     *  (Document's reading order); in place of strips and turns. */
    order?: number[] | null;
  } = $props();

  // ---- Display terms -----------------------------------------------------------
  //
  // Turned a quarter counter-clockwise, the picture's top runs to the left:
  // a point (x, y) shows at (y, 1 - x), and a box (x, y, w, h) at
  // (y, 1 - x - w, h, w).

  /** A box in shares, turned `k` quarter turns clockwise: the top-left
   *  corner goes to the top right, so a point (x, y) lands at (1 - y, x). */
  function turnBy(r: Rect, k: number): Rect {
    let o = { x: r.x, y: r.y, w: r.w, h: r.h };
    for (let i = 0; i < (((k % 4) + 4) % 4); i++) o = { x: 1 - o.y - o.h, y: o.x, w: o.h, h: o.w };
    return o;
  }
  const q = $derived(((turns % 4) + 4) % 4);
  const toD = (r: Rect): Rect => turnBy(r, q);
  const fromD = (r: Rect): Rect => turnBy(r, 4 - q);
  /** The picture's size as shown, in pixels. */
  const W = $derived(q % 2 ? height : width);
  const H = $derived(q % 2 ? width : height);

  // ---- Zoom ------------------------------------------------------------------------

  /** The most zoom, over fit. */
  const ZMAX = 8;
  /** The part shown when zoomed in (display terms); null at fit. */
  let zoomed = $state<Rect | null>(null);
  /** The element's size on screen. Zoomable, it takes the whole stage, so
   *  a zoomed picture grows past the view's own shape into the stage. */
  let ew = $state(0);
  let eh = $state(0);
  /** The element's shape, width over height (the view's until measured). */
  const shape0 = $derived(zoomable && ew > 0 && eh > 0 ? ew / eh : (view.w * W) / (view.h * H));

  /** `r` grown about its middle to the element's shape, and kept on the
   *  view: along an axis where it is larger than the view, centered on it
   *  (the stage shows around the picture); where smaller, inside it. */
  function onView(r: Rect): Rect {
    let w = r.w;
    let h = r.h;
    if ((w * W) / (h * H) < shape0) w = (h * H * shape0) / W;
    else h = (w * W) / (shape0 * H);
    const put = (mid: number, size: number, v0: number, vs: number) =>
      size >= vs ? v0 + (vs - size) / 2 : Math.max(v0, Math.min(mid - size / 2, v0 + vs - size));
    return { x: put(r.x + r.w / 2, w, view.x, view.w), y: put(r.y + r.h / 2, h, view.y, view.h), w, h };
  }

  /** What is shown: the zoomed part, or the whole view, fitted. */
  const vv = $derived(onView(zoomed ?? view));

  $effect(() => {
    void resetKey;
    zoomed = null;
  });

  /** A part to zoom to, at most ZMAX over fit, kept on the view; fit
   *  (or less) is null. */
  function settle(r: Rect): Rect | null {
    const all = onView(view);
    if (r.w >= all.w * 0.999) return null;
    const w = Math.max(r.w, all.w / ZMAX);
    const h = (r.h * w) / r.w;
    return onView({ x: r.x + r.w / 2 - w / 2, y: r.y + r.h / 2 - h / 2, w, h });
  }

  /** Zoom by `k` around a display point, which stays where it is. */
  function zoomAt(k: number, px: number, py: number) {
    const s = 1 / k;
    zoomed = settle({ x: px - (px - vv.x) * s, y: py - (py - vv.y) * s, w: vv.w * s, h: vv.h * s });
  }

  /** Move the zoomed part with a finger or the wheel, by screen pixels. */
  function panBy(dx: number, dy: number) {
    if (!zoomed) return;
    const r = el.getBoundingClientRect();
    zoomed = settle({ ...vv, x: vv.x - (dx / r.width) * vv.w, y: vv.y - (dy / r.height) * vv.h });
  }

  /** A double tap on empty film: close in on the strip there, about two
   *  frames across the view (a strip is already about as wide as the
   *  view, so filling it with the whole strip would gain little), centered
   *  on the strip at the tap; zoomed, back to fit. */
  function zoomToggle(px: number, py: number) {
    zoomedAt = performance.now();
    if (zoomed) {
      zoomed = null;
      return;
    }
    const ds = frames.map((f) => toD(f));
    const near = ds.reduce<Rect | null>((b, d) => (!b || Math.abs(d.y + d.h / 2 - py) < Math.abs(b.y + b.h / 2 - py) ? d : b), null);
    const all = onView(view);
    const k = near ? Math.min(ZMAX, Math.max(2, all.w / (near.w * 2.2))) : 2.5;
    const w = all.w / k;
    const h = all.h / k;
    const cy = near ? near.y + near.h / 2 : py;
    zoomed = settle({ x: px - w / 2, y: cy - h / 2, w, h });
  }

  function wheel(e: WheelEvent) {
    if (!zoomable) return;
    if (e.ctrlKey) {
      const [px, py] = at(e);
      zoomAt(Math.exp(-e.deltaY * 0.01), px, py);
      e.preventDefault();
    } else if (zoomed) {
      panBy(-e.deltaX, -e.deltaY);
      e.preventDefault();
    }
  }

  // ---- Boxes in display terms ------------------------------------------------------

  /** Each box's place in reading order (strip, then along it, as it lies
   *  in `numberTurns`, or as shown). */
  const placeOf = $derived(
    order ? new Map(order.map((id, i) => [id, i])) : new Map(
      frames
        .map((f) => ({ f, d: turnBy(f, numberTurns ?? q) }))
        .sort((a, b) => a.f.strip - b.f.strip || (reversed[a.f.strip] ? b.d.x - a.d.x : a.d.x - b.d.x) || a.d.y - b.d.y)
        .map(({ f }, i) => [f.id, i]),
    ),
  );

  const aspect = $derived((view.w * W) / (view.h * H));

  /** A box's name on its badge: "2-3", or "3" on one strip. */
  const tag = (f: FrameBox) => (oneStrip ? String((placeOf.get(f.id) ?? 0) + 1) : label(f, frames, reversed));
  /** The boxes to draw, with their display rects: the chosen one alone
   *  (Crop), else those the shown part reaches. */
  const shown = $derived(
    frames
      .filter((f) => (only ? f.id === current : true))
      .map((f) => ({ f, d: toD(f) }))
      .filter(({ d }) => only || (d.x < vv.x + vv.w && d.x + d.w > vv.x && d.y < vv.y + vv.h && d.y + d.h > vv.y)),
  );

  // ---- Pointers ----------------------------------------------------------------------

  let el: HTMLDivElement;
  let nextId = 1e6;
  type Handle = 'move' | 'nw' | 'ne' | 'sw' | 'se';
  let drag: {
    f: FrameBox;
    handle: Handle;
    /** The box as it was, in display terms. */
    start: Rect;
    px: number;
    py: number;
    fresh: boolean;
    /** The shape to keep, width over height in display pixels, with `lock`. */
    ratio: number;
    /** The shortest a side may get, in pixels: a third of the other
     *  boxes' (a sliver of a box is too small to see or take). */
    least: number;
  } | null = null;

  /** A third of the other boxes' shorter side (the middle one), in
   *  pixels; 24 with no others. */
  function leastSide(f: FrameBox): number {
    const sides = frames
      .filter((g) => g !== f && g.w > 0 && g.h > 0)
      .map((g) => Math.min(g.w * width, g.h * height))
      .sort((a, b) => a - b);
    return sides.length ? Math.max(24, sides[sides.length >> 1] / 3) : 24;
  }

  /** How near a corner of the chosen box a press takes that corner, in
   *  screen pixels: a finger is wider than the handle it can't see under
   *  itself. A miss would otherwise draw a new box. */
  const GRAB = { mouse: 12, touch: 26 };
  /** A finger moving further than this (screen pixels) is a swipe. */
  const SLOP = 8;
  /** Two taps this close in time and place are a double tap. */
  const DOUBLE = { ms: 300, px: 30 };

  /** Fingers down, for a pinch. */
  const touches = new Map<number, { x: number; y: number }>();
  let pinch: { d: number; x: number; y: number } | null = null;
  /** After a pinch, the finger left on the glass does nothing. */
  let pinched = false;
  /** A finger on empty film, not yet a swipe: a tap, or a double tap. */
  let pending: { id: number; sx: number; sy: number; hx: number; hy: number } | null = null;
  /** A swipe moving the zoomed picture. */
  let panning: { id: number; x: number; y: number } | null = null;
  let lastTap = { t: 0, x: 0, y: 0 };
  /** When a double tap last zoomed: the browser's own dblclick follows it,
   *  on whatever now lies under the finger, and must not open a frame. */
  let zoomedAt = 0;
  /** The last press was a finger: its double taps are the pointer path's. */
  let fingered = false;

  /** The chosen box's corner within reach of this press, if any. */
  function nearCorner(e: PointerEvent): Handle | null {
    const f = frames.find((g) => g.id === current);
    if (!f) return null;
    const d = toD(f);
    const r = el.getBoundingClientRect();
    const sx = (v: number) => r.left + ((v - vv.x) / vv.w) * r.width;
    const sy = (v: number) => r.top + ((v - vv.y) / vv.h) * r.height;
    const reach = e.pointerType === 'mouse' ? GRAB.mouse : GRAB.touch;
    const corners: [Handle, number, number][] = [
      ['nw', sx(d.x), sy(d.y)],
      ['ne', sx(d.x + d.w), sy(d.y)],
      ['sw', sx(d.x), sy(d.y + d.h)],
      ['se', sx(d.x + d.w), sy(d.y + d.h)],
    ];
    let best: Handle | null = null;
    let bestD = reach;
    for (const [k, x, y] of corners) {
      const dd = Math.hypot(e.clientX - x, e.clientY - y);
      if (dd <= bestD) [best, bestD] = [k, dd];
    }
    return best;
  }

  /** A pointer position as a display point. */
  function at(e: { clientX: number; clientY: number }): [number, number] {
    const r = el.getBoundingClientRect();
    return [vv.x + ((e.clientX - r.left) / r.width) * vv.w, vv.y + ((e.clientY - r.top) / r.height) * vv.h];
  }

  /** Start dragging a box (display terms), from the display point (hx, hy). */
  function startDrag(f: FrameBox, handle: Handle, hx: number, hy: number, fresh: boolean) {
    const d = toD(f);
    // The format's shape, lying or standing as the box is (a new box lies
    // along the film).
    const now = d.w && d.h ? (d.w * W) / (d.h * H) : shape;
    const ratio = Math.abs(Math.log(now / shape)) <= Math.abs(Math.log(now * shape)) ? shape : 1 / shape;
    drag = { f, handle, start: d, px: hx, py: hy, fresh, ratio, least: leastSide(f) };
  }

  /** A new box from this display point, on the strip nearest it. */
  function startFresh(hx: number, hy: number) {
    const near = frames.reduce<FrameBox | null>((b, g) => {
      const dg = toD(g);
      return !b || Math.abs(dg.y + dg.h / 2 - hy) < Math.abs(toD(b).y + toD(b).h / 2 - hy) ? g : b;
    }, null);
    const r = fromD({ x: hx, y: hy, w: 0, h: 0 });
    frames.push({ id: nextId++, ...r, strip: near?.strip ?? 1, keep: true });
    const f = frames[frames.length - 1];
    current = f.id;
    startDrag(f, 'se', hx, hy, true);
  }

  /** Let go of a drag that a second finger turned into a pinch. */
  function dropDrag() {
    if (!drag) return;
    if (drag.fresh) frames = frames.filter((g) => g !== drag!.f);
    else Object.assign(drag.f, fromD(drag.start));
    drag = null;
  }

  function cancelPending() {
    pending = null;
  }

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    const touch = e.pointerType !== 'mouse';
    fingered = touch;
    if (touch) touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
    // A second finger: a pinch, whatever the first was doing.
    if (touch && zoomable && touches.size === 2) {
      cancelPending();
      dropDrag();
      panning = null;
      const [a, b] = [...touches.values()];
      pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
      el.setPointerCapture(e.pointerId);
      e.preventDefault();
      return;
    }
    if (touches.size > 1) return;
    pinched = false;
    const [hx, hy] = at(e);
    // Zoomable, the stage shows around the picture: no film there.
    const onFilm = hx >= 0 && hx <= 1 && hy >= 0 && hy <= 1;
    if (picking) {
      if (!onFilm) return;
      const { x, y } = fromD({ x: hx, y: hy, w: 0, h: 0 });
      onpick?.(x, y);
      return;
    }
    const t = e.target as HTMLElement;
    // The badge takes its own clicks.
    if (t.closest('.badge')) return;
    const boxEl = t.closest<HTMLElement>('[data-id]');
    const corner = nearCorner(e);
    if (corner) {
      // Near the chosen box's corner, on it or not: resize, never a new box.
      const f = frames.find((g) => g.id === current);
      if (!f) return;
      startDrag(f, corner, hx, hy, false);
    } else if (boxEl) {
      const f = frames.find((g) => g.id === Number(boxEl.dataset.id));
      if (!f) return;
      if (f.id !== current) {
        // The first click only chooses; drags start on the chosen box.
        current = f.id;
        return;
      }
      startDrag(f, (t.dataset.h as Handle) ?? 'move', hx, hy, false);
    } else if (touch) {
      // Empty film under a finger: a tap, a double tap (zooms), or a swipe
      // (pans when zoomed). Never a new box: the + key adds one.
      pending = { id: e.pointerId, sx: e.clientX, sy: e.clientY, hx, hy };
    } else if (draw && onFilm) {
      startFresh(hx, hy);
    } else return;
    el.setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  function move(e: PointerEvent) {
    if (touches.has(e.pointerId)) touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinch) {
      if (touches.size < 2) return;
      const [a, b] = [...touches.values()];
      const d = Math.hypot(a.x - b.x, a.y - b.y);
      const cx = (a.x + b.x) / 2;
      const cy = (a.y + b.y) / 2;
      const [px, py] = at({ clientX: cx, clientY: cy });
      zoomAt(d / pinch.d, px, py);
      panBy(cx - pinch.x, cy - pinch.y);
      pinch = { d, x: cx, y: cy };
      return;
    }
    if (pending && e.pointerId === pending.id) {
      if (Math.hypot(e.clientX - pending.sx, e.clientY - pending.sy) <= SLOP) return;
      // A swipe: it pans the zoomed picture, and never draws.
      cancelPending();
      if (zoomed) panning = { id: e.pointerId, x: e.clientX, y: e.clientY };
      return;
    }
    if (panning && e.pointerId === panning.id) {
      panBy(e.clientX - panning.x, e.clientY - panning.y);
      panning = { id: e.pointerId, x: e.clientX, y: e.clientY };
      return;
    }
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
      // No smaller than `least` on the shorter side (a new box, drawn,
      // may start from nothing).
      const floor = drag.fresh ? 1 : drag.least * Math.max(1, drag.ratio);
      const wpx = Math.max(Math.abs(w) * W, Math.abs(h) * H * drag.ratio, floor);
      w = wpx / W;
      h = wpx / drag.ratio / H;
      x = k === 'nw' || k === 'sw' ? x1 - w : x1;
      y = k === 'nw' || k === 'ne' ? y1 - h : y1;
    }
    if (!lock && k !== 'move' && !drag.fresh) {
      // No smaller than `least`: the corner across stays put.
      const [mw, mh] = [drag.least / W, drag.least / H];
      if (w < mw) {
        w = mw;
        if (k === 'nw' || k === 'sw') x = s.x + s.w - mw;
      }
      if (h < mh) {
        h = mh;
        if (k === 'nw' || k === 'ne') y = s.y + s.h - mh;
      }
    }
    // A box dragged past its far corner turns inside out: keep it upright.
    if (w < 0) [x, w] = [x + w, -w];
    if (h < 0) [y, h] = [y + h, -h];
    // Inside the picture.
    w = Math.min(w, 1);
    h = Math.min(h, 1);
    x = Math.max(0, Math.min(x, 1 - w));
    y = Math.max(0, Math.min(y, 1 - h));
    Object.assign(f, fromD({ x, y, w, h }));
  }

  function up(e: PointerEvent) {
    touches.delete(e.pointerId);
    if (pinch) {
      // The pinch ends with its first finger up; the other does nothing.
      if (touches.size < 2) {
        pinch = null;
        pinched = touches.size > 0;
      }
      return;
    }
    if (pinched) {
      pinched = touches.size > 0;
      return;
    }
    if (pending && e.pointerId === pending.id) {
      // A tap on empty film: a double tap zooms.
      const p = pending;
      cancelPending();
      const now = performance.now();
      if (zoomable && now - lastTap.t < DOUBLE.ms && Math.hypot(p.sx - lastTap.x, p.sy - lastTap.y) < DOUBLE.px) {
        zoomToggle(p.hx, p.hy);
        lastTap = { t: 0, x: 0, y: 0 };
      } else {
        lastTap = { t: now, x: p.sx, y: p.sy };
      }
      return;
    }
    if (panning && e.pointerId === panning.id) {
      panning = null;
      return;
    }
    if (!drag) return;
    const { f, fresh } = drag;
    drag = null;
    // A click on empty film, or too short a drag: no box.
    const d = toD(f);
    const least = Math.max(40, leastSide(f));
    if (fresh && (d.w * W < least || d.h * H < least)) {
      frames = frames.filter((g) => g !== f);
      current = frames[0]?.id ?? null;
      return;
    }
    onchange?.();
  }

  /** A double click with a mouse on empty film zooms, as a double tap. */
  function dblclick(e: MouseEvent) {
    if (!zoomable || fingered || (e.target as HTMLElement).closest('[data-id]')) return;
    const [px, py] = at(e);
    zoomToggle(px, py);
  }

  const pct = (v: number) => `${v * 100}%`;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="holder"
  class:picking
  class:draw
  class:landing
  class:zoomable
  bind:this={el}
  style:aspect-ratio={zoomable ? null : aspect}
  style:width={zoomable ? '100%' : `min(100%, calc(${fit} * ${aspect}))`}
  style:height={zoomable ? fit : null}
  bind:clientWidth={ew}
  bind:clientHeight={eh}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onwheel={wheel}
  ondblclick={dblclick}
  role="application"
  aria-label="Holder preview: frames"
>
  <!-- The film, clipped to the holder; the boxes and their handles sit
       outside this layer, so a box at the edge keeps its corners. -->
  <div class="film">
    <img
      {src}
      alt=""
      draggable="false"
      style:width={pct(1 / vv.w)}
      style:height={pct(1 / vv.h)}
      style:left={pct(-vv.x / vv.w)}
      style:top={pct(-vv.y / vv.h)}
    />
    {#if only}
      <!-- The Crop view dims the film around the frame. -->
      {#each shown as { f, d } (f.id)}
        <i
          class="dim"
          style:left={pct((d.x - vv.x) / vv.w)}
          style:top={pct((d.y - vv.y) / vv.h)}
          style:width={pct(d.w / vv.w)}
          style:height={pct(d.h / vv.h)}
        ></i>
      {/each}
    {/if}
  </div>
  {#each shown as { f, d } (f.id)}
    <!-- A double click opens the frame: a mouse shortcut for the Frame
         tab and the 2 key. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="box"
      class:cur={f.id === current}
      class:skip={!f.keep}
      data-id={f.id}
      style:left={pct((d.x - vv.x) / vv.w)}
      style:top={pct((d.y - vv.y) / vv.h)}
      style:width={pct(d.w / vv.w)}
      style:height={pct(d.h / vv.h)}
      style:--i={placeOf.get(f.id) ?? 0}
      ondblclick={() => {
        if (performance.now() - zoomedAt > 600) onopen?.();
      }}
    >
      {#if include && !only}
        <!-- The number, and Include: a badge that shows a state changes it. -->
        <button class="badge" class:on={f.keep} onclick={() => (f.keep = !f.keep)} aria-pressed={f.keep}
          title={f.keep ? `${tag(f)}: ${verb} takes this frame (K). Tap to skip it (X)` : `${tag(f)}: skipped (X). Tap to include it (K)`}
          aria-label="Include {tag(f)}">{tag(f)}{#if marks[f.id]}<i class="own" title="Has settings of its own"></i>{/if}</button
        >
      {:else if !only}
        <span class="badge plain">{tag(f)}{#if marks[f.id]}<i class="own" title="Has settings of its own"></i>{/if}</span>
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
    margin: auto;
    /* Clipped a little outside itself: room for the handles and buttons of
       a box at the edge, none for a box the view only grazes. */
    clip-path: inset(-16px);
    user-select: none;
    /* Not zoomable (the Crop view): a finger swiping up or down scrolls
       the page. The chosen box and its handles take every touch (below),
       so they drag rather than scroll. */
    touch-action: pan-y;
    background: #000;
  }
  /* Zooming takes every touch: a pinch, a swipe to pan. The element is
     the whole stage, so around the picture the stage shows. */
  .zoomable {
    touch-action: none;
    background: none;
  }
  .draw {
    cursor: crosshair;
  }
  .film {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  img {
    position: absolute;
    max-width: none;
  }
  .dim {
    position: absolute;
    box-shadow: 0 0 0 9999px rgb(0 0 0 / 0.5);
  }
  .box {
    position: absolute;
    border: 2px solid rgb(184 187 38 / 0.55);
    border-radius: 2px;
    cursor: pointer;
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
    /* Over its neighbors, so its handles' reach isn't under theirs. */
    z-index: 1;
    border-color: var(--label-green);
    cursor: move;
    touch-action: none;
  }
  .box.skip {
    border-style: dashed;
    border-color: rgb(235 219 178 / 0.35);
    background: rgb(0 0 0 / 0.5);
  }
  /* The number badge, in the box's top-left corner: green while included,
     gray and struck through while skipped. Big enough to read and to tap. */
  .badge {
    white-space: nowrap;
    position: absolute;
    left: 3px;
    top: 3px;
    z-index: 2;
    display: flex;
    gap: 4px;
    align-items: center;
    min-height: 20px;
    padding: 1px 7px;
    border-radius: 7px;
    font-size: 0.75rem;
    font-weight: 700;
    line-height: 1;
    background: rgb(29 32 33 / 0.85);
    color: rgb(235 219 178 / 0.7);
    text-decoration: line-through;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.4);
    cursor: pointer;
    touch-action: manipulation;
  }
  .badge.on {
    background: var(--accent);
    color: var(--accent-fg, #1d2021);
    text-decoration: none;
  }
  .badge.plain {
    background: rgb(29 32 33 / 0.7);
    color: #fff;
    text-decoration: none;
    pointer-events: none;
  }
  @media (pointer: coarse) {
    .badge {
      min-height: 24px;
      padding: 2px 8px;
      font-size: 0.8rem;
    }
  }
  .own {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--label-yellow);
    box-shadow: 0 0 4px var(--label-yellow);
  }
  /* On the green badge, a dark dot reads where a yellow one wouldn't. */
  .badge.on .own {
    background: #1d2021;
    box-shadow: none;
  }
  /* Corner handles. What shows is small enough not to hide the frame's
     corner; what takes a press is wider (::before, a finger's width on a
     touch screen), and a press near a corner takes it anyway (GRAB). */
  .h {
    --size: 16px;
    --reach: 10px;
    position: absolute;
    touch-action: none;
    width: var(--size);
    height: var(--size);
    background: var(--label-green);
    border: 2px solid #1d2021;
    border-radius: 4px;
  }
  .h::before {
    content: '';
    position: absolute;
    inset: calc(-1 * var(--reach));
  }
  /* A finger: a little bigger to see, a finger's width (about 46 px) to
     press. Not bigger to see: on a phone a 35 mm frame is about 50 px. */
  @media (pointer: coarse) {
    .h {
      --size: 18px;
      --reach: 14px;
      border-radius: 5px;
    }
  }
  .nw {
    left: calc(var(--size) / -2 - 1px);
    top: calc(var(--size) / -2 - 1px);
    cursor: nwse-resize;
  }
  .ne {
    right: calc(var(--size) / -2 - 1px);
    top: calc(var(--size) / -2 - 1px);
    cursor: nesw-resize;
  }
  .sw {
    left: calc(var(--size) / -2 - 1px);
    bottom: calc(var(--size) / -2 - 1px);
    cursor: nesw-resize;
  }
  .se {
    right: calc(var(--size) / -2 - 1px);
    bottom: calc(var(--size) / -2 - 1px);
    cursor: nwse-resize;
  }
  .picking,
  .picking .box {
    cursor: crosshair;
  }
</style>
