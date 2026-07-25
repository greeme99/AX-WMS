# DOMAIN CONTEXT (core)

## 프로젝트 상태

**G0·G1, G2-1~5와 G3-1~5 구현·검증 완료.** ERP 출하지시 수신→할당→Picking→Goods Issue, 재고실사→승인조정, PP/MRP·ERP용 현시점 재고 Snapshot과 운영 Readiness·Outbox 관측성을 구현했다. 격리 런타임에서 요청 멱등성, 재고 동시성, Outbox 복구, OIDC RBAC·회사경계·감사 추적을 통과했다. 실제 ERP↔WMS E2E에서 전량출고와 4+6 부분출고, Back Order, 복수 Billing Due, Invoice·AR·매출인식까지 폐루프를 완료했다. 남은 통합 Gate는 승인 Platform Broker Adapter로의 교체다.

승인된 전용 경로 `AX-Platform/platform/apps/wms`에서 G1을 구현한다. 중앙 Event Catalog와 공통 패키지는 Platform Team 승인 없이 변경하지 않는다.

## 도메인 목표

창고의 실물재고, 로케이션, 입고, 출고, 조정·실사를 단일 SSOT로 관리하고 ERP·MES·PP/MRP·SCM이 표준 API/Event로 소비할 수 있게 한다.

## 범위

### [포함]

- Warehouse·Location과 재고상태 관리.
- 품목·Lot·Serial 차원의 재고잔량과 이동 Ledger.
- 입고 등록·확정과 Putaway 대상 위치 기록.
- ERP Shipment Instruction 수신, 할당, Picking 확인, 출고 확정.
- 부분출고와 미출고 잔량 결과 반환.
- Cycle Count, 재고조정, 품질 Hold 상태.
- PP/MRP 재고 Snapshot 조회와 ERP·MES 소비 Event 발행.
- Transactional Outbox, 멱등 Consumer, 감사로그.

### [제외 - 기존 기능 연동 금지]

- ERP의 수주, 납기약속, Back Order, 출하지시 원본과 회계재고 평가.
- MES의 Work Order, 공정투입, 생산실적, WIP 원본.
- PP/MRP의 순소요·계획 로직.
- MDM·PLM 품목 원본과 QMS 품질 판정 원본.
- 운송사 배차, TMS, 3PL 정산, 자동화 설비 제어, 고급 Wave Picking. MVP 후속 Backlog로 둔다.
- AX-ERP·AX-MES·AX-PP_MRP 기존 코드의 직접 수정.
- `AX-Platform/platform/packages` 직접 수정.

## 데이터 소유권

| 데이터 | Owner | WMS 처리 |
|---|---|---|
| Warehouse·Location·실물재고·입출고·실사 | WMS | 원본 관리 |
| 수주·납기·Back Order·Shipment Instruction | ERP | Event 소비와 실행 Projection |
| 품목·UOM | MDM, 향후 PLM | 읽기 전용 참조와 Snapshot |
| Work Order·Material Issue·WIP | MES | 인수인계 참조만 저장 |
| MPS·MRP·순소요 | PP/MRP | Stock Snapshot 제공 |
| 회계재고·원가·Invoice | ERP | Goods Receipt·Issue Event 제공 |
| 검사·NCR·품질판정 | QMS | Hold·Release 명령 소비 |

## 폴더 배치

- 설계·계약·승인 산출물. `AX-WMS/domains/core/`.
- G1 코드 후보. `AX-Platform/platform/apps/wms/`.
- 논리 DB 스키마. `wms`.
- 계약 후보. `AX-WMS/domains/core/contracts/`. 승인 후 Platform Team이 중앙 Catalog에 반영한다.

## DB 규칙

- 재고 Ledger는 append-only이며 확정 거래를 수정·삭제하지 않는다.
- 재고잔량은 Ledger에서 갱신하는 운영 Projection이며 `onHand - allocated - hold = available`을 유지한다.
- `company + warehouse + location + item + lot` 차원을 기본으로 하고 Serial 품목은 Serial별 유일성을 보장한다.
- 음수재고를 금지한다. 예외 허용은 별도 ADR 없이는 구현하지 않는다.
- 외부 도메인 DB Foreign Key와 직접 JOIN을 금지한다.
- 확정 입출고의 정정은 반대 거래 또는 Adjustment로 기록한다.

## API·Event 기준

