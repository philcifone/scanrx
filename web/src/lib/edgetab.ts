// RX-UI: the tabs' geometry, copied in all three apps.
// The family's hanging tab (~/.claude/patterns/top-bar.md): the curve at
// the inner end of the top bar's name tab. Copied from glitchRx
// (web/src/lib/edgetab.ts, the hanging-tab part only; SPEC D-9), so both
// apps' tabs bend the same way.

/** Two decimals are plenty for a path, and keep it short. */
const n = (v: number) => +v.toFixed(2);

/**
 * The radius of the bend at either end of an S whose control points lie
 * k of the way along its tangents, over `s` px along the edge and `d` px
 * out from it. A cubic Bezier's curvature at its start is
 * 2/3 x (the turn from its first control leg to its second) / (the first
 * leg's length)^3, which here comes to 2d / (3 k^2 s^2).
 */
export function bendRadius(s: number, d: number, k: number): number {
  return (3 * k * k * s * s) / (2 * d);
}

/**
 * The family's corner: the bend of glitchRx's add tab (an S 46 px long on
 * a tab 34 px wide, k 0.55), about 28 px. Every hanging tab matches it.
 */
export const TAB_BEND = bendRadius(46, 34, 0.55);

/**
 * The S at the inner end of a tab that hangs `d` px down from the top edge,
 * bending as TAB_BEND. Its control points sit 0.7 of the way along their
 * tangents where that keeps the run under `max` px; deeper tabs (behind a
 * home-screen app's status bar) raise k, up to 0.9, to keep the corners.
 */
export function hangingCurve(d: number, max = 52): { s: number; k: number } {
  const prefer = 0.7;
  const s = Math.min(max, Math.sqrt((2 * d * TAB_BEND) / (3 * prefer * prefer)));
  const k = Math.min(0.9, Math.sqrt((2 * d * TAB_BEND) / (3 * s * s)));
  return { s, k };
}

/** How thick a tab is: how far its side shows under its face, px. */
export const TAB_THICK = 4;

/**
 * A hanging tab at the screen's left, `w` px wide and `d` deep, as paths:
 * its `face`, the `line` along the face's foot and curve, and its `side`,
 * the same curve hung TAB_THICK deeper. With `lean` the side also shows
 * along the curve (light from the left: a left tab's does, a right one's,
 * drawn mirrored, does not); it thins to nothing at the top edge either
 * way. The shapes start off the screen, so none ends as Scan's slides.
 */
export function tabShape(w: number, d: number, { s, k }: { s: number; k: number }, lean: boolean) {
  const from = -8; // px, off the screen
  const curve = (x: number, y: number) =>
    `L ${n(x - s)} ${n(y)} C ${n(x - s + k * s)} ${n(y)} ${n(x - k * s)} 0 ${n(x)} 0`;
  const deep = d + TAB_THICK;
  return {
    face: `M ${from} 0 L ${from} ${n(d)} ${curve(w, d)} Z`,
    line: `M ${from} ${n(d)} ${curve(w, d)}`,
    side: `M ${from} 0 L ${from} ${n(deep)} ${curve(lean ? w + TAB_THICK * 0.85 : w, deep)} Z`,
  };
}
