# AX-WMS G2-4 재고실사·조정 구현 증적

## 결과

ERP 런타임과 독립적으로 Cycle Count 등록·승인과 Supervisor 직접 재고조정을 구현했다. 현재고 Snapshot, 조정 이력, append-only Ledger, `stock.adjusted.v1` Outbox와 감사로그를 WMS 트랜잭션으로 완결했다.

## 안전 규칙

- COUNTED 등록은 현재고 Snapshot만 저장하고 StockBalance를 변경하지 않는다.
- 승인 시 현재 onHand가 Snapshot과 다르면 409로 거절한다.
- 조정 후 onHand가 음수가 되거나 allocated와 hold 합계보다 작아지면 거절한다.
- 차이가 0인 실사는 POSTED로 종료하되 Adjustment·Ledger·Event를 만들지 않는다.
- 직접 조정은 기존 StockBalance만 허용하고 `wms:supervisor` 이상을 요구한다.
- Balance Version 갱신, StockAdjustment, Ledger, Outbox와 감사로그를 Serializable 트랜잭션으로 처리한다.

## 개발 DB E2E 결과

| 시나리오 | 결과 |
|---|---|
| 실사 등록 80 → 78 | 승인 전 onHand 80 유지 |
| 실사 승인 | POSTED, onHand 78, Ledger -2, Adjustment 1건, `stock.adjusted.v1` 1건 |
| 0차이 실사 80 → 80 | POSTED, Ledger 0건, Adjustment 0건 |
| Snapshot 79 저장 후 직접 조정으로 80 변경 | 기존 실사 승인 HTTP 409 |
| onHand 80에 -101 직접 조정 | 음수재고 방지 HTTP 409 |
| onHand 100, allocated 20에 -90 직접 조정 | 예약·Hold 하한 방지 HTTP 409 |

Migration 005를 개발 컨테이너 `ax-postgres-wms`의 `ax_platform` DB에 적용했다.

## 검증 결과

- Prisma schema validate와 client generate 통과.
- TypeScript strict typecheck 통과.
- NestJS build와 전체 테스트 18건 통과, 실패 0건.
- `POST /api/v1/cycle-counts` HTTP 실행 통과.
- `POST /api/v1/cycle-counts/{id}/approve` HTTP 실행 통과.
- `POST /api/v1/adjustments` 성공·충돌 HTTP 실행 통과.
- Balance·Ledger·Adjustment·Outbox SQL 대조 통과.

## 잔여 항목

`stock.adjusted.v1`의 실제 ERP·PP/MRP 소비는 승인 Broker Adapter 연결 후 통합 Gate에서 검증한다. Lot·Serial 정책과 QMS Hold 연동은 별도 승인 입력이 필요해 이번 범위에 포함하지 않았다.
