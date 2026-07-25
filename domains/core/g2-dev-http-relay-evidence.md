# AX-WMS G2 개발용 HTTP Outbox Relay 증적

## 목적과 경계

Platform Broker Adapter가 확정되기 전 WMS의 `goods-issue.recorded.v1` Outbox를 ERP 내부 Consumer까지 검증할 수 있도록 개발 전용 HTTP Transport를 추가했다. 이 경로는 운영 Event Bus를 대체하지 않는다.

- 기본값은 `OUTBOX_TRANSPORT=log`이며 Outbox를 발행 완료 처리하지 않는다.
- 개발 통합 검증에서만 `OUTBOX_TRANSPORT=http`을 선택할 수 있다.
- HTTP 대상은 `OUTBOX_HTTP_GOODS_ISSUE_URL`로 명시한다.
- `NODE_ENV=production`에서 HTTP Transport를 선택하면 기동 설정 검증이 실패한다.
- 중앙 `packages`와 ERP 소스는 변경하지 않았다.

## 전달과 재시도 규칙

1. `publishedAt IS NULL`인 Outbox를 생성시각 순으로 조회한다.
2. 중앙 계약 `com.ax.wms.goods-issue.recorded.v1`만 ERP Consumer로 전달한다.
3. HTTP 2xx에서만 `publishedAt`을 기록한다.
4. 네트워크 오류 또는 비 2xx 응답에서는 `publishedAt`을 비워 두고 `attempts`를 증가시킨다.
5. 다음 Relay 주기에서 같은 Event ID로 다시 전달한다. ERP Inbox가 중복 소비를 차단한다.

## 개발 실행 설정

```dotenv
OUTBOX_TRANSPORT=http
OUTBOX_HTTP_GOODS_ISSUE_URL=http://127.0.0.1:4020/api/v1/internal/events/wms-goods-issue
OUTBOX_RELAY_INTERVAL_MS=2000
```

ERP Consumer는 먼저 `127.0.0.1:4020`에서 실행 중이어야 한다. 2026-07-18 확인 시 ERP Health는 연결 거부 상태였으므로 실제 ERP 상태·Billing Due까지의 통합 E2E는 수행하지 않았다.

## 검증 결과

- HTTP 503에서 `attempts=1`, `publishedAt` 미기록을 확인했다.
- 다음 HTTP 200 재시도에서 전달 건수 1과 발행 완료 기록을 확인했다.
- Production HTTP 설정 차단과 URL 누락 차단을 확인했다.
- NestJS build와 전체 테스트 17건이 통과했고 실패는 0건이다.

## 잔여 운영 Gate

Platform Team이 Redis Streams 또는 NATS 기반 Broker Adapter를 승인하면 개발용 HTTP Transport를 사용하지 않고 승인 Adapter로 교체한다. Broker 장애 재처리, DLQ, 관측성, ERP 실제 소비 결과까지 검증한 뒤 G4 운영 판정을 진행한다.
