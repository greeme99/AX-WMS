# CHECKLIST (core)

## G0 설계

- [x] 사용자 독립 AX-WMS 개발 방향 기록.
- [x] ERP·MES·PP/MRP 현재 재고 책임 조사.
- [x] WMS 소유권·범위·제외 범위 정의.
- [x] Aggregate·상태전이·재고 불변식 설계.
- [x] ERP Shipment Instruction Event 후보 작성.
- [x] OpenAPI 3.1 후보 작성.
- [x] E2E 시나리오 작성.
- [x] G0 승인 체크리스트 작성.

## G0 승인

- [x] Claude·ERP의 출하지시 계약 승인.
- [x] Claude·MES의 Custody Point 승인.
- [x] Claude·QMS의 Hold·Release 책임 승인.
- [~] Lot·Serial·FEFO/FIFO는 G1 정책 파라미터 확인 대상으로 이월.
- [x] 중앙 WMS Event 선택 필드 `refType/refId` optional 가산과 WMS Binding 반영.
- [x] Claude 주 책임자의 G0 검수 통과.
- [x] 사용자·Claude의 G0 승인.

## G1 Platform-Native 골격

- [x] G0 승인 후 G1 골격 착수.
- [x] NestJS 앱과 `/api/v1/health` 구성.
- [x] Prisma 6 PostgreSQL `wms` 인프라 스키마 구성.
- [x] OIDC·RBAC Guard와 RFC 9457 오류 응답 구성.
- [x] 쓰기 API 멱등성 기반과 Transactional Outbox 구성.
- [x] 감사로그 기반과 환경설정 검증 구성.
- [x] Prisma 검증·타입체크·단위검증·빌드 증적 기록.

## G2 착수 Gate

- [x] Platform Team이 `com.ax.erp.shipment-instruction.issued.v1`을 중앙 Event Catalog에 등록.
- [x] ERP 발행 Payload가 `contracts/erp-shipment-instruction-event-proposal.yaml`과 정합한지 계약 테스트.
- [ ] Lot·Serial 적용 품목과 FIFO·FEFO 정책 입력 원천 확인.
- [x] G2 출하지시 수신 상태전이와 권한이 ADR-016·ERP V2 계약에 정합.

## G2-1 출하지시 수신 Projection

- [x] OutboundOrder·Line Prisma 모델과 초기 SQL Migration 구성.
- [x] ERP issued·cancelled CloudEvent Envelope와 Payload 런타임 검증.
- [x] Event ID·Business Key·Payload Hash 기반 Inbox 멱등 처리.
- [x] RECEIVED 상태 Version 갱신과 처리 시작 후 갱신·취소 거절.
- [x] 상태변경 감사로그를 Projection 트랜잭션에 원자 기록.
- [x] OIDC 보호 내부 Event Endpoint와 Outbound 조회 API 구성.
- [x] Goods Issue `refType/refId` 중앙 계약 Binding과 Factory 구성.
- [x] Prisma validate·generate, 타입체크, 빌드, 계약·정책 테스트 통과.

## G2-2 재고할당 Gate

- [x] Warehouse·Location Aggregate와 운영상태 구현.
- [x] Goods Receipt 확정→Ledger·Balance·Outbox 원자 처리 구현.
- [x] Stock Ledger·Balance와 `available = onHand - allocated - hold` 불변식 구현.
- [x] NONE 정책 전체·부분 할당과 낙관적 Version 경쟁 차단 구현.
- [ ] Lot 정책 원천과 FIFO·FEFO 정렬키 확정.
- [ ] 부분할당 부족재고 결과 Event 계약을 Platform Team에 제출.
- [x] MDM Active 품목·기준 UOM 소비 Projection과 입고·출하지시 Gate 연결.

## G2-3 Picking·Goods Issue

