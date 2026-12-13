// AX-WMS 데스크톱 홈 대시보드 (12거점 통합 현황 및 4대 하이브리드 기준선).
import { DesktopShell } from "@/components/desktop-shell";

const CARDS = [
  { title: "12개 글로벌 거점", desc: "공장 7 · 해외 판매법인 5 통합 재고 가시성 (Manhattan)" },
  { title: "이원화 SKU · Traceability", desc: "의료 UDI/FEFO · 배터리 S/N·SoC 구역제한 · 전장 릴 (Blue Yonder)" },
  { title: "대기업 라벨 · STO · 보세", desc: "삼성·LG ZPL/PDF 라벨 · 수출 패킹 · 사간이동 (G-WMS/Nexplant)" },
  { title: "초경량 산업용 PDA", desc: "/pda 전용 스캔 화면 · 랙(Rack) 현황 시각화 (아세테크)" },
];

export default function WmsHomePage() {
  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <div>
          <h1 className="text-xl font-bold">AX-WMS 통합 관제 (Rust &amp; Crate P0)</h1>
          <p className="text-sm text-[var(--wms-muted)] mt-1">
            중앙 PostgreSQL(axedp.wms) 승계 · Rust Axum(:4030) · Next.js standalone(:3002)
          </p>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {CARDS.map((card) => (
            <section
              key={card.title}
              className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)]"
            >
              <h2 className="font-semibold text-base">{card.title}</h2>
              <p className="text-sm text-[var(--wms-muted)] mt-1">{card.desc}</p>
            </section>
          ))}
        </div>
      </div>
    </DesktopShell>
  );
}
