# AX-WMS 표준 개정(Rust 편입) 및 독립 저장소 전환 요청

| 항목 | 내용 |
|---|---|
| 문서 ID | REQ-WMS-01 |
| 버전 | v1.0 (2026-12-14) |
| 요청 주체 | AX-WMS |
| 수신 | 플랫폼팀(EA) · AX-IMP(전산팀 MIS) |
| 근거 규칙 | `AX-EP-STD-001 v1.6` 1장·2장(`STD-ARC-01`, `STD-ARC-10`~`13`)·3장·9장, `06_Platform_Standard_ADR_v1.md` |

---

## 1. 요청 배경

2026-12-14 사용자 의사결정에 따라 **AX-WMS** 백엔드를 기존 NestJS+Prisma(`AX-Platform/platform/apps/wms`)에서 **Rust 2021 + Cargo Workspace(멀티 Crate)** 구조로 전환하고, 프론트엔드는 `STD-ARC-01`(`ADR-026`) 정합 **안 A(Next.js LTS `output: 'standalone'`)**를 적용한다. 또한 실행 코드를 독립 Git 저장소(`AX-WMS/`)로 일원화하되 기존 포트·DB 스키마·API/Event 계약을 그대로 승계하여 타 시스템(ERP·MDM·MES·Archive) 영향을 최소화한다.

## 2. 사용자 확정 기준선 (2026-12-14)

| 항목 | 확정 내용 | 비고 |
|---|---|---|
| **운영 구조 (안 A)** | Rust Cargo Workspace 멀티 Crate(`:4030`) + Next.js LTS + React 19 + TS strict + Tailwind(`apps/wms-web`, `:3002`, `output: 'standalone'`) | `STD-ARC-01`(`ADR-026`) 100% 준수 |
| **저장소 전략** | 독립 Git 저장소(`AX-WMS/`, `origin: greeme99/AX-WMS.git`)로 코드 이관 | 컷오버 완료 후 `AX-Platform/platform/apps/wms`, `wms-web` 은퇴 |
| **포트·DB·계약 승계** | Web `3002` · API `4030` · PG `axedp.wms` · 기존 OpenAPI 3.1 및 CloudEvents 1.0 승계 | ERP·MDM·Archive 릴레이 URL 무수정 |
| **표준 개정 선행** | 코드 착수 전 본 요청서(`REQ-WMS-01`) 및 `REQ-WMS-02`로 표준·레지스트리 개정 선행 | `AX-EP-STD-001` 1장 준수 |

## 3. 표준 개정 및 레지스트리 갱신 요청

### 3.1 `STD-ARC-10` Rust 적용 대상 확대
- `AX-IMP`, `AX-AMP`, `AX-HRP`, `AX-FPnMRP`, `AX-CRM`, `AX-EHS`와 동일하게 **`STD-ARC-10`(Rust · Axum · SQLx, `STD-ARC-02` 예외)** 적용 대상에 **AX-WMS** 등재를 요청한다.
- Rust Workspace 초안은 `wms-core`, `wms-master-sync`, `wms-domain`, `ax-wms-api`(필요 시 `ax-wms-ingest` 분리)로 구성하며, 세부 Crate 경계는 개발 요구사항 확정 시 개발계획서에 반영한다.

### 3.2 플랫폼 레지스트리(`dev-standards.md` 3장 · 9장) 갱신
기존 포트·스키마를 유지하면서 스택과 저장소 비고만 갱신한다.

| 모듈 | Web | API | Keycloak client | DB / 스키마 | 비고 (갱신안) |
|---|---|---|---|---|---|
| **AX-WMS** | `3002` | `4030` | `ax-wms-web` | PG `axedp.wms` | Next.js LTS(`STD-ARC-01`) + Rust Cargo Workspace(`STD-ARC-10`) · 독립 Git(`AX-WMS/`) · 창고/로케이션 SSOT |

### 3.3 기동 스크립트 전환 및 기존 앱 은퇴 절차 (`start-wsl-all.sh`)
- **개발·검증 기간** — 기존 `AX-Platform/platform/apps/wms`(:4030)와 충돌하지 않도록 격리 포트에서 관통 검증 완료 후 컷오버한다.
- **컷오버 시점** — `start-wsl-all.sh`의 `wms`(:4030)와 `wms-web`(:3002) 기동 대상을 `AX-WMS/services`(Rust 바이너리) 및 `AX-WMS/apps/wms-web`(Next.js `standalone`)으로 전환하고, 기존 `AX-Platform/platform/apps/wms`·`wms-web`을 은퇴 처리한다.

## 4. 타 도메인 무영향(승계) 원칙

- **DB 스키마(`STD-ARC-12`)** — 중앙 PostgreSQL(`ax-postgres :15432`) `axedp.wms` 기존 17개 테이블을 SQLx 마이그레이션 기준선으로 승계하며, 운영 환경 SQLite·로컬 파일 캐시를 금지한다.
- **SSOT 및 동기화(`STD-ARC-13`)** — WMS의 창고·로케이션 SSOT 원장과 MDM 품목 Projection 소비자 4대 불변식(`verify-master-sync.sh`)을 그대로 유지한다.
- **API·Event 계약(`STD-ARC-04`, `STD-ARC-05`)** — 기존 `/api/v1/*`, `/api/v1/internal/events/*`, Outbox→ERP/Archive 릴레이(`goods-receipt.recorded.v1`, `goods-issue.recorded.v1`, `stock.adjusted.v1`) 하위호환을 보장한다.

## 5. 회신 필요 항목

1. `STD-ARC-10` Rust 적용 대상에 **AX-WMS** 등재 승인 여부.
2. `AX-WMS/` 독립 저장소 이관 및 컷오버 후 `AX-Platform/platform/apps/wms`·`wms-web` 은퇴 절차 승인 여부.
3. `dev-standards.md` 3장·9장 갱신 반영 일정.
