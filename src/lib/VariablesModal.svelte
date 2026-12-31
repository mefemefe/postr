<script lang="ts">
  import { untrack } from "svelte";
  import type { Variable } from "./types";
  import { cloneRequest } from "./requests";
  import Modal from "./Modal.svelte";

  let {
    variables,
    onSave,
    onClose,
  }: {
    variables: Variable[];
    onSave: (variables: Variable[]) => void;
    onClose: () => void;
  } = $props();

  // Edit a draft; nothing persists until Save. (untrack: snapshot at open)
  let draft = $state<Variable[]>(untrack(() => cloneRequest(variables)));

  // Row indexes whose secret value is currently revealed. Visual only:
  // the real value always lives in the draft (and, on save, on disk).
  let revealed = $state<ReadonlySet<number>>(new Set());

  function toggleRevealed(index: number) {
    const next = new Set(revealed);
    if (next.has(index)) next.delete(index);
    else next.add(index);
    revealed = next;
  }

  function setSecret(index: number, secret: boolean) {
    draft[index].secret = secret;
    // Unflagging unmasks the value anyway; drop any stale reveal state so
    // re-flagging the row starts masked again.
    if (!secret && revealed.has(index)) toggleRevealed(index);
  }

  function addRow() {
    draft = [...draft, { key: "", value: "", secret: false }];
  }

  function removeRow(index: number) {
    draft = draft.filter((_, i) => i !== index);
    // Keep reveal state attached to its row after the indexes shift.
    revealed = new Set(
      [...revealed].filter((i) => i !== index).map((i) => (i > index ? i - 1 : i)),
    );
  }

  function save() {
    onSave(draft.filter((v) => v.key.trim() !== ""));
  }
</script>

<Modal title="Variables" {onClose}>
  <p class="hint muted">
    One flat list — no environments. Use <code>{"{{key}}"}</code> in the URL,
    headers, body, or auth, e.g. <code>{"{{baseUrl}}"}</code>. Unknown
    placeholders are sent literally.
  </p>

  <div class="rows">
    {#each draft as variable, i (i)}
      <div class="row">
        <input
          type="text"
          bind:value={variable.key}
          placeholder="key"
          class="mono key"
          aria-label="Variable key"
        />
        <input
          type={variable.secret && !revealed.has(i) ? "password" : "text"}
          bind:value={variable.value}
          placeholder="value"
          class="value"
          aria-label="Variable value"
        />
        <input
          type="checkbox"
          checked={variable.secret}
          onchange={(event) => setSecret(i, event.currentTarget.checked)}
          title="Secret — hide the value on screen"
          aria-label="Secret variable"
        />
        {#if variable.secret}
          <button
            type="button"
            class="reveal"
            onclick={() => toggleRevealed(i)}
            aria-label={revealed.has(i) ? "Hide variable value" : "Show variable value"}
            >{revealed.has(i) ? "Hide" : "Show"}</button
          >
        {/if}
        <button
          type="button"
          class="remove"
          onclick={() => removeRow(i)}
          aria-label="Remove variable">×</button
        >
      </div>
    {/each}
    <button type="button" class="add" onclick={addRow}>+ Add variable</button>
  </div>

  <p class="warning">
    Secret variables are hidden on screen (Show reveals them), but still stored
    in plain text in <code>variables.json</code> on this machine — don't commit
    or share files containing tokens.
  </p>

  <div class="actions">
    <button type="button" onclick={onClose}>Cancel</button>
    <button type="button" class="primary" onclick={save}>Save variables</button>
  </div>
</Modal>

<style>
  .hint,
  .warning {
    margin: 0;
    font-size: 0.85rem;
  }

  .warning {
    background: var(--warning-bg);
    border-radius: 6px;
    padding: 0.5rem 0.65rem;
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .row {
    display: flex;
    gap: 0.4rem;
    align-items: center;
  }

  .key {
    flex: 1;
  }

  .value {
    flex: 2;
  }

  .reveal {
    flex-shrink: 0;
    font-size: 0.8rem;
  }

  .remove {
    padding: 0.2rem 0.5rem;
    color: var(--danger);
  }

  .add {
    align-self: flex-start;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
