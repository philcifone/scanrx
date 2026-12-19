<!-- The family top bar (~/.claude/patterns/top-bar.md), copied from
     photoRx's TopBar.svelte: "ScanRx" in a dark tab hanging from the
     top-left corner, a frosted bar, and at the right the name tab's mirror
     image in green: the main action.

     Two places (SPEC 8): the scanner's page has Preview (Cancel while the
     scanner works, filling with its progress), Open, naming settings and
     the theme toggle, and Scan with the count of frames it will scan. A
     file's page has nothing of the scanner's: Scanner, a place rather than
     an action, back to the holder; Open; the theme; and Export (glitchRx's
     tab) with the count it takes. What is going on shows on the stage, in
     its caption box, not here.

     The tab's shape and measuring are as in photoRx's and glitchRx's. -->
<script lang="ts">
  import { Download, FolderOpen, Moon, ScanEye, ScanLine, Settings, Sun, X } from '@lucide/svelte';
  import { hangingCurve, hangingPath } from '../lib/edgetab';
  import { setTheme, theme } from '../lib/theme.svelte';

  let {
    side,
    count,
    action = 'scan',
    dpi = null,
    onscan,
    onopen,
    onpreview,
    oncancel,
    onscanner,
    onsettings,
    busy = false,
    progress = 0,
  }: {
    /** Which page: the scanner's, or an open file's. */
    side: 'scanner' | 'file';
    /** Frames the tab will scan or export; the tab is off at 0. */
    count: number;
    /** The tab's action: Scan the holder, or Export the open files. */
    action?: 'scan' | 'export';
    /** The resolution Scan will use, shown on the tab beside the count. */
    dpi?: number | null;
    onscan: () => void;
    /** Open negatives from the server's folders. */
    onopen: () => void;
    /** Preview the holder; stop the scanner's job. */
    onpreview: () => void;
    oncancel: () => void;
    /** Back to the scanner's page, from a file's (closing the file). */
    onscanner: () => void;
    /** Open the settings (frame finding, naming). */
    onsettings: () => void;
    /** The scanner is working, and how far (0 to 1). */
    busy?: boolean;
    progress?: number;
  } = $props();

  // The tabs are measured, because their depth changes in a home-screen app
  // (they reach up behind the status bar), and the curve is drawn to fit.
  // Measured on the green tab, which always shows.
  const DEPTH = 48; // px below the safe area: the bar's 44, and 4 more (the family's 44/48)
  let tabH = $state(DEPTH);
  let endW = $state(140);
  // The curve leaves the green tab room for its icon on phones.
  const curve = $derived.by(() => {
    const { s, k } = hangingCurve(tabH, Math.min(52, endW - 24));
    return { s, path: hangingPath(tabH, s, k), box: `0 0 ${(s + 1).toFixed(2)} ${tabH}` };
  });

  // The toggle shows the theme it switches to: a moon in light mode, a sun
  // in dark.
  const dark = $derived(theme.current === 'dark');
  function toggleTheme() {
    setTheme(dark ? 'light' : 'dark');
  }
</script>

