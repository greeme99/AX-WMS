// 입고·적치 관리 화면 (배터리 SoC 구역 제한 · Append-only Ledger · Outbox 연계).
import { DesktopShell } from "@/components/desktop-shell";

export default function InboundPage() {
  return (
    <DesktopShell>
      <div className="max-w-4xl space-y-4">
        <h1 className="text-xl font-bold">입고 · 검수 · 적치(Putaway)</h1>
        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] text-sm space-y-2">
          <p>
            구매발주(PO)·MES 생산완제품·사간이동(STO) 입고를 <code>POST /api/v1/goods-receipts</code>로 등록하고
            <code>Idempotency-Key</code> 기반 중복 차단 및 배터리 SoC 위험물 구역 한도를 자동 검증한다.
          </p>
          <p className="text-xs text-[var(--wms-muted)]">
            입고 확정 시 Append-only 재고 원장 기록과 <code>com.ax.wms.goods-receipt.recorded.v1</code> Outbox가 원자적으로 실행된다.
          </p>
        </section>
      </div>
    </DesktopShell>
  );
}
