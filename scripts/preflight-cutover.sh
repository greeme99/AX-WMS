#!/usr/bin/env bash
# AX-WMS 컷오버 사전 점검(Preflight) 스크립트 — Rust 릴리즈 빌드·단위 테스트·Web standalone 빌드 일괄 검증.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

echo "=== [1/4] Rust Clippy & Workspace Unit Tests ==="
cd "$ROOT/services"
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

echo "=== [2/4] Rust Release Build (ax-wms-api, ax-wms-worker) ==="
cargo build --release --bin ax-wms-api --bin ax-wms-worker

echo "=== [3/4] Next.js Typecheck & Standalone Build ==="
if ! command -v node >/dev/null 2>&1; then
  NODE_DIR="$(dirname "$(ls -1d /home/summm1/.antigravity-ide-server/bin/*/node 2>/dev/null | tail -n 1)")"
  [ -n "$NODE_DIR" ] && export PATH="$NODE_DIR:$PATH"
fi
cd "$ROOT/apps/wms-web"
./node_modules/.bin/tsc --noEmit
./node_modules/.bin/next build
test -f .next/standalone/server.js

echo "=== [4/4] Migrations & OpenAPI Presence Check ==="
test -f "$ROOT/services/crates/ax-wms-api/openapi.yaml"
test -f "$ROOT/services/crates/ax-wms-api/migrations/202612140001_wms_baseline.sql"
test -f "$ROOT/services/crates/ax-wms-api/migrations/202612140002_wms_hybrid_extensions.sql"
test -f "$ROOT/scripts/seed-12-sites.sql"

echo "PREFLIGHT RESULT: PASS (Rust release + Web standalone + migrations ready)"
