// AX-WMS 사용자 가이드 데이터 (STD-UI-10): E2E 시나리오 · Playbook · 사용설명서.
// 2027-01-01 개발 환경 실제 화면에서 따라 해 확인한 내용만 '통과·수정됨'으로 적는다.
import type { PbBook } from "@/components/PlaybookBoard";

export type ScreenLink = { label: string; to: string };

const INBOUND: ScreenLink = { label: "입고·적치", to: "/inbound" };
const OUTBOUND: ScreenLink = { label: "출고·Wave·라벨", to: "/outbound" };
const INVENTORY: ScreenLink = { label: "재고·랙 시각화", to: "/inventory" };
const STO: ScreenLink = { label: "거점·STO·보세", to: "/sto" };
const CONTROL: ScreenLink = { label: "실사·조정·감사", to: "/control" };
const MASTER: ScreenLink = { label: "창고·SKU 기준정보", to: "/master" };
const PDA: ScreenLink = { label: "PDA 모드", to: "/pda" };
const HOME: ScreenLink = { label: "WMS 홈", to: "/" };

export type E2eScenario = {
  id: string;
  division: string;
  title: string;
  path: ScreenLink[];
  steps: string[];
  expected: string;
  actual: string;
  status: "통과" | "수정됨" | "미확인";
};

export const E2E_SCENARIOS: E2eScenario[] = [
  {
    id: "E2E-01", division: "입고", title: "입고 등록 → 확정 → 재고·원장 반영", path: [INBOUND, INVENTORY],
    steps: ["창고 WH-RM-01, 로케이션, 품목 CMP-E2E-001, 수량 100, LOT를 넣고 입고 등록한다.", "목록에서 확정을 누른다.", "랙 현황과 재고 원장을 확인한다."],
    expected: "전표가 CONFIRMED 가 되고 재고 100 과 원장 GOODS_RECEIPT 가 남는다.",
    actual: "확인. 수정: 창고·로케이션·품목 UUID를 직접 입력해야 하던 것을 선택 목록으로 변경.",
    status: "수정됨",
  },
  {
    id: "E2E-02", division: "출고", title: "ERP 출하지시 할당 → 피킹 → 출고확정", path: [OUTBOUND],
    steps: ["완제품 PRD-E2E-001 을 WH-FG-01 에 입고한다.", "출하지시에서 할당, 피킹 완료, 출고확정을 차례로 누른다."],
    expected: "RECEIVED → ALLOCATED → PICKED → ISSUED.",
    actual: "SI-00000001 ISSUED 확인. 수정: 화면에 피킹 단계가 없어 출고확정이 불가능하던 문제, 끝난 전표의 버튼 활성.",
    status: "수정됨",
  },
  {
    id: "E2E-03", division: "재고", title: "PDA 로케이션 이동 → 실사 → 실사 승인", path: [PDA, CONTROL],
    steps: ["PDA에서 로케이션 이동으로 20 EA 를 옮긴다.", "재고 실사로 실제 수량 18 을 등록한다.", "실사·조정 화면에서 승인한다."],
    expected: "이동 후 도착 잔량 20, 승인 후 실사 상태 POSTED.",
    actual: "확인. 수정: 필수값이 비어도 스캔을 버퍼에 담은 것처럼 보이던 문제.",
    status: "수정됨",
  },
  {
    id: "E2E-04", division: "재고", title: "LOT 재고 직접 조정", path: [CONTROL],
    steps: ["창고·로케이션·품목·LOT 를 고르고 증감 -5, 사유를 넣어 조정 확정한다."],
    expected: "조정 후 잔량이 표시된다.",
    actual: "잔량 75 확인. 수정: LOT 입력란이 없어 LOT 재고를 조정할 수 없던 문제.",
    status: "수정됨",
  },
  {
    id: "E2E-05", division: "기준정보", title: "로케이션 · SKU 프로파일 · S/N 등록", path: [MASTER, INVENTORY],
    steps: ["로케이션 LOC-RM-A2 를 만든다.", "품목 프로파일을 저장하고 BOX→EA 환산을 눌러 본다.", "재고 화면에서 시리얼을 등록한다."],
    expected: "로케이션·프로파일·시리얼이 저장되고 3 BOX = 72 EA.",
    actual: "확인. 프로파일 목록은 UUID 대신 품목코드로 표시하도록 수정.",
    status: "수정됨",
  },
  {
    id: "E2E-06", division: "출고", title: "납품 라벨 ZPL · 패킹 리스트 CSV", path: [OUTBOUND, STO],
    steps: ["ZPL 미리보기를 누른다.", "거점·STO 화면에서 CSV 생성을 누른다."],
    expected: "ZPL 코드와 CSV 가 생성된다.",
    actual: "확인. PDF 내려받기는 시험하지 않았다.",
    status: "통과",
  },
  {
    id: "E2E-07", division: "미구현·미시험", title: "Wave 편성 · 거점 이동(STO) · DLQ 재처리", path: [OUTBOUND, STO, CONTROL],
    steps: ["Wave 를 편성해 PDA 로 피킹한다.", "거점 이동을 만들어 출발·도착 처리한다.", "DLQ 항목을 재처리한다."],
    expected: "각 흐름이 화면에서 끝까지 된다.",
    actual: "시험하지 못했다. Wave·STO 생성 화면이 없고, DLQ 항목이 없다.",
    status: "미확인",
  },
];

