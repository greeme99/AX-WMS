# AX-WMS Rust & Crate 전환 개발계획서 v1.0

| 항목 | 내용 |
|---|---|
| 문서 ID | EDP-PLAN-WMS-001 |
| 버전 | v1.0 (2026-12-14) |
| 대상 시스템 | **AX-WMS** (Enterprise Warehouse Management System — 글로벌 제조·유통 통합형) |
| 상위 기준선 | `AX-EP-STD-001 v1.6`, `06_Platform_Standard_ADR_v1.md (v1.12)`, `MASTER_DATA_STANDARD.md (v1.4)`, `AX-WMS/domains/core/context.md` |
| 입력 문서 | [00_벤치마킹_및_구성요구사항.md](00_벤치마킹_및_구성요구사항.md) |
| 선행 요청서 | [REQ-WMS-01](requests/REQ-WMS-01_표준개정_Rust편입_및_독립저장소전환_요청_v1.md), [REQ-WMS-02](requests/REQ-WMS-02_Keycloak_SSO_PKCE_및_마스터릴레이_점검요청_v1.md) |
| 상태 | **G0 기준선 확정 (2026-12-14 사용자 승인) — 표준 개정 반영 및 P0 착수 준비** |

본 계획서는 Enterprise Digital Platform 아키텍처 순서(`Business → Process → Domain → Data → Event → API → UI → Code`)에 따라 4대 벤치마킹 솔루션(Manhattan Active WM · Blue Yonder WMS · G-WMS/Nexplant · 아세테크)의 핵심 강점을 하이브리드로 결합하고, 기존 `axedp.wms` 17개 테이블과 ERP·MDM·Archive 운영 계약을 무파괴 승계하도록 설계했다.

---

## 0. 기준선 정합성 검토 및 G0 확정 사항

| ID | 검토 항목 | 기준선 / 제약 | 확정 조정안 (2026-12-14) |
|---|---|---|---|
| **C1** | 백엔드 스택 및 저장소 | `STD-ARC-02`는 NestJS+Prisma 표준, 기존 코드는 `AX-Platform/platform/apps/wms` 소재 | **Rust 2021 + Cargo Workspace 멀티 Crate** 확정 (`REQ-WMS-01`로 `STD-ARC-10` 편입 선행). 독립 Git 저장소(`AX-WMS/`)로 이관 후 컷오버 시 기존 앱 은퇴 |
| **C2** | 프론트엔드·운영 구조 | `STD-ARC-01`(`ADR-026`) — 기간 업무·복잡 UI는 Next.js 필수 | **안 A 확정** — Next.js LTS + React 19 + TS strict + Tailwind (`apps/wms-web`, `:3002`, `output: 'standalone'`). 현장 PDA용 경량 레이아웃(`/pda/*`) 분리 |
| **C3** | 포트·DB·계약 승계 | 기존 `axedp.wms` 17개 테이블, `:4030`/`:3002`, ERP O2C·MDM·Archive 릴레이 운영 중 | **전면 승계** — 기존 17개 테이블과 OpenAPI·CloudEvents v1 계약을 하위호환 유지하고 하이브리드 기능은 가산(`ADD COLUMN` + 신규 테이블) 확장 |
| **C4** | 마스터데이터 소유권 | `STD-ARC-11`/`13` — 회사(`AX`)·사업장·품목·거래처는 `MDM`, 창고·로케이션은 `WMS`가 SSOT | `warehouses`·`locations`는 WMS 단일 원장 유지. MDM 품목·조직·거래처는 읽기 전용 Projection(4대 불변식)으로 소비, 제품군별 물류 속성만 `wms.item_wms_profiles`로 분리 소유 |
| **C5** | 타 도메인 경계 (`ADR-016`) | ERP 수주/회계재고, MES WIP, QMS 품질판정 침범 금지 | ERP 출하지시 소비·입출고 결과 발행, MES 원자재 출고·완제품 인계 Custody Point만 기록, QMS 품질 Hold·Release 명령 소비-only 유지 |
| **C6** | 동시성·외부 I/F 격리 | 동시 피킹 음수재고 위험, ERP/EDI/라벨/WCS 연동 지연 위험 | `SELECT ... FOR UPDATE` + `version` 낙관적 락 + DB CHECK 제약 3중 방어. 외부 I/F·라벨·WCS는 `ax-wms-worker` Crate로 비동기 격리 |

