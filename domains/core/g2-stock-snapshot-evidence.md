# AX-WMS G2-5 재고 Snapshot 구현 증적

## 결과

G0 OpenAPI와 E2E-WMS-008에 승인된 `GET /api/v1/stock/snapshot`을 구현했다. PP/MRP·ERP는 WMS DB를 직접 읽지 않고 현시점의 onHand, allocated, hold, available을 조회할 수 있다.

## 응답 규칙

- OIDC 회사 범위를 기본 경계로 적용한다.
- `warehouseCode`와 `itemId` 조건을 지원한다.
- 서버 캡처 완료시각을 `snapshotAt`으로 반환한다.
- 요청 `X-Trace-Id`가 유효하면 그대로 반환하고 없으면 UUID v7을 생성한다.
- 일반 `/stock`의 승인된 `availableOnly=true` 필터도 구현했다.

## 과거 asOf 제한

현재 Stock Ledger만으로는 과거 onHand를 일부 복원할 수 있지만 Allocation과 Hold의 시간 이력이 없다. 따라서 과거 시점의 available을 현재 allocated·hold와 혼합해 반환하지 않고 HTTP 409로 차단한다. Historical Snapshot은 temporal allocation·hold ledger가 별도 승인된 뒤 구현한다.

## HTTP E2E

`WH-01`과 단일 Item 조건, `X-Trace-Id=ppmrp-plan-run-20260718-01`로 호출했다.

- HTTP 200.
- 요청 Trace ID 보존.
- Item 1건 반환.
- onHand 80, allocated 0, hold 0, available 80.
- 과거 `asOf=2026-07-17T00:00:00Z`는 HTTP 409.
- `/stock?availableOnly=true`는 HTTP 200.

## 검증

- TypeScript strict typecheck 통과.
- NestJS build 통과.
- 전체 테스트 20건 통과, 실패 0건.
- Preview 재고 탭의 계획용 Snapshot 생성 버튼 연결.
- AX-PP_MRP와 공통 packages 소스는 변경하지 않았다.
