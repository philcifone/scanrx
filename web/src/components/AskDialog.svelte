<!-- A question before something that loses work: the Save dialog's shape
     (an X, the question, one button), answered with a promise.
     `await ask.show(...)` is true when the button was pressed. -->
<script lang="ts">
  import XMark from './XMark.svelte';

  let dialog: HTMLDialogElement;
  let title = $state('');
  let text = $state('');
  let yes = $state('');
  let answer: ((ok: boolean) => void) | null = null;

  export function show(t: string, words: string, button: string): Promise<boolean> {
    title = t;
    text = words;
    yes = button;
    dialog.showModal();
    return new Promise((resolve) => (answer = resolve));
  }

  /** Close with an answer; Escape and the X answer no. */
  function done(ok: boolean) {
    answer?.(ok);
    answer = null;
    if (dialog.open) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="ask-title" onclose={() => done(false)}>
  <div class="head">
    <button class="icon-btn flat" onclick={() => done(false)} title="Cancel" aria-label="Cancel"><XMark size={20} strokeWidth={1.75} /></button>
    <h2 id="ask-title">{title}</h2>
    <button class="button primary" onclick={() => done(true)}>{yes}</button>
  </div>
  <div class="body">
    <p>{text}</p>
  </div>
</dialog>

<style>
  /* The Save dialog's (SaveDialog.svelte). */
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
  }
  p {
    margin: 0;
    font-size: 0.9rem;
  }
</style>