---

## 1. Business Architecture (비즈니스 목표 및 4대 하이브리드 범위)

### 1.1 비즈니스 목표
- **12개 글로벌 거점 단일 재고 가시성** — 국내 3·해외 4 제조사업장 창고와 해외 5개국 판매법인 유통 창고의 실물재고를 실시간 통합 관제한다(Manhattan Active WM).
- **고규제·고위험 제품군 정밀 이력 추적** — 의료기기(UDI·LOT·FEFO), 배터리(S/N·Grade·SoC 위험물 구역 제한), 전장부품(릴 번호)의 완벽한 Traceability를 보장한다(Blue Yonder WMS).
- **대기업 납품·수출입·사간이동 표준화** — 삼성·LG 표준 바코드/QR 라벨(ZPL/PDF)·ASN, 수출입 보세창고·패킹 리스트, 7공장↔5법인 사간이동(STO)을 자동화한다(G-WMS / Nexplant).
- **현장 작업자 중심 초고속 PDA UX** — 중견 제조 현장에 최적화된 단순·신속 스캔 흐름과 직관적 창고 랙(Rack) 현황 시각화로 교육 비용과 오작업을 최소화한다(아세테크).

### 1.2 제품군별 재고 관리 이원화 매트릭스

| 제품군 | 관리 단위 (`tracking_mode`) | 출고·보관 규칙 | 벤치마킹 원천 |
|---|---|---|---|
| **의료기기** | `SERIAL_LOT` + `FEFO` | UDI, LOT, 유효기간(FEFO 강제), 클린/항온항습 구역 | Blue Yonder |
| **배터리 (셀/팩/ESS)** | `SERIAL_LOT` + `FIFO` | 개별 S/N, 셀/팩 등급(Grade), 충전율(SoC) 기준 위험물 보관구역 제한 | Blue Yonder · Nexplant |
| **전장부품 (릴/칩)** | `LOT_REEL` + `FIFO` | 릴(Reel) 번호, 선입선출(FIFO), MES 라인 직납(JIT) | Nexplant · G-WMS |
| **소비재 소형전자 · 수처리 필터** | `BOX_PLT` (입수량 환산) | 박스/파레트 환산, 옴니채널 Wave Picking, B2C 합포장 | Manhattan · 아세테크 |

---

## 2. Process Architecture (핵심 E2E 업무 프로세스)

1. **P-WMS-01 입고·검수·적치(Putaway)** — 구매발주(PO)·생산완제품(MES)·반품·사간이동(STO) 입고 등록 → PDA 바코드/LOT/S/N·UDI·SoC 스캔 → 제품군별 보관 구역(위험물/항온/보세) 검증 → 적치 확정 → Ledger 기록 + `goods-receipt.recorded.v1` Outbox 발행.
2. **P-WMS-02 옴니채널 할당·Wave Picking·출고** — ERP 출하지시(`shipment-instruction.issued.v1`) 수신 → B2B(대기업·조달)·B2C 채널별 Wave 편성 → FIFO/FEFO·등급(Grade) 규칙 기반 재고 할당(`FOR UPDATE`) → PDA 피킹·패킹(합포장) → 대기업 라벨(ZPL/PDF)·패킹 리스트 출력 → 출고 확정(전량/부분출고) + `goods-issue.recorded.v1` Outbox 발행.
3. **P-WMS-03 MES 제조 연동 (Custody Point)** — MES 자재 투입 요청 기준 원자재(릴/셀/화학소재) 창고 출고 및 라인 인계 → 생산 완제품 창고 입고 인계(WIP는 MES 소유 유지).
4. **P-WMS-04 12개 거점 사간이동(STO) 및 보세창고 관리** — 공장→해외 판매법인(또는 공장 간) STO 출고 → 운송중(In-Transit) 상태 추적 → 도착 거점 보세/일반 입고 확정 및 수출 패킹 리스트 생성.
5. **P-WMS-05 재고실사·조정·품질 Hold/Release** — 로케이션/랙 단위 PDA 실사(Cycle Count) → 차이 승인 및 반대거래/조정 Ledger 기록(`stock.adjusted.v1`) → QMS 품질 Hold·Release 이벤트 소비로 가용재고 즉시 격리/해제.
6. **P-WMS-06 실시간 랙 시각화 및 외부 설비(WCS) 연계** — 랙(Rack)·존(Zone)별 점유율·유효기간 임박·위험물 구역 현황 조회 → 향후 AGV/AMR·WCS 지시/완료 이벤트 비동기 어댑터 연동.

