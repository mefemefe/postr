<script lang="ts">
  import type { BodyKind, MultipartField, RequestBody } from "./types";
  import { newKv, newMultipartField } from "./requests";
  import KvEditor from "./KvEditor.svelte";

  let {
    body = $bindable(),
    onchange,
  }: { body: RequestBody; onchange?: () => void } = $props();

  const KINDS: { value: BodyKind; label: string }[] = [
    { value: "none", label: "None" },
    { value: "json", label: "JSON" },
    { value: "raw", label: "Raw" },
    { value: "form", label: "Form" },
    { value: "multipart", label: "Multipart" },
  ];

  let formatError = $state("");

  function setKind(kind: BodyKind) {
    body.kind = kind;
    formatError = "";
    onchange?.();
  }

  function formatJson() {
    try {
      body.content = JSON.stringify(JSON.parse(body.content), null, 2);
      formatError = "";
      onchange?.();
    } catch {
      formatError = "Body is not valid JSON — left unchanged.";
    }
  }

  function addMultipartField(isFile: boolean) {
    body.multipartFields = [...body.multipartFields, newMultipartField(isFile)];
    onchange?.();
  }

  function removeMultipartField(index: number) {
    body.multipartFields = body.multipartFields.filter((_, i) => i !== index);
    onchange?.();
  }

  function setFieldKind(field: MultipartField, value: string) {
    field.isFile = value === "file";
    onchange?.();
  }

  // Webviews don't expose a real filesystem path for picked files, so the
  // bytes travel to Rust base64-encoded inside the request model.
  async function onFileChosen(field: MultipartField, event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = "";
    for (let i = 0; i < bytes.length; i += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    }
    field.contentBase64 = btoa(binary);
    field.fileName = file.name;
    onchange?.();
  }

  function savedFileSize(field: MultipartField): string {
    if (!field.contentBase64) return "";
    const bytes = Math.round((field.contentBase64.length * 3) / 4);
    return bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(1)} KiB`;
  }
</script>

<div class="body-editor">
  <div class="kinds" role="group" aria-label="Body type">
    {#each KINDS as kind (kind.value)}
      <button
        type="button"
        class={body.kind === kind.value ? "active" : ""}
        onclick={() => setKind(kind.value)}
      >
        {kind.label}
      </button>
    {/each}
  </div>

  {#if body.kind === "json" || body.kind === "raw"}
    <textarea
      bind:value={body.content}
      oninput={() => onchange?.()}
      spellcheck="false"
      class="mono content"
      placeholder={body.kind === "json" ? '{\n  "key": "value"\n}' : "Raw body…"}
    ></textarea>
    {#if body.kind === "json"}
      <div class="row">
        <button type="button" onclick={formatJson}>Format JSON</button>
        {#if formatError}<span class="format-error">{formatError}</span>{/if}
      </div>
    {/if}
  {:else if body.kind === "form"}
    <KvEditor bind:entries={body.fields} {onchange} />
  {:else if body.kind === "multipart"}
    {#each body.multipartFields as field, i (i)}
      <div class="row">
        <input
          type="checkbox"
          bind:checked={field.enabled}
          oninput={() => onchange?.()}
          aria-label="Enabled"
        />
        <input
          type="text"
          bind:value={field.key}
          placeholder="Field name"
          oninput={() => onchange?.()}
          class="key"
        />
        <select
          value={field.isFile ? "file" : "text"}
          onchange={(e) => setFieldKind(field, (e.currentTarget as HTMLSelectElement).value)}
          aria-label="Field type"
        >
          <option value="text">Text</option>
          <option value="file">File</option>
        </select>
        {#if field.isFile}
          <input type="file" onchange={(e) => void onFileChosen(field, e)} class="file-input" />
          {#if field.fileName}
            <span class="muted file-note">{field.fileName} ({savedFileSize(field)})</span>
          {/if}
        {:else}
          <input
            type="text"
            bind:value={field.value}
            placeholder="Value"
            oninput={() => onchange?.()}
            class="value"
          />
        {/if}
        <button
          type="button"
          class="remove"
          onclick={() => removeMultipartField(i)}
          aria-label="Remove field">×</button
        >
      </div>
    {/each}
    <div class="row">
      <button type="button" onclick={() => addMultipartField(false)}>+ Text field</button>
      <button type="button" onclick={() => addMultipartField(true)}>+ File field</button>
    </div>
  {/if}
</div>

<style>
  .body-editor {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    height: 100%;
  }

  .kinds {
    display: flex;
    gap: 0.3rem;
    flex-wrap: wrap;
  }

  .kinds button.active {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .content {
    flex: 1;
    min-height: 8rem;
    resize: vertical;
    line-height: 1.45;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex-wrap: wrap;
  }

  .format-error {
    color: var(--danger);
    font-size: 0.85rem;
  }

  .key {
    flex: 1;
    min-width: 7rem;
  }

  .value {
    flex: 2;
    min-width: 7rem;
  }

  .file-input {
    max-width: 13rem;
  }

  .file-note {
    font-size: 0.85rem;
  }

  .remove {
    padding: 0.2rem 0.5rem;
    color: var(--danger);
  }
</style>
