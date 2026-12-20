<script lang="ts">
  import type { KvEntry } from "./types";
  import { newKv } from "./requests";

  let {
    entries = $bindable(),
    onchange,
    keyPlaceholder = "Key",
    valuePlaceholder = "Value",
  }: {
    entries: KvEntry[];
    onchange?: () => void;
    keyPlaceholder?: string;
    valuePlaceholder?: string;
  } = $props();

  function addRow() {
    entries = [...entries, newKv()];
    onchange?.();
  }

  function removeRow(index: number) {
    entries = entries.filter((_, i) => i !== index);
    onchange?.();
  }
</script>

<div class="rows">
  {#each entries as entry, i (i)}
    <div class="row">
      <input
        type="checkbox"
        bind:checked={entry.enabled}
        oninput={() => onchange?.()}
        aria-label="Enabled"
      />
      <input
        type="text"
        bind:value={entry.key}
        placeholder={keyPlaceholder}
        oninput={() => onchange?.()}
        class="key"
      />
      <input
        type="text"
        bind:value={entry.value}
        placeholder={valuePlaceholder}
        oninput={() => onchange?.()}
        class="value"
      />
      <button type="button" class="remove" onclick={() => removeRow(i)} aria-label="Remove row">×</button>
    </div>
  {/each}
  <button type="button" class="add" onclick={addRow}>+ Add row</button>
</div>

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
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
</style>
