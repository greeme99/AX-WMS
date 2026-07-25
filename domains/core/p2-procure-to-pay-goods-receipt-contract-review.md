# P-2 Procure-to-Pay 입고 회신 계약 검토

## 판정

WMS의 기존 `com.ax.wms.goods-receipt.recorded.v1`을 C2 입고 회신 Event로 재사용할 수 있다. C1의 `refType`·`refId` 패턴도 재사용 가능하다. 단 현재 `GoodsReceiptPayload`에는 PO Line 상관 키가 없고 WMS 입고 Line에도 ERP 원천 Line ID가 저장되지 않으므로, 구현 전에 중앙 계약의 가산 확장과 WMS 데이터 상관 필드가 필요하다.

## 권고 경로

1. ERP가 `com.ax.erp.purchase-order.issued.v1` 또는 `.changed.v1`을 발행한다.
2. WMS가 구매발주와 Line을 입고 예정 Projection으로 멱등 수신한다.
3. WMS 입고 확정 시 재고 Ledger와 `goods-receipt.recorded.v1`을 같은 트랜잭션에 기록한다.
4. ERP가 Event ID Inbox로 중복을 차단하고 `refId`로 Purchase Order Line을 찾아 누적 입고수량과 잔량을 갱신한다.
5. ERP는 실물 입고를 회계재고·미착/GRNI 근거로 반영한다. 공급사 Invoice와 AP 확정은 별도 검증과 3-way match 후 수행한다.

## 상관 키 권고

| 필드 | 권고 값 | 판단 |
|---|---|---|
| CloudEvent `id` | WMS Outbox Event ID | Inbox 멱등 키 |
| payload `id` | WMS Stock Ledger Entry ID | 입고 이동의 업무 고유키 |
| `refType` | `PURCHASE_ORDER` | C1 패턴 재사용 |
| `refId` | ERP `purchaseOrderLineId` | 부분·분할 입고 누적 기준 |
| `refDoc` | ERP `poNo` | 운영 조회용 번호이며 멱등 키로 사용하지 않음 |
| `itemId` | MDM Item UUID | PO Line 품목 대조 |
| `quantity`, `uom` | 확정 입고수량과 PO UOM | Decimal 문자열 유지 |

`refId`는 Purchase Order Header ID가 아니라 Line ID여야 한다. 하나의 PO가 여러 품목과 부분입고를 가질 수 있기 때문이다. ERP는 Line으로 Header와 companyCode를 역참조할 수 있다.

## 중앙 계약 가산 확장 제안

기존 소비자를 깨지 않도록 선택 필드로 추가하는 방식을 권고한다.

```ts
interface GoodsReceiptPayload {
  id: string
  itemId: string
  locationCode: string
  quantity: string
  uom: string
  refDoc?: string
  refType?: 'PURCHASE_ORDER'
  refId?: string
  occurredAt: string
}
```

중앙 `packages/event-schema`는 Claude 전속 자산이므로 이 검토에서는 변경하지 않았다. 구현 Gate에서 Platform Team이 계약을 승인·등록한 뒤 WMS 코드를 변경해야 한다.

## 현재 구현과의 차이

- 현재 WMS `CreateGoodsReceiptDto`는 Header `referenceType`과 `referenceNo`만 받고 ERP PO Line ID를 받지 않는다.
- 현재 입고 Line ID는 WMS에서 생성되는 `goods_receipt_lines.id`이며 ERP `purchaseOrderLineId`가 아니다.
- 현재 `GoodsReceiptPayload.refDoc`에는 WMS `receiptNo`가 들어간다. C2에서는 PO 번호를 상관 표시로 써야 하므로 WMS 입고번호를 별도 필드로 둘지 승인 결정이 필요하다.
- 현재 Event는 입고 Line별로 발행돼 부분입고 모델에는 적합하다.
- 현재 HTTP Relay는 Goods Issue만 전달하며 Goods Receipt는 pending에 남는다. C2 실행 시 승인 Broker Adapter 또는 별도 개발 Binding이 필요하다.

## C2 구현 전 결정 필요사항

1. 과입고 허용오차와 UOM 변환 정책.
2. 검사대기·품질보류 입고를 ERP 회계재고로 언제 반영할지.
3. 입고 취소·반품·수량정정 Event 계약. 현재 recorded Event만으로 역분개를 표현할 수 없다.
4. `receiptNo`와 `poNo`를 Payload에서 각각 보존할지.
5. ERP가 입고 시 생성할 회계 상태. 실물 입고만으로 AP를 확정하지 않고 GRNI 또는 입고미착 계정을 우선하는 것을 권고한다.

## 최종 의견

`goods-receipt.recorded.v1 + refType=PURCHASE_ORDER + refId=purchaseOrderLineId`가 최소 C2 계약으로 적합하다. 기존 Event type을 새로 만들 필요는 없다. 다만 역분개 Event와 회계 처리 시점은 최소 관통 이후라도 반드시 별도 승인해야 한다. 이 문서는 계약 검토만 수행하며 구현과 중앙 카탈로그 변경은 포함하지 않는다.