- [x] Allocation별 pickedQty·issuedQty와 DB 수량 Check 추가.
- [x] Picking 확인과 READY 상태전이 구현.
- [x] Goods Issue 시 Balance onHand·allocated 원자 차감.
- [x] 음수 Ledger와 `goods-issue.recorded.v1` Outbox 원자 생성.
- [x] `refType=SHIPMENT_INSTRUCTION`, `refId=sourceLineId` ERP 상관 검증.
- [x] 개발 DB에서 ALLOCATED→READY→ISSUED 런타임 E2E 통과.
- [x] 개발용 HTTP Relay의 실패 재시도·성공 발행·Production 차단 검증.
- [ ] Platform Broker Adapter로 WMS Outbox를 ERP 내부 Consumer에 전달.
- [ ] ERP 런타임과 승인 Broker를 사용해 Billing Due·수주잔량까지 O2C E2E 검증.

## G2-4 재고실사·조정

- [x] CycleCount·Line과 StockAdjustment 모델·Migration 구성.
- [x] COUNTED 등록 시 현재고 Snapshot 저장과 Balance 미변경 확인.
- [x] Supervisor 승인과 Snapshot 이후 재고변경 충돌 차단.
- [x] 예약·Hold 미만 조정 및 음수재고 차단.
- [x] Balance·Ledger·Outbox·감사로그 원자 반영.
- [x] 0차이 실사의 Event·Ledger 생략.
- [x] 직접 Stock Adjustment Supervisor 전용 API 구현.
- [x] Prisma·타입체크·테스트·빌드와 개발 DB E2E 증적 기록.

## 개발 미리보기 업무 탭

- [x] 좌측 6개 메뉴 실제 탭 전환.
- [x] 입고 등록·확정 테스트 폼 연결.
- [x] 재고 조회 전용 탭 연결.
- [x] 출고 상태별 할당·Picking·출고 버튼 연결.
- [x] Cycle Count와 직접 Adjustment 폼 연결.
- [x] Warehouse·Location 기준정보 폼 연결.
- [x] Production 비활성화 유지와 테스트 통과.
- [~] 실행 HTML·내장 JavaScript 검증 완료. Chrome 자동 제어 미가용으로 사용자 클릭 확인 대기.

## G2-5 재고 Snapshot

- [x] 승인된 `GET /stock/snapshot` 구현.
- [x] 회사·Warehouse·Item 필터 적용.
- [x] `snapshotAt`과 `traceId` 응답.
- [x] onHand·allocated·hold·available 일관 응답.
- [x] 과거 `asOf` 오표현 차단.
- [x] `/stock?availableOnly=true` 계약 정합화.
- [x] Preview 재고 탭 Snapshot 실행 연결.
- [x] 타입체크·테스트·빌드·HTTP E2E 증적.
- [ ] Temporal Allocation·Hold Ledger 승인 후 Historical `asOf` 구현.

## G3-1 운영 Readiness·관측성

- [x] `/health/live` 프로세스 Probe 구현.
- [x] `/health/ready` DB·Outbox 상태 구현.
- [x] DB 장애 HTTP 503 판정.
- [x] Outbox 적체가 불필요한 재시작을 유발하지 않도록 Ready 유지.
- [x] Outbox 반복 경고 Throttling.
- [x] 상태 테스트·타입체크·빌드·HTTP 증적.

## G3-2 멱등성·동시성·복구

- [x] 격리 Runtime DB와 4017 테스트 서버 준비.
- [x] 동일 Key·동일 Body 응답 재생과 단일 재고변경 검증.
- [x] 동일 Key·다른 Body HTTP 409 검증.
- [x] 동시 재고경쟁 단일 성공과 음수재고 방지 검증.
- [x] Outbox 최초 503·attempts 증가·동일 Event 재시도 검증.
- [x] 후속 200·publishedAt 기록 검증.
- [x] 발견 오류 없음 확인과 전체 테스트 통과.
- [x] 런타임 SQL·HTTP 증적 기록.

## G3-3 RBAC·회사경계·감사로그

- [x] 로컬 JWKS와 격리 OIDC WMS 서버 준비.
- [x] 무토큰·위조토큰 HTTP 401 검증.
- [x] viewer·operator·supervisor·admin 역할 계층 검증.
- [x] platform:auditor 읽기 전용 검증.
- [x] JWT company_code 회사경계 조회·쓰기 검증.
- [x] 허용 작업의 actor·action·resource·company 감사로그 검증.
- [x] 거부 요청의 업무·멱등·감사 Side Effect 없음 검증.
- [x] 전체 테스트·타입체크·빌드와 런타임 증적 기록.

