#!/usr/bin/env bash
# AX-MES ↔ AX-WMS 크로스앱 실기동 E2E 하네스 (ax-wms-api + ax-wms-worker → 모의 MES 수신기 Outbox 릴레이 검증).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
API_PORT="${WMS_CROSS_API_PORT:-4038}"
MES_PORT="${WMS_CROSS_MES_PORT:-4098}"
SECRET="cross-app-e2e-secret"

# .env.dev 로드
set -a
[ -f "$ROOT/../AX-Platform/platform/.env.dev" ] && source "$ROOT/../AX-Platform/platform/.env.dev"
set +a
PG_USER="${POSTGRES_USER:?POSTGRES_USER is required}"
PG_PASS="${POSTGRES_PASSWORD:?POSTGRES_PASSWORD is required}"
ADMIN_URL="postgresql://${PG_USER}:${PG_PASS}@127.0.0.1:15432/postgres"

cd "$ROOT/services"
cargo build --bin ax-wms-api --bin ax-wms-worker >/dev/null
TARGET_DIR="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"

# 1) 모의 MES 수신기(:4098) — com.ax.wms.warehouse.synced.v1 수신 기록
MES_OUT="/tmp/ax-mes-receiver-${MES_PORT}.json"
rm -f "$MES_OUT"
python3 - "$MES_PORT" "$SECRET" "$MES_OUT" <<'PY' &
import http.server, json, sys
port, secret, out_path = int(sys.argv[1]), sys.argv[2], sys.argv[3]
class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        if self.headers.get("x-internal-event-secret") != secret:
            self.send_response(401); self.end_headers(); return
        length = int(self.headers.get("content-length", "0"))
        body = self.rfile.read(length).decode()
        with open(out_path, "w") as f:
            f.write(body)
        self.send_response(200); self.end_headers(); self.wfile.write(b'{"ok":true}')
    def log_message(self, *args): pass
http.server.HTTPServer(("127.0.0.1", port), Handler).serve_forever()
PY
MES_PID=$!

# 2) 격리 PG 테스트 DB 생성 + 마이그레이션 + Outbox 시드
TEST_DB="ax_wms_cross_$(date +%s)"
python3 - "$ADMIN_URL" "$TEST_DB" "$ROOT/services/crates/ax-wms-api/migrations" <<'PY'
import os, sys, subprocess
# sqlx 대신 컨테이너 내부 psql 또는 python 없이도 동작하도록 docker exec 사용
PY
docker exec ax-postgres psql -U "$PG_USER" -d postgres -c "CREATE DATABASE ${TEST_DB};" >/dev/null
docker exec -i ax-postgres psql -U "$PG_USER" -d "$TEST_DB" < "$ROOT/services/crates/ax-wms-api/migrations/202612140001_wms_baseline.sql" >/dev/null
docker exec -i ax-postgres psql -U "$PG_USER" -d "$TEST_DB" < "$ROOT/services/crates/ax-wms-api/migrations/202612140002_wms_hybrid_extensions.sql" >/dev/null
docker exec -i ax-postgres psql -U "$PG_USER" -d "$TEST_DB" < "$ROOT/scripts/seed-12-sites.sql" >/dev/null
docker exec ax-postgres psql -U "$PG_USER" -d "$TEST_DB" -c "
INSERT INTO wms.outbox (id, type, source, time, payload)
VALUES (
  '22222222-2222-2222-2222-222222222222',
  'com.ax.wms.warehouse.synced.v1',
  'urn:ax:wms',
  NOW(),
  '{\"specversion\":\"1.0\",\"id\":\"22222222-2222-2222-2222-222222222222\",\"source\":\"urn:ax:wms\",\"type\":\"com.ax.wms.warehouse.synced.v1\",\"data\":{\"warehouseCode\":\"WH-P01-MAIN\",\"companyCode\":\"AX\"}}'::jsonb
);" >/dev/null

TEST_DB_URL="postgresql://${PG_USER}:${PG_PASS}@127.0.0.1:15432/${TEST_DB}"

cleanup() {
  kill "${API_PID:-}" "${WORKER_PID:-}" "${MES_PID:-}" 2>/dev/null || true
  docker exec ax-postgres psql -U "$PG_USER" -d postgres -c "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname='${TEST_DB}';" >/dev/null 2>&1 || true
  docker exec ax-postgres psql -U "$PG_USER" -d postgres -c "DROP DATABASE IF EXISTS ${TEST_DB};" >/dev/null 2>&1 || true
}
trap cleanup EXIT

# 3) ax-wms-api & ax-wms-worker 실기동
WMS_API_BIND="127.0.0.1:${API_PORT}" \
DATABASE_URL="$TEST_DB_URL" \
INTERNAL_EVENT_SECRET="$SECRET" \
  "${TARGET_DIR}/debug/ax-wms-api" >/tmp/ax-wms-cross-api.log 2>&1 &
API_PID=$!

WMS_WORKER_POLL_MS=300 \
DATABASE_URL="$TEST_DB_URL" \
INTERNAL_EVENT_SECRET="$SECRET" \
OUTBOX_HTTP_WAREHOUSE_SYNC_URL="http://127.0.0.1:${MES_PORT}/internal/wms/warehouse-synced" \
  "${TARGET_DIR}/debug/ax-wms-worker" >/tmp/ax-wms-cross-worker.log 2>&1 &
WORKER_PID=$!

for _ in $(seq 1 30); do
  curl -sf "http://127.0.0.1:${API_PORT}/api/v1/health/ready" >/dev/null 2>&1 && break
  sleep 0.2
done

# 4) Internal Snapshot Pull 확인 (12개 거점 시드 검증)
SNAP_COUNT="$(curl -sf -H "x-internal-event-secret: ${SECRET}" "http://127.0.0.1:${API_PORT}/api/v1/internal/warehouses/snapshot" | python3 -c "import json,sys; print(len(json.load(sys.stdin)['data']))")"
echo "[PASS] GET /api/v1/internal/warehouses/snapshot -> ${SNAP_COUNT} global sites"
[ "$SNAP_COUNT" -eq 12 ]

# 5) ax-wms-worker → 모의 MES 수신기 Outbox 릴레이 수신 대기
for _ in $(seq 1 30); do
  [ -f "$MES_OUT" ] && break
  sleep 0.2
done
[ -f "$MES_OUT" ] || { echo "[FAIL] MES receiver did not receive warehouse.synced.v1"; exit 1; }
grep -q "WH-P01-MAIN" "$MES_OUT"
echo "[PASS] ax-wms-worker relayed com.ax.wms.warehouse.synced.v1 to MES receiver"

PUBLISHED="$(docker exec ax-postgres psql -U "$PG_USER" -d "$TEST_DB" -tAc "SELECT COUNT(*) FROM wms.outbox WHERE id='22222222-2222-2222-2222-222222222222' AND published_at IS NOT NULL;")"
[ "$PUBLISHED" = "1" ]
echo "[PASS] wms.outbox.published_at marked after MES delivery"
echo "CROSS-APP E2E RESULT: PASS (12-site seed + snapshot + worker->MES relay)"
