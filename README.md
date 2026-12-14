# AX-WMS

전자제조 기업용 독립 창고관리 시스템(AX-WMS)의 업무 경계, API·Event 계약, 설계 및 검증 증적을 관리하는 저장소입니다.

## 역할

AX-WMS는 다음 데이터를 원본으로 관리합니다.

- 창고·로케이션
- 실물재고와 재고 Ledger
- 입고·출고·Picking·Goods Issue
- 재고실사·조정·품질 Hold

ERP, MES, PP/MRP, MDM·PLM, QMS와는 표준 API와 CloudEvents로 연계합니다. 외부 도메인의 원본 데이터베이스에 직접 JOIN하거나 Dual Write하지 않습니다.

## 저장소 구조

```text
domains/core/
├── context.md                 # 도메인 범위·소유권·불변식
├── contracts/                 # OpenAPI·Event 계약
├── e2e-scenarios.md           # E2E 시나리오
└── *-evidence.md              # 단계별 구현·검증 증적
```

실제 WMS 서비스 구현은 승인된 플랫폼 경로에서 관리합니다.

```text
AX-Platform/platform/apps/wms
```

## 핵심 업무 흐름

- Inbound-to-Stock. 입고근거 확인 → 입고 확정 → 재고 반영
- Order-to-Ship. ERP 출하지시 → 할당 → Picking → Goods Issue
- Count-to-Adjust. 실사 → 차이 승인 → 재고조정
- Production Custody Transfer. WMS와 MES 간 자재·완제품 인수인계

## API·Event 기준

- OpenAPI 3.1, `/api/v1`
- 쓰기 API `Idempotency-Key` 필수
- 오류 응답 RFC 9457 Problem Details
- Event CloudEvents 1.0 및 Transactional Outbox
- 중복 Event 멱등 처리와 at-least-once 전달

API 기준 계약은 [`domains/core/contracts/openapi.yaml`](domains/core/contracts/openapi.yaml)에서 확인할 수 있습니다.

## 현재 상태

G0 설계와 G1~G3 수직 기능·검증 증적이 완료되었습니다. ERP↔WMS Order-to-Cash, 부분출고·Back Order, 멱등성·동시성·RBAC·회사 경계·감사 추적을 검증했습니다.

남은 운영 Gate는 승인된 Platform Broker Adapter(Redis Streams 또는 NATS) 선정 및 연결입니다. 현재 개발 HTTP Relay는 개발 검증 전용입니다.

## 관련 문서

- [`domains/core/context.md`](domains/core/context.md)
- [`domains/core/g0-independent-wms-design.md`](domains/core/g0-independent-wms-design.md)
- [`domains/core/e2e-scenarios.md`](domains/core/e2e-scenarios.md)
- [`domains/core/contracts/`](domains/core/contracts/)
- [`domains/core/checklist.md`](domains/core/checklist.md)

## 운영 원칙

- WMS는 창고·재고 실행의 원본 Owner입니다.
- 재고 Ledger는 append-only입니다.
- 음수재고와 회사·창고 경계를 넘는 직접 이동을 허용하지 않습니다.
- 외부 시스템 장애는 Outbox 재시도로 복구하며 재고 트랜잭션과 분리합니다.
