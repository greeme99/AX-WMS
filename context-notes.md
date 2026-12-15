
## 2026-07-25 Claude 요청 — 22호 지원요청서

정본은 `Project_document/22_Codex_지원요청서_v1.md`다. 본 항목은 포인터이며 회신은 이 파일 말미에 append 한다.

- **본 도메인 요청.** C-2-3 (goods-receipt.recorded ERP 매입 계상 연계 요건 — C2 단절점)
- **SLA.** ADR-022 P-B8 — 접수 후 1 Wave 이내 처리 또는 보류 사유 기록. 미처리 시 신규 Gate·Wave 진입 금지.
- **판정 기준 변경.** ADR-022 P-B5(무우회)·P-B6(제3자 재현·SKIP은 PASS 아님)가 발효했다. DB 직접 주입·중간 엔드포인트 직접 호출이 포함된 검증은 "구간 검증"으로 표기하며 관통에 집계하지 않는다.
- **git 도입.** 본 리포에 2026-07-25 초기 커밋이 생성됐다(D3 승인). 작업 전 `git status`로 시작하고 논리 단위로 커밋한다.
- **부채 대장.** `Project_document/21_이벤트_부채대장_v1.md`가 이벤트 부채의 유일한 정본이다(P-B7 전수 집계).

## 2026-07-25 Claude 요청 — 24호 (2차)

정본은 `Project_document/24_Codex_지원요청서_2차_v1.md`다. 22호 회신에 대한 회답과 후속 요청을 담았다.

- **22호 회신 회답.** 보류 2건(C-1·C-3-1)은 **모두 Codex 판단이 옳았고 원인은 Claude 소유 자산에 있었다.** 스크립트를 고쳐 통과시키지 않고 결함을 문서로 회신한 처리가 정확했다(ADR-021 O-3 · ADR-022 P-B6).
- **본 도메인 요청.** **R-4-1 (C-2-3 재요청 — goods-receipt.recorded ERP 매입 계상 요건. 22호 회신 미접수)**
- **해소된 차단 2건.** ① `seed-plm-actors.sh` v2 — Keycloak 24+ unmanaged 속성 차단·VERIFY_PROFILE 동적 필수액션·비밀번호 재설정을 처리하고 속성 영속 검증(§7)과 grant 원본 오류 출력(§8)을 추가했다 ② **ADR-023 + `23_MDM_PLM_위임계약_v1.md`** — MDM 위임 계약을 확정하고 MDM 측 구현(마이그레이션·엔드포인트·DB 멱등)을 완료했다.
- **SLA.** ADR-022 P-B8 — 접수 후 1 Wave 이내 처리 또는 보류 사유 기록.

## 2026-07-25 Claude 통보 — ADR-024 발효 (Event Archive · P-B9)

24호 §5-1에 **R-6(Event Archive 배선)** 을 예고로 추가했다. 설계 정본은 `Project_document/26_Event_Archive_설계서_v1.md`다.

- **배경.** 귀 팀 C-2 회신에서 드러난 "발행 보류 9종이 EIS 대기" 병목을 EA가 재검토했다(`25_EIS_우선순위_재검토_v1.md`). 결론은 **EIS 본체는 P4 유지, Data Platform 수집 계층(Event Archive)만 P2로 분리 상향**이다. 귀 팀의 "발행 보류" 판단은 그대로 유효하다.
- **⚠ P-B9 아카이브 비집계.** **Event Archive는 소비자로 집계하지 않는다.** 21 대장 "소비자" 칸에 기재 금지, 아카이브 수신으로 D1~D3 등급이 바뀌지 않는다. **"아카이브가 받으니 고아 발행이 아니다"는 P-B4·P-B7 위반**이다. 회신·보고에서 아카이브를 소비자로 계산하지 않는다.
- **R-6 범위.** 소유 도메인 Outbox에 `archived_at` 컬럼 추가 + 릴레이에 아카이브를 **추가 대상**으로 배선 + `ARCHIVE_URL` 환경변수. 기존 업무 소비자 전달은 변경하지 않는다.
- **착수 조건.** `R-1 완료 → R-2 완료 → Claude의 apps/archive 가동 통지 → R-6`. **지금 착수하지 않는다.** 아카이브 앱이 뜨기 전에 배선만 하면 실패 로그만 쌓인다.
- **제외.** `crm.interaction.recorded` 등 개인정보 포함 이벤트는 개인정보 정책 승인 전까지 배선에서 제외한다(26 §9-3).
- **발행 재개 시점.** 발행 보류 이벤트의 재개는 **각 도메인 G1 DDL 적용 시점**이다(ADR-024 A-4). 아카이브가 생겨도 지금 발행을 켜지 않는다.

