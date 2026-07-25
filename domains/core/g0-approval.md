# AX-WMS G0 승인 체크리스트

| Decision ID | 승인 항목 | 제안 | 상태 |
|---|---|---|---|
| DEC-WMS-001 | 배포 형태 | 독립 AX-WMS | **승인** (사용자 확정, 06 ADR-016) |
| DEC-WMS-002 | 실물재고 Owner | WMS 단일 Owner | **승인** (ADR-011·016) |
| DEC-WMS-003 | 출하지시 발행자 | ERP | **승인** (Claude·EA, ADR-015·016. `shipment-instruction.issued/cancelled` ERP 발행) |
| DEC-WMS-004 | MES Custody Point | 원자재 창고출고→MES 인수, 완제품 인계→WMS 입고 | **승인** (Claude, ADR-016) |
| DEC-WMS-005 | 음수재고 | 금지 | **승인(구조)** — 예외 필요 업무 유무는 G1 업무 확인 |
| DEC-WMS-006 | 부분할당 | 허용, Back Order는 ERP 판단 | **승인** (Back Order Owner ERP, ADR-015) |
| DEC-WMS-007 | Lot·Serial 정책 | 품목정책에 따라 필수 | **승인(구조 — 정책 구동)** — 적용 품목·FEFO/FIFO는 G1 업무 파라미터 |
| DEC-WMS-008 | 품질 Hold Owner | QMS 판정, WMS 상태 실행 | **승인** (Claude, 소비-only) |
| DEC-WMS-009 | 코드 위치 | `AX-Platform/platform/apps/wms` | **승인** (ADR-016) |
| DEC-WMS-010 | 중앙 Event 계약 | 기존 WMS 3종 유지, ERP 출하지시 신규 등록 | **승인** — WMS 3종 유지, ERP 출하지시는 ERP Core 착수 시 event-schema 등록 |

## G0 승인 조건

- [x] DEC-WMS-003~010의 결정 주체 승인 — Claude 주 책임자 + EA, 2026-07-18 (06 ADR-016)
- [~] `context.md`의 미결 질문 해소 — 출하지시 Event 명칭·MES Custody·QMS Hold 해소. Lot·Serial 적용범위·FEFO/FIFO·음수재고 예외는 G1 업무 파라미터로 이월
- [x] OpenAPI 3.1과 Event 후보 정적 검증 통과 — Codex, 2026-07-18
- [x] 데이터 소유권 위반 없음 — ADR-011·015·016 정합 검토 완료 (DB FK·직접 JOIN·Dual Write 금지 확인)
- [x] E2E-WMS-001~008의 책임과 기대결과 승인
- [x] Evaluator 검수 통과 — Claude 주 책임자 검토와 ADR-016 Baseline으로 대체 승인
- [x] 사용자와 Claude의 G0 승인 — Claude 승인 및 사용자 경계 승인 완료, 2026-07-18

## Claude 주 책임자 검토 기록 (2026-07-18)

CTF 지원팀(Codex)의 독립 AX-WMS G0 설계를 검토했다. ADR-011(재고 소유권)·ADR-015(OMS 취소·ERP 흡수)와 정합하며, 과설계 회피(자동화·3PL·TMS·Wave 제외)와 계약 분리 불변식이 적절하다. 6개 검토 항목을 승인하고 06 ADR-016으로 Baselined 처리했다. **G1 착수(`AX-Platform/platform/apps/wms` 스캐폴딩)를 승인한다.** 잔여 업무 파라미터(창고 수·자동화 도입, Lot·Serial 적용 품목·FEFO/FIFO, 음수재고 예외)는 G1에서 정책 구동으로 확정한다.

G0 승인 전 G1 코드, Prisma Schema, Migration, 중앙 Event Catalog 변경을 금지한다. 본 승인으로 `apps/wms` G1 착수를 허용한다. 중앙 Event Catalog는 Platform Team 책임으로 계속 분리한다.

## 사용자 최종 승인 기록 (2026-07-18)

사용자가 독립 WMS 경계 승인을 완료했다. 이에 따라 DEC-WMS-001~010과 G0 계약을 Baseline으로 고정하고 G1 Platform-Native 골격에 착수한다.