---

## 3. Domain Architecture (Rust Cargo Workspace 멀티 Crate 분리)

과잉 설계를 배제하고 현장 PDA 스캔 API와 외부 I/F(ERP·EDI·라벨·WCS)의 장애 격리를 보장하기 위해 **Rust 2021 Cargo Workspace 멀티 Crate 구조**로 구성한다.

```text
AX-WMS/
├── services/                     # Rust 2021 Cargo Workspace (Axum 0.7 · SQLx 0.8 · Tokio 1 · rust_decimal)
│   ├── Cargo.toml                # workspace members, 공통 의존성 버전 고정
│   └── crates/
│       ├── wms-core              # [lib] camelCase DTO·페이징, RFC 9457 Problem, CloudEvents 1.0,
│       │                         #       Keycloak JWKS JWT + wms:* RBAC + company_code 가드, Idempotency-Key
│       ├── wms-master-sync       # [lib] MDM(품목·조직/12거점·거래처) Projection(소비자 4대 불변식·NOOP_STALE·Snapshot Pull)
│       │                         #       + 창고·로케이션 SSOT 이벤트 발행
│       ├── wms-domain            # [lib] Append-only 재고 Ledger, FOR UPDATE+version 3중 동시성 제어,
│       │                         #       이원화 SKU 정책(FEFO/FIFO·S/N·Grade·SoC 구역제한·Box/PLT 환산),
│       │                         #       Wave Picking·할당·피킹·출고·입고·STO·실사·품질 Hold 상태머신
│       ├── wms-label             # [lib] 대기업(삼성·LG) 납품 라벨(ZPL/PDF)·바코드/QR(rxing)·수출 패킹 리스트(printpdf)
│       ├── ax-wms-api            # [bin :4030] Axum REST API + OpenAPI 3.1 계약 + PDA 초경량 스캔 API + migrations/
│       └── ax-wms-worker         # [bin] 비동기 Outbox/Archive 릴레이 + ERP/EDI/라벨 출력 큐 + WCS/AGV 이벤트 어댑터
└── apps/
    └── wms-web/                  # [안 A :3002] Next.js LTS + React 19 + TS strict + Tailwind (output: 'standalone')
                                  #   ├── app/(desktop)/   # AX-EP 공통 셸(ax-common.js) 기반 관리·랙 시각화·Wave 화면
                                  #   └── app/pda/         # 현장 산업용 PDA 전용 초경량 스캔 레이아웃
```

### 3.1 Crate 의존성 및 품질 규칙
- **단방향 의존성** — `ax-wms-api`는 `wms-domain`, `wms-label`, `wms-master-sync`, `wms-core`를 의존한다. `ax-wms-worker`는 `wms-core`, `wms-label`, `wms-master-sync`만 의존한다.
- **실행 바이너리 격리** — `ax-wms-api`와 `ax-wms-worker`는 상호 비의존하며, PostgreSQL(`wms.outbox`, `wms.label_jobs`) 및 승인 브로커/채널로만 연계한다.
- **정밀 수치 연산** — 모든 재고 수량은 부동소수점(`f64`)을 금지하고 `rust_decimal::Decimal`(DB `NUMERIC(15,3)`)을 사용한다.
- **공통 검증** — 모든 PR·커밋은 `cargo clippy --workspace -- -D warnings && cargo test --workspace` 통과를 완료 조건으로 삼는다.

