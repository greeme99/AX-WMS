#!/usr/bin/env bash
# AX-WMS Rust API 격리 포트(:4039) 실기동 HTTP E2E 관통 검증 스크립트.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PORT="${WMS_E2E_PORT:-4039}"
BASE="http://127.0.0.1:${PORT}"
BIN_LOG="/tmp/ax-wms-e2e-${PORT}.log"

cd "$ROOT/services"
cargo build --bin ax-wms-api >/dev/null

TARGET_DIR="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
BIN="${TARGET_DIR}/debug/ax-wms-api"

WMS_API_BIND="127.0.0.1:${PORT}" \
INTERNAL_EVENT_SECRET="e2e-test-secret" \
APP_ENV="development" \
  "$BIN" >"$BIN_LOG" 2>&1 &
PID=$!
trap 'kill "$PID" 2>/dev/null || true' EXIT

for _ in $(seq 1 30); do
  if curl -sf "${BASE}/api/v1/health/ready" >/dev/null 2>&1; then
    break
  fi
  sleep 0.2
done

PASS=0
FAIL=0
check_status() {
  local name="$1" expected="$2" actual="$3"
  if [ "$actual" = "$expected" ]; then
    echo "[PASS] ${name} (HTTP ${actual})"
    PASS=$((PASS + 1))
  else
    echo "[FAIL] ${name} (expected ${expected}, got ${actual})"
    FAIL=$((FAIL + 1))
  fi
}

check_status "GET /api/v1/health/ready" "200" "$(curl -s -o /dev/null -w '%{http_code}' "${BASE}/api/v1/health/ready")"
check_status "GET /api/v1/pda/ping" "200" "$(curl -s -o /dev/null -w '%{http_code}' "${BASE}/api/v1/pda/ping")"
check_status "GET /api/v1/warehouses (unauthenticated)" "401" "$(curl -s -o /dev/null -w '%{http_code}' "${BASE}/api/v1/warehouses")"
ZPL_BODY='{"template":"SAMSUNG_STD","itemCode":"BAT-01","itemName":"Cell","lotNo":"L1","quantity":"10","uom":"EA","warehouseCode":"WH1"}'
ORG_BODY='{"specversion":"1.0","id":"11111111-1111-1111-1111-111111111111","source":"urn:ax:mdm","type":"com.ax.mdm.org.updated.v1","time":"2026-12-14T00:00:00Z","data":{"companyCode":"AX","plantCode":"P01","plantName":"HQ","sourceVersion":1}}'

check_status "POST /api/v1/labels/zpl (unauthenticated)" "401" "$(curl -s -o /dev/null -w '%{http_code}' -X POST -H 'Content-Type: application/json' -d "$ZPL_BODY" "${BASE}/api/v1/labels/zpl")"
check_status "POST /api/v1/internal/events/mdm-org-updated (bad secret)" "401" "$(curl -s -o /dev/null -w '%{http_code}' -X POST -H 'Content-Type: application/json' -H 'x-internal-event-secret: wrong' -d "$ORG_BODY" "${BASE}/api/v1/internal/events/mdm-org-updated")"

echo "RESULT pass=${PASS} fail=${FAIL}"
[ "$FAIL" -eq 0 ]
