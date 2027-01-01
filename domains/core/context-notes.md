# CONTEXT NOTES (core)

작업 중 결정과 근거를 append한다. (전역 CLAUDE.md §7)

## 2026-07-18. 독립 AX-WMS G0 착수

- 사용자가 독립 AX-WMS 개발을 확정했다. ERP 내장형 비교는 ERP·Claude가 별도로 판단한다.
- ADR-011에 따라 WMS를 실물재고·로케이션·입출고 SSOT로 유지한다.
- PP/MRP `InventoryTx`는 계획용 과도기 입력, MES `InventoryStock/StockMovement`는 현장 운영 View로 재정의할 필요가 있다. 실제 수렴은 Claude 승인 후 별도 계획한다.
- AX-OMS 중지에 따라 WMS 출하지시 원천은 ERP로 변경될 가능성이 높다. `com.ax.erp.shipment-instruction.issued.v1`을 계약 후보로만 작성했다.
- 기존 WMS 발행 Event 3종은 중앙 Catalog에 등록돼 있어 명칭을 변경하지 않는다.
- 음수재고 금지, Ledger append-only, 쓰기 멱등성, Transactional Outbox를 G0 불변식으로 제안한다.

## 2026-07-18. G0 경계 승인과 G1 착수

- Claude 주 책임자의 ADR-016 Baseline과 사용자 최종 경계 승인을 확인했다.
- G1 변경 범위를 `AX-Platform/platform/apps/wms`로 제한한다.
- `AX-Platform/platform/packages`와 중앙 Event Catalog는 수정하지 않는다.
- ERP 출하지시 Event는 승인된 후보 계약을 앱 외부 G0 문서에 유지하고 Platform Team의 중앙 등록 전까지 런타임 Consumer를 구현하지 않는다.

## 2026-07-18. G1 Platform-Native 골격 완료

- NestJS, Prisma 6, PostgreSQL `wms` 스키마, OIDC·RBAC, RFC 9457, DB 멱등 선점, Transactional Outbox, 감사로그, Health API 골격을 `apps/wms`에 구현했다.
- 중앙 `@ax/event-schema` 소스는 수정하지 않았고 기존 패키지 선언 산출물만 표준 빌드했다.
- Prisma validate·generate, TypeScript typecheck, 정적 계약 테스트 4건, NestJS build가 모두 통과했다.
- 저장소가 지정한 pnpm 9 자동 전환 바이너리가 로컬에 없어 설치된 pnpm 10.4.1을 `manage-package-manager-versions=false`로 사용했다. 잠금파일은 생성하지 않았다.
- G2는 ERP 출하지시 Event 중앙 등록과 Payload 계약 검증을 착수 조건으로 유지한다.

## 2026-07-18 [반영 요청 — Platform Team/ERP → WMS] goods-issue 상관 필드

ERP Core V2의 Order-to-Cash 이행 루프가 WMS 출고완료를 소비해 수주 잔량·상태를 갱신한다. 이를 위해 중앙 Catalog(`@ax/event-schema` v0.4.0)에서 `com.ax.wms.goods-issue.recorded.v1` 페이로드에 optional 필드를 가산했다(하위호환).

- `refType?: 'SHIPMENT_INSTRUCTION'`
- `refId?: string` — ERP 출하지시 라인 id(`shipmentInstructionLineId`)

**요청.** WMS가 ERP 출하지시(`com.ax.erp.shipment-instruction.issued.v1`)를 이행해 출고를 확정할 때, 그 goods-issue를 발행하며 `refType='SHIPMENT_INSTRUCTION'`과 `refId`=수신한 출하지시 라인의 `lineId`를 채워 발행할 것. ERP는 발행 이벤트의 `lineId`를 자신의 SI 라인 id와 동일하게 내보내므로, 그 값을 그대로 `refId`로 되돌리면 된다.

- **하위호환.** 필드 미기입 시 ERP는 해당 출고를 주문 이행과 무관한 것으로 간주(무시)하므로 기존 흐름은 깨지지 않는다.
- **근거.** 06 ADR-016, ERP V2(`apps/erp` fulfillment). context.md 미결 "중앙 WMS Event v1 선택 필드 확장 방식"의 확정안(optional 필드 가산).
- **수신처.** ERP 내부 엔드포인트 `POST /api/v1/internal/events/wms-goods-issue`(브로커/릴레이 전달). 멱등은 Event id Inbox로 보장.

## 2026-07-18. G2-1 반영 완료와 Goods Issue Binding

- 중앙 ERP `shipment-instruction.issued/cancelled.v1` 등록과 ERP V2의 출하지시 원본 영속화를 확인하고 WMS 런타임 Consumer를 구현했다.
- WMS는 ERP Event의 `lineId`를 `OutboundOrderLine.sourceLineId`에 보존한다. WMS 내부 Line ID와 구분해 ERP 상관키가 변하지 않게 했다.
- `GoodsIssueEventFactory.fromShipmentInstruction()`이 중앙 `GoodsIssuePayload`의 `refType='SHIPMENT_INSTRUCTION'`, `refId=sourceLineId`, `refDoc=shipmentInstructionNo`를 강제한다.
- Binding 계약은 `contracts/wms-goods-issue-event-binding.yaml`에 등록했다. 실제 Outbox 발행은 G2-3 Goods Issue 트랜잭션에서 이 Factory를 사용한다.
- Event ID·Business Key·Payload Hash Inbox, Version 전이, OIDC 내부 Endpoint, 회사별 조회, 감사로그를 구현했다.
- Prisma validate·generate, TypeScript typecheck, NestJS build와 계약·정책 테스트를 통과했다.

## 2026-07-18. G2-2 기본 재고할당 완료

- Warehouse·Location SSOT와 회사 경계 API를 구현했다. 생성은 `wms:admin`, 입고·할당은 `wms:operator` 이상을 요구한다.
- Goods Receipt 확정 시 Balance 증가, append-only Ledger, `goods-receipt.recorded.v1` Outbox, 감사로그를 Serializable 트랜잭션에 기록한다.
- Stock Balance는 `warehouse + location + item + lot + uom` 유일 차원이며 `available = onHand - allocated - hold`를 계산한다.
- Outbound Allocation은 Location Code 순서로 가용수량을 예약하며 Balance Version 경쟁 시 409로 재시도를 요구한다. 부족재고는 allowPartial 설정에 따라 전체 Rollback 또는 PARTIALLY_ALLOCATED로 처리한다.
- 품목 정책 원천이 확정되지 않았으므로 `lotPolicy=NONE`만 허용하고 FIFO·FEFO는 409로 차단한다.
- MDM Active 품목·기준 UOM 검증은 아직 연결되지 않아 실제 Migration·운영 승격 전에 필수 Gate로 남긴다.

