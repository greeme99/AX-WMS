#!/usr/bin/env bash
# AX-WMS 로컬 통합 기동 스크립트 (ax-wms-api :4030 + ax-wms-worker + wms-web standalone :3002).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOG_DIR="${ROOT}/../.server-logs"
mkdir -p "$LOG_DIR"

set -a
[ -f "${ROOT}/../AX-Platform/platform/.env.dev" ] && source "${ROOT}/../AX-Platform/platform/.env.dev"
set +a

PG_USER="${POSTGRES_USER:?POSTGRES_USER is required}"
PG_PASS="${POSTGRES_PASSWORD:?POSTGRES_PASSWORD is required}"
PG_DB="${POSTGRES_DB:-axedp}"
export DATABASE_URL="${DATABASE_URL:-postgresql://${PG_USER}:${PG_PASS}@127.0.0.1:15432/${PG_DB}?options=-csearch_path%3Dwms}"
export INTERNAL_EVENT_SECRET="${INTERNAL_EVENT_SECRET:-ax-internal-dev-secret}"
export OIDC_ISSUER="${OIDC_ISSUER:-http://localhost:8081/realms/ax-enterprise}"
export OIDC_AUDIENCE="${OIDC_AUDIENCE:-ax-wms-web}"
export ARCHIVE_URL="${ARCHIVE_URL:-http://127.0.0.1:4050/api/v1/internal/events/archive}"
export OUTBOX_HTTP_GOODS_ISSUE_URL="${OUTBOX_HTTP_GOODS_ISSUE_URL:-http://127.0.0.1:4020/api/v1/internal/events/wms-goods-issue}"

cd "${ROOT}/services"
TARGET_DIR="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
API_BIN="${TARGET_DIR}/release/ax-wms-api"
WORKER_BIN="${TARGET_DIR}/release/ax-wms-worker"

if [ ! -x "$API_BIN" ] || [ ! -x "$WORKER_BIN" ]; then
  cargo build --release --bin ax-wms-api --bin ax-wms-worker
fi

setsid nohup "$API_BIN" >"${LOG_DIR}/ax-wms-api.log" 2>&1 &
setsid nohup "$WORKER_BIN" >"${LOG_DIR}/ax-wms-worker.log" 2>&1 &

if ! command -v node >/dev/null 2>&1; then
  NODE_DIR="$(dirname "$(ls -1d /home/summm1/.antigravity-ide-server/bin/*/node 2>/dev/null | tail -n 1)")"
  [ -n "$NODE_DIR" ] && export PATH="$NODE_DIR:$PATH"
fi

cd "${ROOT}/apps/wms-web"
if [ ! -f ".next/standalone/server.js" ]; then
  ./node_modules/.bin/next build
fi
PORT=3002 HOSTNAME=127.0.0.1 setsid nohup node .next/standalone/server.js >"${LOG_DIR}/ax-wms-web.log" 2>&1 &

echo "[STARTED] ax-wms-api (:4030), ax-wms-worker, ax-wms-web standalone (:3002)"
