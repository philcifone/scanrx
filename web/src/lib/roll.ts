// Roll and frame settings (SPEC 8). Every frame keeps its whole settings;
// what it has of its own is whatever differs from the roll's. A change to
// the roll reaches each frame that still had the roll's value there, so a
// frame's own settings stay its own.
import type { Settings } from './types';

/** The settings a frame can have of its own, as paths into Settings. */
export const LEAVES = [
  'conversion.film',
  'conversion.method',
  'conversion.source_gamma',
  'conversion.base',
  'conversion.contrast',
  'conversion.bw',
  'conversion.mix',
  'develop.exposure',
  'develop.temperature',
  'develop.tint',
  'develop.highlights',
  'develop.shadows',
  'develop.whites',
  'develop.blacks',
  'turns',
  'flip',
] as const;
export type Leaf = (typeof LEAVES)[number];

function get(s: Settings, leaf: Leaf): unknown {
  let v: unknown = s;
  for (const k of leaf.split('.')) v = (v as Record<string, unknown>)[k];
  return v;
}

function set(s: Settings, leaf: Leaf, value: unknown) {
  const keys = leaf.split('.');
  let o = s as unknown as Record<string, unknown>;
  for (const k of keys.slice(0, -1)) o = o[k] as Record<string, unknown>;
  o[keys[keys.length - 1]] = structuredClone(value);
}

/** Equal by value: numbers, booleans, strings, null and arrays of them. */
function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The leaves where a frame's settings differ from the roll's. */
export function own(frame: Settings, roll: Settings): Leaf[] {
  return LEAVES.filter((l) => !same(get(frame, l), get(roll, l)));
}

/** Carry a change of the roll (from `before` to `after`) to a frame: each
 *  leaf the frame had at the roll's old value takes the new one. */
export function follow(frame: Settings, before: Settings, after: Settings) {
  for (const l of LEAVES) {
    if (!same(get(before, l), get(after, l)) && same(get(frame, l), get(before, l))) {
      set(frame, l, get(after, l));
    }
  }
}

/** A point of the shown picture (0 to 1 across and down) as a point of the
 *  picture before it was turned `turns` quarter turns clockwise and then
 *  flipped left to right: undo the flip, then the turns. */
export function unturn(u: number, v: number, turns: number, flip: boolean): [number, number] {
  if (flip) u = 1 - u;
  switch (((turns % 4) + 4) % 4) {
    case 1:
      return [v, 1 - u];
    case 2:
      return [1 - u, 1 - v];
    case 3:
      return [1 - v, u];
    default:
      return [u, v];
  }
}
