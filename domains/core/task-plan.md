# TASK PLAN (core)

## 작업 등급

T1 전략·설계. ERP·MES·PP/MRP의 기존 재고 책임과 독립 WMS의 SSOT 경계를 변경한다.

## G0 계획

1. 기존 재고·출고 구현과 Approved ADR을 대조한다. 검증은 ERP·MES·PP/MRP별 현재 Owner와 목표 Owner 표로 확인한다.
2. 독립 WMS Bounded Context와 Aggregate를 정의한다. 검증은 타 도메인 원본을 포함하지 않는지 확인한다.
3. 재고 Ledger·Balance·입고·출고·조정 상태전이와 불변식을 정의한다. 검증은 음수재고·중복·동시성 시나리오로 확인한다.
4. OpenAPI 3.1과 ERP Shipment Instruction Event 후보를 작성한다. 검증은 YAML 파싱과 계약 필수요소로 확인한다.
5. 입고·출고·실사·MES 인수인계·PP/MRP Snapshot E2E를 작성한다. 검증은 각 흐름의 Owner·입력·출력·실패처리가 명시됐는지 확인한다.
6. G0 승인 체크리스트를 제출한다. 검증은 Claude·사용자 승인 전 G1이 차단됐는지 확인한다.

## G1 계획

1. `AX-Platform/platform/apps/wms`에 NestJS 앱과 환경설정 검증을 구성한다.
2. Prisma 6에 PostgreSQL `wms` 인프라 스키마, Outbox, 소비 Event 멱등성, 요청 멱등성, 감사로그 모델을 구성한다.
3. `@ax/auth` 기반 OIDC·RBAC Guard, RFC 9457 Filter, `/api/v1/health`를 구성한다.
4. DB 기반 쓰기 요청 멱등성, WMS 승인 Event만 받는 Outbox Publisher와 Relay 골격을 구성한다.
5. Prisma validate·generate, 타입체크, 단위검증, 빌드를 실행해 G1 증적을 남긴다.
6. 중앙 Event Catalog는 수정하지 않고 ERP 출하지시 소비 계약 등록을 Platform Team Backlog로 유지한다.

G1 완료 후 G2는 ERP 출하지시 계약의 중앙 등록 상태를 확인한 다음 `shipment-instruction.issued.v1` 소비 수직기능부터 시작한다.

## G1 결과

2026-07-18 G1을 완료했다. 상세 증적은 `g1-implementation-evidence.md`에 기록한다.

## G2 계획과 진행 결과

1. 중앙 ERP Shipment Instruction 계약과 G0 후보 계약을 대조한다.
2. G2-1에서 issued·cancelled Event를 멱등 소비해 OutboundOrder 실행 Projection을 생성하고 조회 API를 제공한다.
3. G2-2에서 Warehouse·Location·Stock Ledger·Balance를 구현하고 전체·부분 할당을 연결한다.
4. G2-3에서 Picking과 Goods Issue를 구현해 `goods-issue.recorded.v1`의 `refType/refId`로 ERP 이행 루프를 닫는다.

2026-07-18 G2-1을 완료했다. ERP issued Line ID는 `sourceLineId`로 보존하고 Goods Issue Factory가 이를 중앙 Payload의 `refId`로 되돌리도록 Binding했다. 상세 증적은 `g2-outbound-receive-evidence.md`에 기록한다.

2026-07-18 G2-2 기본 흐름을 완료했다. Warehouse·Location 생성, Goods Receipt Draft·확정, Stock Ledger·Balance, NONE 정책 전체·부분 할당을 구현했다. FIFO·FEFO는 정책 원천 미확정으로 명시적으로 409 차단한다. 상세 증적은 `g2-inventory-allocation-evidence.md`에 기록한다.

