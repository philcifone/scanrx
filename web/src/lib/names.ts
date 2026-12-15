// Names for scanned frames (SPEC 6): a prefix, then two numbers, the
// sheet's strip and the frame along it: MB1068-4-1. Naming settings give
// the sheet's ranges (strips 1-7, frames 1-5); a holder load takes the next
// strips in turn, so a sheet scans in sequential batches.

/** "1-7" as [1, 7]; "3" as [3, 3]; null when it isn't a range. */
export function parseRange(text: string): [number, number] | null {
  const m = text.trim().match(/^(\d+)\s*(?:-\s*(\d+))?$/);
  if (!m) return null;
  const a = Number(m[1]);
  const b = m[2] === undefined ? a : Number(m[2]);
  return a >= 1 && a <= b ? [a, b] : null;
}

/** The sheet strip each holder strip takes, from `next` on, in order
 *  down the holder; past the range's end it starts again at its start. */
export function stripNumbers(
  holderStrips: number[],
  next: number,
  [a, b]: [number, number],
): Record<number, number> {
  const out: Record<number, number> = {};
  let n = Math.min(Math.max(next, a), b);
  for (const s of [...new Set(holderStrips)].sort((x, y) => x - y)) {
    out[s] = n;
    n = n >= b ? a : n + 1;
  }
  return out;
}

/** Frame numbers along one strip: by place among all its boxes (a skipped
 *  frame keeps its number), from `start`; counted from the right when the
 *  strip lies upside down in the holder. */
export function frameNumbers(
  boxes: { id: number; x: number }[],
  start: number,
  upsideDown: boolean,
): Record<number, number> {
  const order = [...boxes].sort((p, q) => (upsideDown ? q.x - p.x : p.x - q.x));
  return Object.fromEntries(order.map((f, i) => [f.id, start + i]));
}

/** The prefix's trailing number one up, keeping its width: MB1068 to
 *  MB1069, C009 to C010. A prefix without one is kept. */
export function bumpPrefix(prefix: string): string {
  const m = prefix.match(/^(.*?)(\d+)$/);
  if (!m) return prefix;
  return m[1] + String(Number(m[2]) + 1).padStart(m[2].length, "0");
}

/** After a batch that used sheet strips up to `last`: the next strip, and
 *  the prefix, one sheet on when the strips ran out. */
export function advance(
  prefix: string,
  last: number,
  [a, b]: [number, number],
): { prefix: string; next: number } {
  return last >= b
    ? { prefix: bumpPrefix(prefix), next: a }
    : { prefix, next: last + 1 };
}

/** MB1068-4-1, or 4-1 without a prefix. */
export const nameOf = (prefix: string, strip: number, frame: number): string =>
  prefix.trim() ? `${prefix.trim()}-${strip}-${frame}` : `${strip}-${frame}`;
