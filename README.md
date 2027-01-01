# AX-WMS

AX-WMS는 12개 글로벌 거점(공장 7·판매법인 5), 하이브리드 재고(BOX/PLT·LOT/FEFO·S/N·배터리 SoC 위험물), 사간이동(STO) 및 대기업 납품 라벨(ZPL)을 지원하는 스마트 창고물류(WMS) 시스템이다.

본 모듈은 `AX-EP-STD-001 v1.7`, `ADR-027`, `MASTER_DATA_STANDARD.md` 기준선에 따라 독립 Rust + Next.js 저장소로 구축되었다.

## 기술 스택 및 배치

| 항목 | 구성 |
|---|---|
| Backend API | Rust 2021 · Cargo Workspace 6-Crate (`ax-wms-api`, `ax-wms-worker`, `wms-core`, `wms-domain`, `wms-label`, `wms-master-sync`) · Axum 0.7 · sqlx 0.8 (`127.0.0.1:4030`) |
| Frontend Web | Next.js 16 (App Router, `output: 'standalone'`) · React 19 · TypeScript (`:3002`, `apps/wms-web`) |
| Database | 중앙 PostgreSQL(`:15432`) `axedp` 내 전용 스키마 `wms` |
| Auth / SSO | Keycloak(`ax-enterprise`) OIDC `ax-wms-web` (Authorization Code + PKCE `S256`) |
| Event Sync | MDM(`item.*`, `org.updated`) · ERP(`erp-shipment-instruction-*`) 수신 및 `wms-goods-issue` Outbox 발행 |

## 사용자 가이드

상단 `사용자 가이드` 버튼에서 **E2E 시나리오 · Playbook · 사용설명서** 3탭을 본다(`STD-UI-10`). 플레이북 체크 진도는 로그인 계정에 저장한다(`GET/PATCH /api/v1/me/playbook-progress`).

- 진도 테이블: `services/crates/ax-wms-api/migrations/202701010001_playbook_progress.sql` 적용이 필요하다.

## 화면 사용 조건

- 조회·처리에는 Keycloak realm 역할 `wms:viewer` 이상이 필요하다(승인·조정 `wms:approver`, 창고 생성·DLQ `wms:admin`).
- 출고는 `할당 → 피킹 완료 → 출고확정` 순서다.
- Wave 편성과 거점 이동(STO) 생성 화면은 아직 없다.

## 실행 및 검증

```bash
# 1. Rust 단위 테스트 및 빌드
cd services && cargo test && cargo build --bin ax-wms-api

# 2. Next.js 프로덕션 빌드
cd apps/wms-web && npm run build
```

통합 기동 스크립트(`AX-EP/start-wsl-all.sh`) 실행 시 `ax-wms-api(:4030)`와 `wms-web(:3002)`가 자동으로 기동된다.

웹은 standalone 빌드본으로 실행되므로, 코드를 고친 뒤에는 `npm run build` 하고 `:3002` 프로세스를 다시 띄워야 반영된다.
