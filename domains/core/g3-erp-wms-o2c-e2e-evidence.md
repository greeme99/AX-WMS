# G3-4 ERP↔WMS 실제 Order-to-Cash E2E 증적

## 검증 경계

- 일시. 2026-07-18 KST.
- 계약. `Project_document/14_ERP_WMS_E2E_통합계약.md`와 ADR-005·016.
- 전용 DB. Docker `ax-postgres-wms`의 `ax_erp_wms_e2e`, 논리 스키마 `erp`와 `wms`.
- ERP. `4020`, `AUTH_MODE=dual`, Shipment Instruction HTTP Relay 활성화.
- WMS. `4030`, `AUTH_MODE=dual`, Goods Issue HTTP Relay 활성화.
- Trace ID. `g3-o2c-e2e-20260718`.
- 기존 개발 DB, AX-ERP·AX-WMS 제품 소스와 중앙 계약 소스는 변경하지 않았다.

## 준비 결과

ERP Migration 001~004와 WMS Migration 001~005를 `ON_ERROR_STOP=1`로 전부 적용했다. WMS에 Warehouse `E2E-WH`, Location `E2E-ST`, ACTIVE MDM Item `eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee`을 API·Event로 만들고 100 EA 입고를 확정했다.

ERP는 다음 실제 WMS Endpoint로 `com.ax.erp.shipment-instruction.issued.v1`을 전달했다.

`POST http://127.0.0.1:4030/api/v1/internal/events/erp-shipment-instruction-issued`

WMS는 다음 실제 ERP Endpoint로 `com.ax.wms.goods-issue.recorded.v1`을 전달했다.

`POST http://127.0.0.1:4020/api/v1/internal/events/wms-goods-issue`

## 실행 결과

| 단계 | 실제 결과 |
|---|---|
| ERP 고객 생성 | `C-000001` |
| ERP 수주 생성 | `SO-00000001`, 10 EA × 1000 KRW |
| ERP 수주 확정 | `CONFIRMED`, `SI-00000001` 발행 |
| ERP Outbox→WMS | HTTP Relay 성공, WMS OutboundOrder `RECEIVED` |
| WMS 할당 | 전량 10 EA, `ALLOCATED` |
| WMS Picking | 10 EA, `READY` |
| WMS Goods Issue | 10 EA, WMS OutboundOrder `ISSUED` |
| WMS Outbox→ERP | HTTP Relay 성공, ERP Goods Issue 적용 |
| ERP 수주·SI | 수주 `ISSUED`, SI `COMPLETED` |
| ERP 수주수량 | 주문 10, 지시 10, 출고 10, 잔량 0 |
| WMS 재고 | onHand 90, allocated 0, hold 0 |
| Billing Due | 10 × 1000 = 10000 KRW 한 건 |
| Invoice | `INV-00000001`, `ISSUED`, 합계 10000 |
| Invoice 후 Due | `BILLED`, Invoice ID 연결 |
| AR·매출인식 | AR `OPEN` 10000, Revenue Recognition 10000 |

## 상관키와 멱등 결과

- ERP `ShipmentInstructionLine.id`는 `019f74ae-3000-71ab-93d3-3627502b8c03`이다.
- WMS `OutboundOrderLine.sourceLineId`와 Goods Issue `data.refId`가 동일 ID를 보존했다.
- Goods Issue Event ID는 `019f74af-b771-73bf-aa55-6151cc368196`이다.
- 동일 Event Envelope를 ERP에 재전송한 응답은 HTTP 200 `{applied:false}`다.
- ERP Inbox는 해당 Event ID 한 건, Billing Due도 source Event 기준 한 건으로 유지됐다.
- 이중 출고수량 반영과 이중청구가 발생하지 않았다.

## Outbox 결과

- ERP `sales-order.confirmed.v1`, `shipment-instruction.issued.v1`, `invoice.issued.v1`은 모두 attempts 0, published true다.
- WMS `goods-issue.recorded.v1`은 attempts 0, published true다.
- WMS `goods-receipt.recorded.v1`은 개발 HTTP Transport가 Goods Issue만 전달하도록 제한되어 pending 상태다. 운영 Broker Adapter 연결 대상이며 이번 O2C 출고 폐루프 판정에는 영향을 주지 않는다.

## 회귀 검증

- ERP `prisma:validate`, `typecheck`, `build` 통과.
- WMS `prisma:validate`, `typecheck`, `test` 통과. 테스트 22/22이며 test 과정의 Nest build도 통과.
- E2E 종료 후 ERP 4020과 WMS 4030 프로세스를 종료했다.
- pnpm 공유 경로의 최종 Prisma Client는 WMS 스키마로 복원했다.

## 통합 하네스 발견사항

1. 계약 문서의 WMS 예시 경로 `/internal/events/erp-shipment-instruction`과 승인 구현 경로 `/internal/events/erp-shipment-instruction-issued`가 다르다. 이번 Relay Map은 중앙 Event 명칭과 일치하는 실제 issued 경로를 사용했다. Platform Team이 문서 예시를 정합화해야 한다.
2. ERP와 WMS의 Prisma generator가 모두 기본 `@prisma/client` 출력 경로를 사용하고 pnpm이 같은 물리 패키지를 공유한다. 한 앱의 `prisma generate`가 다른 앱 Client를 덮어써 두 앱을 같은 설치 트리에서 독립적으로 build·cold start하기 어렵다. 이번에는 ERP 생성·기동 후 WMS 생성·기동 순서로 비침습 검증했다. Platform Team이 앱별 custom output 또는 설치 격리를 승인해야 한다.
3. ERP 앱 의존성이 설치되지 않아 최초 `nest: command not found`가 발생했다. 잠금파일 기준 `pnpm install --filter @ax/erp...` 후 정상화했다.

## 판정

과도기 양방향 HTTP Relay 기준의 ERP 출하지시→WMS 출고→ERP 수주잔량·Billing Due→Invoice Order-to-Cash 폐루프가 실제 NestJS·PostgreSQL 런타임에서 통과했다. 남은 Gate는 승인된 Redis Streams 또는 NATS Broker Adapter로 동일 계약을 교체해 재검증하는 작업이다.
