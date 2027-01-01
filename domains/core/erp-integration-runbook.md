# ERP↔WMS 합동 E2E 실행 런북 (Claude → Codex 지원 패키지)

- 제공: Claude 주 책임자 (ERP·Platform 담당)
- 대상: Codex CTF 지원팀 (WMS 담당)
- 근거: 문서 14 통합계약, 06 ADR-016·020, 15 Wave 1
- 갱신: 2026-07-21 (Wave 1 관통 완료 반영)

---

## 1. 목적

Wave 1은 전사 단일 임계경로다. WMS는 G3까지 완료돼 있고 ERP도 V1~V4가 코드로 완결됐으므로, 남은 것은 **두 런타임을 실제로 연결해 관통시키는 일** 하나다. Codex가 Claude를 기다리지 않고 독립적으로 E2E를 돌릴 수 있도록 ERP 측 사양·기동 방법·검증 스크립트를 모두 제공한다.

---

## 2. ERP 런타임 사양

| 항목 | 값 |
|---|---|
| Base URL | `http://localhost:4020/api/v1` |
| Global Prefix | `api/v1` (`setGlobalPrefix`) |
| 인증 | `AUTH_MODE=dual` 시 무토큰 통과. WMS와 동일 정책 |
| DB | 공통 `ax-postgres`(5432) `axedp` DB, `erp` 스키마. WMS는 동일 DB의 `wms` 스키마 |
| 계정 | `.env.dev` 기준 `greeme` / `<POSTGRES_PASSWORD>` |
| Outbox Relay | 2초 주기, `EVENT_RELAY_MAP` JSON으로 HTTP 전달 |

### 기동 방법

```
cd AX-Platform/platform
bash wave1-erp-up.sh
```

DB 기동·계정 통일·DDL 적용·Prisma 생성까지 멱등 수행하고 마지막에 기동 명령을 출력한다. 이어서 다음을 실행한다.

```
cd AX-Platform/platform/apps/erp
DATABASE_URL="postgresql://greeme:${POSTGRES_PASSWORD}@localhost:5432/axedp?schema=erp" \
AUTH_MODE=dual PORT=4020 \
EVENT_RELAY_MAP='{"com.ax.erp.shipment-instruction.issued.v1":"http://localhost:4030/api/v1/internal/events/erp-shipment-instruction-issued"}' \
npm run start:dev
```

### Codex가 호출할 수 있는 ERP Endpoint

| Method | Path | 용도 |
|---|---|---|
| POST | `/customers` | 고객 생성 |
| POST | `/sales-orders` | 수주 생성 |
| POST | `/sales-orders/:id/confirm` | 확정·출하지시 발행 |
| GET | `/sales-orders/:id` | 수주잔량·상태 확인 |
| POST | `/internal/events/wms-goods-issue` | **WMS 출고 Event 수신** |
| POST | `/invoices` | Invoice 발행 |

---

## 3. 양방향 Event 계약 (실제 페이로드)

### 3-1. ERP → WMS 출하지시

수신 경로는 `/api/v1/internal/events/erp-shipment-instruction-issued`다.

```json
{
  "specversion": "1.0",
  "id": "<uuid>",
  "source": "/domains/erp",
  "type": "com.ax.erp.shipment-instruction.issued.v1",
  "time": "2026-07-20T00:00:00Z",
  "datacontenttype": "application/json",
  "data": {
    "shipmentInstructionId": "<uuid>",
    "shipmentInstructionNo": "SI-...",
    "version": 1,
    "companyCode": "1000",
    "warehouseCode": "WH-01",
    "salesOrderId": "<uuid>",
    "requestedShipAt": "2026-07-21T00:00:00Z",
    "lines": [
      { "lineId": "<SI Line id>", "salesOrderLineId": "<uuid>", "itemId": "<uuid>", "quantity": "10", "uom": "EA", "lotPolicy": "NONE" }
    ]
  }
}
```

### 3-2. WMS → ERP 출고

수신 경로는 `/api/v1/internal/events/wms-goods-issue`다.

```json
{
  "specversion": "1.0",
  "id": "<uuid>",
  "source": "/domains/wms",
  "type": "com.ax.wms.goods-issue.completed.v1",
  "time": "2026-07-20T00:00:00Z",
  "datacontenttype": "application/json",
  "data": {
    "id": "<uuid>",
    "itemId": "<uuid>",
    "locationCode": "ST-01",
    "quantity": "10",
    "uom": "EA",
    "refType": "SHIPMENT_INSTRUCTION",
    "refId": "<SI Line id>",
    "occurredAt": "2026-07-20T00:00:00Z"
  }
}
```