2026-07-18 MDM Item created·updated·deactivated Event 소비 Projection을 추가했다. 입고 생성·확정과 ERP 출하지시 수신은 동일 회사의 ACTIVE 품목 및 기준 UOM이 아니면 409로 거절한다. 개발 DB Migration 003 적용과 런타임 Preview 200 응답을 확인했다.

2026-07-18 G2-3 Picking·Goods Issue를 완료했다. 개발 DB에서 입고 100 EA, 할당·Picking·출고 20 EA를 실행해 Outbound ISSUED, onHand 80, allocated 0을 확인했다. Outbox refId는 ERP sourceLineId와 일치한다. 실제 ERP 전달은 Broker Adapter 선정·연결 후 통합 E2E로 검증한다.

2026-07-18 Broker 승인 전 통합 검증을 위한 WMS 전용 개발 HTTP Outbox Relay를 추가했다. 실패 시 미발행 유지·재시도와 성공 시 발행 완료를 테스트했으며 운영 환경에서는 설정 단계에서 차단한다. ERP 소스와 중앙 공통 패키지는 변경하지 않았다. 실제 ERP 런타임과 승인 Broker Adapter 통합은 별도 Gate로 유지한다.

## G2-4 재고실사·조정 계획

ERP 런타임이 준비될 때까지 독립적으로 진행 가능한 재고통제 수직기능을 구현한다.

1. CycleCount·Line과 StockAdjustment 영속 모델 및 Migration 005를 구성한다.
2. 실사 등록 시 현재고 Snapshot을 저장하고 실제 재고는 변경하지 않는다.
3. `wms:supervisor` 승인 시 Snapshot 이후 재고변경 여부와 예약·Hold 하한을 검증한다.
4. 차이를 Balance·Adjustment Ledger·`stock.adjusted.v1` Outbox·감사로그에 원자 반영한다.
5. 직접 재고조정도 Supervisor 전용으로 제공하되 기존 Balance만 대상으로 하고 음수재고를 금지한다.
6. 계약·권한·동시성·0차이 Event 생략 테스트와 개발 DB 런타임 E2E 증적을 기록한다.

2026-07-18 G2-4를 완료했다. 실사 80→78 승인, 0차이 생략, Snapshot 이후 재고변경 충돌, 음수재고 및 예약·Hold 하한 차단을 개발 DB와 HTTP로 검증했다. 상세 증적은 `g2-inventory-control-evidence.md`에 기록한다.

## 개발 미리보기 업무 탭 계획

Unified Portal Shell을 대체하지 않는 개발 테스트 화면으로 한정해 현재 구현된 API를 메뉴별로 연결한다.

1. 좌측 메뉴를 실제 탭 전환으로 변경한다.
2. 입고 관리에서 기존 ACTIVE 품목을 선택해 Draft 생성·확정을 실행한다.
3. 재고 현황과 출고 실행에서 최신 데이터 조회 및 상태별 할당·Picking·출고를 제공한다.
4. 실사·조정에서 Cycle Count 승인과 Supervisor 직접 조정을 실행한다.
5. 기준정보에서 Warehouse·Location 생성과 현황 조회를 제공한다.
6. Production 비활성화, API 오류 표시, 회귀 테스트와 브라우저 클릭 검증을 수행한다.

2026-07-18 개발 미리보기 업무 탭을 구현했다. 현재 승인된 WMS API만 연결했고 실사·조정 확인창과 내장 JavaScript 회귀 테스트를 추가했다. 상세 증적은 `preview-work-tabs-evidence.md`에 기록한다.

## G2-5 PP/MRP·ERP 재고 Snapshot 계획

1. G0 OpenAPI의 `GET /stock/snapshot` 계약을 구현한다.
2. Warehouse·Item 조건과 OIDC 회사 경계를 적용한다.
3. 응답에 서버 `snapshotAt`과 요청 `X-Trace-Id` 또는 생성 Trace ID를 포함한다.
4. 현재 Balance 한 번의 조회에서 onHand, allocated, hold, available을 반환한다.
5. Allocation·Hold 이력 원장이 없는 상태에서 과거 `asOf`를 현재 값으로 위장하지 않고 명시적으로 차단한다.
6. `/stock`의 승인 `availableOnly` 필터 누락도 함께 정합화한다.
7. 계약 테스트와 개발 DB HTTP E2E 증적을 기록한다.

