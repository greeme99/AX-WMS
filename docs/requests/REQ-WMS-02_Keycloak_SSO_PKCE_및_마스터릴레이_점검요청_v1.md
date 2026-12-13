# AX-WMS Keycloak SSO(PKCE) 검증 및 마스터 이벤트 릴레이 점검 요청

| 항목 | 내용 |
|---|---|
| 문서 ID | REQ-WMS-02 |
| 버전 | v1.0 (2026-12-14) |
| 요청 주체 | AX-WMS |
| 수신 | 플랫폼팀 · AX-IMP(전산팀 MIS) |
| 근거 규칙 | `AX-EP-STD-001 v1.6` 5장(`STD-AUTH-01~06`) · `STD-ARC-11`, `STD-ARC-13` · `MASTER_DATA_STANDARD.md v1.4` |

---

## 1. Keycloak 클라이언트 실반영 확인 (`ax-wms-web`)

`AX-Platform/platform/infra/keycloak/seed-web-sso-clients.sh`에 `ax-wms-web`(`http://localhost:3002`) 시드가 등록돼 있으나 `dev-standards.md` 3장·9장에는 `(예정)` 상태다. 신규 Rust + Next.js(`apps/wms-web`) 전환 시 `STD-AUTH-01` PKCE 전용 로그인을 적용하기 위해 아래 항목의 실행 Realm(`ax-enterprise`) 반영 확인을 요청한다.

- **Client ID** — `ax-wms-web` (공개 클라이언트, Authorization Code + PKCE `S256`)
- **Default Client Scope** — `openid`, `email`, `profile`, `ax-claims`
- **Valid Redirect URIs** — `http://localhost:3002/auth/callback` (및 루트 리다이렉트 허용 여부 확인)
- **Post Logout Redirect URIs** — `http://localhost:3002`
- **Web Origins** — `http://localhost:3002`, `http://localhost:3010`
- **필수 클레임** — `company_code`(`AX`), `plant_code`(`P01` 등), `roles`

## 2. Keycloak Realm 역할 계층 확인 (`wms:*`)

기존 `wms-auth.guard.ts`의 표준 역할 계층을 Rust JWKS·RBAC 미들웨어(`wms-core`)에 1:1 이식한다. 실행 Realm에 아래 역할이 시드돼 있는지 확인을 요청한다.

| 역할명 | 권한 범위 | 비고 |
|---|---|---|
| `wms:viewer` | 재고·입출고·로케이션·실사 읽기 전용 조회 | 기존 계층 유지 |
| `wms:operator` | 입고 등록/확정, 할당, 피킹, 출고 확정, 실사 입력 | 기존 계층 유지 |
| `wms:approver` | 재고조정 승인, 실사 확정, 품질 Hold/Release 확정 | 기존 계층 유지 |
| `wms:admin` | 창고·로케이션 마스터 관리 및 운영 설정 | 기존 계층 유지 |
| `platform:auditor` | 전 도메인 감사 읽기 전용 | 기존 역할 재사용 |

- 운영 모드(`APP_ENV=production`)에서는 `OIDC_AUDIENCE` 미설정 시 기동을 거부하며, 개발용 `dual` 무인증 우회는 제거한다.

## 3. 마스터데이터 이벤트 릴레이 유지 및 확장 확인 (`start-wsl-all.sh`)

기존 포트(`:4030`) 승계로 아래 릴레이는 변경 없이 동작한다.

- **유지 대상 (기존 배선)**
  - `MDM` `com.ax.mdm.item.{created,updated,deactivated}.v1` → `http://127.0.0.1:4030/api/v1/internal/events/mdm-item-{upserted,deactivated}`
  - `ERP` `com.ax.erp.shipment-instruction.issued.v1` → `http://127.0.0.1:4030/api/v1/internal/events/erp-shipment-instruction-issued`
  - `WMS` Outbox → `ERP` (`http://127.0.0.1:4020/api/v1/internal/events/wms-goods-issue`) 및 `Archive` (`http://127.0.0.1:4050/api/v1/internal/events/archive`)
- **추가 검토 대상 (신규 요구사항 확정 시 활성화)**
  - `MDM` `com.ax.mdm.org.updated.v1` → `http://127.0.0.1:4030/api/v1/internal/events/mdm-org-updated` (다사업장 `plant_code` 기준정보 동기화)
  - `MDM` `com.ax.mdm.partner.{created,updated}.v1` → `http://127.0.0.1:4030/api/v1/internal/events/mdm-partner-upserted` (입고 공급사·출고 고객사 참조)

## 4. 검증 기준

- `ax-wms-web` PKCE 로그인 시 `ax-claims` 포함 토큰 발급 및 `wms:viewer`/`operator`/`approver`/`admin` 403 경계 통과.
- `scripts/verify-master-sync.sh`의 `wms` 대사 항목 PASS 유지.
- `dev-standards.md` 3장·9장에서 `ax-wms-web`의 `(예정)` 표기 해소.