## G3-4 ERP↔WMS 실제 O2C E2E

- [x] 전용 DB와 ERP·WMS Migration 준비.
- [x] ERP 4020→WMS 4030 Shipment Instruction Relay 연결.
- [x] WMS 4030→ERP 4020 Goods Issue Relay 연결.
- [x] WMS 100 EA 가용재고 준비.
- [x] ERP 수주 생성·확정과 WMS OutboundOrder 수신 검증.
- [x] WMS 할당·Picking·전량출고 검증.
- [x] ERP 수주 ISSUED·issuedQty 10·잔량 0 검증.
- [x] Billing Due PENDING 10000과 Goods Issue 중복소비 방지 검증.
- [x] Invoice 발행과 Billing Due BILLED 검증.
- [x] 양측 테스트·타입체크·빌드와 E2E 증적 기록.

## G3-5 부분출고·Back Order·복수 Billing Due

- [x] ERP 수주·WMS 할당·Picking 10 EA 준비.
- [x] 1차 Goods Issue 4 EA와 양측 PARTIALLY_ISSUED 검증.
- [x] Back Order 6과 Billing Due 4000 검증.
- [x] 동일 OutboundOrder 2차 Goods Issue 6 EA 검증.
- [x] 필요한 최소 상태 Guard 수정과 회귀 테스트 추가.
- [x] 최종 issuedQty 10·잔량 0·SI COMPLETED 검증.
- [x] Billing Due 4000·6000과 Invoice 10000 검증.
- [x] 과출고 방지·전체 테스트·타입체크·빌드 증적.

## Wave 2 Codex 지원

- [x] C-1 PLM `com.ax.mdm.*` 직접 발행 0건 재확인.
- [x] C-2 PLM 로컬 Event 타입 제거와 중앙 `PLM_EVENT_TYPES` 전환 재확인.
- [x] C-3 QMS 존재하지 않는 CRM Claim Event 참조 제거 재확인.
- [x] P-1 WMS Outbox 실패 재시도·DLQ·주기·배치 운영 지견 회신.
- [x] P-2 Procure-to-Pay 입고 회신 계약 검토.
- [ ] C-1 MDM 내부 API 위임 Adapter는 중앙 API·멱등·재처리 계약 승인 후 구현.
- [ ] WMS 품질처분 실행 Event는 QMS G1 연동 시점까지 보류.

## 2026-07-25 R-4-1 ERP 매입 계상 요건 회신

- [x] 기존 P-2 입고 회신 계약과 C2 단절점 대조.
- [x] PO Line 상관키·GRNI·3-way match 경계와 P2 이월 조건 회신.
- [x] 중앙 Catalog·WMS 제품 코드 무변경 확인.

## 2026-07-26 R-6 Event Archive WMS 배선

- [x] Outbox `archived_at` DDL·Prisma 모델 정합화.
- [x] 업무 릴레이와 독립된 Archive 재시도 배치 구현.
- [x] 실패가 업무 전달 상태와 attempts를 오염시키지 않는 테스트.
- [x] 설정·Readiness·Prisma·타입검사·빌드 검증.
- [x] P-B9 비소비자 원칙을 유지한 Context Notes 기록.

## 2026-07-29 WMS Web Workbench

- [x] `apps/wms-web` Next.js 앱과 WMS API 동일 출처 프록시를 만든다.
- [x] Warehouse·Location·재고 조회와 기존 재고 차원의 입고 확정 화면을 구현한다.
- [x] ERP OutboundOrder의 할당·Picking·Goods Issue 실행 화면을 구현한다.
- [x] 타입 검사·프로덕션 빌드·로컬 Web 및 프록시 응답을 확인한다.
- [x] 변경 사항을 논리 단위 커밋으로 남긴다. `e97e466`

## 2026-07-29 MES 룩앤필 정렬

- [x] MES 기준 헤더·좌측 메뉴·업무 캔버스·KPI 카드 적용.
- [x] WMS 재고·입고·출고 업무 흐름 유지 확인.
- [x] 타입검사·빌드·로컬 화면 확인과 결과 기록.