2026-07-18 G2-5 현시점 재고 Snapshot을 완료했다. 요청 Trace ID 보존, Warehouse·Item 필터, availableOnly와 과거 asOf 명시 차단을 HTTP로 검증했다. 상세 증적은 `g2-stock-snapshot-evidence.md`에 기록한다.

## G3-1 운영 Readiness·Outbox 관측성 계획

1. 기존 `/health` 호환성을 유지하고 `/health/live`와 `/health/ready`를 추가한다.
2. Readiness에서 PostgreSQL 연결과 Outbox pending·최고 attempts·최초 대기시각을 조회한다.
3. DB 장애만 HTTP 503으로 판정하고 Broker 적체는 복구 가능한 운영상태로 노출한다.
4. Outbox `log` Transport의 반복 경고를 상태 변화 또는 60초 주기로 제한한다.
5. 운영 Endpoint는 도메인 API가 아닌 WMS 앱 내부 Probe로 유지하며 공통 packages는 수정하지 않는다.
6. 실패·회복·적체 상태 테스트와 HTTP 증적을 기록한다.

2026-07-18 G3-1 운영 Probe와 Outbox 관측성을 완료했다. 기존 Health, Liveness, Readiness HTTP 200과 Outbox pending 10 상태의 Ready 유지를 확인했다. 상세 증적은 `g3-readiness-observability-evidence.md`에 기록한다.

## G3-2 멱등성·동시성·복구 런타임 계획

1. 기존 개발 DB와 분리된 `ax_wms_g3_runtime` DB에 Migration 001~005를 순서대로 적용한다.
2. 동일 Idempotency-Key·동일 Body 재전송이 같은 응답을 반환하고 재고·Ledger를 한 번만 변경하는지 검증한다.
3. 동일 Key·다른 Body가 HTTP 409인지 검증한다.
4. 동일 재고에 서로 다른 Key로 동시 차감해 하나만 성공하고 음수재고가 없는지 검증한다.
5. Goods Issue Outbox를 Mock ERP Consumer에 전달해 최초 HTTP 503 후 같은 Event ID 재시도와 200 발행 완료를 검증한다.
6. 발견되는 5xx 동시성 오류는 RFC 9457 409 재시도 계약으로 수정한다.
7. 원본 4016 개발 DB와 ERP·공통 packages는 변경하지 않는다.

2026-07-18 G3-2 런타임 검증을 완료했다. 동일 Key 재전송은 같은 응답을 재생하고 다른 Body는 409로 차단했다. 100 EA에 대한 동시 `-70` 조정은 한 건만 성공해 최종 30 EA를 유지했다. Goods Issue Outbox는 Mock ERP의 최초 503 뒤 같은 Event ID로 재시도해 후속 200에서 발행 완료됐다. 상세 증적은 `g3-idempotency-concurrency-recovery-evidence.md`에 기록한다.

## G3-3 RBAC·회사경계·감사로그 런타임 계획

1. 로컬 JWKS로 서명한 표준 AX JWT를 사용하고 `AUTH_MODE=oidc` 격리 서버에서 인증을 검증한다.
2. 무토큰·위조토큰은 401, viewer의 쓰기는 403, 역할 계층별 허용 Endpoint는 2xx인지 확인한다.
3. `platform:auditor`는 읽기만 허용되고 쓰기는 403인지 확인한다.
4. company_code가 다른 JWT로 타 회사 Warehouse·Stock·업무문서를 조회하거나 변경할 수 없는지 검증한다.
5. 허용된 생성·확정·조정의 audit_logs가 JWT sub, action, resource, company_code를 정확히 보존하는지 SQL로 대조한다.
6. 거부 요청이 Idempotency Record나 업무·감사 데이터를 생성하지 않는지 확인한다.
7. 기존 4016 개발 DB, AX-IAM·Keycloak, 공통 auth package는 변경하지 않는다.

