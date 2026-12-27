<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onClose,
    children,
  }: { title: string; onClose: () => void; children: Snippet } = $props();

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") onClose();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- Backdrop click (outside the dialog) also closes. -->
<div
  class="overlay"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div class="modal" role="dialog" aria-modal="true" aria-label={title}>
    <div class="mhead">
      <h2>{title}</h2>
      <button type="button" onclick={onClose} aria-label="Close">×</button>
    </div>
    {@render children()}
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    display: grid;
    place-items: center;
    z-index: 20;
  }

  .modal {
    background: var(--panel);
    color: var(--text);
    border-radius: 10px;
    padding: 1.1rem 1.25rem 1.25rem;
    width: min(30rem, 92vw);
    max-height: 88vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .mhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .mhead h2 {
    margin: 0;
    font-size: 1.1rem;
  }
</style>
