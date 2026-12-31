# AX-WMS Rust & Crate 전환 체크리스트

근거 기준은 `AX-EP-STD-001 v1.6` 8장 및 [01_AX-WMS_Rust전환_개발계획서_v1.md](docs/01_AX-WMS_Rust전환_개발계획서_v1.md)다.

## A. 착수 게이트(G0) 및 플랫폼 선행 요청

- [x] 운영 구조 확정 — 안 A(Next.js LTS `output: 'standalone'` + Rust Cargo Workspace 멀티 Crate) (2026-12-14)
- [x] 저장소 전략 확정 — `AX-WMS/` 독립 Git 저장소 이관 및 컷오버 후 기존 앱 은퇴 (2026-12-14)
- [x] 포트·DB·계약 승계 확정 — Web `3002`, API `4030`, PG `axedp.wms` 17개 테이블 및 OpenAPI·CloudEvents 승계 (2026-12-14)
- [x] 표준 개정 요청서 선행 작성 — `REQ-WMS-01`, `REQ-WMS-02` 작성 완료
- [ ] `REQ-WMS-01` 승인 — `STD-ARC-10`(Rust) 편입 및 `dev-standards.md` 3장·9장 갱신
- [ ] `REQ-WMS-02` 승인 — Keycloak `ax-wms-web` 실반영(`ax-claims`·`wms:*` 역할) 및 MDM 릴레이 확인

## B. AX-EP-STD-001 8장 신규·전환 모듈 체크리스트 (12개 필수)

- [ ] 3장 레지스트리에 Rust + Next.js 전환 비고 및 `ax-wms-web` 확정을 반영했다.
- [ ] Keycloak client(`ax-wms-web`, PKCE `S256`) 실로그인과 `wms:*` 역할 403 경계를 검증했다.
- [x] `apps/wms-web` 데스크톱 레이아웃에 `http://localhost:3010/ax-common.js` 한 줄을 추가했다(`STD-UI-07`).
- [x] 헤더 `<header>`, 메뉴 탭 `<nav>`, 홈 탭(MES 집 SVG) 첫 항목 배치(`STD-UI-00`, `STD-UI-05`).
- [x] `window.AX_USER`, `window.AX_LOGOUT` 훅을 구현했다(`STD-UI-06`).
- [x] 사이드바(`<aside>`) 및 `window.AX_NOTIFICATIONS` 연동, 중복 UI 요소 미배치(`STD-UI-01`, `STD-UI-08`, `STD-UI-09`).
- [x] 로그인 화면은 Keycloak 로그인 버튼 한 개로 구성했다(`STD-AUTH-01`). (`/login`, `/auth/callback` PKCE `S256` 구현 완료)
- [x] OpenAPI 3.1 계약(`openapi.yaml`)과 CloudEvents 1.0 스키마를 코드보다 먼저 커밋했다(`STD-ARC-04`, `STD-ARC-05`).
- [ ] 관통 테스트를 우회 없이 실제 연동으로 수행하고 결과를 기록했다(`STD-ARC-08`).
- [x] `ax-postgres :15432` 전용 스키마 `axedp.wms`를 승계·확장하고 운영 SQLite·파일 캐시 의존을 제거했다(`STD-ARC-12`).
- [ ] 마스터데이터 SSOT 4대 불변식(`company_code=AX`, 이중 키, 멱등, `NOOP_STALE`, Snapshot Pull) 및 `scripts/verify-master-sync.sh` PASS(`STD-ARC-11`, `STD-ARC-13`).
- [ ] `dev-standards.md` 9장 준수 현황표에 전환 결과를 반영했다(IMP 요청).

## C. Phase별 개발 마일스톤

### P0. Cargo Workspace 및 기반 구축
- [x] `AX-WMS/services/` Cargo Workspace(`wms-core`, `wms-master-sync`, `wms-domain`, `wms-label`, `ax-wms-api`, `ax-wms-worker`) 초기화
- [x] 기존 17개 테이블 SQLx 베이스라인 마이그레이션 및 DB CHECK(음수재고 금지) 적용
- [x] `wms-core` Keycloak JWKS·`wms:*` RBAC·`company_code`·RFC 9457·`Idempotency-Key` 구현
- [x] `apps/wms-web` Next.js LTS(`output: 'standalone'`) 데스크톱 셸 및 `/pda/*` 경량 레이아웃 골격 구축

### P1. 기존 G1~G3 핵심 기능 Rust 1:1 이식 및 동시성 검증
- [x] `wms-master-sync` MDM 품목 Projection(4대 불변식) 및 창고·로케이션 SSOT API 구현
- [x] 입고→Append-only Ledger→재고잔량 및 ERP 출하지시→할당(`FOR UPDATE`+`version`)→피킹→전량/부분출고 구현
- [x] 재고실사·승인조정 및 `ax-wms-worker` Outbox→ERP/Archive 릴레이 구현
- [x] 격리 PostgreSQL 50-task 동시 할당 음수재고 0건 · FEFO · MDM 4대 불변식 통합 테스트 PASS (`pg_integration`) — ERP↔WMS 실 O2C 관통은 컷오버 후 수행

### P2. 4대 벤치마킹 하이브리드 도메인 확장
- [x] 12개 거점(`warehouses`/`locations` 확장: 공장 7 + 판매법인 5 + 보세 + 위험물 구역) 및 UTC/거점 타임존 적용
- [x] 제품군 이원화(`item_wms_profiles`), `stock_lots`/`stock_serials`(의료기기 UDI·FEFO, 배터리 S/N·Grade·SoC 구역제한, 전장 릴 번호) 구현
- [x] 옴니채널 Wave Picking(`pick_waves`/`pick_tasks`), Box/PLT 입수량 환산, 사간이동(`stock_transfers` STO) 구현

### P3. 라벨 엔진(`wms-label`), 랙 시각화 및 PDA 경량 UX
- [x] `wms-label` 대기업(삼성·LG) 표준 ZPL·PDF 라벨 및 수출 패킹 리스트(CSV·PDF) + `/api/v1/labels/*` 이력 저장 구현
- [x] `apps/wms-web` 데스크톱 6탭 실 라우트 + 창고 랙(Rack) 시각화(`/inventory`, `/api/v1/racks/map`) + `standalone` 빌드 검증 완료
- [x] `/pda/*` 산업용 PDA 경량 스캔 화면 5종 전체 실 API 연동 + 100-scan 부하 검증 PASS (`p95 = 19.79 ms < 100 ms`)

### P4. 컷오버 및 기존 앱 은퇴
- [x] 컷오버 런북([02_AX-WMS_컷오버_및_기존앱_은퇴_런북_v1.md](docs/02_AX-WMS_컷오버_및_기존앱_은퇴_런북_v1.md)) · `REQ-WMS-03` 작성 및 HTTP E2E 스크립트([tests/e2e/run.sh](tests/e2e/run.sh)) 5/5 PASS
- [ ] 플랫폼/IMP 승인 후 `start-wsl-all.sh` `:4030`/`:3002` 전환 · 기존 `AX-Platform/platform/apps/wms`·`wms-web` 은퇴 및 실 Keycloak+ERP E2E 관통 완료