2026-07-18 G3-3 런타임 검증을 완료했다. 실제 RSA JWKS 서명검증에서 무토큰·위조토큰 401, 역할 부족 403, auditor 읽기 전용, 회사 간 조회 0건과 문서 접근 404를 확인했다. 허용 작업 6건의 actor·action·resource·company 감사로그가 JWT와 Event 원천에 일치했고 거부 요청은 업무·멱등·도메인 감사 Side Effect를 만들지 않았다. 상세 증적은 `g3-rbac-company-audit-evidence.md`에 기록한다.

## G3-4 ERP↔WMS 실제 Order-to-Cash E2E 계획

1. 전용 `ax_erp_wms_e2e` DB에 승인 ERP 001~004와 WMS 001~005 Migration을 적용한다.
2. ERP 4020은 shipment-instruction Event를 WMS 4030의 실제 issued Endpoint로 전달하도록 설정한다.
3. WMS 4030은 goods-issue Event를 ERP 4020 내부 Consumer로 전달하도록 설정한다.
4. WMS Warehouse·Location·MDM Item Projection과 100 EA 재고를 승인 API·Event로 준비한다.
5. ERP 고객·수주 10 EA를 생성·확정하고 Outbox Relay가 WMS OutboundOrder를 만드는지 확인한다.
6. WMS에서 전량 할당·Picking·Goods Issue 후 ERP가 수주 ISSUED, issuedQty 10, 잔량 0과 PENDING Billing Due 10000을 만드는지 확인한다.
7. 동일 Goods Issue Event 재전송이 `{applied:false}`이고 Billing Due가 중복되지 않는지 확인한다.
8. Invoice 발행 후 Billing Due BILLED와 Invoice 총액 10000을 확인하고 양측 DB는 증적 조회만 수행한다.
9. 제품 소스·공통 packages·기존 개발 DB는 변경하지 않는다.

2026-07-18 G3-4 ERP↔WMS 실제 O2C E2E를 완료했다. ERP 수주 10 EA 확정 Event가 WMS OutboundOrder로 전달됐고, WMS 전량 할당·Picking·Goods Issue가 ERP에 돌아가 수주 ISSUED, SI COMPLETED, issuedQty 10, 잔량 0과 Billing Due 10000을 만들었다. 동일 Goods Issue 재전송은 `{applied:false}`였고 Invoice `INV-00000001`, AR·매출인식까지 확인했다. 상세 증적과 통합 하네스 발견사항은 `g3-erp-wms-o2c-e2e-evidence.md`에 기록한다.

## G3-5 부분출고·Back Order·복수 Billing Due E2E 계획

1. ERP 수주 10 EA와 WMS 할당·Picking 10 EA를 준비한다.
2. WMS가 1차 4 EA Goods Issue 후 `PARTIALLY_ISSUED`가 되고 ERP 수주·SI도 부분출고 상태인지 확인한다.
3. 1차 시점 issuedQty 4, Back Order 잔량 6, Billing Due 4000을 확인한다.
4. 동일 OutboundOrder에서 이미 Picking된 잔량 6 EA를 2차 Goods Issue할 수 있어야 한다.
5. 현재 READY 전용 Guard가 2차 출고를 차단하면 `PARTIALLY_ISSUED` 재출고만 최소 가산하고 회귀 테스트를 추가한다.
6. 2차 출고 후 ERP 수주 ISSUED, SI COMPLETED, issuedQty 10, 잔량 0을 확인한다.
7. 독립 Goods Issue Event 두 건과 Billing Due 4000·6000 두 건, Invoice 합계 10000을 검증한다.
8. 과출고·미Picking 출고 방지와 기존 전량출고 계약은 유지한다.

