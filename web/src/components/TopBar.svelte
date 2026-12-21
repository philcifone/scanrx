<!-- The family top bar (~/.claude/patterns/top-bar.md), copied from
     photoRx's TopBar.svelte: "ScanRx" in a dark tab hanging from the
     top-left corner, a frosted bar, and at the right the name tab's mirror
     image in green: the main action.

     Two places (SPEC 8): the scanner's page has Film | Document, Open,
     Settings and the theme toggle, and Scan with the count of frames (or
     pages) it will scan. Preview is in the view bar (PreviewKey). A
     file's page has nothing of the scanner's: Scanner, a place rather than
     an action, back to the holder; Open; the theme; and Export (glitchRx's
     tab) with the count it takes. What is going on shows on the stage, in
     its caption box, not here.

     Film | Document (SPEC 4.2): a switch, the scanner's mode raised; in
     Document mode the page shows the flatbed's glass, and Scan scans its
     pages. On phones the theme toggle is in Settings, to make room. The
     tab says no resolution: the sheet shows it before anything moves.

     The tab's shape and measuring are as in photoRx's and glitchRx's. -->
<script lang="ts">
  import { Download, FileText, Film, FolderOpen, Moon, ScanLine, Settings, Sun } from '@lucide/svelte';
  import { hangingCurve, hangingPath } from '../lib/edgetab';
  import { setTheme, theme } from '../lib/theme.svelte';

  let {
    side,
    count,
    action = 'scan',
    onscan,
    onopen,
    onscanner,
    onsettings,
    busy = false,
    progress = 0,
    doc = false,
    picked = true,
    ondoc,
  }: {
    /** Which page: the scanner's, or an open file's. */
    side: 'scanner' | 'file';
    /** Frames the tab will scan or export; the tab is off at 0. */
    count: number;
    /** The tab's action: Scan the holder, or Export the open files. */
    action?: 'scan' | 'export';
    /** The resolution Scan will use, shown on the tab beside the count. */
    onscan: () => void;
    /** Open negatives from the server's folders. */
    onopen: () => void;
    /** Preview the holder; stop the scanner's job. */
    /** Back to the scanner's page, from a file's (closing the file). */
    onscanner: () => void;
    /** Open the settings (frame finding, naming). */
    onsettings: () => void;
    /** The scanner is working, and how far (0 to 1). */
    /** The start's choice is made (or the page has a preview): before
     *  it, neither Film nor Document is lit. */
    picked?: boolean;
    busy?: boolean;
    progress?: number;
    /** Document mode is on: the flatbed's pages, not the film holder. */
    doc?: boolean;
    /** Switch Document mode on (the glass) or off (the film holder). */
    ondoc?: (on: boolean) => void;
  } = $props();

  // The tabs are measured, because their depth changes in a home-screen app
  // (they reach up behind the status bar), and the curve is drawn to fit.
  // Measured on the green tab, which always shows.
  const DEPTH = 48; // px below the safe area: the bar's 44, and 4 more (the family's 44/48)
  let tabH = $state(DEPTH);
  let endW = $state(140);

  // The group of keys at the window's middle: centered between the tabs,
  // then moved by the difference between their widths, only as far as
  // the room on that side allows (on a phone, it stops short of the name
  // tab rather than covering it).
  let middleEl = $state<HTMLElement>();
  let groupEl = $state<HTMLElement>();
  let shift = $state(0);
  const PAD = 4; // the middle's own padding, each side, at its widest
  function center() {
    if (!middleEl || !groupEl) return;
    const m = middleEl.getBoundingClientRect();
    const now = m.left + m.width / 2;
    const want = document.documentElement.clientWidth / 2;
    const slack = Math.max(0, (m.width - 2 * PAD - groupEl.offsetWidth) / 2);
    shift = Math.round(Math.max(-slack, Math.min(slack, want - now)));
  }
  $effect(() => {
    if (!middleEl || !groupEl) return;
    const watch = new ResizeObserver(center);
    watch.observe(middleEl);
    watch.observe(groupEl);
    return () => watch.disconnect();
  });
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

  <!-- Open | the mode | Settings and the theme: one group, at the
       window's middle as far as the tabs allow (the name tab is wider
       than Scan's, so the space between them is off to the right). -->
  <div class="middle" bind:this={middleEl}>
    <div class="group" bind:this={groupEl} style:transform="translateX({shift}px)">
    <button class="icon-btn" aria-label="Open" title={doc ? 'Open a file: a page, or a project in Film (O)' : 'Open a negative (O)'} onclick={onopen}>
      <FolderOpen size={20} strokeWidth={1.75} />
    </button>
    {#if side === 'scanner'}
      <!-- Film | Document: the scanner's mode, the one in use lit (a mode
           looks like a mode); each takes you to its own. Neither is lit
           before the start's choice. -->
      <div class="segmented mode" role="radiogroup" aria-label="What is on the scanner">
        <button class:on={picked && !doc} role="radio" aria-checked={picked && !doc} onclick={() => ondoc?.(false)} disabled={busy}
          title="Film holder" aria-label="Film holder"><Film size={20} strokeWidth={1.75} /></button
        >
        <button class:on={picked && doc} role="radio" aria-checked={picked && doc} onclick={() => ondoc?.(true)} disabled={busy}
          title="Document: pages and prints on the glass" aria-label="Document"><FileText size={20} strokeWidth={1.75} /></button
        >
      </div>
    {:else}
      <!-- A place, not an action: plain ink, its word where there is
           room. A scan still running fills it, as it fills Preview. -->
      <button class="preview place raised" onclick={onscanner} title="The scanner and the holder" aria-label="Scanner">
        <span class="fill" style:width="{busy ? Math.round(progress * 100) : 0}%"></span>
        <ScanLine size={18} strokeWidth={1.75} />
        <span class="word">Scanner</span>
      </button>
    {/if}
    <!-- Settings, on both sides: Auto reaches files too. -->
    <button class="icon-btn" aria-label="Settings" title="Settings: film and documents" onclick={onsettings}>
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
        : `Export ${count} ${doc ? 'page' : 'picture'}${count === 1 ? '' : 's'}`
      : count === 0
        ? 'No frames to scan'
        : `Scan ${count} ${doc ? 'page' : 'frame'}${count === 1 ? '' : 's'}`}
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
        {#if count > 0}<span class="count">{count}</span>{/if}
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
    justify-content: center;
    align-items: center;
    padding: 0 4px;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  /* The frame count on the green tab, after its word. */
  .count {
    font-size: 0.8rem;
    font-weight: 600;
    opacity: 0.85;
    font-variant-numeric: tabular-nums;
  }

  /* Film | Document: a switch, as Holder | Frame (app.css .segmented),
     with icons; the one in use raised and in the accent. */
  .mode {
    flex: none;
  }
  .mode button {
    display: grid;
    place-items: center;
    min-width: 44px;
    padding: 4px 10px;
    color: var(--fg-dim);
  }
  .mode button.on {
    color: var(--accent);
  }
  .mode button:disabled {
    opacity: 0.5;
  }

  /* ---- Phones ------------------------------------------------------ */

  /* Phones: Scan becomes a narrower tab around its icon and count. */
  @media (max-width: 599px) {
    header {
      --name-w: 122px;
      --end-w: 84px;
    }
    .label {
      display: none;
    }
    /* The theme toggle is in Settings here, for Document's room. */
    .theme {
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
    /* Small phones: the bar's touch targets keep their height but give up
       some width, so Preview, Film | Document, Open and Settings fit. */
    .group {
      gap: 2px;
    }
    .middle {
      padding: 0 2px;
    }
    .middle :global(.icon-btn) {
      min-width: 36px;
    }
    .mode button {
      min-width: 38px;
      padding-inline: 6px;
    }
  }
  /* Narrower still: a little less each, so the group clears both tabs. */
  @media (max-width: 379px) {
    .middle :global(.icon-btn) {
      min-width: 33px;
    }
    .mode button {
      min-width: 34px;
      padding-inline: 4px;
    }
  }
  @media (max-width: 359px) {
    header {
      --name-w: 98px;
    }
    .name h1 {
      font-size: 0.98rem;
    }
    .middle :global(.icon-btn) {
      min-width: 30px;
    }
    .mode button {
      min-width: 29px;
      padding-inline: 3px;
    }
  }
  /* Scanner's pill (on a file's page): a scan still running fills it with
     the job's progress. */
  .preview {
    position: relative;
    overflow: hidden;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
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
  .preview > :global(svg) {
    position: relative;
  }
  @media (max-width: 599px) {
    .preview {
      padding: 0 9px;
    }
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
