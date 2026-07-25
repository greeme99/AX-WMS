# AX-WMS G3-1 Readiness·Outbox 관측성 증적

## 결과

Gate 6의 가용성·운영 모니터링 준비를 위해 WMS 앱 내부에 Liveness와 Readiness Probe를 추가하고 Outbox 적체 관측정보를 연결했다. 기존 `/health` 응답은 하위호환으로 유지한다.

## Endpoint

- `GET /api/v1/health`. 기존 서비스 Health.
- `GET /api/v1/health/live`. 프로세스 생존과 uptime.
- `GET /api/v1/health/ready`. PostgreSQL 연결과 Outbox 상태.

Readiness의 Outbox 정보는 Transport, pending 건수, 최초 대기시각과 최고 재시도 횟수다.

## 운영 판정

- PostgreSQL 연결 성공은 HTTP 200 `ready`다.
- PostgreSQL 연결 실패는 HTTP 503 `not_ready`다.
- Outbox 적체는 재시작이 아니라 Broker 복구·재처리 대상이므로 Readiness 실패로 만들지 않는다.
- `log` Transport 경고는 pending 건수가 바뀌거나 60초가 지났을 때만 출력한다.

## HTTP E2E

- 기존 Health HTTP 200 `ok`.
- Liveness HTTP 200 `alive`.
- Readiness HTTP 200 `ready`.
- Database `up`.
- Outbox Transport `log`, pending 10, maxAttempts 0.
- 실행 로그에서 반복 2초 주기 대신 적체 경고 1회만 확인했다.

## 검증

- DB 장애 Mock에서 HTTP 503 판정 통과.
- Outbox pending 10 상태의 Ready 유지 테스트 통과.
- TypeScript strict typecheck 통과.
- NestJS build와 전체 테스트 22건 통과, 실패 0건.
- 공통 packages와 다른 도메인 소스는 변경하지 않았다.