2026-07-18 G3-5 부분출고 E2E를 완료했다. READY 전용 Goods Issue Guard가 후속 출고를 막는 문제를 테스트로 재현하고 PARTIALLY_ISSUED의 Picking 잔량 출고만 최소 가산했다. 1차 4 EA 후 양측 PARTIALLY_ISSUED·Back Order 6·Due 4000, 2차 6 EA 후 ISSUED·잔량 0·Due 6000을 확인했으며 Invoice 합계는 10000이다. 상세 증적은 `g3-partial-shipment-backorder-evidence.md`에 기록한다.

## 2026-07-25 R-4-1 ERP 매입 계상 요건 회신 계획

1. 기존 P-2 입고 회신 계약과 21 대장의 C2 단절점을 대조한다. 검증은 ERP PO Line 상관키와 WMS 입고 원장이 구분되는 것으로 한다.
2. 실물 입고, 회계재고·GRNI, 공급사 Invoice·AP 확정의 경계를 명시한다. 검증은 실물 입고 Event만으로 AP를 확정하지 않는 것으로 한다.
3. P2 이월·중앙 계약 승인·WMS 데이터 확장 전제와 함께 Context Notes에 회신한다. 검증은 Event Catalog와 WMS 제품 코드 변경이 없는 것으로 한다.

## 2026-07-26 R-6 Event Archive WMS 배선 계획

1. `wms.outbox`에 `archived_at`과 조회 인덱스를 추가하고 Prisma 모델을 정합화한다. 검증은 Prisma validate와 SQL 멱등성으로 한다.
2. 기존 Goods Issue 업무 릴레이와 분리된 아카이브 배치를 구성한다. 검증은 Archive 실패가 `published_at`·`attempts`를 바꾸지 않는 것으로 한다.
3. `ARCHIVE_URL` 기동 검증과 Readiness 관측값을 추가한다. 검증은 production URL 누락 거부와 아카이브 적체 노출로 한다.
4. 회귀 테스트·타입검사·빌드를 실행하고, P-B9상 Archive를 소비자로 기록하지 않는다.

## 2026-07-29 WMS Web Workbench 계획

1. `apps/wms-web`에 WMS API 4030을 사용하는 독립 Next.js Workbench를 신설한다. 기존 NestJS 개발 미리보기와 WMS 도메인 API는 변경하지 않는다.
2. Next.js 동일 출처 프록시를 통해 고정된 WMS API만 호출한다. Bearer 토큰은 브라우저 `sessionStorage`에만 보관하고 서버·저장소에 비밀을 두지 않는다.
3. Warehouse·Location·실물재고 조회, 기존 재고 차원의 입고 생성·확정, ERP가 생성한 OutboundOrder의 할당·Picking·Goods Issue를 제공한다.
4. ERP 출하지시와 MDM 품목 Event를 화면에서 직접 만들지 않는다. 외부 원본은 기존 승인 Consumer가 만든 Projection만 조회·실행한다.
5. PLM Web과 같은 Next 16.2.10·React 19.2.4·Tailwind 4를 사용한다. TypeScript 검사·프로덕션 빌드·로컬 Web과 프록시 응답을 검증한다.

## 2026-07-29 MES 룩앤필 정렬 계획

1. 제공된 MES 화면을 기준으로 2단 네이비 헤더, 좌측 WMS 메뉴, 밝은 업무 캔버스와 상태 KPI 카드를 적용한다. 검증은 재고·입고·출고 API 호출과 토큰 보관이 변하지 않는 것으로 한다.
2. 플랫폼 공용 패키지 없이 WMS Web 컴포넌트와 CSS만 수정한다. 검증은 TypeScript strict·Next.js build·로컬 화면 확인으로 한다.