---

## 4. Data Architecture (기존 17개 테이블 승계 + 하이브리드 가산 확장)

### 4.1 DB 표준 (`STD-ARC-11`, `STD-ARC-12`, `STD-ARC-13`)
- 중앙 PostgreSQL(`ax-postgres :15432`) `axedp` 데이터베이스 내 전용 스키마 **`wms`**를 승계한다.
- 모든 핵심 테이블에 `company_code VARCHAR(10) NOT NULL DEFAULT 'AX'`와 `warehouse_id UUID NOT NULL`을 포함한다.
- 모든 타임스탬프는 `TIMESTAMPTZ` UTC로 통일 저장하고, UI 출력 시 AX-EP 사용자 세션의 거점 타임존으로 변환한다.
- 마이그레이션은 `services/crates/ax-wms-api/migrations/YYYYMMDDNNNN_*.sql` 순차 추가만 허용한다.

### 4.2 기존 17개 테이블 100% 승계 (무파괴 기준선)
기존 Prisma 스키마의 17개 테이블(`outbox`, `processed_events`, `idempotency_records`, `audit_logs`, `outbound_orders`, `outbound_order_lines`, `warehouses`, `locations`, `goods_receipts`, `goods_receipt_lines`, `stock_balances`, `stock_ledger_entries`, `stock_allocations`, `item_references`, `cycle_counts`, `cycle_count_lines`, `stock_adjustments`)의 테이블명·기본 컬럼·유니크 키를 그대로 유지한다.

### 4.3 하이브리드 가산 확장 스키마 (Additive Migration)

| 구분 | 대상 테이블 (`wms.*`) | 추가 컬럼 / 신규 테이블 핵심 설계 | 대응 벤치마킹 |
|---|---|---|---|
| **12개 거점·보세·랙** | `warehouses` (확장) | `plant_code`, `warehouse_type`(MANUFACTURING/SALES_HUB/BONDED), `country_code`, `timezone`(IANA) | Manhattan · G-WMS |
| **구역·위험물·랙 시각화** | `locations` (확장) | `zone_code`, `rack_code`, `bay_no`, `level_no`, `hazmat_class`, `max_soc_pct`, `temp_zone` | Blue Yonder · 아세테크 |
| **제품군별 SKU 속성** | `item_wms_profiles` (신규) | `item_id`(UK), `tracking_mode`(SERIAL_LOT/LOT_REEL/BOX_PLT), `allocation_rule`(FEFO/FIFO), `shelf_life_days`, `pack_qty_box`, `pack_qty_pallet`, `hazmat_flag`, `storage_rules`(JSONB) | Blue Yonder · Manhattan |
| **LOT·유효기간·동적속성** | `stock_lots` (신규) | `company_code`, `warehouse_id`, `item_id`, `lot_no`(UK), `manufactured_at`, `expires_at`, `udi_code`, `reel_no`, `attributes`(JSONB) | Blue Yonder · Nexplant |
| **개별 시리얼(S/N)** | `stock_serials` (신규) | `company_code`, `warehouse_id`, `location_id`, `item_id`, `lot_no`, `serial_no`(UK), `grade`, `soc_pct`, `status`, `attributes`(JSONB) | Blue Yonder (의료·배터리) |
| **옴니채널 Wave·PDA작업** | `pick_waves` / `pick_tasks` (신규) | `wave_no`, `channel_type`(B2B_ENTERPRISE/PROCUREMENT/B2C), `priority`, `assigned_to`, `scan_verified_at`, `status` | Manhattan · 아세테크 |
| **공장↔법인 사간이동** | `stock_transfers` / `stock_transfer_lines` (신규) | `sto_no`, `from_warehouse_id`, `to_warehouse_id`, `in_transit_at`, `received_at`, `customs_doc_no`, `status` | G-WMS · Nexplant |
| **라벨·패킹 리스트** | `shipping_labels` / `packing_lists` (신규) | `template_type`(SAMSUNG_STD/LG_STD/EXPORT_PL/INTERNAL), `format`(ZPL/PDF), `payload_json`, `printed_at` | Nexplant · G-WMS |
| **마스터 Projection** | `plant_projections` / `partner_projections` (신규) | `MDM` 12개 사업장·거래처 읽기 전용 Projection(`source_version` 단조 가드) | `STD-ARC-13` |

