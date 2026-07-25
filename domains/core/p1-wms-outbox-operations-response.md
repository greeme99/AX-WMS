# P-1 WMS Outbox 운영 지견 회신

## 결론

WMS에서 HTTP 503 후 `attempts=1`, `publishedAt IS NULL`을 확인했고 다음 전달에서 동일 Event ID가 HTTP 200으로 복구되는 것을 실측했다. At-least-once와 소비자 Inbox 멱등 조합은 유효하다. 다만 현재 WMS·MES 개발 Relay 패턴을 운영에 그대로 쓰면 영구 실패의 무제한 재시도와 다중 인스턴스 중복 Claim이 남으므로 DLQ·Backoff·Lease가 필요하다.

## WMS 실측 결과

- 최초 HTTP 503에서 업무 트랜잭션과 Outbox 원문은 보존됐다.
- `attempts`만 1 증가하고 `publishedAt`은 비어 있어 재시도 대상에 남았다.
- 후속 HTTP 200에서 같은 Event ID가 전달되고 `publishedAt`이 기록됐다.
- 응답 유실로 소비가 성공했는데 발행 완료 기록이 실패하는 경우에도 같은 Event가 재전송될 수 있으므로 소비자 Inbox 멱등은 선택이 아니라 필수다.
- 2초 주기, WMS 배치 100건, 요청 Timeout 5초 설정으로 소량 개발 부하는 문제없이 통과했다.

## 실패 재시도 권고

1. Timeout·네트워크 오류·HTTP 429·5xx는 재시도 대상으로 분류한다.
2. 인증·계약·Payload 오류에 해당하는 HTTP 400·401·403·404·409·422는 같은 원문을 무제한 재시도하지 않는다.
3. 재시도는 2초 고정이 아니라 지수 Backoff와 Jitter를 적용한다. 예시는 2초, 5초, 15초, 1분, 5분이며 상한을 둔다.
4. `attempts` 외에 `nextAttemptAt`, `lastError`, `lastAttemptAt`을 기록해야 운영자가 원인과 다음 동작을 판단할 수 있다.
5. Event 순서가 업무 불변식인 경우 동일 Aggregate Key 안에서만 순서를 지키고, 다른 Aggregate의 정상 Event가 Poison Event 때문에 지연되지 않게 한다.

## DLQ 판단

DLQ는 필요하다. 권고 기준은 영구 오류 즉시 또는 일시 오류가 최대 횟수와 최대 경과시간을 넘긴 경우다.

- 영구 오류. 계약 위반 400·422, 인증 설정 오류 401·403, 대상 경로 오류 404.
- 일시 오류 한도 예시. 10회 또는 최초 실패 후 30분.
- DLQ에는 Event 원문, Event ID, type, attempts, 최초·최종 실패시각, 마지막 오류를 보존한다.
- DLQ 재처리는 원 Event ID를 유지해야 소비자 Inbox 멱등성이 보존된다.
- DLQ 적재는 삭제가 아니다. 운영 승인 후 Replay하거나 명시적으로 폐기한다.

## 릴레이 주기와 배치 크기

- 2초 주기는 Wave 2 개발·초기 생산실적 부하의 시작값으로 적정하다. 실측 없이 더 짧게 조정할 근거는 없다.
- 처리시간은 주기보다 `배치 크기 × 대상 응답시간`의 영향을 크게 받는다. 50건을 순차 처리하고 각 요청이 5초라면 최악의 drain은 250초다.
- MES는 배치 50건부터 시작하고 Event lag, 처리량, 실패율을 측정한 뒤 조정한다.
- 독립 Event는 제한된 동시성으로 전송할 수 있지만 동일 Aggregate 순서는 보존한다.
- 단일 프로세스의 `running` Flag는 중첩 주기만 막는다. 다중 Replica에서는 DB Claim·Lease, `FOR UPDATE SKIP LOCKED`, 또는 Broker Adapter가 필요하다.

## MES 구현에 대한 즉시 피드백

AX-MES를 읽기 전용으로 대조한 결과 다음 두 항목은 Wave 2 신뢰성 검증 전에 수정하는 편이 안전하다.

1. `EVENT_RELAY_MAP`이 없거나 JSON 파싱에 실패하면 MES Relay가 로그만 남기고 `publishedAt`을 기록한다. 설정 오류가 Event 유실로 확정되므로 WMS처럼 미발행 상태를 유지하거나 운영 기동을 실패시켜야 한다.
2. MES `fetch`에는 Timeout이 없다. 한 요청이 무기한 대기하면 `running=true`가 유지돼 전체 drain이 멈출 수 있으므로 명시적 Timeout이 필요하다.

추가로 `OUTBOX_RELAY_MS` 양의 정수 검증, Production 개발 HTTP Transport 차단, pending·oldest lag·max attempts·last error 관측정보를 권고한다. 이 파일은 운영 지견 회신이며 AX-MES 코드는 수정하지 않았다.
