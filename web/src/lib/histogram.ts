// The histogram of a render, and where it clips (SPEC 8, the lab controls).
// Worked out in the browser from the JPEG the server sent (its Blob, since
// the page's CSP refuses fetching blob: URLs): no second request, and it
// always matches the picture on screen.

/** Bins per channel. */
const BINS = 64;
/** The most pixels read for the histogram (the picture is drawn smaller). */
const SAMPLE_LONG = 480;
/** A channel at or past these 8-bit values counts as clipped. */
const LOW = 1;
const HIGH = 254;
/** The share of pixels that must clip before the corner lights. */
const SHARE = 0.001;

export interface Histogram {
  /** Red, green and blue: each bin's share of the tallest bin, 0 to 1. */
  bins: [number[], number[], number[]];
  /** Shadows lost to black, highlights lost to white. */
  low: boolean;
  high: boolean;
}

async function pixels(blob: Blob, long: number | null): Promise<{ data: Uint8ClampedArray; width: number; height: number }> {
  const bitmap = await createImageBitmap(blob);
  const scale = long ? Math.min(1, long / Math.max(bitmap.width, bitmap.height)) : 1;
  const width = Math.max(1, Math.round(bitmap.width * scale));
  const height = Math.max(1, Math.round(bitmap.height * scale));
  const canvas = new OffscreenCanvas(width, height);
  const ctx = canvas.getContext('2d')!;
  ctx.drawImage(bitmap, 0, 0, width, height);
  bitmap.close();
  return { data: ctx.getImageData(0, 0, width, height).data, width, height };
}

/** The histogram of a picture. */
export async function analyse(blob: Blob): Promise<Histogram> {
  const { data } = await pixels(blob, SAMPLE_LONG);
  const counts = [0, 1, 2].map(() => new Array<number>(BINS).fill(0));
  let low = 0;
  let high = 0;
  const n = data.length / 4;
  for (let i = 0; i < data.length; i += 4) {
    const r = data[i];
    const g = data[i + 1];
    const b = data[i + 2];
    counts[0][(r * BINS) >> 8]++;
    counts[1][(g * BINS) >> 8]++;
    counts[2][(b * BINS) >> 8]++;
    if (r <= LOW || g <= LOW || b <= LOW) low++;
    if (r >= HIGH || g >= HIGH || b >= HIGH) high++;
  }
  // Scaled to the tallest bin, leaving out the end bins, which a clipped
  // picture piles up in and would flatten the rest.
  const top = Math.max(1, ...counts.flatMap((c) => c.slice(1, -1)));
  const bins = counts.map((c) => c.map((v) => Math.min(1, v / top))) as Histogram['bins'];
  return { bins, low: low / n > SHARE, high: high / n > SHARE };
}

/** A picture the size of `blob`'s, clear except where it clips:
 *  red where a channel is lost to white, blue where lost to black. Returns
 *  an object URL; the caller revokes it. */
export async function clipMask(blob: Blob): Promise<string> {
  const { data, width, height } = await pixels(blob, null);
  const out = new ImageData(width, height);
  const o = out.data;
  for (let i = 0; i < data.length; i += 4) {
    const hi = data[i] >= HIGH || data[i + 1] >= HIGH || data[i + 2] >= HIGH;
    const lo = data[i] <= LOW || data[i + 1] <= LOW || data[i + 2] <= LOW;
    if (hi) [o[i], o[i + 1], o[i + 2], o[i + 3]] = [251, 73, 52, 255];
    else if (lo) [o[i], o[i + 1], o[i + 2], o[i + 3]] = [69, 133, 255, 255];
  }
  const canvas = new OffscreenCanvas(width, height);
  canvas.getContext('2d')!.putImageData(out, 0, 0);
  return URL.createObjectURL(await canvas.convertToBlob({ type: 'image/png' }));
}