const pbCase = (
  id: string, question: string, path: ScreenLink[], prep: { label: string; value: string }[],
  steps: { text: string; note?: string }[], check: string, meaning: string, decision: string, tips: string[],
) => ({
  id, question, prep, steps, check,
  path: path.map((p) => ({ label: p.label, href: p.to })),
  more: [{ label: "의미", value: meaning }, { label: "의사결정", value: decision }, { label: "현장 착안점", value: tips }],
});

export const PLAYBOOK_BOOKS: PbBook[] = [
  {
    id: "wms-verified",
    code: "Playbook-01",
    title: "현장에서 바로 따라 하는 3가지",
    summary: "실제 화면에서 확인한 입고·출고·재고 차이 대응 순서입니다.",
    audience: "창고 작업자, 창고 관리자",
    chapters: [
      {
        id: "in", title: "1. 자재가 도착했을 때", intro: "등록하고 확정해야 재고가 생깁니다.",
        cases: [pbCase("WMS-V01", "자재가 도착했다. 어떻게 재고로 잡나?", [INBOUND, INVENTORY],
          [{ label: "테스트 데이터", value: "WH-RM-01 / LOC-RM-A1, 품목 CMP-E2E-001" }],
          [
            { text: "창고, 로케이션, 품목을 고르고 입고번호, LOT, 수량을 넣는다.", note: "배터리가 아니면 SoC 는 비운다." },
            { text: "입고 등록을 누른다.", note: "전표가 DRAFT 로 생긴다." },
            { text: "실물을 확인한 뒤 확정을 누른다.", note: "CONFIRMED 가 된다." },
            { text: "재고·랙 시각화에서 로케이션 수량과 재고 원장을 확인한다." },
          ],
          "로케이션 재고가 늘고 원장에 GOODS_RECEIPT 가 있다.",
          "확정 전에는 재고가 아닙니다.", "수량이 다르면 확정하기 전에 전표를 다시 만듭니다.",
          ["LOT 를 넣은 재고는 이후 조정·이동에서도 같은 LOT 를 지정해야 합니다."])],
      },
      {
        id: "out", title: "2. 출하지시를 처리할 때", intro: "할당 → 피킹 → 출고확정 순서입니다.",
        cases: [pbCase("WMS-V02", "ERP 출하지시가 왔다. 출고확정까지 어떻게 하나?", [OUTBOUND],
          [{ label: "시작 상태", value: "출하 창고에 해당 품목 재고가 있고 출하지시가 RECEIVED 이다." }],
          [
            { text: "할당을 누른다.", note: "ALLOCATED 가 된다." },
            { text: "실물을 꺼낸 뒤 피킹 완료를 누른다.", note: "PICKED 가 된다." },
            { text: "출고확정을 누른다.", note: "ISSUED 가 되고 버튼이 꺼진다." },
          ],
          "전표가 ISSUED 이다.", "출고확정 이벤트가 ERP 로 전달됩니다.", "재고가 모자라면 입고 또는 조정 후 다시 할당합니다.",
          ["빨간 안내문이 보이면 처리되지 않은 것입니다. 사유를 읽고 조치합니다."])],
      },
      {
        id: "count", title: "3. 실물과 전산이 다를 때", intro: "실사를 등록하고 승인해 맞춥니다.",
        cases: [pbCase("WMS-V03", "선반 수량이 전산과 다르다. 어떻게 맞추나?", [PDA, CONTROL],
          [{ label: "시작 상태", value: "LOT 번호를 알고 있다." }],
          [
            { text: "PDA 모드에서 5. 재고 실사를 누르고 창고, 품목, 로케이션(도착 로케이션 칸)을 고른다." },
            { text: "실제 수량을 넣고 LOT 를 스캔(또는 입력 후 Enter)한다.", note: "[COUNT OK] 와 실사번호가 보인다." },
            { text: "실사·조정 화면에서 해당 실사를 승인한다.", note: "POSTED 가 된다." },
          ],
          "실사 상태가 POSTED 이고 재고 원장에 반영된다.",
          "등록과 승인을 나눠 임의 수정을 막습니다.", "차이가 크면 승인 전에 재실사합니다.",
          ["[저장 안 됨] 이 보이면 위의 필수 항목이 빠진 것입니다."])],
      },
    ],
  },
];

