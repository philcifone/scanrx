<!-- ScanRx's one screen, the Bench (SPEC 8; docs/options/main-screen, option
     A): the holder preview or the opened files across the top, the frame
     view below it on a neutral gray stage, and a panel at the right for the
     scanner, naming and Adjust.

     Slice 1 is the shell: the layout with its empty states. The parts fill
     in over the next slices (ROADMAP). -->
<script lang="ts">
  import TopBar from './components/TopBar.svelte';

  // What the server says about itself; null until it answers, and if it
  // can't be reached, the bar says so.
  let version = $state<string | null>(null);
  let unreachable = $state(false);

  $effect(() => {
    fetch('/api/status')
      .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
      .then((s: { version: string }) => (version = s.version))
      .catch(() => (unreachable = true));
  });

  const status = $derived(
    unreachable ? 'The server is not answering' : version ? `ScanRx ${version}` : 'Connecting...',
  );
</script>

<div class="app">
  <TopBar {status} count={0} onscan={() => {}} />

  <main class="bench">
    <!-- The top strip: the preview scan of the holder, or the opened files. -->
    <section class="strip stage" aria-label="Holder preview">
      <p class="empty">No preview yet</p>
    </section>

    <!-- One frame, as large as fits. -->
    <section class="frame stage" aria-label="Frame">
      <p class="empty">Pick a frame to see it here</p>
    </section>

    <aside class="panel">
      <div class="card">
        <h2>Scanner</h2>
        <p class="dim">Scanner settings arrive in slice 4.</p>
      </div>
      <div class="card">
        <h2>Name</h2>
        <p class="dim">Export and naming arrive in slice 3.</p>
      </div>
      <div class="card">
        <h2>Adjust</h2>
        <p class="dim">Conversion and Adjust arrive in slice 2.</p>
      </div>
    </aside>
  </main>
</div>

<style>
  .app {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-areas: 'bar' 'body';
  }

  /* The strip and frame on the left, the panel at the right; the panel
     scrolls on its own. */
  .bench {
    grid-area: body;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    grid-template-rows: minmax(140px, 28%) minmax(0, 1fr);
    grid-template-areas:
      'strip panel'
      'frame panel';
    gap: 12px;
    padding: 12px 0 0 12px;
  }

  /* Pictures sit on neutral gray, never on the warm Gruvbox background. */
  .stage {
    background: var(--stage);
    color: var(--stage-fg);
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    min-height: 0;
    overflow: hidden;
  }
  .strip {
    grid-area: strip;
  }
  .frame {
    grid-area: frame;
    margin-bottom: 12px;
  }
  .empty {
    margin: 0;
    opacity: 0.6;
  }

  .panel {
    grid-area: panel;
    overflow-y: auto;
    padding: 0 12px 12px;
    display: grid;
    gap: 12px;
    align-content: start;
    border-left: var(--hairline);
  }
  .card {
    background: var(--card);
    border-radius: var(--radius-lg);
    padding: 12px 14px;
  }
  .card h2 {
    font-size: 1rem;
    margin-bottom: 6px;
  }
  .card p {
    margin: 0;
    font-size: 0.9rem;
  }

  /* Phones and narrow windows: one column, the panel under the frame. */
  @media (max-width: 820px) {
    .bench {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: 120px minmax(240px, 1fr) auto;
      grid-template-areas: 'strip' 'frame' 'panel';
      overflow-y: auto;
      padding-right: 12px;
    }
    .panel {
      overflow: visible;
      border-left: 0;
      padding: 0 0 12px;
    }
  }
</style>
