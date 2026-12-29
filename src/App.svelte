<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "./lib/api";
  import {
    cloneRequest,
    hasRequestContent,
    newBlankRequest,
    suggestRequestName,
  } from "./lib/requests";
  import type {
    ApiRequest,
    HistoryEntry,
    RequestSummary,
    ResponseData,
    Variable,
  } from "./lib/types";
  import CurlImportModal from "./lib/CurlImportModal.svelte";
  import RequestEditor from "./lib/RequestEditor.svelte";
  import VariablesModal from "./lib/VariablesModal.svelte";
  import ResponsePane from "./lib/ResponsePane.svelte";
  import Sidebar from "./lib/Sidebar.svelte";

  const LAST_ACTIVE_KEY = "postr:lastActiveId";
  // Pre-rename key (the app was called "My Postman"); read once as a fallback.
  const LEGACY_LAST_ACTIVE_KEY = "my-postman:lastActiveId";

  let summaries = $state<RequestSummary[]>([]);
  let activeRequest = $state<ApiRequest | null>(null);
  let activeId = $state<string | null>(null);
  let sending = $state(false);
  let response = $state<ResponseData | null>(null);
  let sendError = $state<string | null>(null);
  let saveState = $state("Ready");
  let bootError = $state<string | null>(null);
  let sidebarCollapsed = $state(false);
  let historyEntries = $state<HistoryEntry[]>([]);
  let activeHistoryId = $state<string | null>(null);
  let variables = $state<Variable[]>([]);
  let showVariables = $state(false);
  let showCurlImport = $state(false);

  const mode = $derived(activeId ? "named" : "scratch");
  const editorKey = $derived(activeId ?? `scratch:${activeRequest?.id ?? "none"}`);

  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let activeSendId: string | null = null;
  let sendWasCancelled = false;

  // ----- loading / switching -----

  function setActive(request: ApiRequest, id: string | null) {
    activeRequest = request;
    activeId = id;
    activeHistoryId = null;
    response = null;
    sendError = null;
    saveState = id ? "Saved" : "Scratch (autosaved)";
    try {
      if (id) localStorage.setItem(LAST_ACTIVE_KEY, id);
      else localStorage.removeItem(LAST_ACTIVE_KEY);
    } catch {
      // localStorage unavailable (rare) — just don't restore next launch.
    }
  }

  async function refreshSummaries() {
    summaries = await api.listRequests();
  }

  async function loadNamed(id: string) {
    const request = await api.loadRequest(id);
    setActive(request, id);
  }

  onMount(async () => {
    try {
      await refreshSummaries();
      // Variables/history are best-effort at boot; a failure there must not
      // block loading the requests list.
      variables = await api.loadVariables().catch(() => []);
      historyEntries = await api.loadHistory().catch(() => []);
      let lastId: string | null = null;
      try {
        lastId = localStorage.getItem(LAST_ACTIVE_KEY) ?? localStorage.getItem(LEGACY_LAST_ACTIVE_KEY);
      } catch {
        /* ignore */
      }
      if (lastId && summaries.some((s) => s.id === lastId)) {
        await loadNamed(lastId);
        return;
      }
      if (summaries[0]) {
        await loadNamed(summaries[0].id);
        return;
      }
      const scratch = await api.loadScratch();
      setActive(scratch ?? newBlankRequest(), null);
    } catch (e) {
      bootError = `Could not load your requests: ${String(e)}`;
    }
  });

  async function selectNamed(id: string) {
    if (id === activeId) return;
    await flushAutosave();
    try {
      await loadNamed(id);
    } catch (e) {
      sendError = String(e);
    }
  }

  async function newRequest() {
    if (
      !activeId &&
      activeRequest &&
      hasRequestContent(activeRequest) &&
      !confirm("Discard the current scratch request and start a new one?")
    ) {
      return;
    }
    await flushAutosave();
    const blank = newBlankRequest();
    try {
      await api.saveScratch(blank);
    } catch {
      // Non-fatal: the next autosave will persist it.
    }
    setActive(blank, null);
  }

  async function deleteNamed(id: string) {
    try {
      await api.deleteRequest(id);
      await refreshSummaries();
      if (activeId === id) {
        const scratch = await api.loadScratch().catch(() => null);
        setActive(scratch ?? newBlankRequest(), null);
      }
    } catch (e) {
      sendError = String(e);
    }
  }

  // ----- autosave -----

  function handleEditorChange() {
    saveState = "Saving soon…";
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => void autosaveNow(), 600);
  }

  async function autosaveNow() {
    clearTimeout(saveTimer);
    saveTimer = undefined;
    if (!activeRequest) return;
    const snapshot = cloneRequest(activeRequest);
    try {
      if (activeId) {
        await api.saveRequest(snapshot);
        await refreshSummaries();
        saveState = "Saved";
      } else {
        await api.saveScratch(snapshot);
        saveState = "Scratch (autosaved)";
      }
    } catch (e) {
      saveState = `Save failed: ${String(e)}`;
    }
  }

  async function flushAutosave() {
    if (saveTimer !== undefined) await autosaveNow();
  }

  // ----- save as / send -----

  async function saveAs(name: string) {
    if (!activeRequest || activeId) return;
    const request = cloneRequest(activeRequest);
    request.name = name.trim() || suggestRequestName(request);
    try {
      await api.saveRequest(request);
      await api.clearScratch();
      await refreshSummaries();
      setActive(request, request.id);
    } catch (e) {
      sendError = String(e);
    }
  }

  async function send() {
    if (sending || !activeRequest) return;
    await flushAutosave();
    const sendId = crypto.randomUUID();
    activeSendId = sendId;
    sendWasCancelled = false;
    sending = true;
    sendError = null;
    try {
      response = await api.sendRequest(cloneRequest(activeRequest), sendId);
      // Record history best-effort: a failed history write must never
      // turn a successful send into an error.
      try {
        const entry: HistoryEntry = {
          id: crypto.randomUUID(),
          timestampMs: Date.now(),
          request: cloneRequest(activeRequest),
          response: cloneRequest(response),
        };
        await api.appendHistory(entry);
        historyEntries = await api.loadHistory();
        activeHistoryId = entry.id;
      } catch {
        /* ignore */
      }
    } catch (e) {
      response = null;
      if (!sendWasCancelled) {
        sendError = String(e).replace(/^Error:\s*/, "");
      }
    } finally {
      sending = false;
      if (activeSendId === sendId) activeSendId = null;
      sendWasCancelled = false;
    }
  }

  async function cancelSend() {
    if (!sending || !activeSendId) return;
    const sendId = activeSendId;
    sendWasCancelled = true;
    try {
      await api.cancelSend(sendId);
    } catch {
      if (activeSendId === sendId) sendWasCancelled = false;
    }
  }

  async function selectHistory(entry: HistoryEntry) {
    if (
      !activeId &&
      activeRequest &&
      activeRequest.id !== entry.request.id &&
      hasRequestContent(activeRequest) &&
      !confirm("Discard the current scratch request and load this history entry?")
    ) {
      return;
    }
    await flushAutosave();
    const snapshot = cloneRequest(entry.request);
    try {
      await api.saveScratch(cloneRequest(snapshot));
    } catch {
      // Non-fatal: next autosave persists it.
    }
    setActive(snapshot, null);
    response = cloneRequest(entry.response);
    activeHistoryId = entry.id;
  }

  async function clearHistory() {
    try {
      await api.clearHistory();
      historyEntries = [];
      activeHistoryId = null;
    } catch (e) {
      sendError = String(e);
    }
  }

  async function saveVariables(next: Variable[]) {
    try {
      await api.saveVariables(next);
      variables = next;
      showVariables = false;
    } catch (e) {
      sendError = String(e);
    }
  }

  async function importCurl(parsed: ApiRequest) {
    if (
      !activeId &&
      activeRequest &&
      hasRequestContent(activeRequest) &&
      !confirm("Discard the current scratch request and import this curl command?")
    ) {
      return;
    }
    await flushAutosave();
    const request = cloneRequest(parsed);
    request.id = crypto.randomUUID();
    try {
      await api.saveScratch(cloneRequest(request));
    } catch {
      // Non-fatal: next autosave persists it.
    }
    setActive(request, null);
    showCurlImport = false;
  }

  async function copyCurl() {
    if (!activeRequest) return;
    try {
      const curl = await api.generateCurl(cloneRequest(activeRequest));
      await navigator.clipboard.writeText(curl);
    } catch (e) {
      sendError = String(e).replace(/^Error:\s*/, "");
    }
  }

  // Ctrl/Cmd+Enter sends; Esc cancels an in-flight send;
  // Ctrl/Cmd+Shift+C copies the request as curl.
  $effect(() => {
    function onKeydown(event: KeyboardEvent) {
      // Let CodeMirror consume Esc while its find panel is open; otherwise
      // Esc means "cancel the send" everywhere else.
      const editorSearchOpen =
        event.target instanceof HTMLElement && event.target.closest(".cm-search") !== null;
      if (
        event.key === "Escape" &&
        sending &&
        !showVariables &&
        !showCurlImport &&
        !editorSearchOpen
      ) {
        event.preventDefault();
        void cancelSend();
      } else if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
        event.preventDefault();
        void send();
      } else if (
        (event.ctrlKey || event.metaKey) &&
        event.shiftKey &&
        event.key.toLowerCase() === "c"
      ) {
        event.preventDefault();
        void copyCurl();
      }
    }
    window.addEventListener("keydown", onKeydown);
    return () => window.removeEventListener("keydown", onKeydown);
  });