### 4.4 재고 동시성 3중 방어 규칙
1. **DB CHECK 제약** — `stock_balances`에 `CHECK (on_hand >= 0 AND allocated >= 0 AND hold >= 0 AND on_hand - allocated - hold >= 0)`를 강제한다.
2. **비관적 락** — 할당·피킹·출고·조정 트랜잭션에서 대상 `stock_balances` 행을 `(warehouse_id, location_id, item_id, lot_no)` 결정적 정렬 순으로 `SELECT ... FOR UPDATE` 잠금하여 교착상태(Deadlock)와 음수재고를 동시에 차단한다.
3. **낙관적 락 + Append-only Ledger** — `version = version + 1` 조건부 갱신과 동일 트랜잭션 내 `stock_ledger_entries` INSERT 및 `outbox` INSERT를 원자적으로 수행한다.

---

## 5. Event & API Architecture (`STD-ARC-04`, `STD-ARC-05`, `STD-AUTH-01~06`)

### 5.1 API 계약 승계 및 확장
- **승계 경로** — `/api/v1/health/ready`, `/api/v1/warehouses/*`, `/api/v1/goods-receipts/*`, `/api/v1/outbound-orders/*`, `/api/v1/inventory/*`, `/api/v1/cycle-counts/*`, `/api/v1/internal/events/*`.
- **신규 확장 경로** — `/api/v1/waves/*`, `/api/v1/transfers/*`(STO), `/api/v1/labels/*`(ZPL/PDF 생성), `/api/v1/pda/*`(단일 스캔 왕복 최적화 경량 응답), `/api/v1/racks/*`(랙 시각화).
- **공통 규칙** — OpenAPI 3.1 Contract-First(`openapi.yaml` 선커밋), JSON camelCase, RFC 9457 오류 모델, 모든 쓰기 API `Idempotency-Key` 필수.

### 5.2 인증 및 RBAC (`REQ-WMS-02`)
- Keycloak Realm `ax-enterprise`, 공개 클라이언트 `ax-wms-web`(PKCE `S256`), scope `openid email profile ax-claims`.
- 역할 계층 — `wms:viewer` < `wms:operator` < `wms:approver` < `wms:admin` (+ `platform:auditor` 읽기 전용). 모든 쿼리에 JWT `company_code` 경계 강제.

### 5.3 CloudEvents 1.0 발행·구독
- **발행 (기존 승계 + 확장)** — `com.ax.wms.goods-receipt.recorded.v1`, `com.ax.wms.goods-issue.recorded.v1`, `com.ax.wms.stock.adjusted.v1`, (신규 후보) `com.ax.wms.warehouse.synced.v1`(창고·로케이션 SSOT), `com.ax.wms.sto.dispatched.v1`.
- **구독** — `com.ax.mdm.item.{created,updated,deactivated}.v1`, `com.ax.mdm.org.updated.v1`, `com.ax.mdm.partner.{created,updated}.v1`, `com.ax.erp.shipment-instruction.{issued,cancelled}.v1`, (후속) `com.ax.qms.hold.{placed,released}.v1`, `com.ax.ehs.chemical.regulated.v1`.

---

## 6. UI/UX Architecture (`STD-UI-00~09`, 안 A 확정)