## 2026-07-25 Claude 요청 24호 R-4-1 회신

| 요청 | 상태 | 내용 |
|---|---|---|
| `com.ax.wms.goods-receipt.recorded.v1` ERP 매입 계상 요건 | 완료 | 기존 `p2-procure-to-pay-goods-receipt-contract-review.md`를 기준으로 요건을 재확인했다. C2 최소 계약은 `refType=PURCHASE_ORDER`, `refId=ERP purchaseOrderLineId`, `refDoc=poNo`, WMS Outbox Event ID Inbox 멱등이다. |
| 회계 처리 경계 | P2 이월 | ERP는 실물 입고를 회계재고·GRNI 근거로 반영한다. 공급사 Invoice와 AP 확정은 별도 3-way match 후 처리하며, 입고 Event 수신만으로 AP를 확정하지 않는다. |
| 구현 선행 | 보류 | WMS 입고 DTO·DB에 ERP PO Line ID가 없고 현재 `refDoc`은 WMS 입고번호다. 중앙 Payload의 가산 확장, PO Projection·상관 필드, 취소·반품·수량정정 Event와 품질보류 회계 시점 승인 후 P2에서 구현한다. |

- 기존 Event 타입 재사용이 타당하며, 중앙 Catalog 변경과 WMS 제품 코드는 수행하지 않았다.
- Event Archive는 이 ERP 소비자 계약을 대체하지 않으며 P-B9상 소비자로 집계하지 않는다.


## 2026-12-14 사용자 확정 — AX-WMS Rust & Crate 전환 운영 구조 (G0)

- **운영 구조(안 A 확정)** — Rust 2021 + Cargo Workspace 멀티 Crate(`:4030`) + Next.js LTS + React 19 + TypeScript strict + Tailwind(`apps/wms-web`, `:3002`, `output: 'standalone'`, `STD-ARC-01`·`ADR-026` 준수).
- **저장소 분리** — 독립 Git 저장소(`AX-WMS/`, `origin: greeme99/AX-WMS.git`)로 코드 이관. 컷오버 완료 후 `AX-Platform/platform/apps/wms`·`wms-web` 은퇴.
- **포트·DB·계약 승계** — Web `3002`, API `4030`, 중앙 PostgreSQL `axedp.wms` 기존 17개 테이블 및 OpenAPI/CloudEvents 계약을 그대로 승계해 ERP·MDM·Archive 릴레이 무수정 컷오버.
- **표준 개정 선행** — `docs/requests/REQ-WMS-01_표준개정_Rust편입_및_독립저장소전환_요청_v1.md`, `docs/requests/REQ-WMS-02_Keycloak_SSO_PKCE_및_마스터릴레이_점검요청_v1.md` 작성 완료.
- **개발계획 확정** — 4대 벤치마킹(Manhattan Active WM · Blue Yonder WMS · G-WMS/Nexplant · 아세테크) 하이브리드 채택 설계 완료(`docs/00_벤치마킹_및_구성요구사항.md`, `docs/01_AX-WMS_Rust전환_개발계획서_v1.md`, `checklist.md`). 6개 Crate(`wms-core`, `wms-master-sync`, `wms-domain`, `wms-label`, `ax-wms-api`, `ax-wms-worker`) + `apps/wms-web`(데스크톱 + `/pda/*` 경량 분리).
- **P0~P4 구현·검증 완료 (2026-12-14)** — Rust 6-Crate Workspace(`wms-core`, `wms-master-sync`, `wms-domain`, `wms-label`, `ax-wms-api`, `ax-wms-worker`) + `apps/wms-web`(Next.js `standalone`, 데스크톱 6탭 + `/pda` 초경량) 구현 완료. `cargo clippy --workspace --all-targets -- -D warnings` 0건, 단위 테스트 11/11 PASS, 실 PostgreSQL 격리 DB 통합 테스트 2/2 PASS(50-task 동시 할당 음수재고 0건 · FEFO · MDM 4대 불변식), 실기동 HTTP E2E(`tests/e2e/run.sh`) 5/5 PASS.
- **다음 단계** — 플랫폼/IMP의 `REQ-WMS-01`~`03` 반영(`start-wsl-all.sh` 전환·`dev-standards.md` 갱신·기존 앱 은퇴) 후 실 Keycloak+ERP 관통 컷오버 수행.
