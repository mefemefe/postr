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

  function addRow() {
    draft = [...draft, { key: "", value: "" }];
  }

  function removeRow(index: number) {
    draft = draft.filter((_, i) => i !== index);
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
          type="text"
          bind:value={variable.value}
          placeholder="value"
          class="value"
          aria-label="Variable value"
        />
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
    Stored in plain text in <code>variables.json</code> on this machine —
    don't commit or share files containing tokens.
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