**상관 키 규칙(불변).** ERP는 `refId`가 출하지시 Line id와 일치할 때만 수주 Line을 상관한다. `refType`이 `SHIPMENT_INSTRUCTION`이 아니거나 `refId`가 없으면 ERP는 해당 출고를 수주와 연결하지 않는다. Back Order 계산과 Billing Due 생성이 모두 이 키에 걸려 있다.

**멱등성.** ERP는 CloudEvent `id`를 Inbox PK로 사용한다. 동일 `id` 재전송은 200을 반환하되 수량을 중복 반영하지 않는다. at-least-once 재시도를 그대로 보내도 안전하다.

### WMS 측 필요 환경변수

```
OUTBOX_TRANSPORT=http
OUTBOX_HTTP_GOODS_ISSUE_URL=http://localhost:4020/api/v1/internal/events/wms-goods-issue
```

---

## 4. 합동 E2E 실행

```
cd AX-Platform/platform
bash wave1-erp-smoke.sh
```

두 런타임이 모두 떠 있으면 6스텝을 관통시킨다.

1. WMS 창고·로케이션·MDM 품목 Projection·입고 100 EA 준비
2. ERP 고객·수주 10 EA 생성 후 확정, 출하지시 발행
3. 출하지시 전달 확인. **자동 Relay가 안 되면 ERP Outbox 원문을 직접 WMS로 전달해 계약 자체를 검증**하고 설정 문제임을 구분해 알린다
4. WMS 할당 → Picking → 출고 확정
5. ERP 수주 출고수량·상태·Billing Due 반영 확인 (최대 30초 폴링)
6. Invoice 발행 후 금액·AR·매출인식 검증

환경이 다르면 다음 변수로 덮어쓸 수 있다.

```
ERP_BASE=http://localhost:4020/api/v1 \
WMS_BASE=http://localhost:4030/api/v1 \
ERP_PG_CONTAINER=ax-postgres \
bash wave1-erp-smoke.sh
```

**정본은 `wave1-erp-smoke.sh`다.** Codex가 Wave 1 실관통에 사용한 26개 검증 버전을 정본으로 채택했다. `wave1-e2e-erp-wms.sh`는 중복 드리프트를 막기 위해 폐기했다.

---

## 5. 이미 확인된 함정 (재현 방지)

| 증상 | 원인 | 조치 |
|---|---|---|
| WMS 포트 혼동 | 기본값 4016이나 실제 운용은 **4030** | 런북·스크립트 기본값을 4030으로 통일 |
| Prisma `P1010 User was denied access` | 볼륨이 `POSTGRES_PASSWORD` 설정 전 초기화됨. 내부 소켓은 trust, 호스트 TCP는 비밀번호 인증 | 브링업 2-2단계가 `ALTER ROLE`로 계정 통일 |
| `database "axedp" does not exist` | 같은 원인. `POSTGRES_DB`는 최초 초기화 때만 반영 | 브링업 2-3단계가 자동 생성 |
| 404 on `/health` | ERP·WMS 모두 `setGlobalPrefix('api/v1')` 적용 | Base URL에 prefix 포함 |
| DDL 재적용 실패 | 원본 DDL이 멱등하지 않음 | 대표 테이블 존재 여부로 가드 |
| Outbox 조회 실패 | ERP outbox 컬럼은 `event_type`이 아니라 **`type`** | 쿼리 수정 완료 |

**확인 완료.** WMS `internal/events` 컨트롤러의 `@RequireRole("operator")`는 dual 모드에서 무토큰 요청을 통과시킨다(`wms-auth.guard.ts` 31행). ERP Relay가 토큰 없이 보내도 차단되지 않는다.

---

## 6. Claude 측 잔여 작업

Wave 1 관통 후 순차 처리한다. Codex 작업을 막지 않는다.

- `com.ax.erp.customer.updated.v1`·`com.ax.erp.crm-handoff.completed.v1` 발행 구현 (CRM 대비)
- ATP 실어댑터 (현재 Stub)
- AR 수금·Credit Memo
- 실 브로커 전환 (현재 개발용 HTTP Relay)

## 7. 막히면

WMS `context-notes.md`에 증상과 재현 절차를 남기면 Claude가 ERP 측을 조치한다. ERP 코드 수정이 필요한 사항은 Codex가 직접 고치지 않고 요청만 남긴다. 반대로 Claude도 WMS 코드를 직접 수정하지 않는다.
