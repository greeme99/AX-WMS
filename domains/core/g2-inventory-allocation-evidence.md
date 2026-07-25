# AX-WMS G2-2 기본 재고할당 구현 증적

## 결과

Warehouse·Location 생성 → Goods Receipt 확정 → Stock Ledger·Balance 증가 → ERP OutboundOrder 전체·부분 할당의 기본 수직기능을 구현했다.

## 구현 범위

| 영역 | 구현 |
|---|---|
| 창고 | Warehouse·Location 생성·목록, 회사 범위·상태 검증 |
| 입고 | DRAFT 생성·조회·CONFIRMED 전이 |
| 재고 | append-only StockLedgerEntry, StockBalance Projection |
| Event | 입고 Line별 `goods-receipt.recorded.v1` Transactional Outbox |
| 할당 | Location Code 순서, 전체·부분 할당, StockAllocation 영속화 |
| 동시성 | Serializable 트랜잭션 + Balance Version 조건 갱신 |
| 권한·감사 | admin 마스터 관리, operator 입고·할당, 상태변경 감사로그 |

## 불변식

- `available = onHand - allocated - hold`.
- DB Check로 `allocated + hold <= onHand`를 강제한다.
- 입고 확정 거래는 수정·삭제하지 않고 Ledger에 append한다.
- allowPartial=false에서 한 Line이라도 부족하면 전체 할당 트랜잭션을 Rollback한다.
- FIFO·FEFO 출하지시는 정책 원천과 만료일 정렬키 승인 전 409로 거절한다.
- 외부 도메인 DB FK와 직접 JOIN을 추가하지 않았다.

## 검증

| 검증 | 결과 |
|---|---|
| Prisma 6 validate·generate | 통과 |
| TypeScript strict typecheck | 통과 |
| NestJS build | 통과 |
| 계약·정책 테스트 | 14건 통과, 실패 0 |

개발환경에서는 `/api/v1/preview` 화면으로 입고→재고→출하지시→할당 흐름을 확인할 수 있다. 이 화면은 Production에서 404로 차단되며 Unified Portal 계약을 대체하지 않는다.

실제 PostgreSQL·Keycloak·Broker 통합환경이 없어 SQL Migration 적용과 런타임 E2E는 수행하지 않았다.

## 잔여 Gate

1. Lot·Serial 정책 원천과 FIFO·FEFO 정렬키를 승인한다.
2. 부분할당 부족재고 결과 Event 계약을 Platform Team에 제출한다.
3. G2-3 Picking·Goods Issue에서 StockAllocation을 차감하고 `refType/refId` Binding으로 ERP 이행 루프를 닫는다.

MDM Active 품목·기준 UOM Gate는 `ItemReference` Event 소비 Projection과 Migration 003으로 완료했다.
