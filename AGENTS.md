# AGENTS.md (AX-WMS)

이 파일은 Codex 전용 프로젝트 지침이다. 상위 `AGENTS.md`와 함께 적용하며 Claude 소유 파일은 변경하지 않는다.

## 역할

- Claude와 프로젝트 책임자가 설계·통합의 주 책임자다.
- Codex는 승인된 설계와 작업계획에 따라 독립 단위 과제를 지원한다.
- 기본 활성 도메인은 `core`이다. 다른 도메인 작업은 사용자가 명시한 경우에만 전환한다.

## 시작 시 필수 확인

1. `../CLAUDE.md`와 이 프로젝트의 `CLAUDE.md`.
2. `../Project_document/05_통합개발계획서_Enterprise_Digital_Platform_v1.md`.
3. `../Project_document/06_Platform_Standard_ADR_v1.md`.
4. `domains/core/context.md`, `task-plan.md`, `checklist.md`, `context-notes.md`.
5. 기존 변경, 실행 중 프로세스, 저장소 상태.

계획이 비어 있거나 설계 기준이 확정되지 않았으면 구현을 시작하지 않는다.

## 변경 경계

- 이 프로젝트 폴더 안의 배정된 파일만 수정한다.
- `CLAUDE.md`, `.claude/`, `agents/`, 상위 `.agent-templates/`, 상위 `global/`은 수정하지 않는다.
- `../AX-Platform/platform/packages`는 직접 수정하지 않는다. 공통 기능 변경은 플랫폼 팀 요청사항으로 기록한다.
- 다른 시스템 소유 데이터는 직접 생성·변경하지 않는다. Approved API/Event 계약으로만 연계한다.
- 새 Git 저장소 생성, 원격 변경, push, 배포는 별도 지시 없이는 하지 않는다.

## 구현 기준

- Backend는 NestJS + Prisma 6 + PostgreSQL 도메인 스키마 분리를 따른다.
- Frontend는 플랫폼 모노레포에 고정된 Next.js LTS + React 19 + TypeScript strict + Tailwind 기준을 따른다.
- API는 REST + OpenAPI 3.1, `/api/v1/`, RFC 9457, 쓰기 Idempotency-Key, Contract-First를 따른다.
- Event는 CloudEvents 1.0과 중앙 Event Catalog를 사용하며 Transactional Outbox와 멱등 소비를 기본으로 한다.
- 인증은 OIDC/Keycloak과 `@ax/auth`를 사용하고 자체 인증·사용자 테이블을 만들지 않는다.
- 완료 전 관련 테스트, 타입체크, 빌드를 실행하고 `context-notes.md`에 결정과 검증 결과를 기록한다.

<!-- hermes-growing-agent:start version=1.1.0 -->
## Hermes Growing Agent

- 세션 시작 시 `memory/MEMORY.md`, `memory/USER.md`, `.Codex/memory/MEMORY.md`와 pending 초안을 읽는다.
- 비단순 작업에는 `project-workflow`를 적용한다. 종료 시 plugin의 `grow` 절차로 저장 가치를 점검한다.
- 사실은 memory, 재사용 절차는 skill로 분류하며 같은 내용을 중복 저장하지 않는다.
- 학습 후보는 pending에만 두고 사용자 승인 후 `Resolve-LearningDraft.ps1`로 반영한다.
- 사용한 프로젝트 skill은 `Record-SkillUsage.ps1`로 기록하고 주 1회 plugin의 `curator` 절차를 실행한다.
- 시크릿, 개인정보, 원시 로그, 미검증 추측을 memory/skill에 저장하지 않는다.
- 구현 전 요구사항과 기존 코드를 먼저 확인하고, YAGNI를 적용해 `reuse → standard library → framework native → installed dependency → one-liner → 최소 신규 코드` 순으로 해결한다.
- 단, 입력 검증·오류 처리·데이터 안전·보안·접근성·사용자의 명시 요구는 코드 절감을 이유로 생략하지 않는다. 비단순 로직은 최소 1개의 실행 가능한 검증으로 고정한다.
- 구현 전에는 `ponytail`, 완료 후에는 `ponytail-review` 스킬로 과잉 구현과 불필요한 추상화를 점검한다.
- 자세한 운영법은 `GROWING-AGENT.md`를 따른다.
<!-- hermes-growing-agent:end -->
