# AX-WMS G1 구현 증적

## 결과

2026-07-18 G0 승인 경계 안에서 `AX-Platform/platform/apps/wms` Platform-Native 골격을 구현하고 검증했다.

## 구현 범위

| 영역 | 구현 |
|---|---|
| 서비스 | NestJS 앱, `/api/v1/health`, 환경설정 검증 |
| 데이터 | Prisma 6, PostgreSQL `wms` 스키마, 외부 도메인 FK 없음 |
| 인증·인가 | `@ax/auth` OIDC 검증, `wms:viewer/operator/supervisor/admin` 역할 계층 |
| 오류 | RFC 9457 `application/problem+json` 전역 Filter |
| 멱등성 | 쓰기 `Idempotency-Key` 필수, company·method·path 단위 DB 선점, 완료 응답 재생 |
| Event | 중앙 `WmsEventType`만 허용하는 CloudEvents 1.0 Outbox Publisher |
| 운영 | Outbox Relay Adapter 경계, append-only 감사로그 기반 |

G1은 인프라 골격만 포함한다. Warehouse, Location, Stock, Receipt, Shipment Aggregate는 G2 승인 수직기능에서 추가한다.

## 변경 경계

- 신규 코드와 설정은 `AX-Platform/platform/apps/wms`에만 작성했다.
- `AX-Platform/platform/packages`의 소스와 중앙 Event Catalog는 수정하지 않았다.
- 타입 검증에 필요한 기존 `@ax/event-schema` 선언 산출물은 패키지 표준 `build` 명령으로만 생성했다.
- ERP·MES·PP/MRP·QMS 코드와 DB는 수정하지 않았다.

## 검증 증적

| 검증 | 결과 |
|---|---|
| `prisma validate` | 통과, Prisma CLI 6.19.3 |
| `prisma generate` | 통과, Prisma Client 6.19.3 |
| `tsc --noEmit` | 통과 |
| `node --test tests/*.test.mjs` | 4건 통과, 실패 0 |
| `nest build` | 통과 |

정적 계약 테스트는 모든 Prisma 인프라 모델의 `wms` 스키마 격리, 공개 Health와 `/api/v1`, 중앙 WMS Event 타입 제한, 멱등 요청의 DB 선점 후 완료 전이를 검증한다.

실제 PostgreSQL Migration과 Broker 발행은 G1 범위에 포함하지 않았다. G2에서 승인된 Aggregate Migration과 Broker Adapter를 함께 검증한다.

## G2 착수 조건

1. Platform Team이 `com.ax.erp.shipment-instruction.issued.v1`을 중앙 Event Catalog에 등록한다.
2. ERP Payload를 `contracts/erp-shipment-instruction-event-proposal.yaml`과 계약 테스트한다.
3. Lot·Serial 적용 품목과 FIFO·FEFO 정책 원천을 확인한다.
4. Claude 주 책임자가 출하지시 수신→할당→출고 대표 수직기능의 상태전이와 권한을 확인한다.

위 조건 전에는 후보 Event 문자열을 WMS 앱에 복제하거나 중앙 공통 패키지를 우회하지 않는다.