</script>

<div class="shell">
  {#if sidebarCollapsed}
    <div class="rail">
      <button type="button" onclick={() => (sidebarCollapsed = false)} title="Show sidebar">»</button>
      <button type="button" onclick={() => void newRequest()} title="New request">＋</button>
      <button type="button" onclick={() => (showVariables = true)} title="Variables">{"{}"}</button>
      <button type="button" onclick={() => (showCurlImport = true)} title="Import curl">{">_"}</button>
    </div>
  {:else}
    <Sidebar
      {summaries}
      history={historyEntries}
      {activeId}
      {activeHistoryId}
      activeIsScratch={mode === "scratch"}
      onSelect={(id) => void selectNamed(id)}
      onNew={() => void newRequest()}
      onDelete={(id) => void deleteNamed(id)}
      onSelectHistory={(entry) => void selectHistory(entry)}
      onClearHistory={() => void clearHistory()}
      onOpenVariables={() => (showVariables = true)}
      onImportCurl={() => (showCurlImport = true)}
      onToggleCollapse={() => (sidebarCollapsed = true)}
    />
  {/if}

  <main class="main">
    {#if bootError}
      <div class="boot-error">
        <h1>postr</h1>
        <p>{bootError}</p>
      </div>
    {:else if activeRequest}
      {#key editorKey}
        <RequestEditor
          bind:request={activeRequest}
          {mode}
          {sending}
          {saveState}
          onchange={handleEditorChange}
          onSend={() => void send()}
          onCancel={() => void cancelSend()}
          onSaveAs={(name) => void saveAs(name)}
          onCopyCurl={copyCurl}
        >
          {#snippet responsePane()}
            <ResponsePane {response} error={sendError} loading={sending} />
          {/snippet}
        </RequestEditor>
      {/key}
    {/if}
  </main>
</div>

{#if showVariables}
  <VariablesModal
    {variables}
    onSave={(next) => void saveVariables(next)}
    onClose={() => (showVariables = false)}
  />
{/if}

{#if showCurlImport}
  <CurlImportModal
    onImport={(request) => void importCurl(request)}
    onClose={() => (showCurlImport = false)}
  />
{/if}

<style>
  .shell {
    display: flex;
    flex-direction: row;
    flex-wrap: nowrap;
    height: 100vh;
    overflow: hidden;
  }

  .rail {
    width: 3rem;
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4rem;
    padding: 0.6rem 0.3rem;
    background: var(--panel);
    border-right: 1px solid var(--border);
  }

  .rail button {
    width: 2.2rem;
    padding: 0.35rem 0;
  }

  .main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .boot-error {
    margin: auto;
    text-align: center;
    padding: 2rem;
  }
</style>