## 2026-07-18. Chrome 개발 미리보기 추가

- Health JSON을 업무화면으로 오인하지 않도록 `/api/v1/preview`에 개발 전용 WMS 운영 미리보기를 추가했다.
- 창고·Location·Stock·Outbound 현황을 API에서 조회하며 샘플 버튼으로 입고 100 EA → ERP 출하지시 20 EA → 할당 흐름을 실행한다.
- Unified Portal 대체물이 아니며 `NODE_ENV=production`에서는 404로 차단한다.
- TypeScript typecheck, NestJS build와 전체 테스트 13건이 통과했다.

## 2026-07-18. MDM Active 품목·UOM Gate 완료

- 중앙 `item.created/updated/deactivated.v1`을 `ItemReference` 읽기 Projection으로 멱등 소비한다.
- Event ID·Business Key·Payload Hash 결합으로 Event ID 재사용을 차단하고 상태변경 감사로그를 같은 트랜잭션에 기록한다.
- Goods Receipt 생성·확정과 ERP Shipment Instruction 수신 시 동일 회사 ACTIVE 품목과 기준 UOM을 검증한다.
- Preview 샘플도 임의 품목을 직접 사용하지 않고 MDM Item Event를 먼저 수신한다.
- 개발 DB `ax-postgres-wms`에 Migration 003을 적용했고 Health·Preview HTTP 200과 전체 테스트 14건 통과를 확인했다.

## 2026-07-18. G2-3 Picking·Goods Issue 런타임 통과

- StockAllocation에 pickedQty·issuedQty를 추가하고 `issued <= picked <= allocated quantity`를 DB Check로 강제했다.
- Picking은 Allocation Location과 수량을 검증해 READY로 전이한다. Serial 정책 미확정 상태에서는 Serial Picking을 차단한다.
- Goods Issue는 Balance onHand·allocated 차감, Allocation·Outbound Line 진행수량, 음수 Ledger, 감사로그, Outbox를 Serializable 트랜잭션으로 처리한다.
- 개발 DB E2E 결과는 Outbound `ALLOCATED → READY → ISSUED`, onHand `100 → 80`, allocated `20 → 0`, available `80`이다.
- Outbox `com.ax.wms.goods-issue.recorded.v1`의 refType은 SHIPMENT_INSTRUCTION이고 refId는 ERP sourceLineId와 일치했다.
- 중앙 Broker가 아직 없으므로 Outbox→ERP 내부 Endpoint 전달은 미완료다. 직접 DB·HTTP 우회 전달은 구현하지 않는다.

## 2026-07-18. 개발용 HTTP Outbox Relay 검증

- Platform Broker Adapter 미확정 상태에서 E2E 결선만 검증할 수 있도록 WMS 앱 내부에 개발 전용 HTTP Transport를 추가했다.
- 기본 `log` Transport는 Outbox를 대기 상태로 유지한다. `http` Transport는 `goods-issue.recorded.v1`만 ERP 내부 Consumer로 전달한다.
- HTTP 2xx에서만 `publishedAt`을 기록하고 실패 시 `attempts`를 증가시켜 같은 Event ID로 재시도한다. ERP Inbox의 멱등 소비 계약을 전제로 한다.
- `NODE_ENV=production`에서는 HTTP Transport를 설정 단계에서 차단한다. 운영 Broker를 우회하거나 대체하지 않는다.
- 503 실패 후 200 성공 재시도 기능 테스트를 포함한 전체 17건이 통과했다.
- ERP Health `127.0.0.1:4020`는 연결 거부 상태였다. ERP 소스·DB를 변경하지 않았으며 실제 Billing Due와 수주잔량 반영 검증은 ERP 런타임 및 승인 Broker 연결 후 수행한다.

## 2026-07-18. G2-4 재고실사·조정 착수

- Claude 토큰 제약으로 ERP 런타임 연동 E2E는 KST 17시 이후로 보류했다.
- ERP 없이 진행 가능한 승인 범위에서 Cycle Count와 Stock Adjustment를 다음 수직기능으로 선정했다.
- 실사 등록은 현재고 Snapshot만 저장하고 승인 전 Balance를 변경하지 않는다.
- 승인 시 Snapshot 이후 재고가 바뀌었으면 덮어쓰지 않고 409로 재실사를 요구한다.
- 조정 후 onHand가 allocated와 hold 합계보다 작아지는 경우를 차단해 기존 출고예약과 품질 Hold를 훼손하지 않는다.
- 0차이는 POSTED와 감사로그만 기록하고 Ledger와 `stock.adjusted.v1` Event는 생성하지 않는다.

## 2026-07-18. G2-4 재고실사·조정 완료

- CycleCount·Line과 StockAdjustment 모델 및 Migration 005를 구현하고 개발 DB에 적용했다.
- 실사 80→78 등록 직후 Balance 80 유지, 승인 후 Balance 78·Ledger -2·Adjustment 1건·`stock.adjusted.v1` 1건을 확인했다.
- 0차이 실사는 POSTED로 종료됐고 Ledger와 Adjustment가 각각 0건임을 확인했다.
- Snapshot 이후 직접 조정으로 재고를 변경한 뒤 기존 실사 승인이 409로 차단되는 것을 확인했다.
- 음수재고 조정과 onHand가 allocated+hold 아래로 내려가는 조정이 각각 409로 차단됐다.
- Prisma validate·generate, TypeScript typecheck, NestJS build와 전체 테스트 18건이 통과했다.
- ERP 런타임 E2E는 사용자 결정에 따라 KST 17시 이후 후속 작업으로 유지한다.

## 2026-07-18. 개발 루트 미리보기 연결

- 브라우저가 `http://127.0.0.1:4016/`을 열 때 API Global Prefix 때문에 `Cannot GET /` 404가 발생하는 문제를 수정했다.
- 개발환경의 GET `/`만 `/api/v1/preview`로 302 이동시킨다. Production에서는 루트와 Preview를 계속 노출하지 않는다.
- 전체 테스트 18건과 타입체크가 통과했고 실제 GET `/`의 302 Location 및 최종 Preview HTML 200을 확인했다.

