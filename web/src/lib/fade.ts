// A thumbnail that arrives fades in, briefly, instead of popping in, and
// one still being made gets a sheen until it arrives. One the browser
// already had (a folder seen before) shows at once. Copied from glitchRx's
// lib/fade.ts (itself photoRx 0.14.0's), for Open's grid: its `.thumb`
// frame takes the sheen.

/** How long a load must take to count as arriving rather than cached. */
const CACHED_MS = 60;
const FADE = 'opacity 180ms ease-out';

/** Before a thumbnail still on its way gets the sheen (D-80, options page
 *  8 C): the same 200 ms as the working line, so cached ones never do. */
const SHEEN_MS = 200;

/** Svelte action for a grid thumbnail. One that has not arrived after
 *  200 ms (never made: a new folder's first visit) marks its `.thumb`
 *  frame `coming`, which the file browser draws as a slow sheen until it arrives. */
export function fadeIn(img: HTMLImageElement) {
  if (img.complete && img.naturalWidth > 0) return; // already here
  const started = performance.now();
  img.style.opacity = '0';
  const frame = img.closest('.thumb');
  const sheen = setTimeout(() => frame?.classList.add('coming'), SHEEN_MS);
  const show = () => {
    clearTimeout(sheen);
    frame?.classList.remove('coming');
    const arrived = performance.now() - started > CACHED_MS;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (arrived && !still) img.style.transition = FADE;
    img.style.opacity = '1';
  };
  img.addEventListener('load', show, { once: true });
  img.addEventListener('error', show, { once: true });
  return {
    destroy() {
      clearTimeout(sheen);
      frame?.classList.remove('coming');
    },
  };
}
