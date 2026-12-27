#!/usr/bin/env bash
# Local mirror of the CI gate (.github/workflows/ci.yml) — same commands,
# same order, fastest/most-likely-to-fail first. Run it manually
# (`scripts/check.sh` or `npm run checks`) or via .githooks/pre-commit.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run check

echo "All checks passed."