## 2026-07-18. 개발 미리보기 업무 탭 착수

- 사용자가 좌측 메뉴가 비활성인 현재 화면을 확인하고 기능별 개발 테스트 화면 구성을 요청했다.
- 독립 운영 프런트엔드를 만들지 않는 원칙은 유지한다. NestJS `/preview` 내부의 개발 전용 테스트 하네스만 확장한다.
- 새 API를 추측해 추가하지 않고 현재 승인·구현된 Warehouse, Location, Goods Receipt, Stock, Outbound, Cycle Count, Adjustment API만 연결한다.

## 2026-07-18. 개발 미리보기 업무 탭 구현 완료

- 좌측 6개 메뉴를 실제 View 전환으로 변경하고 입고, 재고, 출고, 실사·조정, 기준정보 API를 연결했다.
- 최초 빌드 후 실행 HTML JavaScript 구문검증에서 동적 출고 버튼의 따옴표 오류를 발견했고 `data-*` 속성 전달 방식으로 수정했다.
- 같은 유형의 회귀를 막기 위해 빌드된 Preview HTML의 내장 JavaScript와 6개 View·Action 존재를 자동 테스트에 추가했다.
- 실사수량은 선택 현재고를 기본값으로 채우고 차이조정과 직접조정 전에 사용자 확인창을 요구한다.
- TypeScript typecheck, NestJS build와 전체 테스트 19건이 통과했고 실행 HTML 최종 구문도 통과했다.
- Chrome 자동 제어 연결은 이 세션에서 가용하지 않았다. 서버는 최종 빌드로 4016 포트에 기동했으며 실제 클릭은 사용자 새로고침 확인 대상으로 남긴다.

## 2026-07-18. G2-5 재고 Snapshot 착수

- G0 OpenAPI와 E2E-WMS-008에 `GET /stock/snapshot`이 이미 승인됐지만 앱 구현이 누락된 것을 확인했다.
- 현재 Snapshot은 StockBalance 단일 조회의 현시점 결과로 제공하고 `snapshotAt`과 Trace ID를 반환한다.
- 과거 `asOf`의 onHand는 Ledger로 일부 복원할 수 있어도 allocated·hold의 시간 이력이 없어 정확한 available을 재현할 수 없다. 오정보 방지를 위해 과거 `asOf`는 temporal allocation·hold ledger 승인 전까지 차단한다.
- 일반 `/stock` 계약의 `availableOnly`도 DTO와 응답 필터에 반영한다.

## 2026-07-18. G2-5 현시점 재고 Snapshot 완료

- 승인된 `GET /stock/snapshot`에 회사·Warehouse·Item 경계와 `snapshotAt`·`traceId`를 구현했다.
- 요청 `X-Trace-Id=ppmrp-plan-run-20260718-01`이 응답에 보존되고 단일 품목 onHand 80, allocated 0, hold 0, available 80이 반환되는 것을 확인했다.
- 과거 asOf는 allocation·hold 시간 이력 부재를 설명하는 RFC 9457 HTTP 409로 종료됐다.
- `/stock?availableOnly=true`가 가용재고만 반환하도록 승인 계약 누락을 보완했다.
- Preview 재고 탭에 계획용 Snapshot 생성과 결과 표시를 연결했다.
- TypeScript typecheck, NestJS build와 전체 테스트 20건이 통과했다. AX-PP_MRP와 중앙 packages는 변경하지 않았다.

## 2026-07-18. G3-1 운영 Readiness·Outbox 관측성 착수

- Gate 6의 가용성·운영 모니터링 준비 기준을 다음 독립 작업으로 선정했다.
- 다른 Platform 앱에는 readiness 구현이 아직 없어 공통 표준을 추측하지 않고 WMS 앱 내부 Probe로 한정한다.
- Outbox 적체는 Transactional Outbox의 복구 대상이며 서비스 재시작으로 해결되지 않는다. DB 연결만 readiness 실패로 판정하고 적체 수치·최초 대기시각·재시도 최고값은 관측정보로 제공한다.
- 현재 `log` Transport가 2초마다 같은 적체 경고를 출력하므로 상태 변화 또는 60초 경과 시에만 기록하도록 제한한다.

## 2026-07-18. G3-1 운영 Readiness·Outbox 관측성 완료

- 기존 `/health`를 유지하고 `/health/live`와 `/health/ready`를 추가했다.
- 실제 HTTP에서 Health `ok`, Liveness `alive`, Readiness `ready`와 Database `up`을 확인했다.
- 승인 Broker 대기 Outbox 10건과 최초 대기시각, 최고 attempts 0이 Readiness에 표시됐다. 적체만으로 서비스 재시작을 유발하지 않는다.
- DB 장애 Mock은 HTTP 503 `not_ready`로 판정됐다.
- log Transport의 동일 pending 경고는 최초 1회만 출력되고 2초마다 반복되지 않았다.
- TypeScript typecheck, NestJS build와 전체 테스트 22건이 통과했다.

## 2026-07-18. G3-2 멱등성·동시성·복구 런타임 착수

- 기존 4016 개발 데이터와 격리된 `ax_wms_g3_runtime` DB와 4017 서버를 사용한다.
- 멱등 재전송은 응답 동일성뿐 아니라 StockBalance·Adjustment·Ledger 건수를 SQL로 대조한다.
- 동시 재고경쟁은 100 EA에 -70 요청 두 건을 동시에 실행해 한 건만 성공해야 한다.
- Outbox 복구는 Mock ERP가 최초 503, 후속 200을 반환하게 하고 attempts·publishedAt·Event ID를 대조한다.
- 테스트 범위는 WMS 소유 DB와 앱 프로세스에 한정하며 ERP 런타임과 공통 packages는 변경하지 않는다.

## 2026-07-18. G3-2 멱등성·동시성·복구 런타임 완료

