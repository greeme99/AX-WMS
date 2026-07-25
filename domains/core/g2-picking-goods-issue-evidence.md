# AX-WMS G2-3 Picking·Goods Issue 구현 증적

## 결과

ERP Shipment Instruction 기반 OutboundOrder의 할당 이후 Picking과 Goods Issue를 구현하고 개발 PostgreSQL에서 실제 수직 흐름을 검증했다.

## 트랜잭션 범위

Goods Issue는 다음 변경을 Serializable DB 트랜잭션 하나로 처리한다.

1. StockBalance `onHand`와 `allocated` 차감.
2. StockAllocation `issuedQty`와 상태 갱신.
3. OutboundOrderLine `issuedQty` 갱신.
4. 음수 StockLedgerEntry append.
5. `goods-issue.recorded.v1` Transactional Outbox 생성.
6. OutboundOrder 상태와 감사로그 갱신.

## ERP 상관 계약

- `refType`은 `SHIPMENT_INSTRUCTION`.
- `refId`는 WMS 내부 Line ID가 아니라 ERP issued Event의 `lineId`를 보존한 `sourceLineId`.
- `refDoc`은 ERP Shipment Instruction No.

개발 DB에서 Outbox refId와 `wms.outbound_order_lines.source_line_id`가 동일함을 확인했다.

## 런타임 E2E 결과

| 항목 | 전 | 후 |
|---|---:|---:|
| Outbound 상태 | ALLOCATED | READY → ISSUED |
| onHand | 100 | 80 |
| allocated | 20 | 0 |
| available | 80 | 80 |
| pickedQty | 0 | 20 |
| issuedQty | 0 | 20 |

## 검증

- Prisma validate·generate 통과.
- TypeScript strict typecheck 통과.
- NestJS build 통과.
- 계약·정책 테스트 15건 통과, 실패 0.
- 개발 DB Migration 004 적용 통과.
- 실제 HTTP Picking·Goods Issue 호출과 DB·Outbox 조회 통과.

## 잔여 Gate

Platform Broker Adapter가 아직 없어 WMS Outbox Event가 ERP 내부 Consumer로 자동 전달되지는 않는다. Redis Streams 또는 NATS 등 Platform Team 승인 Adapter가 연결된 뒤 ERP Billing Due·수주잔량까지 포함한 Order-to-Cash 통합 E2E를 수행한다.
