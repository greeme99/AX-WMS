# CLAUDE.md (AX-WMS)

이 프로젝트의 스택별 규칙. 상위 워크스페이스 CLAUDE.md와 하위 Agent CLAUDE.md가 자동 병합됨.

## 스택
<!-- 예. Next.js 14 (App Router) + TypeScript + Tailwind + Postgres -->
<!-- 실제 스택을 명시 -->

## 폴더 규칙
<!-- 예. -->
<!-- - App Router 구조. 도메인별 `app/(<domain>)/` -->
<!-- - 컴포넌트. `components/<domain>/` -->
<!-- - API Route. `app/api/<domain>/` -->
<!-- - DB 접근. `lib/db/<domain>.ts` 신규 생성으로 분리 -->
<!-- - 마이그레이션. `lib/db/migrations/<domain>_*.sql` -->

## 코딩 규칙
<!-- 예. -->
<!-- - TypeScript. any 금지, 인터페이스는 `types/<domain>.ts`에 -->
<!-- - Tailwind. 기존 클래스 패턴 준수, 커스텀 클래스 최소화 -->
<!-- - 환경변수. `.env.local` 사용, 하드코딩 금지 -->

## 도메인 목록
<!-- 진행 중인 도메인 나열. init-agents.sh 실행 시 자동 추가 -->
- <!-- domain-name → domains/<domain-name>/context.md -->

---
편집 가이드. 이 파일은 프로젝트 소유. Agent 지침은 `agents/`에, 도메인 정의는 `domains/`에 위치.
- core → domains/core/context.md