- 격리 DB `ax_wms_g3_runtime`에 Migration 001~005를 적용하고 4017 WMS에서 검증했다.
- 동일 Key·Body 재전송은 동일 Adjustment ID와 HTTP 201을 재생했고 재고는 한 번만 100→105로 변경됐다. 동일 Key·다른 Body는 HTTP 409였다.
- 100 EA에 `-70` 동시 요청 두 건은 HTTP 201과 409로 나뉘고 최종재고 30을 유지했다. 5xx 오류는 발견되지 않았다.
- 실제 Goods Issue Event는 Mock ERP 최초 503에서 attempts 1로 남은 뒤 같은 Event ID로 재전송돼 후속 200에서 publishedAt이 기록됐다.
- Goods Issue Payload의 optional `refType=SHIPMENT_INSTRUCTION`, `refId=ERP sourceLineId`도 재시도 전후 유지됐다.
- 전체 테스트 22건, 타입체크, 빌드가 통과했다. 격리 프로세스는 종료했고 기존 4016 서버는 유지했다.

## 2026-07-18. G3-3 RBAC·회사경계·감사로그 런타임 착수

- dual 개발모드는 무토큰 요청의 역할·회사경계를 의도적으로 생략하므로 보안 검증에는 사용하지 않는다.
- AX 공통 auth package를 수정하거나 Keycloak을 구성하지 않고, 동일 JWKS 계약을 제공하는 로컬 Issuer와 서명 JWT로 `AUTH_MODE=oidc` Guard 전체를 실행한다.
- 역할 검증은 viewer 읽기, operator 일반 쓰기, supervisor 실사 승인·직접조정, admin Warehouse·Location 생성의 최소권한으로 구성한다.
- `platform:auditor`는 Guard 계약에 따라 GET만 허용하고 POST는 거부해야 한다.
- 허용 요청의 도메인 감사로그와 거부 요청의 무변경을 SQL로 대조한다. 중앙 IAM 감사 Event 확장은 이번 WMS 범위에 포함하지 않는다.

## 2026-07-18. G3-3 RBAC·회사경계·감사로그 런타임 완료

- 로컬 RSA JWKS와 역할별 AX JWT를 사용해 `AUTH_MODE=oidc` 4019 서버에서 실제 `@ax/auth` 검증을 실행했다.
- 무토큰·서명변조는 401, viewer·operator·auditor의 권한 밖 쓰기는 403이었다. operator 입고와 supervisor 조정, admin 기준정보 생성은 허용됐다.
- company 2000 JWT에서는 company 1000 Warehouse·Stock이 0건이고 Receipt·Location 직접 접근은 404였다. Body 회사코드 위조도 403으로 차단됐다.
- audit_logs 6건의 actor는 g3-admin, g3-operator, g3-supervisor와 event:/domains/mdm으로 업무 실행 주체에 일치했다.
- 거부 요청은 업무행, PENDING Idempotency Record, 도메인 감사로그를 만들지 않았다. 접근거부 중앙 IAM 감사 Event는 Platform 통합 Gate로 유지한다.
- 전체 테스트 22건, 타입체크, 빌드가 통과했다. 4019·4100은 종료했고 기존 4016 서버는 유지했다.

## 2026-07-18. G3-4 ERP↔WMS 실제 O2C E2E 착수

- Claude 측 ERP 구현과 Project_document 14 통합 계약은 준비됐지만 점검 시 ERP 4020과 WMS 4016은 미기동이고 준비 PostgreSQL에는 ERP 스키마가 없었다.
- 기존 개발 DB를 오염시키지 않도록 `ax_erp_wms_e2e` 전용 DB에서 ERP·WMS 스키마를 함께 사용하되 런타임 간 상호작용은 HTTP API·Event로만 수행한다.
- 계약 문서의 WMS 예시 Endpoint `/erp-shipment-instruction`은 현재 승인 구현의 `/erp-shipment-instruction-issued`와 다르므로 ERP Relay Map은 실제 중앙 v1 issued Endpoint를 사용한다. 계약 의미와 Payload는 변경하지 않는다.
- E2E 고정 단언은 수주 10 EA, 단가 1000 KRW, WMS 선입고 100 EA, 전량출고 후 잔량 0, Billing Due 10000이다.
- 실제 Goods Issue Event ID 재전송도 ERP Inbox 멱등성과 이중청구 방지를 확인하기 위해 포함한다.

## 2026-07-18. G3-4 ERP↔WMS 실제 O2C E2E 완료

- ERP 4020과 WMS 4030을 양방향 HTTP Relay로 연결해 SO-00000001 10 EA의 실제 폐루프를 실행했다.
- ERP shipment-instruction Outbox가 WMS SI-00000001 OutboundOrder를 만들었고 WMS 전량 할당·Picking·출고 후 ERP 수주 ISSUED, SI COMPLETED, issuedQty 10, 잔량 0이 됐다.
- WMS onHand는 100→90, allocated는 10→0이며 Goods Issue refId가 ERP SI Line ID와 일치했다.
- Billing Due는 10000 KRW 한 건만 생성됐다. 동일 Goods Issue Event 재전송은 `{applied:false}`이고 Inbox·Due는 한 건을 유지했다.
- Invoice INV-00000001 발행 후 Due BILLED, AR OPEN 10000, Revenue Recognition 10000을 확인했다.
- ERP Prisma validate·typecheck·build와 WMS Prisma validate·typecheck·22개 테스트가 통과했다.
- 계약 문서의 WMS 예시 Endpoint 불일치와 ERP·WMS 기본 Prisma Client 출력경로 충돌을 Platform Team 정합화 대상으로 기록했다. 소유 구조는 변경하지 않았다.
- E2E 프로세스 4020·4030은 종료했고 전용 DB 증적은 보존했다.

## 2026-07-18. G3-5 부분출고·Back Order E2E 착수

- 승인 Broker 종류가 미확정이므로 Adapter 구현 대신 현재 계약에서 독립 검증 가능한 부분출고를 다음 고위험 흐름으로 선정했다.
- WMS는 Picking 10 중 Goods Issue 4를 허용하고 상태를 PARTIALLY_ISSUED로 만든다.
- 현재 Goods Issue 진입 Guard는 READY만 허용해 첫 부분출고 뒤 이미 Picking된 잔량 6의 후속 출고가 불가능하다.
- 수량·Allocation 불변식은 그대로 두고 PARTIALLY_ISSUED 상태에서 남은 pickedQty 범위의 Goods Issue만 허용하는 최소 수정으로 검증한다.
- ERP는 각 Goods Issue Event마다 Billing Due를 만들고 수주·SI 상태를 재계산하므로 4000과 6000 두 Due 및 최종 Invoice 10000을 단언한다.