### 6.1 데스크톱 관리 셸 (`apps/wms-web/app/(desktop)/`, `:3002`)
- Next.js LTS + React 19 + TypeScript strict + Tailwind CSS (`output: 'standalone'`).
- `http://localhost:3010/ax-common.js` 1줄 로드 및 `window.AX_USER`, `window.AX_LOGOUT`, `window.AX_NOTIFICATIONS` 연동.
- 상단 컨텍스트 바에 **12개 거점(공장 7 + 판매법인 5) 전환 필터** 및 **거점 로컬 타임존 표시** 적용.

| 1차 탭 (6탭) | 하위 메뉴 (LNB, 2차) | 벤치마킹 패턴 |
|---|---|---|
| **① WMS 홈 (집 SVG)** | 12거점 통합 재고 현황 · 오늘의 입출고/Wave · 유효기간 임박/위험물 경보 | Manhattan 통합 가시성 |
| **② 입고·적치** | 입고 예정/등록(PO·MES·STO) · 검수/LOT·S/N 등록 · 적치 지시 | Blue Yonder · 아세테크 |
| **③ 출고·Wave** | ERP 출하지시 · 옴니채널 Wave 편성 · 피킹/패킹 · 라벨(ZPL/PDF)·ASN | Manhattan · Nexplant |
| **④ 재고·추적** | 재고 현황(Box/PLT 환산) · LOT/S/N·UDI 이력추적 · 랙(Rack) 시각화 · 실사/조정/Hold | Blue Yonder · 아세테크 |
| **⑤ 거점·STO·보세** | 12거점 창고/로케이션(SSOT) · 사간이동(STO)·In-Transit · 보세/수출 패킹 | G-WMS · Nexplant |
| **⑥ PDA 모드 전환** | `/pda` 경량 스캔 작업 화면 바로가기 | 아세테크 |

### 6.2 산업용 PDA 전용 경량 레이아웃 (`apps/wms-web/app/pda/`)
- 데스크톱 GNB/LNB/차트 번들을 로드하지 않는 독립 경량 레이아웃으로 바코드 스캐너 키보드 웨지(Enter 자동 트리거) 입력 즉시 처리한다.
- 핵심 5개 화면 — 입고 스캔 · 적치 이동 · Wave 피킹 · 로케이션 이동 · 재고 실사.

---

## 7. 단계별 구현 로드맵 및 검증 기준 (목표 → 검증)

### Phase 0. 착수 게이트(G0) 및 Cargo Workspace 기반 (1주)
- **작업** — `REQ-WMS-01`/`REQ-WMS-02` 승인 확인, `AX-WMS/services/` Cargo Workspace(6개 Crate) 및 `apps/wms-web`(안 A, `standalone`) 스캐폴딩, 기존 17개 테이블 SQLx 베이스라인 마이그레이션, `wms-core`(JWKS·RBAC·RFC 9457·Idempotency-Key) 구현.
- **검증** — `cargo clippy --workspace -- -D warnings && cargo test --workspace` 통과, `/api/v1/health/ready` 200 OK, 무토큰 401·역할 불일치 403·타 회사 403 단위 테스트 통과.

### Phase 1. 기존 G1~G3 핵심 기능 Rust 1:1 이식 및 컷오버 검증 (2~3주)
- **작업** — `wms-master-sync`(MDM 품목 4대 불변식 + Snapshot Pull), 창고/로케이션 SSOT, 입고→Ledger→재고잔량, ERP 출하지시→할당(`FOR UPDATE`+`version`)→피킹→전량/부분출고, 실사/조정, `ax-wms-worker`(Outbox→ERP/Archive 릴레이) 구현.
- **검증** — 기존 ERP↔WMS O2C E2E(전량출고 + 4+6 부분출고 + Back Order) 우회 없이 관통 PASS, 동시 피킹 50-thread 부하 테스트에서 음수재고 0건, `scripts/verify-master-sync.sh` `wms` 대사 PASS.

