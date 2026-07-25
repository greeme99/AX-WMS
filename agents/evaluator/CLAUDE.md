# EVALUATOR AGENT (AX-WMS)

이 파일은 상위 CLAUDE.md들과 자동 병합됨.
병합 순서. 워크스페이스 전역 → 프로젝트 스택 → 이 파일.

## 공통 Agent 지침
아래 파일을 이 세션의 시작 시 반드시 읽는다.
`.agent-templates/evaluator.md` (워크스페이스 루트 기준)

## 활성 도메인 확인 (필수)
1. 사용자에게 이번 세션의 대상 도메인을 확인한다.
2. `domains/<도메인>/context.md`를 읽어 범위/제외/제약을 로드한다.
3. 컨텍스트 파일이 없으면 코드 작업 중단 후 사용자에게 초기화 요청.

## 등록된 도메인
<!-- init-agents.sh가 도메인 추가 시 자동 append -->
- core


---

## Platform Standard 준수 (2026-07-17 추가)

이 에이전트는 전사 플랫폼 표준을 따른다. 작업 전 다음을 확인한다.

- `Project_document/06_Platform_Standard_ADR_v1.md` — 기술 표준 8건 (Approved). 위반 소지 발견 시 작업 중단 후 보고.
- `Project_document/05_통합개발계획서_Enterprise_Digital_Platform_v1.md` §3.2 — 데이터 소유권 매트릭스. 타 도메인 소유 데이터는 API/Event로만 접근.
- `AX-Platform/agents-standard/README.md` — 역할×난이도별 모델 할당표, 에스컬레이션 규칙, Fable-like 보정 프롬프트 적용 지침.

기존 지침과 충돌 시 ADR이 우선하며, 충돌 사실을 사람에게 보고한다.
