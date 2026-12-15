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

## 실행 및 검증

```bash
# 1. Rust 단위 테스트 및 빌드
cd services && cargo test && cargo build --bin ax-wms-api

# 2. Next.js 프로덕션 빌드
cd apps/wms-web && npm run build
```

통합 기동 스크립트(`AX-EP/start-wsl-all.sh`) 실행 시 `ax-wms-api(:4030)`와 `wms-web(:3002)`가 자동으로 기동된다.
