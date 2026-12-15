// ScanRx: copied from photoRx's editor/lib/view.test.ts, unchanged.
// photoRx: copied from glitchRx 0.5.0's lib/view.test.ts; two tests added
// for the step-by-step pinch (marked).
import { describe, expect, it } from 'vitest';
import {
  FIT,
  clampView,
  geometry,
  isZoomed,
  pan,
  percent,
  pinch,
  placement,
  spread,
  toPhoto,
  toggle,
  visible,
  wheelZoom,
  zoomAt,
} from './view';

// A phone-ish stage (400 x 600 CSS px, 3x screen) and a 6000 x 4000 photo:
// at fit the photo is 400 x 266.7, centred vertically.
const g = geometry({ w: 400, h: 600 }, { w: 6000, h: 4000 }, 3);
const close = (a: number, b: number) => expect(a).toBeCloseTo(b, 6);

describe('geometry', () => {
  it('fits the photo and knows 100%', () => {
    close(g.fit.w, 400);
    close(g.fit.h, 4000 * (400 / 6000));
    // 6000 photo pixels across 400 CSS px = 1200 device px: 5x to reach 1:1.
    close(g.z100, 5);
    close(g.zMax, 40);
  });

  it('copes with a stage not laid out yet', () => {
    const empty = geometry({ w: 0, h: 0 }, { w: 6000, h: 4000 }, 2);
    expect(empty.fit).toEqual({ w: 0, h: 0 });
  });

  it('enlarges a photo smaller than the stage', () => {
    close(geometry({ w: 960, h: 640 }, { w: 480, h: 320 }, 1).fit.w, 960);
  });
});

describe('placement and clamping', () => {
  it('centres the picture at fit', () => {
    const r = placement(FIT, g);
    close(r.x, 0);
    close(r.y, (600 - g.fit.h) / 2);
  });

  it('lets a zoomed picture go a little past the edges', () => {
    // Zoomed 2x: 800 px wide on a 400 px stage. An edge may come 100 px
    // (a quarter of the stage) inside it, so the centre goes from 0.125.
    const v = clampView({ z: 2, x: 0.01, y: 0.9 }, g);
    close(v.x, 100 / 800);
    // The height (533 px) is under the stage's 600: it moves 150 px either
    // way of centre (a quarter of 600, under the 160 px cap).
    close(v.y, 0.5 + 150 / (g.fit.h * 2));
    expect(clampView({ z: 100, x: 0.5, y: 0.5 }, g).z).toBe(g.zMax);
    expect(clampView({ z: 0.2, x: 0.5, y: 0.5 }, g).z).toBe(1);
  });

  it('keeps the fit centred, and grows the overpan in from there', () => {
    expect(clampView({ z: 1, x: 0.1, y: 0.9 }, g)).toEqual(FIT);
    // Halfway up the ramp (1.25x, 500 px wide): half the slack, 50 px.
    close(clampView({ z: 1.25, x: 0, y: 0.5 }, g).x, (200 - 50) / 500);
  });
});

describe('gestures', () => {
  it('zooms about the point under the finger', () => {
    const p = { x: 300, y: 250 };
    const before = toPhoto(p, FIT, g);
    const v = zoomAt(FIT, 3, p, g);
    const after = toPhoto(p, v, g);
    close(after.x, before.x);
    close(after.y, before.y);
  });

  it('pinches: zoom by spread, the picture stays under the fingers', () => {
    const start = zoomAt(FIT, 2, { x: 200, y: 300 }, g);
    const from = spread({ x: 150, y: 300 }, { x: 250, y: 300 });
    const under = toPhoto(from.mid, start, g);
    // Fingers twice as far apart, and both moved 20 px left.
    const now = spread({ x: 80, y: 300 }, { x: 280, y: 300 });
    const v = pinch(start, from, now, g);
    close(v.z, 4);
    const still = toPhoto(now.mid, v, g);
    close(still.x, under.x);
    close(still.y, under.y);
  });

  // photoRx (2026-12-05): the stage pinches step by step, each move from
  // the last, as here.
  it('pinched step by step, reverses at once after passing the most zoom', () => {
    const at = (apart: number) => spread({ x: 200 - apart / 2, y: 300 }, { x: 200 + apart / 2, y: 300 });
    let v = zoomAt(FIT, g.zMax / 2, { x: 200, y: 300 }, g);
    // Spread to eight times as far apart: four times past the most.
    for (let a = 50; a < 400; a += 50) v = pinch(v, at(a), at(a + 50), g);
    close(v.z, g.zMax);
    // Back together a little: out at once, by the same share.
    v = pinch(v, at(400), at(300), g);
    close(v.z, g.zMax * 0.75);
  });

  it('pinched step by step, lands where one pinch would', () => {
    const start = zoomAt(FIT, 2, { x: 200, y: 300 }, g);
    const a = spread({ x: 150, y: 300 }, { x: 250, y: 300 });
    const b = spread({ x: 120, y: 290 }, { x: 260, y: 300 });
    const c = spread({ x: 80, y: 300 }, { x: 280, y: 300 });
    const once = pinch(start, a, c, g);
    const twice = pinch(pinch(start, a, b, g), b, c, g);
    close(twice.z, once.z);
    close(twice.x, once.x);
    close(twice.y, once.y);
  });

  it('pans with the finger and stops a little past the edges', () => {
    const v = zoomAt(FIT, 4, { x: 200, y: 300 }, g);
    const moved = pan(v, -40, 0, g);
    // 40 px left on a 1600 px wide picture is 1/40 of it.
    close(moved.x - v.x, 40 / 1600);
    // The left edge stops 100 px inside the stage: the centre at 100 px.
    expect(pan(v, 10000, 0, g).x).toBeCloseTo(100 / 1600, 6);
  });

  it('wheel zoom is gentle and bounded per event', () => {
    const p = { x: 200, y: 300 };
    close(wheelZoom(FIT, -100, p, g).z, Math.SQRT2);
    close(wheelZoom(FIT, -1000, p, g).z, Math.SQRT2);
    expect(wheelZoom(FIT, 100, p, g).z).toBe(1);
  });

  it('the magnifier goes to 100% and back', () => {
    const v = toggle(FIT, { x: 200, y: 300 }, g);
    close(v.z, 5);
    expect(percent(v, g)).toBe(100);
    expect(isZoomed(v)).toBe(true);
    expect(toggle(v, { x: 0, y: 0 }, g)).toEqual(FIT);
    // A small photo: 100% is barely a zoom, so it goes to 2x.
    const small = geometry({ w: 400, h: 600 }, { w: 600, h: 400 }, 2);
    close(toggle(FIT, { x: 200, y: 300 }, small).z, 2);
  });
});

describe('visible', () => {
  it('is the whole picture at fit', () => {
    const { crop, screen } = visible(FIT, g);
    expect(crop).toEqual({ x: 0, y: 0, w: 1, h: 1 });
    close(screen.w, 400);
    close(screen.h, g.fit.h);
  });

  it('is the part on screen when zoomed', () => {
    // 4x about the centre: a quarter of the width; the height (1067 px)
    // overflows the 600 px stage too.
    const { crop, screen } = visible({ z: 4, x: 0.5, y: 0.5 }, g);
    close(crop.w, 0.25);
    close(crop.x, 0.375);
    close(crop.h, 600 / (g.fit.h * 4));
    close(screen.w, 400);
    close(screen.h, 600);
  });
});
