# G3-5 부분출고·Back Order·복수 Billing Due E2E 증적

## 검증 범위

- 일시. 2026-07-18 KST.
- 전용 DB. `ax_erp_wms_e2e`의 `erp`·`wms` 스키마.
- ERP 4020↔WMS 4030 과도기 HTTP Relay.
- Trace ID. `g3-partial-o2c-20260718`.
- ERP 수주. `SO-00000002`, 10 EA, 단가 1000 KRW.
- ERP 출하지시. `SI-00000002`.
- WMS OutboundOrder. `019f74c1-7887-76fd-8b32-9cd8e3c3fe84`.

## 발견·수정

WMS는 READY 상태에서 4 EA 부분 Goods Issue를 실행해 PARTIALLY_ISSUED로 전이했지만, `confirmGoodsIssue` 진입 Guard가 READY만 허용해 이미 Picking된 잔량 6 EA의 두 번째 출고를 차단했다.

수량·Allocation 검증과 상태 계산은 이미 누적 부분출고를 지원하므로 다음 최소 변경만 적용했다.

- Goods Issue 허용 상태를 READY 또는 PARTIALLY_ISSUED로 가산했다.
- `quantity <= pickedQty - issuedQty` 검증은 그대로 유지했다.
- 최종 완료 전 PARTIALLY_ISSUED, 전량 완료 시 ISSUED 전이는 그대로 유지했다.
- 개발 Preview도 PARTIALLY_ISSUED에 Picking 잔량 출고확정 버튼을 표시하도록 정합화했다.

## 실제 상태전이

| 단계 | WMS | ERP 수주 | ERP SI | issuedQty | Back Order |
|---|---|---|---|---:|---:|
| 출하지시 수신·Picking | READY | CONFIRMED | ISSUED | 0 | 10 |
| 1차 Goods Issue 4 | PARTIALLY_ISSUED | PARTIALLY_ISSUED | PARTIALLY_ISSUED | 4 | 6 |
| 2차 Goods Issue 6 | ISSUED | ISSUED | COMPLETED | 10 | 0 |

최종 WMS 재고는 기존 전량출고 E2E 후 90에서 80으로 감소했고 allocated 0, hold 0이다.

## Event·Billing 결과

두 Goods Issue Event는 서로 다른 Event ID를 사용하고 같은 ERP SI Line 상관키 `019f74c1-777e-72ad-9831-0a028cf6f6e6`을 보존했다.

| 출고량 | Billing Due | Event ID | Relay |
|---:|---:|---|---|
| 4 | 4000 KRW | `019f74c1-7a28-706e-98ae-0a44d8658abf` | attempts 0, published |
| 6 | 6000 KRW | `019f74c1-7c3f-7661-9a79-0ce835b55f55` | attempts 0, published |

- ERP Inbox는 두 Event를 각각 한 건으로 소비했다.
- Billing Due는 4000과 6000 두 건이며 Invoice `INV-00000002` 하나로 집계됐다.
- Invoice 합계는 10000이고 두 Due 모두 BILLED로 연결됐다.
- 최종 ISSUED 상태에서 추가 1 EA Goods Issue는 HTTP 409로 차단됐다.
- WMS 감사로그에는 OUTBOUND_PARTIALLY_ISSUED와 OUTBOUND_ISSUED가 각각 한 건 기록됐다.

## 테스트 결과

- 변경 전 신규 회귀 테스트는 READY 전용 Guard를 정확히 검출해 22 pass, 1 fail이었다.
- 변경 후 WMS 테스트 23/23 통과.
- TypeScript typecheck 통과.
- Nest build는 test 선행 단계에서 통과.
- Preview 내장 JavaScript 구문검증도 통과.
- E2E 종료 후 ERP 4020과 WMS 4030을 종료했다.

## 하네스 주의사항

filtered pnpm install 사이에 앱별 devDependency symlink와 공유 Prisma Client가 다시 소실·교체되는 현상을 재확인했다. 앱별 `--force` 설치와 ERP 기동 후 WMS 생성·기동 순서로 복구했다. 제품 기능 결함과 분리된 Platform 하네스 개선사항이며 G3-4에서 기록한 custom Prisma output 또는 설치 격리 필요성을 재확인한다.

## 판정

동일 OutboundOrder의 4+6 복수 Goods Issue, ERP Back Order 중간상태, 복수 Billing Due, 최종 Invoice 집계와 과출고 차단이 실제 런타임에서 통과했다.