<header style:--flare="{curve.s.toFixed(2)}px" style:--tab-h="{DEPTH}px">
  <a class="tab name" href="#/" title="ScanRx">
    <svg viewBox={curve.box} preserveAspectRatio="none" aria-hidden="true"
      ><path d={curve.path} /></svg
    >
    <h1>ScanRx</h1>
  </a>

  <div class="middle">
    {#if side === 'scanner'}
      <button
        class="preview"
        class:busy
        onclick={busy ? oncancel : onpreview}
        title={busy ? 'Stop the scanner' : 'Preview the holder (P)'}
        aria-label={busy ? 'Cancel' : 'Preview'}
      >
        <span class="fill" style:width="{busy ? Math.round(progress * 100) : 0}%"></span>
        {#if busy}<X size={18} strokeWidth={1.75} />{:else}<ScanEye size={18} strokeWidth={1.75} />{/if}
        <span class="label">{busy ? 'Cancel' : 'Preview'}</span>
      </button>
    {:else}
      <!-- A place, not an action: plain ink, its word where there is
           room. A scan still running fills it, as it fills Preview. -->
      <button class="preview place" onclick={onscanner} title="The scanner and the holder" aria-label="Scanner">
        <span class="fill" style:width="{busy ? Math.round(progress * 100) : 0}%"></span>
        <ScanLine size={18} strokeWidth={1.75} />
        <span class="word">Scanner</span>
      </button>
    {/if}
    <button class="icon-btn" aria-label="Open" title="Open a negative (O)" onclick={onopen}>
      <FolderOpen size={20} strokeWidth={1.75} />
    </button>
    <!-- Settings, on both sides: Auto reaches files too. -->
    <button class="icon-btn" aria-label="Settings" title="Settings: frame finding and naming" onclick={onsettings}>
      <Settings size={20} strokeWidth={1.75} />
    </button>
    <button
      class="icon-btn theme"
      aria-label={dark ? 'Light theme' : 'Dark theme'}
      title={dark ? 'Light theme' : 'Dark theme'}
      onclick={toggleTheme}
    >
      {#if dark}
        <Sun size={20} strokeWidth={1.75} />
      {:else}
        <Moon size={20} strokeWidth={1.75} />
      {/if}
    </button>
  </div>

  <!-- The main action, in the name tab's mirror image, green. -->
  <button
    class="tab end"
    bind:clientWidth={endW}
    bind:clientHeight={tabH}
    disabled={count === 0}
    onclick={onscan}
    title={action === 'export'
      ? count === 0
        ? 'Nothing included to export'
        : `Export ${count} picture${count === 1 ? '' : 's'}`
      : count === 0
        ? 'No frames to scan'
        : `Scan ${count} frames${dpi ? ` at ${dpi} dpi` : ''}`}
    aria-label={action === 'export' ? 'Export' : 'Scan'}
  >
    <svg viewBox={curve.box} preserveAspectRatio="none" aria-hidden="true"
      ><path d={curve.path} /></svg
    >
    <span class="in">
      {#if action === 'export'}
        <Download size={18} strokeWidth={2} /><span class="label">Export</span>
        {#if count > 0}<span class="count">{count}</span>{/if}
      {:else}
        <ScanLine size={18} strokeWidth={2} /><span class="label">Scan</span>
        {#if count > 0}<span class="count">{count}</span>{#if dpi}<span class="dpi">· {dpi}</span>{/if}{/if}
      {/if}
    </span>
  </button>
</header>

<style>
  header {
    /* The name tab is sized for its word; --bar-h comes from app.css. */
    --name-w: 140px;
    --end-w: 172px; /* room for "Scan 8 · 3200" */
    --safe-top: env(safe-area-inset-top);
    --safe-left: env(safe-area-inset-left);
    --safe-right: env(safe-area-inset-right);

    grid-area: bar;
    position: relative;
    z-index: 2; /* the tab hangs over the content below */
    display: grid;
    grid-template-columns:
      calc(var(--name-w) + var(--safe-left))
      minmax(0, 1fr)
      calc(var(--end-w) + var(--safe-right));
    grid-template-rows: var(--bar-h);
    align-items: center;
    padding-top: var(--safe-top);
    color: var(--fg);
  }

  /* The bar: the cards' color, frosted, on a layer behind the contents. It
     runs from under one tab's flat part to under the other's, so none
     shows around the curves. */
  header::before {
    content: '';
    position: absolute;
    inset: 0 calc(var(--safe-right) + max(0px, var(--end-w) - var(--flare) - 6px)) 0
      calc(var(--safe-left) + max(0px, var(--name-w) - var(--flare) - 6px));
    z-index: -1;
    border-bottom: 1px solid var(--line);
    background: color-mix(in srgb, var(--card) 78%, transparent);
    backdrop-filter: saturate(180%) blur(20px);
  }
  @supports not (backdrop-filter: blur(1px)) {
    header::before {
      background: var(--card);
    }
  }

  /* ---- The name tab ---------------------------------------------- */

  .tab {
    position: relative;
    align-self: start;
    /* Up through the safe area (home-screen mode) and down past the bar. */
    margin-top: calc(-1 * var(--safe-top));
    height: calc(var(--tab-h) + var(--safe-top));
    padding-top: var(--safe-top);
    display: grid;
    align-items: center;
    filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.25));
  }
  /* The flat part, up to where the curve starts... */
  .tab::before {
    content: '';
    position: absolute;
    inset: 0 var(--flare) 0 0;
    background: var(--fill);
  }
  /* ...and the curve, its own fixed length. */
  .tab svg {
    position: absolute;
    top: 0;
    left: calc(100% - var(--flare) - 1px);
    width: calc(var(--flare) + 1px);
    height: 100%;
    fill: var(--fill);
  }

  /* The dark page color and a light grey, the same in both themes.
     Centered on the visible body: the screen edge to the curve's middle. */
  .name {
    --fill: #1d2021;
    grid-column: 1;
    padding-left: var(--safe-left);
    padding-right: calc(var(--flare) / 2);
    justify-items: center;
    color: #d5c4a1;
    text-decoration: none;
  }
  /* Level with the bar's words: in the bar's middle, not the tab's. */
  .name h1 {
    position: relative;
    margin: 0 0 calc(var(--tab-h) - var(--bar-h));
    font-size: 1.15rem;
    white-space: nowrap;
  }
  .name:focus-visible {
    outline: none;
  }
  .name:focus-visible h1 {
    outline: 2px solid var(--accent);
    outline-offset: 4px;
    border-radius: 6px;
  }

  /* ---- Scan: the name tab's mirror image, in the accent ----------- */

  .end {
    --fill: var(--accent);
    grid-column: 3;
    grid-row: 1;
    padding: var(--safe-top) var(--safe-right) 0 calc(var(--flare) / 2);
    justify-items: center;
    /* Safari does not lay a button's contents out as a grid, so the label
       would sit at the start; centered text centers it there too (the
       label is inline-flex). */
    text-align: center;
    color: var(--accent-fg);
    font-weight: 600;
    /* Only the painted tab takes taps, not the empty corner above its
       curve. (Taps on the parts still reach the button's handler.) */
    pointer-events: none;
  }
  .end::before {
    inset: 0 0 0 var(--flare);
  }
  /* The tab's word in the heading face, as glitchRx's (its D-104;
     Phil, 2026-12-07). */
  .end .label {
    font-family: var(--font-head);
    font-weight: 400;
  }
  .end svg {
    left: 0;
    transform: scaleX(-1);
  }
  .end::before,
  .end svg path,
  .end .in {
    pointer-events: auto;
  }
  .end .in {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-bottom: calc(var(--tab-h) - var(--bar-h));
  }
  .end:disabled {
    --fill: color-mix(in srgb, var(--accent) 45%, var(--fg-dim));
    cursor: default;
  }
  .end:disabled .in {
    opacity: 0.6;
  }
  .end:focus-visible {
    outline: none;
  }
  .end:focus-visible .in {
    outline: 2px solid var(--accent-fg);
    outline-offset: 4px;
    border-radius: 6px;
  }

  /* ---- The bar's contents ---------------------------------------- */

  .middle {
    grid-column: 2;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 4px 0 8px;
  }
  /* The frame count on the green tab, after its word. */
  .count {
    font-size: 0.8rem;
    font-weight: 600;
    opacity: 0.85;
    font-variant-numeric: tabular-nums;
  }

  /* The resolution after the count, quieter; not on phones. */
  .dpi {
    font-size: 0.72rem;
    font-weight: 600;
    opacity: 0.65;
    font-variant-numeric: tabular-nums;
  }

  /* ---- Phones ------------------------------------------------------ */

  /* Phones: Scan becomes a narrower tab around its icon and count. */
  @media (max-width: 599px) {
    header {
      --name-w: 122px;
      --end-w: 84px;
    }
    .label,
    .dpi {
      display: none;
    }
  }
  @media (max-width: 429px) {
    header {
      --name-w: 114px;
    }
    .name h1 {
      font-size: 1.08rem;
    }
    .middle {
      gap: 4px;
    }
  }
  @media (max-width: 359px) {
    header {
      --name-w: 98px;
    }
    .name h1 {
      font-size: 0.98rem;
    }
  }
  /* Preview: a soft pill; while the scanner works it reads Cancel and
     fills with the job's progress. Phones show only its icon. */
  .preview {
    position: relative;
    overflow: hidden;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--radius);
    background: var(--fill);
    font-weight: 600;
    font-size: 0.9rem;
  }
  .preview:hover {
    background: var(--fill-strong);
  }
  .preview .fill {
    position: absolute;
    inset: 0 auto 0 0;
    background: color-mix(in srgb, var(--accent) 30%, transparent);
    transition: width 0.3s linear;
    pointer-events: none;
  }
  .preview > :global(svg),
  .preview .label {
    position: relative;
  }
  @media (max-width: 599px) {
    .preview .label {
      display: none;
    }
    .preview {
      padding: 0 9px;
    }
  }
  /* Scanner: a place, so no pill behind it as Preview has (an action);
     only the hover's. */
  .place {
    background: none;
  }
  .place .word {
    position: relative;
  }
  /* Its word goes on the narrowest phones, where it would push Open off. */
  @media (max-width: 419px) {
    .place .word {
      display: none;
    }
  }
</style>