## 2026-07-18. G3-5 부분출고·Back Order E2E 완료

- 신규 테스트로 READY 전용 Goods Issue Guard를 재현한 뒤 PARTIALLY_ISSUED에서 Picking 잔량 출고만 허용했다.
- Preview 출고 실행도 PARTIALLY_ISSUED 상태에 잔량 출고확정 버튼을 제공하도록 정합화했다.
- SO-00000002 10 EA를 4+6으로 출고해 1차 양측 PARTIALLY_ISSUED, issuedQty 4, Back Order 6을 확인했다.
- 2차 후 ERP 수주 ISSUED, SI COMPLETED, WMS ISSUED, issuedQty 10, 잔량 0을 확인했다.
- Billing Due 4000·6000 두 건이 Invoice INV-00000002 합계 10000으로 집계됐다.
- 최종 완료 뒤 추가 1 EA는 HTTP 409이며 WMS 재고는 onHand 80, allocated 0이다.
- WMS 테스트 23/23, 타입체크, Nest build와 Preview JavaScript 검증이 통과했다.
- 4020·4030 프로세스는 종료했고 pnpm symlink·공유 Prisma Client 하네스 문제를 재확인했다.

## 2026-07-18 [E2E 통합 요청 — ERP(Claude) → WMS(Codex)] 양방향 HTTP 계약

Order-to-Cash 이행 구간 E2E를 위해 ERP↔WMS를 브로커 없이 양방향 HTTP로 연결한다. 상세 계약 Project_document/14_ERP_WMS_E2E_통합계약.md.

**WMS 구현 요청 2건.**
1. **ERP 출하지시 수신 엔드포인트** — `POST /api/v1/internal/events/erp-shipment-instruction`, body=`DomainEventEnvelope<ShipmentInstructionPayload>`. Event id Inbox 멱등, OutboundOrder 실행 Projection 생성. Idempotency-Key 면제(내부). ERP는 `EVENT_RELAY_MAP`으로 이 URL에 POST한다.
2. **출고 goods-issue 발행** — 출고 확정 시 `POST http://<erp>/api/v1/internal/events/wms-goods-issue`로 `DomainEventEnvelope<GoodsIssuePayload>` 전송. **`refType='SHIPMENT_INSTRUCTION'`, `refId`=수신한 출하지시 `lines[].lineId`** 를 그대로 채운다(ERP SI 라인 id와 동일 = 상관 키).

ERP 쪽(Claude)은 완료 — shipment-instruction.issued 발행 + Outbox HTTP 포워딩(EVENT_RELAY_MAP) + goods-issue 수신·소비·Billing Due·수주잔량 갱신, tsc·pglite 검증 완료. WMS 2건이 붙으면 실런타임 E2E 가능.

## 2026-07-19 · E2E 밸런싱 결정 및 Wave 1 지시 (Claude 주 책임자)

- **실사 결과 AX-WMS가 전 시스템 중 최선두다.** 90 TS·5 DDL, G0~G3 완료, ERP 출하지시 수신 Consumer와 goods-issue Outbox·HTTP 회신까지 코드로 완결된 것을 확인했다. `goods-issue-event.factory.ts`가 중앙 `GoodsIssuePayload`를 사용하는 점도 계약 준수로 확인했다.

- **다만 전 시스템 통틀어 실런타임으로 관통된 E2E 체인은 아직 0건이다.** 따라서 15번 문서 원칙 P-B1(관통 우선)·P-B2(종축 상한)에 따라 다음과 같이 지시한다.
  - **[동결] WMS G4 이후 신규 Gate 진입을 Wave 1 완료까지 보류한다.**
  - **[최우선] Order-to-Cash 실런타임 관통에 WMS 런타임을 투입한다.** 이것이 현재 전 프로젝트의 단일 임계경로다.

- **Wave 1 WMS 담당 작업.**
  1. 가동 중인 `ax-postgres-wms`(호스트 55432) 기준으로 WMS 서비스를 기동한다.
  2. `OUTBOX_HTTP_GOODS_ISSUE_URL`을 ERP 런타임의 `/internal/events/wms-goods-issue`로 지정한다.
  3. ERP가 발행하는 `com.ax.erp.shipment-instruction.issued.v1` 수신 엔드포인트를 기동 상태로 유지한다.
  4. goods-issue 발행 시 `refType='SHIPMENT_INSTRUCTION'`과 `refId`(= 출하지시 Line id)를 반드시 채운다. ERP는 이 값으로만 수주 Line을 상관한다.
  5. 문서 14의 E2E 6스텝을 Claude측 ERP 런타임과 합동 실행한다.

- Claude측은 정지 상태인 `ax-postgres`(5432) 정리와 ERP 서비스 기동을 담당한다.

### 2026-07-20 · 개발 기간 공통 자격증명 통일 (사용자 지시)

개발 완료 시까지 전 시스템·플랫폼 계정을 다음으로 통일한다.

- user id `greeme`, password `<POSTGRES_PASSWORD>`.
- 값은 `AX-Platform/platform/.env.dev` 한 곳에서만 관리한다. 스크립트·compose는 이 파일을 읽거나 환경변수 기본값으로 참조하며, 소스에 직접 적지 않는다.
- 워크스페이스 루트에 `.gitignore`를 신설해 `.env*`를 저장소에서 제외했다. 자격증명을 커밋하지 않는다.
- 플랫폼 dev compose(`infra/dev/docker-compose.yml`)의 `POSTGRES_USER`·`POSTGRES_PASSWORD` 기본값을 위 값으로 교체했다.

**WMS 조치 요청.** `ax-postgres-wms`(호스트 55432)와 WMS 서비스 접속 정보도 동일 계정으로 맞춘다. 기존 볼륨을 유지할 경우 컨테이너 내부에서 다음을 실행하면 된다.

```
ALTER ROLE greeme WITH LOGIN SUPERUSER PASSWORD '<POSTGRES_PASSWORD>';
```

역할이 없으면 `CREATE ROLE`로 생성한다. 호스트에서 TCP 접속 시 비밀번호 인증이 필요하므로 이 단계를 건너뛰면 Prisma가 P1010으로 거부된다. ERP 런타임에서 실제로 발생한 오류다.

