# AX-WMS 컷오버 기동 전환·레지스트리 갱신 및 기존 앱 은퇴 요청

| 항목 | 내용 |
|---|---|
| 문서 ID | REQ-WMS-03 |
| 버전 | v1.0 (2026-12-14) |
| 요청 주체 | AX-WMS |
| 수신 | 플랫폼팀(EA) · AX-IMP(전산팀 MIS) |
| 연계 문서 | [REQ-WMS-01](REQ-WMS-01_표준개정_Rust편입_및_독립저장소전환_요청_v1.md), [REQ-WMS-02](REQ-WMS-02_Keycloak_SSO_PKCE_및_마스터릴레이_점검요청_v1.md), [02_AX-WMS_컷오버_및_기존앱_은퇴_런북_v1.md](../02_AX-WMS_컷오버_및_기존앱_은퇴_런북_v1.md) |

---

## 1. 요청 배경

AX-WMS Rust & Crate(6개 Crate) 및 Next.js `standalone`(`apps/wms-web`, 데스크톱 6탭 + `/pda` 초경량 레이아웃) P0~P4 구현과 실 PostgreSQL 50-task 동시성·FEFO·MDM 4대 불변식·HTTP E2E 검증을 완료했다. 플랫폼 소유 공용 파일 전환과 기존 NestJS/Next.js 앱 은퇴를 요청한다.

## 2. 플랫폼/IMP 반영 요청 항목 (비간섭 경계 준수)

1. **`start-wsl-all.sh` 기동 대상 전환**
   - API(`:4030`) — `AX-Platform/platform/apps/wms` 대신 `AX-WMS/services`의 `ax-wms-api` 및 `ax-wms-worker` 기동.
   - Web(`:3002`) — `AX-Platform/platform/apps/wms-web` 대신 `AX-WMS/apps/wms-web` (`output: 'standalone'`) 기동.
   - 기존 `MDM_RELAY_MAP`, `EVENT_RELAY_MAP`, `OUTBOX_HTTP_GOODS_ISSUE_URL`, `ARCHIVE_URL` 포트(`:4030`)는 수정 없이 유지한다.
2. **`AX-Platform/platform/apps/all-in-one-portal/dev-standards.md` 갱신**
   - `STD-ARC-10` Rust 적용 대상에 `AX-WMS` 등재.
   - 3장 레지스트리 `AX-WMS` 행에 `Next.js LTS(STD-ARC-01) + Rust Cargo Workspace(STD-ARC-10) · 독립 Git(AX-WMS/)` 반영 및 `ax-wms-web`의 `(예정)` 표기 해소.
   - 9장 준수 현황표에 `AX-WMS (Rust + Next.js standalone)` 최신 결과 반영.
3. **기존 앱 은퇴 처리**
   - 컷오버 및 실 E2E 관통 확인 후 `AX-Platform/platform/apps/wms` 및 `AX-Platform/platform/apps/wms-web` 아카이브/제거.
