<!-- Save a project over itself (SPEC 6.1): a project is a working file, as a
     glitchRx .glrx is, and the only file ScanRx writes over, so it asks
     first. The page does the saving (`onsave`); this waits on it, as a
     full-size conversion takes a few seconds. -->
<script lang="ts">
  import XMark from './XMark.svelte';

  let { onsave }: { onsave: () => Promise<void> } = $props();

  let dialog: HTMLDialogElement;
  let name = $state('');
  let saving = $state(false);
  let error = $state<string | null>(null);

  export function show(file: string) {
    name = file;
    error = null;
    saving = false;
    dialog.showModal();
  }

  async function save() {
    saving = true;
    error = null;
    try {
      await onsave();
      dialog.close();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      saving = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="save-title" oncancel={(e) => saving && e.preventDefault()}>
  <div class="head">
    <button class="icon-btn flat" onclick={() => dialog.close()} disabled={saving} title="Cancel" aria-label="Cancel"
      ><XMark size={20} strokeWidth={1.75} /></button
    >
    <h2 id="save-title">Save the project</h2>
    <button class="button primary" onclick={save} disabled={saving}>{saving ? 'Saving...' : 'Save'}</button>
  </div>
  <div class="body">
    <p>Save over <b>{name}</b>?</p>
    <p class="dim">
      Its positive and preview are made again with these settings. The negative inside stays as it was scanned,
      turned if you turned it.
    </p>
    {#if error}<p class="err">{error}</p>{/if}
  </div>
</dialog>

<style>
  .head {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-bottom: var(--hairline);
  }
  .head h2 {
    font-size: 1.1rem;
    text-align: center;
  }
  .body {
    padding: var(--pad);
    display: grid;
    gap: 10px;
  }
  p {
    margin: 0;
    font-size: 0.9rem;
  }
  .dim {
    color: var(--fg-dim);
  }
  .err {
    color: var(--label-red);
  }
</style>