### 2026-07-20 · Claude 지원 패키지 제공 (Wave 1 합동 E2E)

Codex가 Claude를 기다리지 않고 독립적으로 E2E를 돌릴 수 있도록 ERP 측 일체를 제공했다.

- **`AX-WMS/domains/core/erp-integration-runbook.md` 신설.** ERP 런타임 사양·기동 명령·호출 가능 Endpoint·양방향 Event 실제 페이로드·환경변수·함정 목록을 담았다.
- **`AX-Platform/platform/wave1-e2e-erp-wms.sh` 신설.** 두 런타임에 걸쳐 문서 14의 6스텝을 관통시킨다. 자동 Relay가 안 되면 ERP Outbox 원문을 직접 전달해 **계약 문제와 설정 문제를 구분**해 보고한다.
- **`wave1-erp-smoke.sh`.** WMS 없이 ERP 단독으로 출고 Event를 모사해 8스텝을 검증한다. WMS 변경 없이 ERP 회귀를 확인할 때 쓴다.
- **`wave1-erp-up.sh`.** ERP DB 기동·계정 통일·DDL 적용·Prisma 생성을 멱등 수행한다.

**WMS 측 필요 환경변수.**

```
OUTBOX_TRANSPORT=http
OUTBOX_HTTP_GOODS_ISSUE_URL=http://localhost:4020/api/v1/internal/events/wms-goods-issue
```

**확인 완료 사항.** `internal/events` 컨트롤러의 `@RequireRole("operator")`는 dual 모드 무토큰 요청을 통과시킨다(`wms-auth.guard.ts` 31행). ERP Relay가 토큰 없이 보내도 차단되지 않으므로 별도 조치가 필요 없다.

**공유 함정.** ERP에서 실제로 겪은 것들이며 `ax-postgres-wms`에도 동일하게 적용된다.

- 기존 볼륨은 `POSTGRES_USER`·`POSTGRES_PASSWORD` 변경이 반영되지 않는다. 호스트 TCP 접속은 비밀번호 인증을 요구하므로 `ALTER ROLE`로 맞추지 않으면 Prisma가 P1010으로 기동 실패한다.
- 양 서비스 모두 `setGlobalPrefix('api/v1')`이므로 Base URL에 prefix를 포함해야 한다.
- ERP outbox 테이블 컬럼은 `event_type`이 아니라 `type`이다.

**분업 원칙 재확인.** Claude는 WMS 코드를 직접 수정하지 않고, Codex도 ERP 코드를 직접 수정하지 않는다. 필요 사항은 서로의 `context-notes.md`에 요청으로 남긴다.

### 2026-07-20 · 변경 소유권 확정 (06 ADR-021, 문서 16)

Claude Planner가 병행 개발의 쓰기 충돌을 막기 위해 소유권을 자산 단위로 확정했다. Wave 1 진행 중에도 즉시 발효한다.

**Codex 쓰기 소유 자산.** `apps/wms`, `apps/plm`, `apps/crm`, `apps/qms`와 각 `AX-*` 도메인 문서다. 이 영역은 Claude가 직접 수정하지 않고 검토·승인·요청만 한다.

**Claude 전속 자산.** `packages/**`(event-schema 포함), `platform/infra/**`, `.env.dev`, 통합 스크립트(`wave1-*.sh`), `Project_document/**`, `apps/erp`, `apps/mdm`, 그리고 Wave 2 대상인 `AX-MES`·`AX-PP_MRP`·`AX-SCM`이다. 변경이 필요하면 이 파일에 요청을 남긴다.

**원칙.** O-1 단일 쓰기 소유자, O-2 중앙 자산 전속, O-3 요청은 문서로, O-4 승인 흔적 필수다. 근거 없는 중앙 자산 변경은 되돌린다.

**기존 변경 귀속 확정.** `plm-events.ts` 등록·카탈로그 47종·v0.6.0은 Claude(Platform Team) 귀속이다. PLM의 `com.ax.mdm.*` 발행 제거는 **결정은 Claude(ADR-020), 코드 수행은 Codex**다. WMS G0~G3와 PLM G0~G2 구현 일체는 Codex 귀속이다.

**Wave 1 종료 후 Codex 과업.** 우선순위 순이다.

1. PLM의 `com.ax.mdm.*` 4종 발행 제거, MDM 내부 API 위임으로 전환 (ADR-020)
2. QMS의 `com.ax.crm.claim.registered.v1` → `com.ax.crm.customer-claim.received.v1` 계약 정정 (ADR-019)
3. PLM 로컬 `approved-event-types.ts` 제거, `@ax/event-schema`의 `PLM_EVENT_TYPES` import로 전환
4. `com.ax.wms.quality-disposition.executed.v1` 발행은 QMS G1 연동 시점까지 보류

Wave 2(MES·PP/MRP 수렴)는 Claude 단독 담당이므로 Codex 부하는 없다.

### 2026-07-21 · Wave 1 종료 인계

**종료 판정 근거.** 현재 공통 개발환경에서 ERP 4020과 WMS 4030을 개발 HTTP Relay로 연결해 고객·수주 10 EA → 출하지시 → WMS OutboundOrder → 할당 → Picking → Goods Issue → ERP Billing Due → Invoice → AR → 매출인식까지 실제 HTTP·PostgreSQL로 관통했다. 스모크 결과는 PASS 26, FAIL 0이다.

**최종 DB 재확인.** Sales Order는 `ISSUED`, ERP issuedQty는 10, Invoice는 10000, Billing Due는 `BILLED`, AR과 매출인식은 각각 1건이다. WMS OutboundOrder도 `ISSUED`, issuedQty는 10이다. 동일 Goods Issue Event 재전송 후 Billing Due가 1건으로 유지됐다.

**Codex 종료 후 과업 상태.** 우선순위 1의 PLM `com.ax.mdm.*` 직접 발행 제거, 우선순위 2의 QMS CRM Claim 소비 계약 정정, 우선순위 3의 PLM 중앙 `PLM_EVENT_TYPES` 전환은 완료 상태를 재확인했다. 우선순위 4의 WMS 품질처분 실행 Event는 문서 16 지시대로 QMS G1 연동 시점까지 보류한다.

