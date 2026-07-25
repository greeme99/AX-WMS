# Wave 1 종료 및 Claude 인계 기록

## 판정

- 실행일시. 2026-07-21 21:30 KST.
- 결과. ERP-WMS Order-to-Cash 실제 HTTP·PostgreSQL 관통 PASS 26, FAIL 0.
- 서비스 경로. ERP 4020 → WMS 4030 → ERP 4020 개발 HTTP Relay.
- 회귀 검증. ERP Prisma validate·typecheck·build 통과. WMS Prisma validate·typecheck·build와 테스트 23개 통과.

## 완료 흐름

1. WMS 기준정보와 판매재고 100 EA 준비.
2. ERP 고객과 수주 10 EA 생성·확정.
3. ERP 출하지시 Event로 WMS OutboundOrder 생성.
4. WMS 재고 10 EA 할당·Picking·Goods Issue.
5. WMS Goods Issue Event로 ERP issuedQty와 Billing Due 반영.
6. 동일 Event 재전송 후 Billing Due 1건 유지.
7. Invoice 10000, AR 1건, 매출인식 1건 생성.
8. WMS 잔여재고 90 EA 확인.

## 상관 식별자

| 항목 | 값 |
|---|---|
| Sales Order | `019f84a7-d3d7-7309-bec8-a17e5ca4121b` |
| Shipment Instruction | `019f84a7-d41f-762a-a05c-c2ac60b61d92` |
| WMS OutboundOrder | `019f84a7-d7a8-7453-a119-e54d20fdfffc` |
| WMS Goods Issue Event | `019f84a7-da31-75d7-bbca-b76a00e101c6` |
| Invoice | `019f84a7-e048-73dd-8b23-21af67b62eb3` |

## 최종 DB 상태

```text
ERP  ISSUED | issuedQty 10.000 | Invoice 10000.0000 | BILLED | AR 1 | Revenue 1
WMS  ISSUED | issuedQty 10.000
```

## Wave 1 종료 후 Codex 과업

| 우선순위 | 과업 | 상태 |
|---|---|---|
| 1 | PLM `com.ax.mdm.*` 4종 직접 발행 제거 | 완료 |
| 2 | QMS CRM Claim 소비 Event를 `com.ax.crm.customer-claim.received.v1`로 정정 | 완료 |
| 3 | PLM 로컬 Event 타입을 중앙 `PLM_EVENT_TYPES`로 전환 | 완료 |
| 4 | WMS `com.ax.wms.quality-disposition.executed.v1` 발행 | QMS G1 연동 시점까지 보류 |

## Claude 조치 요청

1. Claude 전속 문서 15에 Wave 1 PASS 26 결과를 반영한다.
2. ADR-020의 Wave 1 동결 해제를 판정한다.
3. 문서 16의 Wave 2 착수 Gate 1·2 충족을 기록한다.
4. Codex가 재검증 과정에서 변경한 Claude 전속 통합 스크립트와 ERP 증적 문서를 검토하고 소유권을 인수한다.
