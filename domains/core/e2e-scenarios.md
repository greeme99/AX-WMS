# AX-WMS G0 E2E 시나리오

## E2E-WMS-001. 입고 확정

1. Operator가 Active 품목과 Location으로 Goods Receipt를 생성한다.
2. Lot·Serial 정책과 수량을 검증한다.
3. 입고를 확정한다.
4. Ledger, Balance, Outbox가 한 트랜잭션에 기록된다.
5. `goods-receipt.recorded.v1`이 발행된다.

성공 기준은 동일 Idempotency-Key 재전송 시 Balance가 한 번만 증가하는 것이다.

## E2E-WMS-002. ERP 출하지시와 정상 출고

1. ERP `shipment-instruction.issued.v1`을 수신한다.
2. WMS가 instructionId·version 중복을 검사한다.
3. 가용재고를 할당하고 Picking을 확인한다.
4. Goods Issue를 확정한다.
5. Ledger와 Balance를 갱신하고 `goods-issue.recorded.v1`을 발행한다.
6. ERP가 Event를 소비해 출고·Billing 상태를 갱신한다.

성공 기준은 WMS가 수주·Invoice를 생성하지 않고 실물출고만 확정하는 것이다.

## E2E-WMS-003. 부분출고와 부족재고

1. 출하지시수량보다 가용재고가 적다.
2. WMS는 가용수량만 부분할당하거나 정책에 따라 전체 보류한다.
3. 출고된 수량만 Goods Issue로 기록한다.
4. 부족수량과 사유를 ERP에 반환한다.
5. Back Order 판단은 ERP가 수행한다.

성공 기준은 음수재고가 없고 미출고 잔량을 WMS가 주문 Back Order로 소유하지 않는 것이다.

## E2E-WMS-004. 동시출고 경쟁

1. 같은 재고를 대상으로 두 출고가 동시에 확정된다.
2. 잠금 또는 Version 검증으로 하나만 재고를 선점한다.
3. 나머지 요청은 409 Conflict로 종료한다.

성공 기준은 Ledger와 Balance가 일치하고 onHand가 0 미만이 되지 않는 것이다.

## E2E-WMS-005. Cycle Count 조정

1. Supervisor가 Location 실사결과를 승인한다.
2. 장부수량과 실사수량의 delta를 계산한다.
3. Adjustment Ledger와 `stock.adjusted.v1`을 기록한다.
4. PP/MRP와 ERP가 결과를 소비한다.

성공 기준은 원본 Ledger를 수정하지 않고 조정 근거와 승인자가 감사되는 것이다.

## E2E-WMS-006. MES Custody Transfer

1. WMS가 생산 Staging Location으로 자재를 출고한다.
2. MES가 자재인수를 확인하고 이후 WIP·소비를 관리한다.
3. MES가 완제품 인계를 요청한다.
4. WMS가 완제품을 입고 확정한다.

성공 기준은 동일 재고를 MES와 WMS가 동시에 실물 On-hand로 소유하지 않는 것이다.

## E2E-WMS-007. 중복 Event와 Outbox 복구

1. ERP 출하지시 Event가 두 번 전달된다.
2. WMS는 하나의 OutboundOrder만 만든다.
3. WMS Event 발행 중 브로커가 중단된다.
4. Outbox Relay가 재시도한다.
5. 소비자는 중복 WMS Event를 멱등 처리한다.

성공 기준은 재고 트랜잭션이 한 번만 반영되고 Event가 유실되지 않는 것이다.

## E2E-WMS-008. PP/MRP 재고 Snapshot

1. PP/MRP가 기준시각과 품목·Warehouse 조건으로 Snapshot을 조회한다.
2. WMS는 onHand, allocated, hold, available을 반환한다.
3. PP/MRP는 값을 계획 입력으로 저장하고 원천 재고를 수정하지 않는다.

성공 기준은 Snapshot 기준시각과 WMS Trace ID로 계산 근거를 재현할 수 있는 것이다.
