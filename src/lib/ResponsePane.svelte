<script lang="ts">
  import type { ResponseData } from "./types";

  let {
    response,
    error,
    loading,
  }: { response: ResponseData | null; error: string | null; loading: boolean } = $props();

  let view = $state<"pretty" | "raw">("pretty");
  let copied = $state(false);

  // Each new response starts in pretty mode.
  $effect(() => {
    response;
    view = "pretty";
    copied = false;
  });

  const prettyText = $derived.by(() => {
    if (!response?.bodyText) return null;
    try {
      return JSON.stringify(JSON.parse(response.bodyText), null, 2);
    } catch {
      return null;
    }
  });

  const displayedText = $derived(
    view === "pretty" && prettyText !== null ? prettyText : (response?.bodyText ?? ""),
  );

  const statusClass = $derived.by(() => {
    if (!response) return "";
    if (response.status >= 500) return "s5xx";
    if (response.status >= 400) return "s4xx";
    if (response.status >= 300) return "s3xx";
    return "s2xx";
  });

  function formatBytes(size: number): string {
    if (size < 1024) return `${size} B`;
    if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KiB`;
    return `${(size / (1024 * 1024)).toFixed(1)} MiB`;
  }

  async function copyBody() {
    if (!response?.bodyText) return;
    await navigator.clipboard.writeText(response.bodyText);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  // Binary bodies aren't previewed; offer them as a file download instead.
  function saveBinary() {
    if (!response?.bodyBase64) return;
    const binary = atob(response.bodyBase64);
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
    const blob = new Blob([bytes], {
      type: response.contentType ?? "application/octet-stream",
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = "download";
    link.click();
    URL.revokeObjectURL(url);
  }
</script>

<div class="response">
  {#if loading}
    <p class="empty muted">Sending…</p>
  {:else if error}
    <div class="error-box">
      <p class="error-title">Request failed</p>
      <p class="mono">{error}</p>
      <p class="muted">Check the URL, your network connection, and TLS.</p>
    </div>
  {:else if !response}
    <p class="empty muted">Send a request to see the response here.</p>
  {:else}
    <div class="meta">
      <span class="status {statusClass}">{response.status}</span>
      <span>{response.durationMs} ms</span>
      <span>{formatBytes(response.sizeBytes)}</span>
      {#if response.contentType}<span class="muted type">{response.contentType}</span>{/if}
      <span class="spacer"></span>
      {#if response.bodyText && prettyText !== null}
        <span class="view-toggle">
          <button type="button" class={view === "pretty" ? "active" : ""} onclick={() => (view = "pretty")}>Pretty</button>
          <button type="button" class={view === "raw" ? "active" : ""} onclick={() => (view = "raw")}>Raw</button>
        </span>
      {/if}
      {#if response.bodyText}
        <button type="button" onclick={() => void copyBody()}>{copied ? "Copied ✓" : "Copy body"}</button>
      {/if}
    </div>

    {#if response.tooLarge}
      <p class="empty">Response is larger than 50 MB, so it isn't previewed. ({formatBytes(response.sizeBytes)} received.)</p>
    {:else if response.bodyBase64}
      <div class="binary">
        <p>Binary response{response.contentType ? ` (${response.contentType})` : ""} — not previewed.</p>
        <button type="button" class="primary" onclick={saveBinary}>Save file</button>
      </div>
    {:else if response.bodyText}
      <pre class="mono body">{displayedText}</pre>
    {:else}
      <p class="empty muted">(empty body)</p>
    {/if}

    {#if response.headers.length > 0}
      <details class="headers">
        <summary>Response headers ({response.headers.length})</summary>
        <table>
          <tbody>
            <!-- Index key: header names repeat legitimately (e.g. set-cookie),
                 and duplicate keys in a keyed each block abort Svelte's render. -->
            {#each response.headers as header, i (i)}
              <tr>
                <td class="mono hkey">{header.key}</td>
                <td class="mono">{header.value}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </details>
    {/if}
  {/if}
</div>

<style>
  .response {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    padding: 0.75rem;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    flex-wrap: wrap;
    flex: none;
  }

  .status {
    font-weight: 800;
    font-size: 1.05rem;
    padding: 0.1rem 0.5rem;
    border-radius: 6px;
    background: var(--hover);
  }

  .status.s2xx { color: #16a34a; }
  .status.s3xx { color: #2563eb; }
  .status.s4xx { color: #d97706; }
  .status.s5xx { color: var(--danger); }

  .type {
    font-size: 0.8rem;
    max-width: 16rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .spacer {
    flex: 1;
  }

  .view-toggle {
    display: inline-flex;
    gap: 0.25rem;
  }

  .view-toggle button.active {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .body {
    margin: 0;
    font-size: 0.85rem;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .empty {
    color: var(--muted);
  }

  .error-box {
    background: var(--error-bg);
    border-radius: 8px;
    padding: 0.75rem 1rem;
  }

  .error-title {
    font-weight: 700;
    margin: 0 0 0.3rem;
  }

  .binary {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    align-items: flex-start;
  }

  .headers {
    flex: none;
    font-size: 0.85rem;
  }

  .headers summary {
    cursor: pointer;
    color: var(--muted);
  }

  .headers table {
    border-collapse: collapse;
    margin-top: 0.4rem;
  }

  .headers td {
    padding: 0.15rem 0.8rem 0.15rem 0;
    vertical-align: top;
  }

  .hkey {
    color: var(--muted);
    white-space: nowrap;
  }
</style>
