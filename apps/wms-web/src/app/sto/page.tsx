// 12개 글로벌 거점(공장 7 ↔ 해외 판매법인 5) 사간이동(STO) · 보세·수출 패킹 화면.
import { DesktopShell } from "@/components/desktop-shell";

export default function StoPage() {
  return (
    <DesktopShell>
      <div className="max-w-4xl space-y-4">
        <h1 className="text-xl font-bold">12개 거점 사간이동(STO) · 보세 · 수출 패킹</h1>
        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] text-sm space-y-2">
          <p>
            국내외 7개 제조공장과 해외 5개국 판매법인 간 사간이동(<code>/api/v1/transfers</code>)의 출발(<code>IN_TRANSIT</code>)부터
            보세창고 도착 입고(<code>RECEIVED</code>), 수출 패킹 리스트(<code>/api/v1/labels/packing-list</code>)까지 일괄 추적한다.
          </p>
        </section>
      </div>
    </DesktopShell>
  );
}
