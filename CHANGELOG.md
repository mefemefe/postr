# Changelog

All notable changes to postr are documented here, following
[Keep a Changelog](https://keepachangelog.com/) and
[Semantic Versioning](https://semver.org/).

## [0.1.1] - 2026-12-31

### Added

- Variables can be flagged secret in the Variables modal: the value is
  masked on screen with a Show/Hide toggle, so tokens don't appear in
  screenshots or screenshares. Masking is visual only — values are still
  stored in plain text in `variables.json`.
- Bearer tokens and Basic-auth passwords in the auth editor are likewise
  masked with a Show/Hide toggle.

## [0.1.0] - 2026-12-29

First release. Linux x64 only for now (macOS/Windows planned later),
shipped as `.deb`/`.rpm` packages plus a portable binary tarball.

### Added

- Core HTTP loop: common methods, query params, headers, and
  none/Bearer/Basic auth, sent from the Rust backend via reqwest.
- Flat sidebar of named requests stored as plain JSON files, with an
  auto-saved scratch request and "Save as…" for named requests.
- JSON, raw, form, and multipart request bodies. JSON/raw bodies are
  edited in CodeMirror with syntax highlighting; JSON bodies are linted
  as you type.
- Responses with status, duration, size, headers, and pretty/raw body
  preview (binary bodies can be saved to a file; bodies over 50 MB are
  not previewed).
- Flat `{{variables}}` substituted in URL, headers, body, and auth.
- Curl import from a DevTools-style command, and "Copy curl" to export
  the current request.
- History of the last 200 sends; entries reload their request and
  response as a scratch request.
- Cancellable in-flight sends (Esc).