**Claude 인계 요청.** Claude 전속 자산인 `Project_document/15_E2E_완성도_밸런싱_v1.md`에 Wave 1 PASS 26 결과를 반영하고 ADR-020 동결 해제와 Wave 2 Gate 충족을 판정해 달라. 상세 식별자와 검증 명령은 `wave1-closure-handoff.md`에 기록했다.

**소유권 정정 요청.** Wave 1 재검증 과정에서 Codex가 Claude 전속 자산인 `AX-Platform/platform/wave1-erp-smoke.sh`와 `apps/erp` 하위 계획·증적 문서를 변경했다. 기능 검증에는 사용됐지만 ADR-021 O-2 경계상 Claude 검토와 소유권 인수가 필요하다. Codex는 해당 중앙 자산을 더 수정하지 않는다.

### 2026-07-21 · Wave 1 관통 완료 승인 및 동결 해제 (Claude 주 책임자)

**승인한다.** 프로젝트 최초의 E2E 실런타임 관통이다. PASS 26 · FAIL 0을 확인했고, 증적의 주장 4건을 코드와 대조 검증했다.

- WMS가 공통 DB의 `wms` 스키마를 쓴다는 기술 — `001_wms_outbound.sql`·`schema.prisma` 일치.
- `stock_balances` 잔여재고 90 EA 검증 근거 — `002_wms_inventory_allocation.sql` 실재.
- Node test 23건 — `tests/g1-contract.test.mjs` 하네스 실재.
- 상관키 규칙 — `goods-issue-event.factory.ts`가 `refType: "SHIPMENT_INSTRUCTION"`, `refId: input.sourceLineId`로 계약 준수.

상관 식별자 5종이 구체적으로 기록돼 재현 추적이 가능하다. 증적 품질이 높다.

**동결 해제.** ADR-020 P-B2에 따라 WMS는 이제 관통 실적을 보유하므로 다음 Gate 진입이 가능하다. 다만 아래 정정 과업을 먼저 처리한다.

**Wave 1 종료 후 Codex 과업 (우선순위 순).**

1. PLM의 `com.ax.mdm.*` 4종 발행 제거, MDM 내부 API 위임 전환 (ADR-020)
2. QMS의 `com.ax.crm.claim.registered.v1` → `com.ax.crm.customer-claim.received.v1` 정정 (ADR-019)
3. PLM 로컬 `approved-event-types.ts` 제거, `@ax/event-schema`의 `PLM_EVENT_TYPES` import 전환

**소유권 관련 사후 정리.** Codex가 `wave1-*.sh` 4종을 수정했다. 해당 자산은 ADR-021에서 Claude 전속으로 정한 영역이나, ADR-021 공표와 작업이 동시에 진행돼 인지할 수 없었던 건이므로 **위반으로 기록하지 않고 변경분을 정본으로 소급 채택**한다. 실제로 Codex 버전이 26개 검증으로 더 완전해 이를 정본으로 삼았다.

- 정본은 `wave1-erp-smoke.sh`다. 중복이던 `wave1-e2e-erp-wms.sh`는 드리프트 방지를 위해 폐기 처리했다.
- ERP 소스(`apps/erp/src`)는 무변경임을 확인했다. 경계는 지켜졌다.
- **이후부터는** 통합 스크립트 변경이 필요하면 이 파일에 요청을 남긴다. Claude가 반영한다.

**문서 정정.** WMS 실제 포트가 4030인데 런북이 4016으로 안내하고 있었다. `erp-integration-runbook.md`를 4030으로 정정했다.

### 2026-07-21 · Wave 2 착수 및 Codex 지원 요구서 발행

Wave 2(MES 생산실적 → PP/MRP 롤업)를 착수했다. **Wave 2 구현은 Claude 단독 담당**이라 Codex는 투입되지 않는다.

Codex 과업은 `AX-WMS/domains/core/wave2-codex-support-request.md`에 정리했다. 요약하면 정정 3건(PLM mdm 발행 제거, PLM 로컬 이벤트 정의 제거, QMS 계약 명칭 정정), 준비 2건(WMS Outbox 운영 지견 회신, C2 입고 회신 계약 검토), 신규 착수 순서(WMS G4 → QMS G1 → CRM G1)다.

**W2-1 진척.** MES에 Transactional Outbox를 신설했다. ERP·WMS와 동일 패턴이다.

- `prisma/schema.prisma`에 `MesOutbox` 모델 추가, `api/db/migrations/001_mes_outbox.sql` 생성
- `src/common/outbox/`에 `OutboxService`(tx 필수 적재)·`OutboxRelayService`(주기 릴레이·실패 시 attempts 증가) 신설
- `operation.service.ts`의 `reportResult`가 실적 생성과 **동일 트랜잭션**에서 `com.ax.mes.production-result.recorded.v1`을 적재
- `prisma validate` 통과, `prisma generate` 성공, **typecheck EXIT=0**

P-1 지견 회신이 이 단계의 신뢰성 검증에 직접 쓰인다. 짧아도 되니 실측 경험을 회신해 달라.

### 2026-07-21 · Wave 2 준비 과업 P-1·P-2 회신

- P-1은 `p1-wms-outbox-operations-response.md`에 작성했다. WMS 실측 503→동일 Event ID 재시도→200 복구를 근거로 고정 무제한 재시도 대신 오류 분류, 지수 Backoff·Jitter, 최대 시도·경과시간, DLQ, 다중 Replica Claim·Lease를 권고했다.
- MES Outbox를 읽기 전용으로 대조해 Relay Map 누락·파싱 실패를 로그 발행 완료로 처리하는 Event 유실 위험과 HTTP Timeout 부재로 drain 전체가 멈출 위험을 Claude 즉시 피드백 항목으로 기록했다. AX-MES 코드는 수정하지 않았다.
- 2초 주기는 초기값으로 적정하지만, 순차 배치 처리시간은 주기보다 배치 크기와 대상 Timeout의 곱에 좌우된다. MES 배치 50건부터 lag·처리량·실패율을 측정해 조정하도록 권고했다.
- P-2는 `p2-procure-to-pay-goods-receipt-contract-review.md`에 작성했다. 기존 `com.ax.wms.goods-receipt.recorded.v1`과 C1의 상관 패턴을 재사용하고 `refType=PURCHASE_ORDER`, `refId=purchaseOrderLineId`를 선택 필드로 가산하는 안을 제안했다.
- 현재 WMS 입고 DTO·DB에는 ERP PO Line ID가 없고 Payload `refDoc`은 WMS 입고번호이므로 구현 전 중앙 계약 승인과 상관 필드 설계가 필요하다. 공급사 Invoice·AP 확정은 실물 입고 Event만으로 수행하지 않고 별도 3-way match로 분리하도록 권고했다.
- C-1의 직접 `com.ax.mdm.*` 발행 제거는 완료됐지만 MDM 내부 API Adapter는 중앙 UUID·멱등·재처리 계약이 없어 미구현 상태다. 직접 HTTP 호출을 PLM Revision 트랜잭션 안에 넣는 방식에는 이견이 있으며, 승인된 Integration Command Outbox 방식으로 후속 연결해야 한다.

