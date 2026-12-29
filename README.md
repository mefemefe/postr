# postr

A simple, comfortable HTTP client — a deliberately minimal, local-only
alternative to Postman for solo developers testing APIs. Send a request,
read the response, get back to work. No accounts, no sync, no telemetry,
no workspaces.

> **Status: 0.1.0 — first release (Linux x64).** Core loop, variables,
> curl import/export, history, CodeMirror body editing with JSON lint,
> and cancellable sends. See [Download](#download) below; macOS/Windows
> builds are planned for a later release.

## Stack

- **Desktop shell:** [Tauri 2](https://tauri.app) (Rust backend, system webview)
- **Frontend:** Svelte 5 + TypeScript + Vite (plain SPA, no SvelteKit)
- **HTTP (phase 2+):** Rust `reqwest` behind a Tauri command — no CORS, one
  behaviour on Linux/macOS/Windows

## Download

Linux x64 builds are on [GitHub Releases](https://github.com/mefemefe/postr/releases):

- **Debian/Ubuntu:** `sudo apt install ./postr_*_amd64.deb`
- **Fedora/RHEL:** `sudo dnf install ./postr-*.rpm`
- **Portable:** extract `postr_*_linux-x64.tar.gz` and run `./postr`
  (needs `libwebkit2gtk-4.1-0` and `libgtk-3-0` installed)

Verify any download with `sha256sum -c SHA256SUMS.txt`. The packages are
unsigned; installing a locally downloaded `.deb`/`.rpm` works regardless.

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
  type; no Save button, no dirty state. Ctrl/Cmd+Enter sends; Esc cancels
  an in-flight send.
- Responses: status/duration/size, headers, pretty-or-raw body. Bodies over
  50 MB and binary payloads aren't previewed (binary can be saved as a file).
- ⚠️ Requests, variables, and history (including tokens) live in plaintext
  JSON files on your own machine (~/.local/share/dev.postr.app).
  Don't commit or share them unredacted ⚠️.

- **Variables:** one flat `{{key}}` list (Variables… in the sidebar),
  substituted in URL/headers/body/auth at send time. Unknown placeholders
  are sent literally.
- **Curl:** “Import curl…” pastes a DevTools-style curl command into a
  scratch request; “Copy curl” (or Ctrl/Cmd+Shift+C) renders the current
  request back as curl.
- **History:** every successful send is recorded (last 200, newest first)
  in `history.json`; click an entry to reload its request *and* response
  as a scratch request.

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
(`svelte-check`, `cargo fmt`/`clippy`, `cargo test`) — release bundles are
kept out so PRs stay fast. Pushing a `v*` tag instead runs
`.github/workflows/release.yml`: the same gate, then a Linux build that
creates a *draft* GitHub Release (`.deb`/`.rpm` plus a portable binary
tarball, with `SHA256SUMS.txt`) for manual smoke-testing and publishing.
Linux ships `.deb`/`.rpm` only (`src-tauri/tauri.linux.conf.json`): an
AppImage would bundle WebKitGTK/GTK and reach ~200 MB, while the packages
depend on the system webview libraries instead (≈3 MB downloads).
