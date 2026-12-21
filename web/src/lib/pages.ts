// The order a glass's pages are numbered and named in.

/** A box on the glass, in shares of it (0 to 1, from the top left). */
export interface PageBox {
  id: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * Reading order: rows from the top, each read left to right.
 *
 * A box joins the row above when its top is within half a box's height of
 * that row's first top (half the shorter of the two): two prints laid side
 * by side by hand are never level to the pixel, and comparing tops alone
 * made their numbers swap whenever one was a hair higher than the other.
 */
export function readingOrder<T extends PageBox>(boxes: T[]): T[] {
  const byTop = [...boxes].sort((a, b) => a.y - b.y || a.x - b.x);
  const rows: T[][] = [];
  for (const b of byTop) {
    const row = rows[rows.length - 1];
    const first = row?.[0];
    if (first && b.y - first.y < Math.min(first.h, b.h) / 2) row.push(b);
    else rows.push([b]);
  }
  return rows.flatMap((row) => row.sort((a, b) => a.x - b.x));
}