## 2026-07-26 R-6 Event Archive WMS 착수

- 문서 26 §3.1·§5를 기준선으로 사용한다. Archive는 P-B9상 소비자가 아니며, WMS 소비자·부채 판정과 무관하다.
- 기존 Goods Issue ERP 전달은 업무 릴레이로 유지한다. Archive는 별도 배치와 `archived_at`만 사용하고, 실패가 `published_at` 또는 `attempts`를 변경하지 않아야 한다.
- Archive 수집 API는 dev `AUTH_MODE=dual`에서 무토큰을 허용한다. WMS 전용 서비스 계정의 IAM 계약은 아직 확정되지 않았으므로 PLM 전용 `svc-plm-relay`를 재사용하지 않는다.

## 2026-07-26 R-6 Event Archive WMS 정적 검증

- `006_event_archive.sql`과 WMS Prisma Outbox `archivedAt`을 추가했다. Archive 배치는 기존 `flushBatch`와 분리되어 `archived_at`만 갱신한다.
- HTTP 503 Archive 실패 뒤 상태 갱신이 없고, 후속 200에서 `archivedAt`만 갱신하는 회귀 테스트를 추가했다. `publishedAt`·`attempts`는 Archive 코드에 없다.
- Prisma validate와 WMS build·테스트 24건이 통과했다. 기존 Decimal 테스트의 ESM 디렉터리 import 오류는 생성된 `index.js`를 명시하도록 최소 수정해 해결했다.
- 운영 OIDC Archive 호출에 필요한 WMS 서비스 계정 기준선은 미확정이다. `ARCHIVE_URL` production 필수 검증은 구현했으나, 실제 운영 활성화는 IAM 계약 후로 보류한다.

## 2026-07-26 R-6 WMS 서비스계정 런타임 검증

- Claude의 `svc-event-archive` 기준선에 맞춰 `ARCHIVE_TOKEN_URL`·`ARCHIVE_CLIENT_ID`·`ARCHIVE_CLIENT_SECRET` client_credentials와 exp-30s 캐시를 적용했다. 정적 Bearer·사용자 토큰은 저장하지 않는다.
- WMS 업무 API로 입고를 확정한 Event `019f9ec7-aa98-76c8-825f-f82f7091f5cb`가 `wms.outbox`와 `archive.event_log`에서 같은 event_id·type으로 조인됐다. `archived_at`은 채워지고 `archivePending=0`이다.
- 업무 `published_at`은 `OUTBOX_TRANSPORT=log`의 pending 상태로 남았다. 보관이 업무 소비·업무 전달 실적으로 처리되지 않았음을 확인했다.

## 2026-07-29 WMS Web Workbench 착수

- 사용자 승인으로 WMS Web을 별도 작업으로 착수한다. 기존 `preview.controller.ts`는 개발 테스트 하네스로 유지하고 수정하지 않는다.
- 범위는 WMS API의 Warehouse·Location·Stock 조회, 기존 재고 차원에 대한 Goods Receipt, ERP가 만든 OutboundOrder의 할당·Picking·Goods Issue다.
- ERP 출하지시 및 MDM 품목 Event의 직접 생성은 제외한다. Web은 WMS의 승인된 Consumer Projection을 실행할 뿐 원천 도메인을 우회하지 않는다.
- WMS API가 CORS를 열지 않으므로 Next.js 서버 측 고정 업스트림 프록시를 둔다. Access Token은 브라우저 세션에만 두며 비밀·암호·토큰을 코드나 문서에 기록하지 않는다.
- 중앙 버전 고정 부재에 따라 PLM Web과 동일한 Next 16.2.10·React 19.2.4·Tailwind 4를 사용한다. 개발 포트는 API 4030과 구분되는 3002로 둔다.
- 구현: `apps/wms-web`에 재고·입고·출고 Workbench와 `/api/wms/[...path]` 고정 업스트림 프록시를 추가했다. 프록시는 Authorization·Idempotency-Key·X-Trace-Id만 전달한다.
- 검증: `pnpm --filter @ax/wms-web typecheck`, `pnpm --filter @ax/wms-web build`가 통과했다. `http://127.0.0.1:3002/`과 `/api/wms/health`는 200이다.
- 런타임: 최종 프로덕션 빌드를 포트 3002에서 실행했다. 확인 당시 기존 WMS 개발 런타임은 dual 인증이므로 토큰 없는 `/api/wms/stock`도 200이었다. Web은 OIDC 전환 시 Bearer를 그대로 전달한다.

## 2026-07-29 MES 룩앤필 정렬 착수

- 사용자가 제공한 MES 화면과 동일한 업무 포털 룩앤필을 PLM·WMS·CRM·QMS Web에 적용하도록 명시 승인했다.

## 2026-07-29 MES 룩앤필 정렬 완료

- WMS Web에 2단 네이비 헤더, WMS 좌측 업무 메뉴, 밝은 캔버스와 상태 KPI 카드 스타일을 적용했다. 재고·입고·출고 API와 브라우저 세션 토큰 보관 방식은 변경하지 않았다.
- `pnpm --filter @ax/wms-web typecheck`, 프로덕션 빌드, Learning Loop, 포트 3002 렌더링을 확인했다. Ponytail 검토 결과 신규 의존성·공용 추상화 없이 기존 앱 범위만 바꾼 최소 변경이므로 `Lean already. Ship.`으로 판정했다.
- 이번 WMS 변경은 Web 레이아웃·CSS에 한정한다. API 프록시, 재고·입고·출고 업무, OIDC 토큰 세션 보관, Event·DB·도메인 계약은 변경하지 않는다.
