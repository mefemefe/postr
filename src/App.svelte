<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";

  // Phase 1 spike: prove the frontend can call Rust over Tauri IPC.
  // Replaced by the real request editor in phase 2.
  let backendStatus = $state("calling Rust backend…");

  onMount(async () => {
    try {
      backendStatus = await invoke<string>("ping");
    } catch {
      backendStatus = "not running inside Tauri (browser-only preview?)";
    }
  });
</script>

<main>
  <h1>My Postman</h1>
  <p class="tagline">A simple, comfortable HTTP client — codename <code>my_postman</code>.</p>
  <p class="status">Backend: <span>{backendStatus}</span></p>
  <p class="phase">Phase 1 skeleton. The request editor arrives in phase 2.</p>
</main>

<style>
  :root {
    color-scheme: light dark;
    font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
  }

  main {
    min-height: 100vh;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 0.5rem;
    text-align: center;
    padding: 2rem;
  }

  h1 {
    font-size: 2.5rem;
    margin: 0;
  }

  .tagline,
  .phase {
    opacity: 0.75;
    margin: 0;
  }

  .status {
    margin: 1rem 0 0;
  }

  .status span {
    font-family: ui-monospace, monospace;
  }
</style>
