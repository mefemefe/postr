# My Postman (codename: `my_postman`)

A simple, comfortable HTTP client — a deliberately minimal, local-only
alternative to Postman for solo developers testing APIs. Send a request,
read the response, get back to work. No accounts, no sync, no telemetry,
no workspaces.

> **Status: Phase 1 — skeleton.** Tauri (Rust) + Svelte/TypeScript app that
> builds a window and proves frontend↔Rust IPC (`ping` command). The
> request editor arrives in phase 2. A real product name will be chosen
> before the first public release.

## Stack

- **Desktop shell:** [Tauri 2](https://tauri.app) (Rust backend, system webview)
- **Frontend:** Svelte 5 + TypeScript + Vite (plain SPA, no SvelteKit)
- **HTTP (phase 2+):** Rust `reqwest` behind a Tauri command — no CORS, one
  behaviour on Linux/macOS/Windows

## Run it

Prerequisites: [Rust](https://rustup.rs), Node 22+, and the
[Tauri Linux prerequisites](https://tauri.app/start/prerequisites/#linux) on
Ubuntu/Debian:

```sh
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

```sh
npm install
npm run tauri dev    # dev window with hot reload
npm run tauri build  # release bundles into src-tauri/target/release/bundle/
```

## How v1 will work (planned)

- HTTP only: common methods, query params, headers, JSON/raw/form/multipart
  bodies, Bearer/Basic auth. No GraphQL, WebSockets, scripting, or proxies.
- Flat list of named requests + auto-history (last 200), stored as plain
  JSON files (one per request) in the OS app-data directory — back them up,
  diff them in git, share a single file.
- Flat `{{variables}}`, curl import/export, single-pane autosave editing.
- ⚠️ Requests, variables, and history (including tokens) live in plaintext
  JSON files on your own machine. Don't commit or share them unredacted.

## CI

`.github/workflows/build.yml` builds release bundles on Ubuntu, macOS, and
Windows for every push/PR, so “it only builds on my machine” is caught early.
