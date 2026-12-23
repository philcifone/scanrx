<!-- Document mode's page (SPEC 4.2 and 8; docs/options/documents): the
     flatbed's glass in place of the film holder, or a page opened from a
     file (a scan made earlier, a page of prints kept whole). It fills
     App's view bar and stage (its two elements take those grid areas),
     and stays mounted while Film shows (`active` off), so its boxes wait.

     The view bar: Color | Gray, Preview, then two hardware keys, PDF (each
     page scanned or exported also joins the stack) and Paper white (each
     page balanced to its own paper). All but Preview are kept in
     settings.toml.

     The stage: the glass, or the opened page, as its pages will come out,
     with a box per page. A box's badge is its number, top to bottom: its
     name's number and its place in the scan. + adds a 4x6-shaped box in
     the middle; the deck turns the chosen page and removes it. The glass
     and an opened page each keep their own boxes. While the scanner works,
     the scan shows as it comes, upright, the lamp sweeping down. Pages
     waiting for a PDF (the stack, kept by the server) line the stage's
     foot; its green key opens the PDF sheet.

     App routes the top bar here: preview(), openSheet() (Scan, or Export
     for an opened page), openPage(), and the tab's count and action. -->
<script lang="ts">
  import { ChevronLeft, ChevronRight, FileDown, RotateCcw, RotateCw, Trash2 } from '@lucide/svelte';
  import XMark from './XMark.svelte';
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import { flip } from 'svelte/animate';
  import { quartOut } from 'svelte/easing';
  import { slide } from 'svelte/transition';
  import Boxes, { type FrameBox } from './Boxes.svelte';
  import LiveScan from './LiveScan.svelte';
  import PageSheet from './PageSheet.svelte';
  import PdfSheet from './PdfSheet.svelte';
  import PreviewKey from './PreviewKey.svelte';
  import { readingOrder } from '../lib/pages';
  import * as api from '../lib/api';
  import { tip } from '../lib/hold';
  import type { DocInfo, GlassInfo, Profile, ScanSettings, ScannerStatus, StackEntry } from '../lib/types';

  let {
    active,
    scan,
    profile,
    cfg = $bindable(),
    count = $bindable(0),
    exporting = $bindable(false),
    onstarted,
    addMark,
    start,
    picked,
    onpick,
    shown = $bindable(false),
  }: {
    /** Document mode shows: off, nothing is drawn, but the state stays. */
    active: boolean;
    /** The scanner's job, as App polls it. */
    scan: ScannerStatus | null;
    profile: Profile | null;
    /** settings.toml: the page's tone, its keys, its resolution. */
    cfg: ScanSettings | null;
    /** The pages the tab takes (none while working). */
    count?: number;
    /** The tab exports (an opened page) rather than scans. */
    exporting?: boolean;
    /** A job started: App polls the scanner until it ends. */
    onstarted: () => void;
    /** Add's mark, as on the holder's page. */
    addMark: Snippet;
    /** The start choice (App's), on the empty glass. */
    start: Snippet;
    /** The start's choice is made: Preview works before a preview too. */
    picked: boolean;
    /** The strip's +: Open, picking several pictures (App's dialog).
     *  `taken`, the stack's paths; `onadd` adds the picks. */
    onpick: (taken: string[], onadd: (paths: string[]) => Promise<void>) => void;
    /** The glass previewed or a page open: the start isn't showing. */
    shown?: boolean;
  } = $props();
  $effect(() => {
    shown = !!glass || !!page;
  });

  // ---- What is shown, and its boxes -------------------------------------------
  //
  // The glass's last preview, or a page opened from a file over it. Each
  // has its own boxes, turns and chosen box, so a page opened and closed
  // leaves the glass's as they were.

  interface BoxSet {
    boxes: FrameBox[];
    /** Each page's quarter turns clockwise, by box id. */
    turnsOf: Record<number, number>;
    current: number | null;
    /** The boxes as they last settled (a drag's release), for the render. */
    settled: api.Area[];
  }
  const blank = (): BoxSet => ({ boxes: [], turnsOf: {}, current: null, settled: [] });

  let glass = $state<GlassInfo | null>(null);
  /** A file opened as a page; null shows the glass. */
  let page = $state<{ id: number; info: DocInfo } | null>(null);
  /** A file being read, to open as a page. */
  let opening = $state(false);
  let sets = $state<{ glass: BoxSet; page: BoxSet }>({ glass: blank(), page: blank() });
  const which = $derived<'glass' | 'page'>(page ? 'page' : 'glass');
  /** The boxes of what is shown. */
  const S = $derived(sets[which]);
  let nextId = 1;

  /** What is shown, its size in pixels; null before a preview. */
  const surface = $derived(page ? { width: page.info.width, height: page.info.height } : glass);

  /** What is shown, in mm, portrait: the glass's, or the page's at its
   *  resolution (the page setting's when the file doesn't say). */
  const glassMm = $derived<[number, number]>(glass?.mm ?? profile?.flatbed_mm ?? [215.9, 297.18]);
  const mm = $derived.by((): [number, number] => {
    if (!page) return glassMm;
    const at = page.info.dpi ?? cfg?.page_dpi ?? 600;
    return [(page.info.width / at) * 25.4, (page.info.height / at) * 25.4];
  });

  /** The boxes in reading order (rows from the top, each left to right):
   *  their badges' numbers and their names'. */
  const ordered = $derived(readingOrder(S.boxes));

  const working = $derived(!!scan?.job);
  $effect(() => {
    count = surface && !working ? S.boxes.length : 0;
    exporting = !!page;
  });

  /** A new box on `set`: 4x6 inches, portrait, in the middle of what is
   *  `size` mm; each next one a little down and right, so it doesn't hide
   *  the last. */
  function addTo(set: BoxSet, size: [number, number]) {
    const w = Math.min(1, 101.6 / size[0]);
    const h = Math.min(1, 152.4 / size[1]);
    const step = (set.boxes.length % 5) * 0.03;
    const id = nextId++;
    // Kept inside: a small page fills it, and the steps stop at its edge.
    const inside = (v: number, size: number) => Math.min(Math.max(v, 0), 1 - size);
    set.boxes.push({ id, x: inside((1 - w) / 2 + step, w), y: inside((1 - h) / 2 + step, h), w, h, strip: 1, keep: true });
    set.current = id;
    settle(set);
  }

  function addBox() {
    if (surface) addTo(S, mm);
  }

  function removeBox() {
    const set = S;
    const gone = set.current;
    if (gone === null) return;
    const i = ordered.findIndex((b) => b.id === gone);
    const rest = ordered.filter((b) => b.id !== gone);
    set.boxes = set.boxes.filter((b) => b.id !== gone);
    delete set.turnsOf[gone];
    set.current = rest[Math.min(i, rest.length - 1)]?.id ?? null;
    settle(set);
  }

  function turn(by: 1 | -1) {
    const set = S;
    if (set.current === null) return;
    set.turnsOf[set.current] = ((set.turnsOf[set.current] ?? 0) + by + 4) % 4;
  }

  /** Pages turned: a dot on their badge. */
  const marks = $derived<Record<number, boolean>>(Object.fromEntries(Object.entries(S.turnsOf).map(([id, t]) => [id, t !== 0])));

  /** The glass's last preview: the boxes stay (the next pages often go
   *  where the last ones were); with none yet, one to start. */
  async function loadGlass() {
    const g = await api.flatbed();
    if (!g) return;
    glass = g;
    for (const b of sets.glass.boxes) b.strip = 1;
    if (!sets.glass.boxes.length) addTo(sets.glass, g.mm);
  }

  // ---- Its picture ------------------------------------------------------------
  //
  // The server renders what is shown as the pages will come out, in the
  // tone, and with Paper white measured in each box. Boxes are read once
  // they settle, not on every move.

  function settle(set: BoxSet = S) {
    set.settled = set.boxes.map(api.areaOf);
  }

  let src = $state<string | null>(null);
  /** What `src` shows: a page's id or the glass's serial. */
  let srcKey = '';
  let rendering: AbortController | null = null;
  $effect(() => {
    const p = page;
    const g = glass;
    if (!active || (!p && !g)) return;
    const tone = cfg?.page_tone ?? 'color';
    const paper = cfg?.page_paper ?? false;
    const areas = paper ? (p ? sets.page : sets.glass).settled : [];
    const key = p ? `page ${p.id}` : `glass ${g!.serial}`;
    // Another picture: the old one goes at once, not under the new boxes.
    if (key !== srcKey) {
      srcKey = key;
      const old = untrack(() => src);
      if (old) URL.revokeObjectURL(old);
      src = null;
    }
    const timer = setTimeout(async () => {
      rendering?.abort();
      const ctl = new AbortController();
      rendering = ctl;
      try {
        const blob = p ? await api.pageRender(p.id, tone, paper, areas, ctl.signal) : await api.flatbedRender(tone, paper, areas, ctl.signal);
        if (srcKey !== key) return;
        const old = untrack(() => src);
        src = URL.createObjectURL(blob);
        if (old) URL.revokeObjectURL(old);
      } catch (e) {
        if (!ctl.signal.aborted) failure = e instanceof Error ? e.message : String(e);
      }
    }, 150);
    return () => clearTimeout(timer);
  });

  // ---- The keys in settings.toml ---------------------------------------------

  async function setKey(change: Partial<ScanSettings>) {
    if (!cfg) return;
    const before = cfg;
    cfg = { ...cfg, ...change };
    try {
      cfg = await api.saveScanSettings({ ...before, ...change });
    } catch (e) {
      cfg = before;
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  // ---- A page opened from a file ------------------------------------------------

  /** Open a file as a page, over the glass, with one box around all of it:
   *  Export right away gives the page back; boxes cut it up. (App has
   *  closed any file of the film's first: the server holds one file.) */
  export async function openPage(path: string): Promise<boolean> {
    failure = null;
    opening = true;
    try {
      // Before: one file open at a time, on the server too.
      if (page) void api.close(page.id);
      page = null;
      const info = await api.open(path);
      page = { id: info.id, info };
      const id = nextId++;
      sets.page = { boxes: [{ id, x: 0, y: 0, w: 1, h: 1, strip: 1, keep: true }], turnsOf: {}, current: id, settled: [] };
      settle(sets.page);
      said = null;
      return true;
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
      return false;
    } finally {
      opening = false;
    }
  }

  /** Back to the glass: the page's file closes. */
  export function closePage() {
    if (page) void api.close(page.id);
    page = null;
    failure = null;
  }

  /** The server let the page go (a film file took its place): forget it. */
  export function dropPage() {
    page = null;
  }

  // ---- Preview, Scan and Export ----------------------------------------------------

  let sheet: PageSheet;
  let pdfSheet: PdfSheet;
  let failure = $state<string | null>(null);
  /** The pages of the scan under way, to move the names on after it. */
  let scanning: number | null = null;
  /** What was just saved, for the caption, for a few seconds (as film's
   *  caption says what it did): never left standing, so it isn't taken
   *  for what is shown. */
  let said = $state<string | null>(null);
  let saidTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string | null) {
    said = text;
    clearTimeout(saidTimer);
    if (text) saidTimer = setTimeout(() => (said = null), 6000);
  }
  let stack = $state<StackEntry[]>([]);

  // ---- The strip: the PDF being built (SPEC 8) ---------------------------------
  //
  // It shows while PDF is on, empty or not, and while pages wait in it
  // (PDF turned off with pages in it: they stay in sight). Pages scanned
  // or exported slide in; + adds pictures from disk through Open. A page
  // tapped is chosen: outlined, with keys over it to move it along the
  // strip or take it out (its picture stays on disk).

  /** The page is in use: the start's choice made, or something on it. */
  const engaged = $derived(picked || !!glass || !!page);
  /** Always there once the page is in use, empty or not. */
  const stripShown = $derived(engaged);
  /** The chosen page's path; null when none (or it left the stack). */
  let chosenPath = $state<string | null>(null);
  const chosen = $derived(chosenPath !== null && stack.some((p) => p.path === chosenPath) ? chosenPath : null);
  const chosenAt = $derived(chosen === null ? -1 : stack.findIndex((p) => p.path === chosen));
  let wellEl = $state<HTMLElement>();
  let rowEl = $state<HTMLOListElement>();
  /** The chosen page's middle, in px from the well's left: where its keys
   *  stand. Measured without transforms, so they go straight to where a
   *  moved page ends up while it glides there. */
  let keysAt = $state(0);

  function placeKeys() {
    if (!chosen || !rowEl) return;
    const li = rowEl.querySelector<HTMLElement>(`[data-path="${CSS.escape(chosen)}"]`);
    if (li) keysAt = rowEl.offsetLeft + li.offsetLeft - rowEl.scrollLeft + li.offsetWidth / 2;
  }
  $effect(() => {
    void chosen;
    void stack;
    void tick().then(placeKeys);
  });

  function choosePage(path: string) {
    chosenPath = chosen === path ? null : path;
  }

  /** A tap outside the strip lets the chosen page go. */
  function outside(e: PointerEvent) {
    if (chosen && wellEl && !wellEl.contains(e.target as Node)) chosenPath = null;
  }

  async function restack(paths: string[]) {
    try {
      stack = await api.setStack(paths);
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  /** The chosen page one place left (-1) or right (1). */
  function movePage(by: -1 | 1) {
    const i = chosenAt;
    const j = i + by;
    if (i < 0 || j < 0 || j >= stack.length) return;
    const paths = stack.map((p) => p.path);
    [paths[i], paths[j]] = [paths[j], paths[i]];
    void restack(paths);
  }

  /** Take the chosen page out of the strip; nothing stays chosen, so a
   *  second press can't take another. */
  function unstack() {
    if (!chosen) return;
    const gone = chosen;
    chosenPath = null;
    void restack(stack.map((p) => p.path).filter((p) => p !== gone));
  }

  /** +: pictures from disk, picked in Open, to the strip's end. */
  function addPictures() {
    chosenPath = null;
    onpick(
      stack.map((p) => p.path),
      async (paths) => {
        stack = await api.addToStack(paths);
      },
    );
  }

  // Arrivals: each new page eases in along the strip from its far end,
  // its place opening as it comes, one after another (0.26 s apart); only
  // the + after it steps along. None with reduced motion.
  let arriving = 0;
  function arrivalDelay(): number {
    if (arriving === 0) setTimeout(() => (arriving = 0));
    return arriving++ * 260;
  }
  const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  function arrive(node: HTMLElement, { delay = 0 }: { delay?: number }) {
    const w = node.offsetWidth;
    return {
      delay,
      duration: still() ? 0 : 420,
      easing: quartOut,
      css: (t: number, u: number) =>
        `width: ${t * w}px; margin-right: ${-8 * u}px; transform: translateX(${u * 70}px); opacity: ${Math.min(1, t / 0.6)}`,
    };
  }
  /** The strip opening, as a drawer from the stage's foot. */
  function drawer(node: HTMLElement) {
    const h = node.offsetHeight;
    return {
      duration: still() ? 0 : 320,
      easing: quartOut,
      css: (t: number, u: number) =>
        `max-height: ${t * h}px; opacity: ${t}; transform: translateY(${u * 12}px); overflow: hidden; margin-bottom: ${t * 10}px`,
    };
  }
  /** The chosen page's keys, growing in where they stand. */
  function grow(node: HTMLElement) {
    return {
      duration: still() ? 0 : 140,
      easing: quartOut,
      css: (t: number) => `opacity: ${t}; transform: translateX(-50%) scale(${0.85 + 0.15 * t})`,
    };
  }
  /** A page taken out: its place closes up. */
  function leave(node: HTMLElement) {
    const w = node.offsetWidth;
    return {
      duration: still() ? 0 : 180,
      css: (t: number, u: number) => `width: ${t * w}px; margin-right: ${-8 * u}px; opacity: ${t}; transform: scale(${0.9 + 0.1 * t})`,
    };
  }

  /** Preview the glass: an opened page closes, for the glass to show. */
  export async function preview() {
    if (working) return;
    failure = null;
    closePage();
    try {
      await api.flatbedPreview();
      onstarted();
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    }
  }

  /** The tab: Scan the glass's pages, or Export an opened page's. */
  export function openSheet() {
    if (!surface || working || !S.boxes.length) return;
    const pages = ordered.map((b) => ({ ...api.areaOf(b), turns: S.turnsOf[b.id] ?? 0 }));
    void sheet.show(pages, mm, page ? { id: page.id, width: page.info.width, height: page.info.height, dpi: page.info.dpi } : null);
  }

  function started(pages: number) {
    scanning = pages;
    failure = null;
    onstarted();
  }

  /** Pages written, by a scan or an export: say where, move the names
   *  on, and fetch the stack they grew. */
  function written(files: string[], pages: number) {
    const folder = cfg?.folder?.split('/').filter(Boolean).pop() ?? 'home';
    if (files.length) say(`Saved ${pages} page${pages === 1 ? '' : 's'} in ${folder}`);
    if (cfg) void setKey({ page_next: cfg.page_next + pages });
    void api.stack().then((s) => (stack = s));
  }

  // A new preview loads; a scan of ours ends.
  $effect(() => {
    const st = scan;
    if (!st) return;
    untrack(() => {
      if (st.flatbed != null && st.flatbed !== glass?.serial) void loadGlass();
      if (st.job || scanning === null) return;
      const pages = scanning;
      scanning = null;
      if (!st.error) written(st.files, pages);
    });
  });

  onMount(() => {
    void loadGlass();
    api.stack().then(
      (s) => (stack = s),
      () => {},
    );
  });

  /** The page's keys (App sends them while Document mode shows): P
   *  previews, A adds a box, R and Shift+R turn, Delete removes, Escape
   *  closes an opened page; with a page chosen in the strip, Delete takes
   *  it out, the arrows move it and Escape lets it go. True when the key
   *  was one of these. */
  export function key(k: string): boolean {
    if (k === 'p') {
      if (picked || glass) void preview();
    } else if (k === 'a') addBox();
    else if (k === 'r') turn(1);
    else if (k === 'R') turn(-1);
    else if (chosen && (k === 'Delete' || k === 'Backspace')) unstack();
    else if (chosen && k === 'ArrowLeft') movePage(-1);
    else if (chosen && k === 'ArrowRight') movePage(1);
    else if (chosen && k === 'Escape') chosenPath = null;
    else if (k === 'Delete' || k === 'Backspace') removeBox();
    else if (k === 'Escape' && page) closePage();
    else return false;
    return true;
  }

  // ---- The caption -----------------------------------------------------------

  const TURNED = ['', 'turned right', 'upside down', 'turned left'];
  const caption = $derived.by((): { line: string; bad: boolean } => {
    if (working) return { line: '', bad: false };
    if (opening) return { line: 'Reading the file...', bad: false };
    if (scan?.error && !page) return { line: scan.error, bad: true };
    if (failure) return { line: failure, bad: true };
    if (said) return { line: said, bad: false };
    const t = S.current !== null ? (S.turnsOf[S.current] ?? 0) : 0;
    if (t) return { line: `Page ${ordered.findIndex((b) => b.id === S.current) + 1} ${TURNED[t]}`, bad: false };
    return { line: '', bad: false };
  });
</script>

<svelte:window onpointerdown={outside} onresize={placeKeys} />

{#if active}
<nav class="viewbar" aria-label="The page">
  <!-- Before the start's choice only Preview shows (resting): the page's
       settings mean nothing yet. -->
  {#if engaged}
  <div class="segmented tone" role="radiogroup" aria-label="Tone">
    <button role="radio" aria-checked={cfg?.page_tone !== 'gray'} class:on={cfg?.page_tone !== 'gray'} onclick={() => setKey({ page_tone: 'color' })}
      title="Pages in color" aria-label="Color"
      ><!-- A band of the rainbow, red to violet (Gruvbox's colors, indigo
           between blue and purple). --><svg width="22" height="14" viewBox="0 0 22 14" aria-hidden="true"
        ><defs
          ><linearGradient id="rainbow"
            ><stop offset="0" stop-color="#fb4934" /><stop offset="0.17" stop-color="#fe8019" /><stop offset="0.33" stop-color="#fabd2f" /><stop
              offset="0.5"
              stop-color="#b8bb26"
            /><stop offset="0.67" stop-color="#83a598" /><stop offset="0.83" stop-color="#6c71c4" /><stop offset="1" stop-color="#d3869b" /></linearGradient
          ></defs
        ><rect x="0.5" y="0.5" width="21" height="13" rx="3" fill="url(#rainbow)" /></svg
      ></button
    >
    <button role="radio" aria-checked={cfg?.page_tone === 'gray'} class:on={cfg?.page_tone === 'gray'} onclick={() => setKey({ page_tone: 'gray' })}
      title="Pages in gray: one channel, a third the size" aria-label="Gray"
      ><!-- A circle half filled: light and dark, no hue. --><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor"
        stroke-width="1.75" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor" /></svg
      ></button
    >
  </div>
  {/if}
  <PreviewKey end off={!picked && !glass && !page} busy={working} writing={scan?.phase === 'writing'} progress={scan?.progress ?? 0} onpreview={preview}
    oncancel={() => api.cancel()} title={page ? 'Back to the glass, and preview it (P)' : 'Preview the glass (P)'} />
</nav>

<section class="stage" class:topped={!!surface || working || opening} class:keyed={!!surface} aria-label={page ? page.info.name : 'Glass'}>
  {#if surface}
    <!-- Paper white, at the stage's top right while there is a page on it
         (the glass or an opened page): a pipette, the paper's color
         picked as its white (Lucide's pipette, as one path: drawn as
         three, its strokes leave seams where they meet). -->
    <button {@attach tip} class="hk paper" class:on={cfg?.page_paper} aria-pressed={!!cfg?.page_paper} aria-label="Paper white" onclick={() => setKey({ page_paper: !cfg?.page_paper })}
      title={cfg?.page_paper ? 'Paper white: each page balanced to its own paper. Press to keep the paper as it is' : "Paper white: press to make each page's paper white"}
      ><i class="led"></i><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"
        stroke-linejoin="round" aria-hidden="true"
        ><path
          d="m12 9-8.414 8.414A2 2 0 0 0 3 18.828v1.344a2 2 0 0 1-.586 1.414A2 2 0 0 1 3.828 21h1.344a2 2 0 0 0 1.414-.586L15 12m3-3 .4.4a1 1 0 1 1-3 3l-3.8-3.8a1 1 0 1 1 3-3l.4.4 3.4-3.4a1 1 0 1 1 3 3z"
        /></svg
      ></button
    >
  {/if}
  {#if (page && !working) || ((surface || working || opening) && caption.line)}
    <!-- An opened page's name, with its x back to the glass; and what is
         going on, while it is. The glass itself goes unnamed: Document in
         the top bar says where this is. -->
    <div class="caption">
      <span class="words">
        <!-- The file's resolution beside its name, only when the file
             says one: nothing guessed. -->
        {#if page && !working}<b>{page.info.name}{#if page.info.dpi}<span class="dpi">&nbsp;· {page.info.dpi} dpi</span>{/if}</b>{/if}
        {#if caption.line}<span class:bad={caption.bad} class:alone={!page || working} role={caption.bad ? 'alert' : 'status'}>{caption.line}</span>{/if}
      </span>
      {#if page && !working}
        <button class="close" onclick={closePage} title="Close the file, back to the glass (Escape)" aria-label="Close the file"
          ><XMark size={16} strokeWidth={1.75} /></button
        >
      {/if}
    </div>
  {/if}

  {#if scan && working}
    <div class="fit">
      <LiveScan status={scan} fit="100cqh" areaMm={glassMm} upright />
    </div>
    <div class="under words">
      {#if scan.phase === 'warming'}
        <!-- The lamp chip says it is warming up; here, how long. -->
        <p class="dim">About 25 seconds before it starts to move. The {profile?.model ?? 'scanner'} does this before every scan.</p>
      {:else if scan.job === 'flatbed-scan'}
        <p class="say">{scan.phase === 'writing' ? 'Writing the pages' : 'Scanning the pages'}</p>
      {/if}
    </div>
  {:else if surface && src}
    <div class="fit">
      <Boxes
        {src}
        width={surface.width}
        height={surface.height}
        bind:frames={sets[which].boxes}
        bind:current={sets[which].current}
        draw
        oneStrip
        order={ordered.map((b) => b.id)}
        fit="100cqh"
        {marks}
        verb={page ? 'Export' : 'Scan'}
        onchange={() => settle()}
      />
    </div>
    <!-- The deck centered in the row's left half, + in its right. -->
    <div class="under halves">
      <div class="deck keys">
        <button {@attach tip} class="key danger" onclick={removeBox} disabled={S.current === null} title="Remove the chosen box (Delete)"
          aria-label="Remove the chosen box"><Trash2 size={20} strokeWidth={1.75} /></button
        >
        <span class="gap"></span>
        <button {@attach tip} class="key" onclick={() => turn(-1)} disabled={S.current === null} title="Turn the page left (Shift+R)" aria-label="Turn left"
          ><RotateCcw size={20} strokeWidth={1.75} /></button
        >
        <button {@attach tip} class="key" onclick={() => turn(1)} disabled={S.current === null} title="Turn the page right (R)" aria-label="Turn right"
          ><RotateCw size={20} strokeWidth={1.75} /></button
        >
      </div>
      <button {@attach tip} class="key call add" onclick={addBox} title="Add a page box, 4x6 (A)" aria-label="Add a page box">{@render addMark()}</button>
    </div>
  {:else if !glass && !page && !opening}
    <div class="empty">
      {#if failure || scan?.error}<p class="err" role="alert">{failure ?? scan?.error}</p>{/if}
      {@render start()}
    </div>
  {/if}
    {#if stripShown}
      <!-- The strip: the PDF being built, its pages numbered, + where the
           next one goes, and its key. It opens as a drawer once the page
           is in use, and stays. -->
      <div class="stack" bind:this={wellEl} transition:drawer>
        <!-- Its name until the first page: then the pages say it, and
             have the room. -->
        {#if !stack.length}<span class="title" aria-hidden="true" transition:slide={{ axis: 'x', duration: still() ? 0 : 200 }}>PDF</span>{/if}
        <ol aria-label="The PDF's pages" bind:this={rowEl} onscroll={placeKeys}>
          {#each stack as p, i (p.path)}
            <li data-path={p.path} in:arrive={{ delay: arrivalDelay() }} out:leave animate:flip={{ duration: 200, easing: quartOut }}>
              <button class="pg" class:chosen={chosen === p.path} aria-pressed={chosen === p.path} onclick={() => choosePage(p.path)}
                title="{p.name}, page {i + 1}" aria-label="Page {i + 1}, {p.name}"
                ><img src={api.fileThumbUrl(p.path, `${p.bytes}`)} alt="" loading="lazy" /></button
              >
              <span class="n">{i + 1}</span>
            </li>
          {/each}
          <li class="next">
            <button {@attach tip} class="slot" onclick={addPictures} title="Add pictures you have" aria-label="Add pictures to the PDF"
              ><!-- The dashed outline drawn side by side: a CSS dashed border
                   leaves odd gaps at the ends. Each side's pathLength makes
                   its dashes and gaps one unit each, a dash at both ends: 3
                   across, 4 down, so the corners close and opposite sides
                   match. --><svg class="dashes" viewBox="0 0 26 34" aria-hidden="true"
                ><path d="M0 0.75h26" pathLength="5" /><path d="M0 33.25h26" pathLength="5" /><path
                  d="M0.75 0v34"
                  pathLength="7"
                /><path d="M25.25 0v34" pathLength="7" /></svg
              ><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
                aria-hidden="true"><path d="M5 12h14M12 5v14" /></svg
              ></button
            >
          </li>
          {#if !stack.length}
            <li class="hint"><span class="wide">Pages from Scan or Export land here; + adds pictures you have</span><span class="narrow">Pages land here</span></li>
          {/if}
        </ol>
        <button {@attach tip} class="key call pdf" onclick={() => pdfSheet.show()} disabled={!stack.length} title="Make the PDF"
          aria-label="Make the PDF of {stack.length} pages"><FileDown size={20} strokeWidth={1.75} /></button
        >
        {#if chosen}
          <!-- The chosen page's keys, over it: along the strip, or out.
               They grow in over each page chosen, no glide. -->
          {#key chosen}
          <div class="pagekeys" style:left="{keysAt}px" role="toolbar" aria-label="Page {chosenAt + 1}" in:grow>
            <button {@attach tip} class="key" onclick={() => movePage(-1)} disabled={chosenAt <= 0} title="Move it left (Left arrow)"
              aria-label="Move the page left"><ChevronLeft size={18} strokeWidth={1.75} /></button
            >
            <button {@attach tip} class="key danger" onclick={unstack} title="Take it out of the PDF (Delete); the picture stays"
              aria-label="Take the page out of the PDF"><Trash2 size={18} strokeWidth={1.75} /></button
            >
            <button {@attach tip} class="key" onclick={() => movePage(1)} disabled={chosenAt >= stack.length - 1} title="Move it right (Right arrow)"
              aria-label="Move the page right"><ChevronRight size={18} strokeWidth={1.75} /></button
            >
          </div>
          {/key}
        {/if}
      </div>
    {/if}
</section>
{/if}

<PageSheet bind:this={sheet} dpis={profile?.page_dpis} onstarted={started} onexported={written} onsettings={(s) => (cfg = s)} />
<PdfSheet bind:this={pdfSheet} bind:stack onmade={(file) => say(`Saved ${file}`)} />

<style>
  /* As App's view bar and stage (App.svelte), in the same grid areas. */
  .viewbar {
    grid-area: views;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: var(--row-room) 0;
  }
  /* Paper white, at the stage's top right (the caption box has the
     left): an icon under the LED. */
  .hk.paper {
    position: absolute;
    top: 12px;
    right: 14px;
    z-index: 3;
    display: grid;
    place-items: center;
    padding: 9px 0 0;
  }
  /* Color | Gray: icons, so narrower keys. */
  .tone button {
    min-width: 48px;
    display: grid;
    place-items: center;
  }

  /* Rows: the page (or the start), the strip, the deck. */
  .stage > :global(.fit),
  .stage > .empty {
    grid-row: 1;
  }
  .stage > .stack {
    grid-row: 2;
  }
  .stage > .under {
    grid-row: 3;
  }
  .stage {
    grid-area: stage;
    margin-bottom: 12px;
    --under: var(--stage);
    background: var(--stage);
    box-shadow: var(--raised);
    color: var(--stage-fg);
    border-radius: var(--radius-lg);
    min-height: 0;
    overflow: hidden;
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto auto;
    /* One column, the stage's width: without it the column grows to its
       widest content (a long strip) and pushes everything off the side;
       held, the strip scrolls inside its well. */
    grid-template-columns: minmax(0, 1fr);
  }
  .fit {
    min-height: 0;
    margin: 16px;
    container-type: size;
    display: grid;
    place-items: center;
  }
  .stage.topped .fit {
    margin-top: 64px;
  }
  /* With Paper white up there, a little more: room under the key before
     the page. */
  .stage.keyed .fit {
    margin-top: 76px;
  }
  .empty {
    margin: auto;
    display: grid;
    justify-items: center;
    gap: 10px;
  }
  .err {
    margin: 0;
    max-width: 40ch;
    text-align: center;
    color: var(--label-red);
  }

  /* The caption box, frosted, at the top left (App's). */
  .caption {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 3;
    max-width: calc(100% - 20px);
    display: flex;
    align-items: center;
    padding: 4px 8px;
    border-radius: var(--radius);
    background: var(--glass);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    color: #eee;
    font-size: 0.8rem;
    line-height: 1.3;
    pointer-events: none;
  }
  .caption .words {
    display: grid;
    min-width: 0;
    padding: 0 4px;
  }
  .caption .words > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .caption b {
    font-weight: 600;
  }
  .caption .words span {
    opacity: 0.75;
  }
  /* A line with no name above it: as bright as a name. */
  .caption .words .alone {
    opacity: 1;
  }
  .caption .words .bad {
    opacity: 1;
    color: #fb4934;
    white-space: normal;
  }
  /* Close, on an opened page's caption: takes taps, as App's steps do. */
  .caption .close {
    pointer-events: auto;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    margin-left: 4px;
    border-radius: 8px;
    color: #eee;
    flex: none;
  }
  @media (hover: hover) {
    .caption .close:hover {
      background: rgb(255 255 255 / 0.14);
    }
  }

  .words {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    opacity: 0.85;
  }
  .say {
    margin: 0;
    font-family: var(--font-head);
    font-size: 1.2rem;
  }
  .dim {
    margin: 0;
    max-width: 36ch;
    text-align: center;
    font-size: 0.88rem;
  }

  /* The stack: a dark well the pages sit in, numbered (upright figures,
     not italic), its key at the end, in the well too. */
  .stack {
    position: relative;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 48px;
    margin: 0 12px 10px;
    /* A little room inside, all round. */
    padding: 8px;
    border-radius: 12px;
    /* The well's floor over the stage, as one opaque color. */
    --under: color-mix(in srgb, #000 calc(var(--well-floor) * 100%), var(--stage));
    background: var(--under);
    box-shadow: var(--well);
  }
  .stack ol {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    /* As much above the pages as under them, so they sit in the middle:
       room for their numbers, which stand 4 px out at the bottom right,
       and for the chosen one's outline (3 px out). More at the left, off
       the well's rail. */
    padding: 5px 4px 5px 6px;
    list-style: none;
    overflow-x: auto;
  }
  .stack li {
    position: relative;
    flex: none;
  }
  .stack .pg {
    display: block;
    border-radius: 3px;
    outline: 2px solid transparent;
    outline-offset: 1px;
    transition: outline-color 0.12s;
  }
  .stack .pg.chosen {
    outline-color: var(--accent);
  }
  .stack img {
    display: block;
    width: 26px;
    height: 34px;
    object-fit: cover;
    border-radius: 2px;
    background: #e9e6df;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.4);
  }
  .stack .n {
    position: absolute;
    right: -4px;
    bottom: -4px;
    padding: 0 4px;
    border-radius: 6px;
    background: #1d2021;
    color: #ebdbb2;
    font-size: 0.62rem;
    font-weight: 600;
    font-style: normal;
    font-variant-numeric: tabular-nums;
  }
  .caption .dpi {
    font-weight: 400;
    color: var(--stage-fg);
    opacity: 0.7;
    font-variant-numeric: tabular-nums;
  }
  /* +: the next page's place, a dashed page, pinned to the strip's end
     when it scrolls. */
  /* Its name, small, at the well's start. */
  .stack .title {
    flex: none;
    padding: 0 4px 0 6px;
    color: #a89984;
    font-size: 0.72rem;
    font-weight: 600;
    letter-spacing: 0.08em;
  }
  .stack .next {
    position: sticky;
    right: 0;
    z-index: 1;
    /* Pinned at the end, pages scroll under it: a backing the well's own
       color (--under), so none shows through. */
    align-self: stretch;
    display: flex;
    align-items: center;
    /* Where the next page would be: the row's own gap before it, no
       more. */
    padding: 0 2px 0 0;
    background: var(--under);
    /* The same color spread over the row's padding, which pages show
       through too (the strip's own edge clips it). */
    box-shadow: 0 0 0 6px var(--under);
  }
  .slot {
    display: grid;
    place-items: center;
    width: 26px;
    height: 34px;
    position: relative;
    color: #a89984;
    background: rgb(20 20 20 / 0.6);
    transition: color 0.15s;
  }
  .slot .dashes {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .slot .dashes path {
    fill: none;
    stroke: rgb(235 219 178 / 0.38);
    stroke-width: 1.5;
    stroke-dasharray: 1 1;
    transition: stroke 0.15s;
  }
  @media (hover: hover) {
    .slot:hover {
      color: var(--accent);
    }
    .slot:hover .dashes path {
      stroke: var(--accent);
    }
  }
  .stack .hint {
    min-width: 0;
    padding-left: 2px;
    color: #a89984;
    font-size: 0.82rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hint .narrow {
    display: none;
  }
  @media (max-width: 599px) {
    .hint .wide {
      display: none;
    }
    .hint .narrow {
      display: inline;
    }
  }
  /* The chosen page's keys, standing over it; they glide when it moves. */
  .pagekeys {
    position: absolute;
    bottom: calc(100% + 8px);
    transform: translateX(-50%);
    z-index: 3;
    display: flex;
    gap: 5px;
    padding: 5px;
    border-radius: 12px;
    --under: var(--deck);
    background: var(--deck);
    box-shadow: var(--raised);
  }
  .pagekeys .key {
    width: 36px;
    height: 34px;
  }
  .key.pdf {
    width: 40px;
    height: 36px;
    flex: none;
    /* Centered with its side: face and side together in the middle. */
    margin: 0 var(--key-dx) var(--key-dy) 0;
  }

  /* The deck and Add: the deck in the left half, + in the right. */
  .under.halves {
    display: grid;
    grid-template-columns: 1fr 1fr;
    justify-items: center;
  }
  .under {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 10px;
    padding: 0 12px 14px;
  }
  .keys {
    display: flex;
    gap: 7px;
    padding: 9px 14px 11px;
    border-radius: 18px;
  }
  .keys .gap {
    width: 11px;
  }
  .key.add {
    width: 48px;
    height: 48px;
  }

  /* The smallest phones: Color | Gray, Preview and the two keys share
     the bar, so each gives up a little width. */
  @media (max-width: 379px) {
    .viewbar {
      gap: 5px;
    }
    .tone button {
      min-width: 0;
      padding-inline: 8px;
    }
  }

  /* Phones, as App's. */
  @media (max-width: 760px) {
    .stage {
      margin-bottom: 0;
      padding-bottom: env(safe-area-inset-bottom);
    }
    .fit {
      margin: 8px;
    }
    .tone button {
      min-width: 0;
      padding-inline: 12px;
    }
    .keys {
      padding: 7px 9px 9px;
      gap: 5px;
    }
    .keys .gap {
      width: 4px;
    }
  }

  /* A phone on its side: the strip and the deck share a row, and the page
     has the height up to the top (what is in the corners stands clear of
     its middle), or almost nothing would be left for it. */
  @media (max-height: 480px) and (min-width: 600px) {
    .stage {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .stage > :global(.fit),
    .stage > .empty,
    .stage > .under {
      grid-column: 1 / -1;
    }
    .stage.topped .fit,
    .stage.keyed .fit {
      margin: 10px;
    }
    .stage > .stack {
      margin-bottom: 12px;
    }
    .stage:has(> .stack) > .under.halves {
      grid-row: 2;
      grid-column: 2;
      display: flex;
      padding: 0 12px 12px 0;
    }
  }
</style>
