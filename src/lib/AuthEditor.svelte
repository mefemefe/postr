<script lang="ts">
  import type { RequestAuth } from "./types";

  let {
    auth = $bindable(),
    onchange,
  }: { auth: RequestAuth; onchange?: () => void } = $props();

  // Bearer token and password start masked; Show/Hide reveals either.
  // Visual only — the values are still stored in the request JSON.
  let showToken = $state(false);
  let showPassword = $state(false);

  // Switching auth type away and back shouldn't leave a secret revealed.
  $effect(() => {
    if (auth.kind !== "bearer") showToken = false;
    if (auth.kind !== "basic") showPassword = false;
  });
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
    <div class="field">
      <label for="auth-token">Token</label>
      <div class="row">
        <input
          id="auth-token"
          type={showToken ? "text" : "password"}
          bind:value={auth.token}
          placeholder="Bearer token"
          oninput={() => onchange?.()}
        />
        <button
          type="button"
          class="reveal"
          onclick={() => (showToken = !showToken)}
          aria-label={showToken ? "Hide bearer token" : "Show bearer token"}
          >{showToken ? "Hide" : "Show"}</button
        >
      </div>
    </div>
  {:else if auth.kind === "basic"}
    <label>
      Username
      <input
        type="text"
        bind:value={auth.username}
        oninput={() => onchange?.()}
      />
    </label>
    <div class="field">
      <label for="auth-password">Password</label>
      <div class="row">
        <input
          id="auth-password"
          type={showPassword ? "text" : "password"}
          bind:value={auth.password}
          oninput={() => onchange?.()}
        />
        <button
          type="button"
          class="reveal"
          onclick={() => (showPassword = !showPassword)}
          aria-label={showPassword ? "Hide password" : "Show password"}
          >{showPassword ? "Hide" : "Show"}</button
        >
      </div>
    </div>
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

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.85rem;
    color: var(--muted);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .row input {
    flex: 1;
    min-width: 0;
  }

  .reveal {
    flex-shrink: 0;
    font-size: 0.8rem;
  }
</style>
