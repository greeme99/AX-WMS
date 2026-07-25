# AX-WMS 개발 미리보기 업무 탭 구현 증적

## 목적과 경계

Unified Portal 연계 전 Chrome에서 WMS API를 기능별로 검증할 수 있도록 기존 NestJS 개발 Preview를 탭형 테스트 하네스로 확장했다. 운영용 독립 프런트엔드가 아니며 Production에서는 계속 404로 차단한다.

## 구성

- 운영 대시보드. Warehouse, Location, Stock, Outbound KPI와 현황 조회.
- 입고 관리. 기존 ACTIVE 품목 재고 차원을 선택해 Goods Receipt 등록·확정.
- 재고 현황. onHand, allocated, hold, available 조회.
- 출고 실행. 상태에 따른 할당, Picking, Goods Issue 실행.
- 실사·조정. Cycle Count 등록·승인과 직접 Stock Adjustment 실행.
- 기준정보. Warehouse와 Location 생성 및 현황 조회.

## 안전장치

- 실사수량 기본값을 선택 재고의 현재고로 자동 설정한다.
- 현재고와 다른 실사수량은 확인창 승인 후에만 실행한다.
- 직접 재고조정도 확인창 승인 후 실행한다.
- 모든 쓰기 요청은 Preview가 개별 Idempotency-Key를 생성한다.
- API 오류는 하단 실행 로그에 표시한다.

## 검증

- TypeScript strict typecheck 통과.
- NestJS build와 전체 테스트 19건 통과, 실패 0건.
- 빌드된 Preview HTML의 내장 JavaScript를 `new Function`으로 구문 검증했다.
- 6개 View ID와 6개 업무 Action 함수 존재를 회귀 테스트로 고정했다.
- 실행 서버 GET `/` → Preview HTML 200과 최종 스크립트 구문을 확인했다.
- Chrome 자동 제어 연결은 현재 세션에서 제공되지 않아 실제 클릭은 사용자 새로고침 확인 대상으로 남긴다.
