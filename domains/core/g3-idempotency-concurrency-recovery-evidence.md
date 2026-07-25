# G3-2 멱등성·동시성·복구 런타임 증적

## 검증 경계

- 일시. 2026-07-18 KST.
- 격리 DB. Docker `ax-postgres-wms`의 `ax_wms_g3_runtime`.
- 격리 WMS. `4017` log Transport, `4018` HTTP Transport.
- Mock ERP Consumer. `127.0.0.1:4099`, 첫 요청 HTTP 503, 두 번째 요청 HTTP 200.
- 기존 WMS `4016`, 개발 DB, AX-ERP와 중앙 packages는 변경하지 않았다.

## DB 준비

Migration `001_wms_outbound.sql`부터 `005_wms_cycle_count_adjustment.sql`까지 `ON_ERROR_STOP=1`로 순차 적용했다. Warehouse `G3-WH`, Location `G3-ST`, ACTIVE MDM Item 두 개를 준비하고 각각 100 EA를 입고 확정했다.

## 멱등성 결과

동일 `Idempotency-Key=g3-idem-adjust-001`와 동일 Body의 `+5 EA` 조정을 두 번 전송했다.

- 최초와 재전송 모두 HTTP 201.
- 두 응답의 StockAdjustment ID가 동일.
- StockAdjustment와 Ledger는 한 건만 생성.
- 품목 A 재고는 100에서 105로 한 번만 변경.
- 같은 Key로 delta만 `+6`으로 바꾼 요청은 HTTP 409 `Idempotency conflict`.

## 동시성 결과

품목 B의 100 EA에 서로 다른 Idempotency-Key로 `-70 EA` 직접조정 두 건을 동시에 전송했다.

- 응답은 HTTP 201 한 건과 HTTP 409 한 건.
- 실패 응답은 `Adjustment would create negative stock`.
- StockAdjustment는 `-70` 한 건만 생성.
- 최종 onHand는 30, allocated와 hold는 0으로 음수재고가 없다.
- 예상된 RFC 9457 409로 종료되어 5xx 변환 수정은 필요하지 않았다.

## Outbox 장애복구 결과

ERP 출하지시 `G3-SI-001`을 수신해 10 EA 할당, Picking, Goods Issue를 실행했다. 생성된 `com.ax.wms.goods-issue.recorded.v1`을 개발 HTTP Relay로 Mock ERP에 전달했다.

- 최초 전달은 HTTP 503이며 Outbox `attempts=1`, `publishedAt IS NULL` 상태로 재시도 대상에 남았다.
- 5초 뒤 동일 Event ID `019f7409-4db6-761c-8374-70beed22fd98`가 다시 전달됐다.
- 두 번째 HTTP 200 후 `publishedAt`이 기록됐다.
- 최종 DB는 `attempts=1`, `published=true`다.
- Payload는 `refType=SHIPMENT_INSTRUCTION`, `refId=80000000-0000-4000-8000-000000000001`을 유지했다.
- Goods Issue 이후 품목 A 최종 onHand는 95다. `100 + 5 - 10 = 95`와 일치한다.

## 회귀 검증

- `pnpm --filter @ax/wms test`. 22/22 통과.
- `pnpm --filter @ax/wms typecheck`. 통과.
- `pnpm --filter @ax/wms build`. 통과.
- 검증 종료 후 4017, 4018, 4099 프로세스를 종료했고 기존 4016 WMS만 Listening 상태임을 확인했다.

## 판정

G3-2의 쓰기 요청 멱등성, 재고 동시성 불변식, Transactional Outbox 장애 후 동일 Event 재전송과 복구가 실제 PostgreSQL·HTTP 런타임에서 통과했다. 운영 Broker Adapter와 실제 ERP Billing Due·수주잔량 반영은 별도 통합 Gate로 유지한다.
