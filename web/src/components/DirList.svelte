<!-- RX-UI: the folder list, with .listcard and photoRx's FolderRow. -->
<script lang="ts">
  // The folders inside one folder, as a plain list like a file manager's:
  // `..` first (the folder above, when there is one), then each folder.
  // Used by the Open dialog and the folder picker. From glitchRx;
  // its look is photoRx's: a .listcard (depth-scanrx.css), its rows as its
  // FolderRow's.
  import Folder from '@lucide/svelte/icons/folder';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';

  let {
    dirs,
    parent,
    ongo,
  }: {
    dirs: { name: string; path: string }[];
    /** The folder above, or null at the top. */
    parent: string | null;
    ongo: (path: string) => void;
  } = $props();
</script>

{#snippet row(name: string, onopen: () => void, up = false)}
  <button onclick={onopen} title={up ? 'The folder above' : undefined} aria-label={up ? 'The folder above' : undefined}>
    <Folder size={20} strokeWidth={1.75} />
    <span class="name">{name}</span>
    {#if !up}<ChevronRight class="go" size={18} strokeWidth={1.75} />{/if}
  </button>
{/snippet}

{#if parent !== null || dirs.length}
  <ul class="listcard">
    {#if parent !== null}
      <li>{@render row('..', () => ongo(parent ?? ''), true)}</li>
    {/if}
    {#each dirs as d (d.path)}
      <li>{@render row(d.name, () => ongo(d.path))}</li>
    {/each}
  </ul>
{/if}

<style>
  button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: var(--touch);
    padding: 0 11px 0 16px;
    text-align: left;
    /* The groove between this row and the one above (.listcard). */
    box-shadow: var(--groove);
  }
  /* Pressed: into the card, as long as the finger is down. */
  button:active {
    background: color-mix(in srgb, var(--track) var(--track-ink), var(--plate));
    box-shadow: var(--pressed-in);
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -3px;
    border-radius: 8px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button :global(svg) {
    flex: none;
    color: var(--accent);
  }
  button :global(svg.go) {
    color: var(--fg-dim);
  }
  /* With a mouse: closer rows. */
  @media (hover: hover) and (pointer: fine) {
    button {
      gap: 10px;
      min-height: 40px;
      padding: 0 7px 0 12px;
    }
    button:not(:active):hover {
      background: var(--fill);
    }
  }
</style>
