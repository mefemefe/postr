# postr

A simple, comfortable HTTP client — a deliberately minimal, local-only
alternative to Postman for solo developers testing APIs. Send a request,
read the response, get back to work. No accounts, no sync, no telemetry,
no workspaces.

> **Status: Phase 2 — core loop.** You can create requests (params,
> headers, body, auth), send them via the Rust backend, read pretty/raw
> responses, and they autosave as JSON files. Variables, curl import, and
> history land in phase 3; CodeMirror editing and cancellation in phase 4.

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

## How it works

- HTTP only: common methods, query params, headers, JSON/raw/form/multipart
  bodies, Bearer/Basic auth. No GraphQL, WebSockets, scripting, or proxies.
- Flat sidebar list of named requests, stored as plain JSON files (one per
  request) in the OS app-data directory — back them up, diff them in git,
  share a single file. New requests start as a *scratch* request (autosaved
  separately) and join the list via “Save as…”.
- Single-pane editing with autosave: named requests save themselves as you
  type; no Save button, no dirty state. Ctrl/Cmd+Enter sends.
- Responses: status/duration/size, headers, pretty-or-raw body. Bodies over
  50 MB and binary payloads aren't previewed (binary can be saved as a file).
- ⚠️ Requests, variables, and history (including tokens) live in plaintext
  JSON files on your own machine. Don't commit or share them unredacted.

Coming in phase 3: flat `{{variables}}`, curl import/export, and auto-history
(last 200 sends).

## Local checks

`scripts/check.sh` (or `npm run checks`) mirrors the CI gate locally:
`cargo fmt`, `cargo clippy`, `cargo test`, and `svelte-check`. The
pre-commit hook runs the same script on every commit — enable it once per
clone with:

```sh
git config core.hooksPath .githooks
```

Bypass in a pinch with `git commit --no-verify`.

## CI

`.github/workflows/ci.yml` runs a fast Ubuntu gate on every push/PR
(`svelte-check`, `cargo fmt`/`clippy`, `cargo test`). While pre-release
there are no release-bundle builds in CI — they dominated PR time for
little signal beyond the phase-1 packaging spike, and will be re-added
before the first release. Linux ships `.deb`/`.rpm` only
(`src-tauri/tauri.linux.conf.json`): an AppImage would bundle
WebKitGTK/GTK and reach ~200 MB, while the packages depend on the system
webview libraries instead (≈3 MB downloads, like the other platforms).
