# G3-3 RBAC·회사경계·감사로그 런타임 증적

## 검증 경계

- 일시. 2026-07-18 KST.
- 격리 DB. Docker `ax-postgres-wms`의 `ax_wms_g3_security`.
- 격리 WMS. `4019`, `AUTH_MODE=oidc`.
- 로컬 Issuer. `127.0.0.1:4100/realms/ax-test`, RSA-2048 JWKS와 1시간 만료 JWT.
- JWT Claim. `sub`, `company_code`, `plant_codes`, `roles`, `sensitivity_clearance`, `iss`, `exp`.
- 기존 4016 WMS, 개발 DB, AX-IAM·Keycloak, `@ax/auth`와 다른 중앙 packages는 변경하지 않았다.

## 인증 결과

| 시나리오 | 결과 |
|---|---|
| Public Health 무토큰 | HTTP 200 |
| 보호된 Warehouse 조회 무토큰 | HTTP 401 |
| 서명 변조 JWT | HTTP 401 |
| 정상 서명 `wms:viewer` JWT | HTTP 200 |

WMS가 자체 토큰 파싱으로 우회하지 않고 `@ax/auth`의 Remote JWKS 검증을 실제 실행했다.

## 역할 계층 결과

| 역할·요청 | 결과 |
|---|---|
| viewer Warehouse 조회 | HTTP 200 |
| viewer Goods Receipt 생성 | HTTP 403 |
| operator Warehouse 생성 | HTTP 403 |
| operator Goods Receipt 생성·확정 | HTTP 201 |
| operator 직접 Stock Adjustment | HTTP 403 |
| supervisor 직접 Stock Adjustment | HTTP 201 |
| admin Warehouse·Location 생성 | HTTP 201 |
| platform:auditor Stock 조회 | HTTP 200 |
| platform:auditor Goods Receipt 생성 | HTTP 403 |

viewer < operator < supervisor < admin 계층과 auditor 읽기 전용 규칙이 Guard 선언대로 동작했다.

## 회사경계 결과

- `company_code=1000` admin이 Body `companyCode=2000` Warehouse를 생성하려 한 요청은 HTTP 403이다.
- 회사 1000의 Warehouse 1건과 Stock 1건은 `company_code=2000` admin 조회에서 모두 0건이다.
- 회사 2000 토큰으로 회사 1000 Goods Receipt ID를 조회하면 HTTP 404다.
- 회사 2000 토큰으로 회사 1000 Warehouse에 Location을 생성하면 HTTP 404다.
- 허용된 회사 1000 재고는 입고 50과 Supervisor 조정 10을 합산해 onHand 60이다.

## 감사로그와 Side Effect 결과

허용된 업무의 `wms.audit_logs`는 다음 6건이다.

| actor_id | action | resource | company_code |
|---|---|---|---|
| g3-admin | WAREHOUSE_CREATED | Warehouse | 1000 |
| g3-admin | LOCATION_CREATED | Location | 1000 |
| event:/domains/mdm | ITEM_REFERENCE_UPSERTED | ItemReference | 1000 |
| g3-operator | GOODS_RECEIPT_CREATED | GoodsReceipt | 1000 |
| g3-operator | GOODS_RECEIPT_CONFIRMED | GoodsReceipt | 1000 |
| g3-supervisor | STOCK_ADJUSTED | StockAdjustment | 1000 |

최종 업무 건수는 Warehouse 1, Location 1, Goods Receipt 1, Stock Adjustment 1이다. Idempotency Record도 허용된 일반 쓰기 5건만 `COMPLETED/201`이며, 권한 거부·회사경계 거부 요청은 PENDING Record나 업무·도메인 감사로그를 남기지 않았다.

접근거부 자체의 중앙 `com.ax.iam.audit.recorded.v1` 발행은 IAM·Platform 책임이며 이번 WMS 도메인 감사로그 범위에는 추가하지 않았다.

## 회귀 검증

- `pnpm --filter @ax/wms test`. 22/22 통과.
- `pnpm --filter @ax/wms typecheck`. 통과.
- `pnpm --filter @ax/wms build`. 통과.
- 검증 종료 후 4019와 4100 프로세스를 종료했고 기존 4016 WMS만 Listening 상태임을 확인했다.

## 판정

G3-3의 OIDC 서명검증, 역할 최소권한, 회사 데이터 격리, JWT `sub` 기반 도메인 감사 추적이 실제 HTTP·PostgreSQL 런타임에서 통과했다. 실제 Keycloak Realm·Client·Role Mapper와 중앙 IAM 접근거부 감사 Event는 Platform 통합 Gate에서 별도로 검증한다.
