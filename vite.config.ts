import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

// Fixed port 1420: Tauri's devUrl expects it (see src-tauri/tauri.conf.json).
export default defineConfig({
  plugins: [svelte()],

  // Don't let Vite obscure Rust errors in the terminal.
  clearScreen: false,

  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    watch: {
      // Rust sources are watched by Cargo/Tauri, not Vite.
      ignored: ["**/src-tauri/**"],
    },
  },
});
