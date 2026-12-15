# AX-WMS Rust & Crate 컷오버 및 기존 앱 은퇴 런북 v1.0

| 항목 | 내용 |
|---|---|
| 문서 ID | EDP-RUNBOOK-WMS-001 |
| 버전 | v1.0 (2026-12-14) |
| 대상 | `AX-WMS` Rust API(`:4030`) · `ax-wms-worker` · Next.js `standalone`(`:3002`) |
| 은퇴 대상 | `AX-Platform/platform/apps/wms`, `AX-Platform/platform/apps/wms-web` |

---

## 1. 사전 조건 (컷오버 게이트)

1. `REQ-WMS-01` (`STD-ARC-10` 등재), `REQ-WMS-02` (Keycloak `ax-wms-web` 실반영), `REQ-WMS-03` (`start-wsl-all.sh` 전환 승인) 완료.
2. `cd AX-WMS/services && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` 경고 0건·전체 통과.
3. 격리 DB 통합 테스트 `cargo test --test pg_integration -- --ignored` 통과(50-task 동시 할당 음수재고 0건 · FEFO · MDM 4대 불변식).
4. HTTP E2E `bash AX-WMS/tests/e2e/run.sh` 통과(`fail=0`).
5. `cd AX-WMS/apps/wms-web && npm ci && npm run typecheck && npm run build` (`output: 'standalone'`) 성공.

## 2. 무중단 컷오버 절차

1. **DB 백업 및 가산 마이그레이션 적용** — `axedp.wms` 스키마 백업 후 `202612140001_wms_baseline.sql`, `202612140002_wms_hybrid_extensions.sql` 적용(`IF NOT EXISTS` 멱등 보장).
2. **릴리즈 바이너리 빌드** — `cd AX-WMS/services && cargo build --release --bin ax-wms-api --bin ax-wms-worker`.
3. **기존 NestJS/Next.js 중지 및 신규 기동** — `:4030`(NestJS `apps/wms`)·`:3002`(Next.js `apps/wms-web`) 중지 후 동일 포트로 `ax-wms-api`(`:4030`), `ax-wms-worker`, `AX-WMS/apps/wms-web` standalone(`:3002`) 기동.
4. **기동 직후 검증** — `GET http://127.0.0.1:4030/api/v1/health/ready` (`db: "up"`), `scripts/verify-master-sync.sh` `wms` PASS, Keycloak `ax-wms-web` PKCE 로그인 및 ERP↔WMS O2C 출하지시 관통 확인.

## 3. 롤백 절차

- 이상 징후 발생 시 신규 `ax-wms-api`/`ax-wms-worker`/`apps/wms-web` 프로세스를 중지하고 기존 `AX-Platform/platform/apps/wms`·`wms-web`을 재기동한다.
- 마이그레이션이 기존 17개 테이블을 파괴하지 않는 가산(Additive) 방식이므로 DB 롤백 없이 기존 앱이 즉시 정상 동작한다.
