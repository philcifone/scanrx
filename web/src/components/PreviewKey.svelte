<!-- Preview, in the middle of the view bar on the scanner's page (SPEC 8),
     film or glass: a soft pill with its word. While the scanner works it
     reads Cancel (Stop while the files are written: what is written
     stays) and stretches across the room there is, filling with the
     job's progress. With `off` (the start, before Film holder or Document
     is picked: the scanner can't tell which is in) it rests, unless a job
     is running, which it can always cancel. -->
<script lang="ts">
  import { ScanEye } from '@lucide/svelte';
  import XMark from './XMark.svelte';

  let {
    busy,
    writing = false,
    progress,
    onpreview,
    oncancel,
    title,
    off = false,
    end = false,
  }: {
    /** The scanner is working: Cancel, with the progress. */
    busy: boolean;
    /** The job is writing its files. */
    writing?: boolean;
    /** 0 to 1. */
    progress: number;
    onpreview: () => void;
    oncancel: () => void;
    /** What Preview previews, for its tooltip. */
    title: string;
    /** Resting: nothing is picked to preview yet. */
    off?: boolean;
    /** At its bar's right end, not its middle. */
    end?: boolean;
  } = $props();
</script>

<div class="room" class:end>
  <button class="preview raised" class:busy onclick={busy ? oncancel : onpreview} disabled={off && !busy}
    title={busy ? 'Stop the scanner' : off ? 'Pick Film holder or Document first' : title}
    aria-label={busy ? 'Cancel' : 'Preview'}
  >
    <span class="fill" style:width="{busy ? Math.round(progress * 100) : 0}%"></span>
    {#if busy}<XMark size={18} strokeWidth={1.75} />{:else}<ScanEye size={18} strokeWidth={1.75} />{/if}
    <span class="label">{busy ? (writing ? 'Stop' : 'Cancel') : 'Preview'}</span>
  </button>
</div>

<style>
  /* The room between the view bar's ends: Preview in its middle. */
  .room {
    flex: 1;
    min-width: 0;
    container-type: inline-size;
    display: flex;
    justify-content: center;
  }
  .room.end {
    justify-content: flex-end;
  }
  .preview {
    position: relative;
    overflow: hidden;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 14px;
    color: var(--fg);
    font-weight: 600;
    font-size: 0.9rem;
  }
  .preview :global(svg) {
    color: var(--accent);
  }
  @media (hover: hover) {
    .preview:not(:disabled):hover {
      background: var(--fill-strong);
    }
  }
  /* Working: as wide as the room allows, so the progress reads. */
  .preview.busy {
    flex: 1;
    max-width: 280px;
  }
  .preview:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    background: color-mix(in srgb, var(--accent) 30%, transparent);
    transition: width 0.3s linear;
    pointer-events: none;
  }
  .preview > :global(svg),
  .label {
    position: relative;
  }
  /* The icon keeps its size in a tight bar. */
  .preview > :global(svg) {
    flex: none;
  }
  /* Too little room for the word (a phone, the glass's view bar): the
     icon alone, while idle. */
  @container (max-width: 112px) {
    .preview:not(.busy) .label {
      display: none;
    }
    .preview {
      padding: 0 10px;
    }
  }
</style>
