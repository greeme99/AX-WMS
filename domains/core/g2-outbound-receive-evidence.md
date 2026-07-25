# AX-WMS G2-1 출하지시 수신 구현 증적

## 결과

2026-07-18 중앙 `@ax/event-schema` v0.4.0의 ERP 출하지시 계약을 기준으로 issued·cancelled Event 수신부터 OutboundOrder 실행 Projection 조회까지 구현했다.

## 구현 범위

| 영역 | 결과 |
|---|---|
| 중앙 계약 | `com.ax.erp.shipment-instruction.issued.v1`·`.cancelled.v1` 정합 확인 |
| 데이터 | OutboundOrder·OutboundOrderLine, `wms` 스키마 SQL Migration |
| Event 수신 | OIDC `wms:operator` 보호 내부 Endpoint 2개 |
| 멱등성 | Event ID + Business Key + Payload Hash Inbox |
| 상태 전이 | CREATE, 동일 Version 중복, 구버전 무시, RECEIVED 상태 Version 갱신 |
| 취소 | RECEIVED만 허용, 처리 시작 후 409 |
| 감사 | 수신·개정·취소를 Projection과 같은 DB 트랜잭션에 기록 |
| API | `GET /api/v1/outbound-orders`, `GET /api/v1/outbound-orders/{id}` |
| ERP 상관 | `sourceLineId` 보존, Goods Issue `refType/refId` Factory와 Binding |

## 소유권 준수

- ERP는 Shipment Instruction 원본과 Sales Order·Back Order를 계속 소유한다.
- WMS는 출고 실행에 필요한 참조와 수량만 Projection으로 저장한다.
- ERP·MDM 등 외부 스키마 FK와 직접 JOIN을 추가하지 않았다.
- 중앙 공통 패키지 소스는 수정하지 않았다.

## 계약 판정

중앙 `ShipmentInstructionPayload`의 필수 필드는 G0 계약의 필수 필드와 일치한다. G0 원안에만 있던 `salesOrderNo`, `customerId`, `shipToCode`, `priority`, `requestedLotNo`는 중앙 v1에 포함되지 않았으므로 WMS 런타임이 의존하지 않는다.

ERP V2가 WMS `goods-issue.recorded.v1`에 선택 필드 `refType`·`refId`를 추가했다. G2-3 출고 시 `refId`에는 WMS 내부 Line ID가 아니라 ERP가 발행한 `sourceLineId`를 사용한다. 이 규칙은 `contracts/wms-goods-issue-event-binding.yaml`과 `GoodsIssueEventFactory`에 반영했다.

## 검증 증적

| 검증 | 결과 |
|---|---|
| Prisma 6 `validate` | 통과 |
| Prisma Client `generate` | 통과 |
| TypeScript strict typecheck | 통과 |
| NestJS build | 통과 |
| 정적·정책 테스트 | 10건 통과, 실패 0 |

테스트는 스키마 격리, 중앙 계약 필드, Version 전이, Event Envelope·수량 검증, 내부 Endpoint 역할, Inbox Payload 결합, ERP Goods Issue 상관키를 확인한다.

실제 PostgreSQL·Keycloak·Broker가 현재 Platform infra에 함께 구성돼 있지 않아 Migration 적용과 런타임 E2E는 수행하지 않았다.

## 다음 단계

G2-2는 Warehouse·Location과 Stock Ledger·Balance를 먼저 구현한다. 이후 동시성 제어가 포함된 전체·부분 할당과 부족재고 결과 Event 계약을 연결한다. Lot·Serial 품목정책 원천과 FIFO·FEFO 정렬키가 확정되기 전에는 임의 정책을 하드코딩하지 않는다.
