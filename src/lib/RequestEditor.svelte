<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import type { ApiRequest, KvEntry } from "./types";
  import { METHODS, suggestRequestName } from "./requests";
  import AuthEditor from "./AuthEditor.svelte";
  import BodyEditor from "./BodyEditor.svelte";
  import KvEditor from "./KvEditor.svelte";

  let {
    request = $bindable(),
    mode,
    sending,
    saveState,
    onchange,
    onSend,
    onCancel,
    onSaveAs,
    onCopyCurl,
    responsePane,
  }: {
    request: ApiRequest;
    mode: "named" | "scratch";
    sending: boolean;
    saveState: string;
    onchange: () => void;
    onSend: () => void;
    onCancel: () => void;
    onSaveAs: (name: string) => void;
    onCopyCurl: () => Promise<void>;
    responsePane: Snippet;
  } = $props();

  type Tab = "params" | "headers" | "body" | "auth";
  let tab = $state<Tab>("params");

  // Focus the URL field on mount (this component remounts per active request).
  let urlInput = $state<HTMLInputElement | null>(null);
  onMount(() => urlInput?.focus());

  // --- Save-as modal (scratch requests only) ---
  let showSaveAs = $state(false);
  let draftName = $state("");
  let modalInput = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (showSaveAs) modalInput?.focus();
  });

  function openSaveAs() {
    draftName = request.name.trim() || suggestRequestName(request);
    showSaveAs = true;
  }

  function submitSaveAs() {
    showSaveAs = false;
    onSaveAs(draftName);
  }

  function enabledCount(entries: KvEntry[]): number {
    return entries.filter((e) => e.enabled && e.key.trim() !== "").length;
  }

  // --- Resizable config/response split ---
  let splitPercent = $state(55);
  let splitEl = $state<HTMLDivElement | null>(null);

  function startDrag(event: PointerEvent) {
    event.preventDefault();
    const container = splitEl;
    if (!container) return;
    const startX = event.clientX;
    const startPercent = splitPercent;
    const width = container.getBoundingClientRect().width;

    function onMove(move: PointerEvent) {
      const delta = ((move.clientX - startX) / width) * 100;
      splitPercent = Math.min(75, Math.max(25, startPercent + delta));
    }
    function onUp() {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  let copiedCurl = $state(false);

  async function copyCurl() {
    await onCopyCurl();
    copiedCurl = true;
    setTimeout(() => (copiedCurl = false), 1500);
  }

  function onUrlKeydown(event: KeyboardEvent) {
    if (event.key === "Enter") {
      event.preventDefault();
      onSend();
    }
  }
</script>

<div class="editor">
  <div class="toolbar">
    <div class="url-row">
      <select bind:value={request.method} oninput={onchange} aria-label="Method" class="method-select">
        {#each METHODS as method (method)}
          <option value={method}>{method}</option>
        {/each}
      </select>
      <input
        type="url"
        bind:value={request.url}
        oninput={onchange}
        onkeydown={onUrlKeydown}
        placeholder="https://api.example.com/…"
        class="url-input mono"
        aria-label="URL"
        bind:this={urlInput}
      />
      <button
        type="button"
        class="primary send"
        title={sending ? "Cancel this send (Esc)" : undefined}
        onclick={sending ? onCancel : onSend}
      >
        {sending ? "Cancel" : "Send ▸"}
      </button>
      <button type="button" disabled={sending} onclick={() => void copyCurl()}>
        {copiedCurl ? "Copied ✓" : "Copy curl"}
      </button>
    </div>
  </div>

  <div class="tabs" role="tablist" aria-label="Request configuration">
    <button type="button" class={tab === "params" ? "active" : ""} onclick={() => (tab = "params")}>
      Params{#if enabledCount(request.params) > 0} ({enabledCount(request.params)}){/if}
    </button>
    <button type="button" class={tab === "headers" ? "active" : ""} onclick={() => (tab = "headers")}>
      Headers{#if enabledCount(request.headers) > 0} ({enabledCount(request.headers)}){/if}
    </button>
    <button
      type="button"
      class={tab === "body" ? "active" : ""}
      onclick={() => (tab = "body")}
    >
      Body{#if request.body.kind !== "none"} · {request.body.kind}{/if}
    </button>
    <button type="button" class={tab === "auth" ? "active" : ""} onclick={() => (tab = "auth")}>
      Auth{#if request.auth.kind !== "none"} · {request.auth.kind}{/if}
    </button>
    <span class="spacer"></span>
    <input
      type="text"
      bind:value={request.name}
      oninput={onchange}
      placeholder={mode === "scratch" ? "Name (used when you Save as…)" : "Request name"}
      class="name-input"
      aria-label="Request name"
    />
    <span class="muted save-state">{saveState}</span>
    {#if mode === "scratch"}
      <button type="button" onclick={openSaveAs}>Save as…</button>
    {/if}
  </div>

  <div
    class="split"
    bind:this={splitEl}
    style="grid-template-columns: {splitPercent}% 8px 1fr;"
  >
    <section class="config">
      {#if tab === "params"}
        <KvEditor bind:entries={request.params} {onchange} />
      {:else if tab === "headers"}
        <KvEditor bind:entries={request.headers} {onchange} keyPlaceholder="Header" valuePlaceholder="Value" />
      {:else if tab === "body"}
        <BodyEditor bind:body={request.body} {onchange} />
      {:else}
        <AuthEditor bind:auth={request.auth} {onchange} />
      {/if}
    </section>

    <div
      class="divider"
      role="separator"
      aria-label="Resize response pane"
      onpointerdown={startDrag}
    ></div>

    <section class="response-side">
      {@render responsePane()}
    </section>
  </div>

  {#if showSaveAs}
    <div class="overlay">
      <form class="modal" onsubmit={(e) => { e.preventDefault(); submitSaveAs(); }}>
        <h2>Save request</h2>
        <label>
          Name
          <input type="text" bind:value={draftName} bind:this={modalInput} />
        </label>
        <p class="muted hint">
          Saved as a JSON file on this machine and added to the sidebar list.
        </p>
        <div class="modal-actions">
          <button type="button" onclick={() => (showSaveAs = false)}>Cancel</button>
          <button type="submit" class="primary">Save request</button>
        </div>
      </form>
    </div>
  {/if}
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem 0.75rem 0.5rem;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }

  .url-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .name-input {
    width: 13rem;
    font-weight: 600;
  }

  .save-state {
    font-size: 0.8rem;
  }

  .spacer {
    flex: 1;
  }

  .method-select {
    font-weight: 700;
    width: 7.5rem;
    flex: none;
  }

  .url-input {
    flex: 1;
  }

  .send {
    flex: none;
    padding: 0.4rem 1.1rem;
  }

  .tabs {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.5rem 0.75rem 0.45rem;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    border: none;
    border-radius: 6px 6px 0 0;
    background: none;
    color: var(--muted);
  }

  .tabs button.active {
    color: var(--text);
    font-weight: 600;
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .split {
    display: grid;
    flex: 1;
    min-height: 0;
  }

  .config {
    padding: 0.75rem;
    overflow-y: auto;
    min-width: 0;
    min-height: 0;
  }

  .divider {
    cursor: col-resize;
    border-left: 1px solid var(--border);
  }

  .divider:hover {
    background: var(--hover);
  }

  .response-side {
    min-width: 0;
    min-height: 0;
    background: var(--panel);
    border-left: 1px solid var(--border);
  }

  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    display: grid;
    place-items: center;
    z-index: 10;
  }

  .modal {
    background: var(--panel);
    border-radius: 10px;
    padding: 1.25rem;
    width: min(24rem, 90vw);
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .modal h2 {
    margin: 0;
    font-size: 1.1rem;
  }

  .modal label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.85rem;
    color: var(--muted);
  }

  .hint {
    margin: 0;
    font-size: 0.82rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
