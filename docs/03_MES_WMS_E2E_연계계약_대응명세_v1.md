# AX-MES ↔ AX-WMS 연계 E2E 대응 명세서 v1.0

| 항목 | 내용 |
|---|---|
| 문서 ID | EDP-IF-MES-WMS-001 |
| 버전 | v1.0 (2026-12-30) |
| 대응 근거 | `AX-MES/docs/P63_ERP_출하지시_MES_상관투영.md`, `P68_ERP_출하지시_Shipment_연결.md`, `P5_자재투입_백엔드_E2E.md`, `ADR-016` |
| 대상 API | `AX-WMS` Rust API (`:4030`, OpenAPI `1.5.0`) · `ax-wms-worker` |

---

## 1. P63/P68 미결 선행 과제 대응 요약

| MES 선행 요구 (P63·P68·P5) | AX-WMS 구현 대응 | 인증 / 멱등 |
|---|---|---|
| **Canonical Warehouse UUID Producer** (`P63 #2`, `P68`) | 창고 생성(`POST /api/v1/warehouses`) 시 동일 트랜잭션 내 `wms.outbox`에 `com.ax.wms.warehouse.synced.v1` 발행 + `ax-wms-worker` `OUTBOX_HTTP_WAREHOUSE_SYNC_URL` 릴레이 | `X-Internal-Event-Secret` |
| **Canonical Warehouse UUID Snapshot Pull** (`P63 #2`, `STD-ARC-13`) | `GET /api/v1/internal/warehouses/snapshot` — `companyCode + code` ↔ `id`(canonical UUID) 전체 스냅샷 제공 | `X-Internal-Event-Secret` |
| **Pre-dispatch / Unknown-Outcome 대사** (`P63 #4`, `P68`) | `GET /api/v1/outbound-orders/by-instruction/{shipmentInstructionId}` — 출고 상태, `canonicalWarehouseId`, 라인별 `sourceLineId`·수량, **LOT별 할당 및 현재 QMS Hold 수량(`currentHoldQty`)** 반환 | Bearer JWT(`wms:viewer`) 또는 `X-Internal-Event-Secret` |
| **MES 자재투입 Custody Point** (`ADR-016`, `P5`) | `POST /api/v1/mes/material-issues` — `FOR UPDATE OF b` 가용재고(Hold 제외) 차감 + `MES_MATERIAL_ISSUE` Ledger + `com.ax.wms.material-issue.recorded.v1` Outbox | Bearer JWT(`wms:operator`) 또는 `X-Internal-Event-Secret`, `Idempotency-Key` |
| **MES 완제품 입고 Custody Point** (`ADR-016`, `P2`) | `POST /api/v1/mes/finished-goods-receipts` — 생산 LOT(`stock_lots` UDI·유효기간) 등록 + SoC 구역 검증 + `stock_balances` 적재 + `MES_FG_RECEIPT` Ledger + `com.ax.wms.goods-receipt.recorded.v1` Outbox | Bearer JWT(`wms:operator`) 또는 `X-Internal-Event-Secret`, `Idempotency-Key` |

## 2. 경계 준수 사항 (`ADR-016`)

- WMS는 MES의 Work Order, 공정 실적, WIP 원장을 소유하지 않으며 `reference_type = 'WORK_ORDER'`, `reference_id = work_order_id` 참조만 저장한다.
- QMS 품질 Hold 수량은 `on_hand - allocated - hold` 계산에서 제외되므로, 품질 보류 중인 자재는 MES 자재투입 출고(`POST /api/v1/mes/material-issues`) 시 422로 차단된다.
- 모든 쓰기 엔드포인트는 `Idempotency-Key` 재전송 시 동일 응답 Replay, 다른 본문 재사용 시 409 Conflict를 반환한다.

## 3. 검증 방법

```bash
cd AX-WMS/services
WMS_TEST_ADMIN_DATABASE_URL="postgresql://greeme:${POSTGRES_PASSWORD}@127.0.0.1:15432/postgres" \
  cargo test --test mes_wms_e2e -- --ignored --nocapture
```
