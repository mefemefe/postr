<script lang="ts">
  import { api } from "./api";
  import type { ApiRequest } from "./types";
  import Modal from "./Modal.svelte";

  let {
    onImport,
    onClose,
  }: { onImport: (request: ApiRequest) => void; onClose: () => void } = $props();

  let command = $state("");
  let error = $state("");
  let importing = $state(false);

  async function submit() {
    error = "";
    importing = true;
    try {
      onImport(await api.parseCurl(command));
    } catch (e) {
      error = String(e).replace(/^Error:\s*/, "");
    } finally {
      importing = false;
    }
  }
</script>

<Modal title="Import curl" {onClose}>
  <p class="hint muted">
    Paste a curl command — e.g. from browser DevTools (“Copy as cURL”). It
    opens as a scratch request you can tweak, send, and Save as….
  </p>

  <textarea
    bind:value={command}
    rows="7"
    spellcheck="false"
    class="mono command"
    placeholder={"curl 'https://api.example.com/users' -H 'Authorization: Bearer …'"}
  ></textarea>

  {#if error}
    <p class="error-box mono">{error}</p>
  {/if}

  <div class="actions">
    <button type="button" onclick={onClose}>Cancel</button>
    <button
      type="button"
      class="primary"
      disabled={importing || command.trim() === ""}
      onclick={() => void submit()}
    >
      {importing ? "Importing…" : "Import request"}
    </button>
  </div>
</Modal>

<style>
  .hint {
    margin: 0;
    font-size: 0.85rem;
  }

  .command {
    width: 100%;
    resize: vertical;
    font-size: 0.82rem;
    line-height: 1.45;
  }

  .error-box {
    margin: 0;
    background: var(--error-bg);
    border-radius: 6px;
    padding: 0.55rem 0.7rem;
    font-size: 0.82rem;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