export type ManualTopic = {
  id: string;
  title: string;
  purpose: string;
  path: ScreenLink[];
  steps: string[];
  terms: { term: string; meaning: string }[];
  knowledge: string[];
};

export const MANUAL_TOPICS: ManualTopic[] = [
  { id: "man-home", title: "WMS 홈", purpose: "창고·출하지시 건수와 연계 대기(Outbox)를 본다.", path: [HOME],
    steps: ["상단에서 거점을 선택한다.", "창고 현황과 Outbox 대기/DLQ 를 확인한다."],
    terms: [{ term: "Outbox / DLQ", meaning: "다른 시스템에 보낼 이벤트와, 재시도를 넘겨 실패한 항목" }],
    knowledge: ["조회·처리에는 WMS 역할(viewer 이상)이 필요하다."] },
  { id: "man-inbound", title: "입고·적치", purpose: "도착한 자재를 등록하고 확정해 재고를 만든다.", path: [INBOUND],
    steps: ["창고 → 로케이션 → 품목 순서로 고른다.", "입고번호, LOT, 수량, 배터리면 SoC 를 넣고 등록한다.", "목록에서 확정한다."],
    terms: [{ term: "SoC", meaning: "배터리 충전 상태. 위험물 구역은 허용치를 넘으면 거부된다." }],
    knowledge: ["확정 전 전표는 재고에 반영되지 않는다."] },
  { id: "man-outbound", title: "출고·라벨", purpose: "ERP 출하지시를 할당·피킹·확정하고 납품 라벨을 만든다.", path: [OUTBOUND],
    steps: ["할당 → 피킹 완료 → 출고확정.", "라벨 양식, 품목코드, LOT 를 넣고 ZPL 미리보기 또는 PDF 를 받는다."],
    terms: [{ term: "할당", meaning: "재고를 이 출하지시 몫으로 잡는다." }, { term: "ZPL", meaning: "라벨 프린터 명령어" }],
    knowledge: ["피킹 완료는 할당 수량 전량을 한 번에 처리한다.", "라벨의 품목명·수량은 현재 예시값이다."] },
  { id: "man-inventory", title: "재고·랙·추적", purpose: "로케이션별 재고, 이동 원장, LOT·S/N 을 본다.", path: [INVENTORY],
    steps: ["랙 시각화, 재고 원장, LOT/S/N 탭을 오간다.", "S/N 은 창고·로케이션·품목·LOT 를 지정해 등록한다."],
    terms: [{ term: "원장", meaning: "지우거나 고치지 않고 쌓이는 이동 기록" }],
    knowledge: ["로그인하지 않았거나 서버에 연결하지 못하면 예시 랙이 보인다."] },
  { id: "man-control", title: "실사·조정·감사", purpose: "실사를 승인하고 재고를 조정하며 기록을 확인한다.", path: [CONTROL],
    steps: ["COUNTED 실사를 승인한다.", "직접 조정은 창고·로케이션·품목·LOT·증감·사유를 넣는다.", "아래에서 감사 로그를 확인한다."],
    terms: [{ term: "POSTED", meaning: "실사 차이가 재고에 반영된 상태" }],
    knowledge: ["가용 재고가 음수가 되는 조정은 거부된다.", "승인·조정은 wms:approver 이상이 필요하다."] },
  { id: "man-master", title: "창고·SKU 기준정보", purpose: "창고·로케이션과 품목별 추적·출고 규칙을 정한다.", path: [MASTER],
    steps: ["창고를 만들고, 창고를 골라 로케이션을 만든다.", "품목을 골라 추적 방식, 출고 규칙, 입수량을 저장한다."],
    terms: [{ term: "FEFO / FIFO", meaning: "유효기간이 빠른 것 / 먼저 들어온 것부터 출고" }],
    knowledge: ["창고·로케이션 생성은 wms:admin 이 필요하다."] },
  { id: "man-pda", title: "PDA 스캔", purpose: "현장에서 입고·이동·실사를 스캔으로 처리한다.", path: [PDA],
    steps: ["작업 버튼을 고른다.", "창고·품목·로케이션을 고르고 수량을 넣는다.", "바코드를 스캔한다(Enter)."],
    terms: [{ term: "Wave Pick Task", meaning: "묶음 피킹의 작업 단위" }],
    knowledge: ["[저장 안 됨] 은 서버에 아무것도 남지 않았다는 뜻이다."] },
  { id: "man-sto", title: "거점 이동·패킹", purpose: "거점 간 이동 현황과 수출 패킹 리스트를 다룬다.", path: [STO],
    steps: ["DRAFT 이동은 출발확정한다.", "인보이스 번호를 넣고 CSV 또는 PDF 를 만든다."],
    terms: [{ term: "STO", meaning: "거점 간 재고 이동 지시" }],
    knowledge: ["이동 지시를 만드는 화면은 아직 없다.", "패킹 리스트 내용은 현재 예시값이다."] },
];
