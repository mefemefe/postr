<script lang="ts">
  import type { HistoryEntry, RequestSummary } from "./types";
  import { statusTone } from "./requests";

  let {
    summaries,
    history,
    activeId,
    activeHistoryId,
    activeIsScratch,
    onSelect,
    onNew,
    onDelete,
    onSelectHistory,
    onClearHistory,
    onOpenVariables,
    onImportCurl,
    onToggleCollapse,
  }: {
    summaries: RequestSummary[];
    history: HistoryEntry[];
    activeId: string | null;
    activeHistoryId: string | null;
    activeIsScratch: boolean;
    onSelect: (id: string) => void;
    onNew: () => void;
    onDelete: (id: string) => void;
    onSelectHistory: (entry: HistoryEntry) => void;
    onClearHistory: () => void;
    onOpenVariables: () => void;
    onImportCurl: () => void;
    onToggleCollapse: () => void;
  } = $props();

  let view = $state<"requests" | "history">("requests");
  let query = $state("");
  let confirmDeleteId = $state<string | null>(null);
  let confirmClear = $state(false);

  const needle = $derived(query.trim().toLowerCase());

  const filteredRequests = $derived(
    needle === ""
      ? summaries
      : summaries.filter((s) =>
          `${s.method} ${s.name} ${s.url}`.toLowerCase().includes(needle),
        ),
  );

  const filteredHistory = $derived(
    needle === ""
      ? history
      : history.filter((h) =>
          `${h.request.method} ${h.request.url} ${h.response.status}`
            .toLowerCase()
            .includes(needle),
        ),
  );

  function formatTime(timestampMs: number): string {
    const date = new Date(timestampMs);
    const time = date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return `${date.toLocaleDateString()} ${time}`;
  }
</script>

<aside class="sidebar">
  <div class="header">
    <div class="segmented" role="tablist" aria-label="Sidebar view">
      <button
        type="button"
        class={view === "requests" ? "active" : ""}
        onclick={() => (view = "requests")}
      >
        Requests <span class="count">{summaries.length}</span>
      </button>
      <button
        type="button"
        class={view === "history" ? "active" : ""}
        onclick={() => (view = "history")}
      >
        History <span class="count">{history.length}</span>
      </button>
    </div>
    <button type="button" onclick={onNew} title="New request">＋</button>
    <button type="button" onclick={onToggleCollapse} title="Collapse sidebar">«</button>
  </div>

  <input
    type="search"
    bind:value={query}
    placeholder={view === "requests" ? "Find request…" : "Search history…"}
    class="search"
  />

  {#if view === "requests" && activeIsScratch}
    <div class="scratch-note">Scratch request — use “Save as…” to keep it in this list.</div>
  {/if}

  <div class="list">
    {#if view === "requests"}
    {#each filteredRequests as summary (summary.id)}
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

    {#if filteredRequests.length === 0}
      <p class="empty muted">
        {summaries.length === 0
          ? "No saved requests yet. Send something, then use “Save as…”."
          : "No requests match your search."}
      </p>
    {/if}
    {:else}
    {#each filteredHistory as entry (entry.id)}
      <div class="item {entry.id === activeHistoryId ? 'active' : ''}">
        <button
          type="button"
          class="open"
          onclick={() => onSelectHistory(entry)}
          title={entry.request.url}
        >
          <span class="method">{entry.request.method}</span>
          <span class="texts">
            <span class="name">{entry.request.url || "—"}</span>
            <span class="url muted">{formatTime(entry.timestampMs)}</span>
          </span>
          <span class="statuschip {statusTone(entry.response.status)}">
            {entry.response.status}
          </span>
        </button>
      </div>
    {/each}

    {#if filteredHistory.length === 0}
      <p class="empty muted">
        {history.length === 0
          ? "Nothing sent yet. Your last 200 sends will appear here."
          : "No history entries match your search."}
      </p>
    {/if}

    {#if history.length > 0}
      {#if confirmClear}
        <div class="confirm-row">
          <span>Clear all history?</span>
          <button
            type="button"
            class="danger-btn"
            onclick={() => {
              confirmClear = false;
              onClearHistory();
            }}>Clear</button
          >
          <button type="button" onclick={() => (confirmClear = false)}>Cancel</button>
        </div>
      {:else}
        <button type="button" class="clear-btn" onclick={() => (confirmClear = true)}>
          Clear history
        </button>
      {/if}
    {/if}
    {/if}
  </div>

  <div class="footer">
    <button type="button" onclick={onOpenVariables}>Variables…</button>
    <button type="button" onclick={onImportCurl}>Import curl…</button>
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

  .segmented {
    display: flex;
    flex: 1;
    border: 1px solid var(--border);
    border-radius: 6px;
    overflow: hidden;
  }

  .segmented button {
    flex: 1;
    border: none;
    border-radius: 0;
    background: none;
    color: var(--muted);
    padding: 0.35rem 0.4rem;
    font-size: 0.82rem;
    white-space: nowrap;
  }

  .segmented button.active {
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }

  .footer {
    display: flex;
    gap: 0.4rem;
    border-top: 1px solid var(--border);
    padding-top: 0.6rem;
    margin-top: auto;
  }

  .footer button {
    flex: 1;
  }

  .statuschip {
    font-size: 0.75rem;
    font-weight: 700;
    font-family: ui-monospace, monospace;
    margin-left: auto;
    flex: none;
  }

  .statuschip.s2xx { color: #16a34a; }
  .statuschip.s3xx { color: #2563eb; }
  .statuschip.s4xx { color: #d97706; }
  .statuschip.s5xx { color: var(--danger); }

  .clear-btn {
    align-self: flex-start;
    color: var(--danger);
    font-size: 0.82rem;
  }

  .confirm-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.82rem;
    padding: 0.3rem 0.2rem;
  }

  .danger-btn {
    color: var(--danger);
    border-color: var(--danger);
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
    flex: 1;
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
