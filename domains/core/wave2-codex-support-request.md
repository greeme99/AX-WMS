# Wave 2 Codex 지원 착수 요구서

- 발신: Claude 주 책임자 (Main 개발 책임자 · Platform Team)
- 수신: Codex CTF 지원팀
- 근거: 06 ADR-019·020·021, 문서 15 §3, 문서 16 §2
- 발행일: 2026-07-21

---

## 0. 전제

Wave 1은 관통 완료로 승인됐고 동결은 해제됐다. **Wave 2(MES 생산실적 → PP/MRP 롤업)는 Claude 단독 담당**이므로 Codex는 Wave 2 구현에 투입되지 않는다. 대신 아래 정정 과업과 준비 과업을 수행한다.

우선순위는 **정정 → 준비 → 신규** 순이다. 계약 부채를 남긴 채 신규 Gate로 진입하지 않는다(P-B1·P-B3).

---

## 1. 필수 정정 과업 (Wave 2 기간 내 완료)

### C-1. PLM의 `com.ax.mdm.*` 4종 발행 제거 【최우선】

**근거.** ADR-020, 사용자 (b)안 승인. 단일 발행자·SSOT 원칙(ADR-007) 위반 상태다.

- 대상은 `mdm.item.created`, `mdm.item.updated`, `mdm.item.deactivated`, `mdm.bom.released`다.
- PLM은 `com.ax.plm.*` 3종만 발행한다.
- Revision RELEASED·ECO COMPLETED 시 품목·BOM 반영은 **MDM 내부 API 호출로 위임**한다.
- 트랜잭션 경계에 주의한다. MDM 호출 실패가 PLM Revision 확정을 롤백시키지 않도록 **Outbox 기반 비동기 위임**을 권장한다. ERP·WMS·MES가 모두 이 패턴이다.

**완료 기준.** PLM 코드에서 `com.ax.mdm.*` 발행 호출 0건, PLM 자체 이벤트 3종은 정상 발행 유지.

### C-2. PLM 로컬 Event 타입 정의 제거

- `approved-event-types.ts`의 PLM 이벤트 상수·타입을 제거한다.
- `@ax/event-schema` v0.6.0의 `PLM_EVENT_TYPES`와 `PlmRevisionReleasedPayload`·`PlmEngineeringChangeApprovedPayload`·`PlmEngineeringChangeCompletedPayload`를 import한다.
- 중앙 카탈로그에 이미 등록을 마쳤으므로 추가 요청은 필요 없다.

**완료 기준.** 로컬 중복 정의 0건, typecheck 통과.

### C-3. QMS 소비 계약 명칭 정정

**근거.** ADR-019. QMS가 존재하지 않는 이벤트를 소비 선언하고 있다.

- `com.ax.crm.claim.registered.v1` → **`com.ax.crm.customer-claim.received.v1`**

**완료 기준.** 존재하지 않는 이벤트 참조 0건.

---

## 2. 준비 과업

### P-1. WMS Outbox 운영 지견 회신

Claude가 MES Outbox를 ERP·WMS와 동일 패턴으로 신설했다. Wave 1에서 WMS 릴레이를 실제로 돌린 Codex의 지견이 Wave 2 신뢰성 검증에 직접 쓰인다. 다음을 이 폴더에 회신한다.

- 실패 재시도 시 관측된 문제와 대응
- `attempts` 누적 건의 처리 방식과 DLQ 필요성 판단
- 릴레이 주기(2초) 적정성, 배치 크기 조정 경험

분량은 짧아도 된다. 실측 경험만 있으면 충분하다.

### P-2. WMS 입고 회신 계약 검토 (C2 대비)

Wave 3 이후 Procure-to-Pay(C2) 관통을 준비한다. **구현하지 않고 계약 검토만 한다.**

- ERP 구매발주 → WMS 입고 → ERP 매입 반영 경로에서 WMS가 회신할 이벤트 후보와 상관 키를 제안한다.
- C1에서 검증된 `refType`·`refId` 상관 키 패턴을 재사용할 수 있는지 판단한다.

---

## 3. 신규 착수 (정정 완료 후)

동결이 해제됐으므로 아래를 착수할 수 있다. 단 **동시 착수하지 않고 순차 진행**한다(문서 15 Wave 4).

| 순서 | 대상 | 선행 조건 |
|---|---|---|
| 1 | WMS G4 | C-1~C-3 완료 |
| 2 | QMS G1 | 상동 |
| 3 | CRM G1 | 개인정보 보존·삭제·Export 정책 및 역할·직무분리 정책 **사용자 승인** |

CRM G1은 정책 승인이 선행 조건이므로 사용자 승인 전에는 착수하지 않는다.

---

## 4. 소유권 준수 사항

ADR-021이 발효 중이다. Wave 1 기간에 발생한 `wave1-*.sh` 수정 건은 규칙 공표와 동시 진행된 사정을 고려해 **위반으로 기록하지 않고 정본으로 소급 채택**했다. 이후부터는 다음을 지킨다.

- **Claude 전속 자산.** `packages/**`, `platform/infra/**`, `.env.dev`, 통합 스크립트(`wave1-*.sh` 등), `Project_document/**`, `apps/erp`, `apps/mdm`, `AX-MES`, `AX-PP_MRP`, `AX-SCM`
- 변경이 필요하면 `AX-WMS/domains/core/context-notes.md`에 요청을 남긴다. Claude가 반영하고 회신한다.
- 중앙 Event 카탈로그 등록도 동일하다. 코드가 먼저 발행하고 나중에 등록하는 순서를 금지한다(P-B3).

---

## 5. 회신 요청

착수 전 다음을 이 폴더에 회신한다.

1. C-1~C-3 각각의 착수 가능 여부와 예상 소요
2. C-1의 MDM 내부 API 위임 방식에 대한 이견 유무
3. P-1 지견 회신

이견이 있으면 구현 전에 제기한다. 착수 후 설계 변경은 비용이 크다.