### Phase 2. 4대 벤치마킹 하이브리드 핵심 도메인 확장 (3주)
- **작업** — 12개 거점 프로파일(`warehouses`/`locations` 확장), 제품군 이원화(`item_wms_profiles`), `stock_lots`/`stock_serials`(의료기기 UDI·FEFO, 배터리 S/N·Grade·SoC 구역제한, 전장 릴 번호), 옴니채널 `pick_waves`/`pick_tasks`, 공장↔법인 사간이동(`stock_transfers`), Box/PLT 입수량 환산.
- **검증** — FEFO 만료일 우선 할당·배터리 SoC 초과 구역 입고 차단(422)·STO In-Transit→도착 입고 정합성 통합 테스트 PASS.

### Phase 3. 라벨 엔진(`wms-label`), 랙 시각화 및 PDA 경량 UX (2주)
- **작업** — `wms-label` Crate(삼성·LG 표준 ZPL/PDF 바코드·QR·수출 패킹 리스트), `apps/wms-web` 데스크톱 6탭 + 창고 랙(Rack) 시각화, `/pda/*` 초경량 스캔 UI 5종 구현, `ax-common.js` 9대 UI 규칙 적용.
- **검증** — ZPL/PDF 스냅샷 생성 테스트 통과, PDA 스캔 API p95 < 100ms(워커 부하 동시 실행 시 무영향), `STD-UI-00~09` 브라우저 점검 10/10 통과.

### Phase 4. 컷오버, 기존 NestJS 앱 은퇴 및 E2E 관통 완료 (1주)
- **작업** — `start-wsl-all.sh` `:4030`/`:3002` 대상을 `AX-WMS` Rust + Next.js `standalone`으로 전환, `AX-Platform/platform/apps/wms`·`wms-web` 은퇴, Keycloak `ax-wms-web` 실로그인 E2E 및 `dev-standards.md` 3장·9장 갱신 요청.
- **검증** — 우회 없는 전사 E2E 관통 테스트(`ADR-022` P-B5~P-B8) 통과 및 `AX-EP-STD-001` 8장 온보딩 체크리스트 12개 항목 100% 완료.

---

## 부록. AX-WMS 전용 바이브 코딩 마스터 프롬프트 (Rust & Crate 기준선)

신규 기능 구현 세션 시작 시 아래 제약 블록을 기준으로 코드를 작성한다.

```text
[AX-WMS RUST & CRATE ENGINEERING CONTRACT]
1. Architecture: Rust 2021 Cargo Workspace (wms-core, wms-master-sync, wms-domain, wms-label, ax-wms-api, ax-wms-worker) + Next.js LTS standalone (apps/wms-web, /pda/* 경량 분리).
2. DB & Precision: Central PostgreSQL axedp.wms only (NO SQLite/file cache). Every core table includes company_code('AX') & warehouse_id. All timestamps UTC TIMESTAMPTZ. All quantities rust_decimal::Decimal (NUMERIC(15,3), NO f64).
3. Stock Atomicity (MANDATORY):
   - stock_ledger_entries is strictly append-only (never UPDATE/DELETE).
   - Every balance mutation runs inside sqlx::Transaction with deterministic ORDER BY + SELECT ... FOR UPDATE + version = version + 1 + DB CHECK(on_hand - allocated - hold >= 0).
4. Dual-Mode SKU & Hybrid Rules:
   - Medical/Battery/Auto: enforce LOT/Serial(S/N), FEFO/FIFO, UDI, Grade, SoC hazmat zone limit, JSONB attributes.
   - Consumer/Filter: Box/PLT UoM conversion and Wave Picking.
5. Isolation & Contracts:
   - Never block ax-wms-api PDA scan paths with ERP/EDI/label/WCS I/O; offload via wms.outbox / ax-wms-worker.
   - Contract-First OpenAPI 3.1, camelCase JSON, RFC 9457 Problem Details, Idempotency-Key on all writes, Keycloak JWKS + wms:* RBAC + company_code isolation.
6. Verification Gate: Run `cargo clippy --workspace -- -D warnings && cargo test --workspace` before reporting completion.
```
