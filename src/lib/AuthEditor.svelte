<script lang="ts">
  import type { RequestAuth } from "./types";

  let {
    auth = $bindable(),
    onchange,
  }: { auth: RequestAuth; onchange?: () => void } = $props();
</script>

<div class="auth">
  <label>
    Type
    <select bind:value={auth.kind} oninput={() => onchange?.()}>
      <option value="none">No auth</option>
      <option value="bearer">Bearer token</option>
      <option value="basic">Basic auth</option>
    </select>
  </label>

  {#if auth.kind === "bearer"}
    <label>
      Token
      <input
        type="text"
        bind:value={auth.token}
        placeholder="Bearer token"
        oninput={() => onchange?.()}
      />
    </label>
  {:else if auth.kind === "basic"}
    <label>
      Username
      <input
        type="text"
        bind:value={auth.username}
        oninput={() => onchange?.()}
      />
    </label>
    <label>
      Password
      <input
        type="password"
        bind:value={auth.password}
        oninput={() => onchange?.()}
      />
    </label>
  {/if}
</div>

<style>
  .auth {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    max-width: 26rem;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.85rem;
    color: var(--muted);
  }
</style>
