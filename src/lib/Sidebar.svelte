<script lang="ts">
  import type { RequestSummary } from "./types";

  let {
    summaries,
    activeId,
    activeIsScratch,
    onSelect,
    onNew,
    onDelete,
    onToggleCollapse,
  }: {
    summaries: RequestSummary[];
    activeId: string | null;
    activeIsScratch: boolean;
    onSelect: (id: string) => void;
    onNew: () => void;
    onDelete: (id: string) => void;
    onToggleCollapse: () => void;
  } = $props();

  let query = $state("");
  let confirmDeleteId = $state<string | null>(null);

  const filtered = $derived(
    query.trim() === ""
      ? summaries
      : summaries.filter((s) =>
          `${s.method} ${s.name} ${s.url}`.toLowerCase().includes(query.trim().toLowerCase()),
        ),
  );
</script>

<aside class="sidebar">
  <div class="header">
    <strong>Requests</strong>
    <span class="muted count">{summaries.length}</span>
    <span class="spacer"></span>
    <button type="button" onclick={onNew} title="New request">＋</button>
    <button type="button" onclick={onToggleCollapse} title="Collapse sidebar">«</button>
  </div>

  <input type="search" bind:value={query} placeholder="Find request…" class="search" />

  {#if activeIsScratch}
    <div class="scratch-note">Scratch request — use “Save as…” to keep it in this list.</div>
  {/if}

  <div class="list">
    {#each filtered as summary (summary.id)}
      <div class="item {summary.id === activeId ? 'active' : ''}">
        <button type="button" class="open" onclick={() => onSelect(summary.id)} title={summary.url}>
          <span class="method">{summary.method}</span>
          <span class="texts">
            <span class="name">{summary.name || "Untitled"}</span>
            <span class="url muted">{summary.url || "—"}</span>
          </span>
        </button>
        {#if confirmDeleteId === summary.id}
          <span class="confirm">
            <button
              type="button"
              class="danger"
              onclick={() => {
                confirmDeleteId = null;
                onDelete(summary.id);
              }}>Delete</button
            >
            <button type="button" onclick={() => (confirmDeleteId = null)}>Cancel</button>
          </span>
        {:else}
          <button
            type="button"
            class="trash"
            title="Delete request"
            aria-label={`Delete ${summary.name || "Untitled"}`}
            onclick={() => (confirmDeleteId = summary.id)}>×</button
          >
        {/if}
      </div>
    {/each}

    {#if filtered.length === 0}
      <p class="empty muted">
        {summaries.length === 0
          ? "No saved requests yet. Send something, then use “Save as…”."
          : "No requests match your search."}
      </p>
    {/if}
  </div>
</aside>

<style>
  .sidebar {
    width: 16.5rem;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.75rem;
    background: var(--panel);
    border-right: 1px solid var(--border);
    min-height: 0;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .count {
    font-size: 0.85rem;
  }

  .spacer {
    flex: 1;
  }

  .search {
    width: 100%;
  }

  .scratch-note {
    font-size: 0.8rem;
    background: var(--warning-bg);
    border-radius: 6px;
    padding: 0.45rem 0.6rem;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    overflow-y: auto;
    min-height: 0;
  }

  .item {
    display: flex;
    align-items: stretch;
    gap: 0.25rem;
    border-radius: 6px;
  }

  .item:hover {
    background: var(--hover);
  }

  .item.active {
    background: var(--hover);
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .open {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    text-align: left;
    background: none;
    border: none;
    padding: 0.45rem 0.5rem;
    min-width: 0;
  }

  .open:hover {
    background: none;
  }

  .method {
    font-size: 0.7rem;
    font-weight: 700;
    font-family: ui-monospace, monospace;
    min-width: 3.4rem;
  }

  .texts {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .url {
    font-size: 0.78rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .trash,
  .confirm button {
    padding: 0.2rem 0.45rem;
  }

  .trash {
    color: var(--danger);
    background: none;
    border: none;
    align-self: center;
  }

  .confirm {
    display: flex;
    gap: 0.3rem;
    align-items: center;
  }

  .confirm .danger {
    color: var(--danger);
    border-color: var(--danger);
  }

  .empty {
    font-size: 0.85rem;
    padding: 0.5rem;
  }
</style>