- API는 OpenAPI 3.1, `/api/v1`, RFC 9457, 쓰기 `Idempotency-Key`를 따른다.
- 발행 Event는 중앙 Catalog의 `goods-receipt.recorded.v1`, `goods-issue.recorded.v1`, `stock.adjusted.v1`을 사용한다.
- MDM의 `item.created.v1`, `item.updated.v1`, `item.deactivated.v1`을 소비한다.
- ERP의 `shipment-instruction.issued.v1`·`.cancelled.v1`은 중앙 `@ax/event-schema` v0.4.0 승인 계약을 사용한다.
- 모든 Event는 CloudEvents 1.0, Transactional Outbox, at-least-once, 멱등 소비를 적용한다.

## 성공 지표

- 독립 WMS 소유권과 MES·ERP·PP/MRP 경계가 Claude·책임자에게 승인된다.
- 입고→재고, 출하지시→할당→출고, 실사→조정 수직 흐름이 계약으로 완결된다.
- 동일 명령·Event 재전송에서 중복 재고 이동이 발생하지 않는다.
- 동시출고에서 음수재고가 발생하지 않는다.
- ERP·MES·PP/MRP가 WMS DB를 직접 읽지 않는다.
- G1 구현이 승인된 경계와 전용 앱 경로를 벗어나지 않는다.

## 미결 질문

- [해소 2026-07-18, 06 ADR-016] ERP Shipment Instruction Event — 명칭 `com.ax.erp.shipment-instruction.issued/cancelled.v1` 승인, Payload 방향 확정(취소 별도 Event, 부족재고 비동기 결과 Event, warehouseCode 원천 WMS). 최종 등록은 ERP Core 착수 시.
- [해소 2026-07-18, 06 ADR-016] MES Custody Point — 원자재 창고출고→MES 인수, 완제품 인계→WMS 입고. MES 현장재고·WIP는 MES View로 유지.
- [해소 2026-07-18, 06 ADR-016] 품질 Hold·Release — QMS가 판정 Owner, WMS는 Hold 상태 실행(소비-only).
- [업무 확인 필요 — G1] Lot·Serial 적용 품목과 FEFO·FIFO 정책 (정책 구동, MDM 품목속성 기반).
- [반영 완료 2026-07-18, Platform Team·Codex] 중앙 WMS Event v1 선택 필드 확장 = optional 필드 가산(하위호환). ERP 출하지시 Line ID를 `OutboundOrderLine.sourceLineId`로 보존하고 `goods-issue.recorded.v1` 발행 Factory가 `refType='SHIPMENT_INSTRUCTION'`·`refId=sourceLineId`를 강제한다.
- [운영 Gate] Platform Broker Adapter는 Redis Streams 또는 NATS 중 미확정이다. WMS 개발 HTTP Relay는 Production에서 차단하며 승인 Adapter 선정 후 교체한다.

## G0 산출물

- [`g0-independent-wms-design.md`](./g0-independent-wms-design.md).
- [`contracts/openapi.yaml`](./contracts/openapi.yaml).
- [`contracts/erp-shipment-instruction-event-proposal.yaml`](./contracts/erp-shipment-instruction-event-proposal.yaml).
- [`e2e-scenarios.md`](./e2e-scenarios.md).
- [`g0-approval.md`](./g0-approval.md).
- [`g1-implementation-evidence.md`](./g1-implementation-evidence.md).
- [`contracts/wms-goods-issue-event-binding.yaml`](./contracts/wms-goods-issue-event-binding.yaml).
- [`g2-outbound-receive-evidence.md`](./g2-outbound-receive-evidence.md).
- [`g2-inventory-allocation-evidence.md`](./g2-inventory-allocation-evidence.md).
- [`g2-picking-goods-issue-evidence.md`](./g2-picking-goods-issue-evidence.md).
- [`g2-dev-http-relay-evidence.md`](./g2-dev-http-relay-evidence.md).
- [`g2-inventory-control-evidence.md`](./g2-inventory-control-evidence.md).
- [`preview-work-tabs-evidence.md`](./preview-work-tabs-evidence.md).
- [`g2-stock-snapshot-evidence.md`](./g2-stock-snapshot-evidence.md).
- [`g3-readiness-observability-evidence.md`](./g3-readiness-observability-evidence.md).
- [`g3-idempotency-concurrency-recovery-evidence.md`](./g3-idempotency-concurrency-recovery-evidence.md).
- [`g3-rbac-company-audit-evidence.md`](./g3-rbac-company-audit-evidence.md).
- [`g3-erp-wms-o2c-e2e-evidence.md`](./g3-erp-wms-o2c-e2e-evidence.md).
- [`g3-partial-shipment-backorder-evidence.md`](./g3-partial-shipment-backorder-evidence.md).
