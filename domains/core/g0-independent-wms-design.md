# AX-WMS G0 독립 WMS 설계안

| 항목 | 내용 |
|---|---|
| 상태 | **Proposed / Claude Review Required** |
| 배포 방향 | 독립 AX-WMS. 사용자 확정 |
| 코드 위치 | G0 승인 후 `AX-Platform/platform/apps/wms` |
| 데이터 Owner | 실물재고·Warehouse·Location·입출고·실사 |
| 결정 주체 | Claude 주 책임자, Enterprise Architect, Domain Owner |

## 1. Business Process

### Inbound-to-Stock

입고근거 확인 → 품목·UOM 검증 → Goods Receipt 작성 → Lot·Serial 확인 → 입고 확정 → 위치재고 증가 → Event 발행.

### Order-to-Ship

ERP Shipment Instruction 수신 → 중복 검증 → 재고 할당 → Picking 확인 → Goods Issue 확정 → 위치재고 감소 → ERP·SCM·MES·PP/MRP Event 발행.

### Count-to-Adjust

실사계획 → Location Count → 장부수량 비교 → 차이 승인 → Adjustment 기록 → 재고 Projection 갱신 → Event 발행.

### Production Custody Transfer

WMS 원자재 창고 출고 → MES 자재인수 → MES 생산·WIP 관리 → MES 완제품 인계 → WMS 완제품 입고.

## 2. Bounded Context와 Aggregate

| Aggregate | 책임 | 주요 상태 |
|---|---|---|
| Warehouse | 창고와 운영속성 | ACTIVE, INACTIVE |
| Location | 보관위치와 유형·상태 | AVAILABLE, HOLD, BLOCKED |
| GoodsReceipt | 입고근거와 입고 Line 확정 | DRAFT, CONFIRMED, CANCELLED |
| OutboundOrder | ERP 출하지시의 WMS 실행본 | RECEIVED, ALLOCATED, PARTIALLY_ALLOCATED, PICKING, READY, PARTIALLY_ISSUED, ISSUED, CANCELLED |
| StockLedgerEntry | 확정된 재고 증감 원장 | 불변·append-only |
| StockBalance | 차원별 현재고 Projection | onHand, allocated, hold, available |
| CycleCount | 실사와 차이 승인 | PLANNED, COUNTED, APPROVED, POSTED, CANCELLED |

OutboundOrder는 ERP Shipment Instruction의 실행 Projection이다. 수주·Back Order·납기 원본을 복제하지 않는다.

## 3. 상태전이 규칙

### Goods Receipt

- DRAFT만 수정·취소할 수 있다.
- CONFIRMED 전 Active 품목, UOM, Location, Lot·Serial 정책을 검증한다.
- CONFIRMED는 Ledger와 Outbox를 한 트랜잭션에 기록한다.
- 확정 후 취소하지 않고 반대 Adjustment 또는 반품 출고를 기록한다.

### Outbound Order

- 동일 ERP instructionId·version은 한 번만 수신한다.
- 할당은 `available` 범위에서만 허용한다.
- 부분할당은 허용하되 부족수량과 사유를 ERP에 반환한다.
- Picking 확인 수량은 할당수량을 초과할 수 없다.
- Goods Issue 누적수량은 지시수량을 초과할 수 없다.
- ERP 취소는 Picking 전까지만 직접 반영한다. 이후에는 보상흐름이 필요하다.

### Cycle Count

- COUNTED 수량은 승인 전 재고에 반영하지 않는다.
- 차이 0은 POSTED 처리만 하고 Event를 생략할 수 있다.
- 차이가 있으면 `wms:supervisor` 이상이 승인한다.
- POSTED 시 Adjustment Ledger와 Outbox를 원자적으로 기록한다.

## 4. 재고 불변식

- `available = onHand - allocated - hold`.
- 모든 수량은 0 이상이며 Adjustment delta만 부호를 가진다.
- 출고 후 onHand가 0 미만이 되는 트랜잭션은 거절한다.
- Serial은 한 시점에 하나의 Location과 하나의 상태만 가진다.
- Lot 수량 합계는 품목·Location Balance와 일치해야 한다.
- 같은 Idempotency-Key와 Event ID는 동일 결과를 반환한다.
- 회사·창고 경계를 넘는 이동은 출고와 입고 두 거래로 기록한다.

## 5. 시스템 경계

| 시스템 | WMS가 소비 | WMS가 제공 | 금지사항 |
|---|---|---|---|
| ERP | Shipment Instruction, 입고근거 참조 | Goods Receipt·Issue, Stock 조회 | 수주·Invoice·회계전표 변경 |
| MDM·PLM | 품목·UOM·Lot/Serial 정책 | 사용 중 품목 참조상태 | 품목 원본 생성·수정 |
| MES | 자재인수·완제품 인계 참조 | 생산창고 출고·완제품 입고 | Work Order·WIP 원본 변경 |
| PP/MRP | Snapshot 요청 | 가용재고 Snapshot·재고 Event | 순소요 계산·계획 변경 |
| QMS | Hold·Release·Disposition | Hold 대상 재고와 위치 | 검사·NCR·CAPA 판정 |
| SCM | 필요 시 공급·이동 참조 | 재고 가시성과 입출고 Event | 공급계획 원본 변경 |

## 6. 기존 시스템 수렴 방향

- MES `InventoryStock/StockMovement`는 WMS 가동 전 과도기 원본이다. Cutover 후 MES는 현장 WIP·자재투입 View만 유지하고 일반 창고 입출고 쓰기를 중단한다.
- PP/MRP `InventoryTx`는 WMS Snapshot 소비 Projection으로 전환한다.
- ERP Delivery의 직접 재고 차감은 WMS Shipment Instruction 발행과 Goods Issue 소비로 전환한다.
- 각 전환은 데이터 대사, 쓰기 Freeze, Rollback 기준을 별도 계획하며 Dual Write를 금지한다.

## 7. 보안·감사

- `wms:viewer`는 조회, `wms:operator`는 입출고·Picking, `wms:supervisor`는 조정·실사승인, `wms:admin`은 창고·Location 설정을 수행한다.
- `platform:auditor`는 읽기와 감사조회만 가능하다.
- 재고수량은 민감도 1, 고객 출하참조는 민감도 2로 제안한다.
- 입출고·조정·Hold·권한거부는 사용자, 역할, 시각, Trace ID, 사유를 감사한다.

## 8. 장애와 복구

- 외부 Event 발행 실패는 Outbox 재시도로 복구하며 재고 트랜잭션을 Rollback하지 않는다.
- ERP Shipment Instruction 중복은 Event ID와 instructionId·version으로 무시한다.
- MDM 조회 실패 시 신규 품목 입출고 확정을 보류하고 이미 캐시된 Active 품목만 정책에 따라 허용한다.
- 동시 할당·출고는 DB 잠금 또는 Optimistic Version으로 직렬화한다.
- Balance와 Ledger 불일치는 Reconciliation Job이 검출하되 자동 수정하지 않는다.

## 9. G1 착수 조건

- ERP Shipment Instruction 계약 승인.
- MES Custody Point 승인.
- Lot·Serial·재고상태 업무정책 승인.
- OpenAPI와 WMS Event Payload 정합 검토.
- 사용자·Claude의 G0 승인.
