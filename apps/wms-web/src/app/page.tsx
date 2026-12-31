// AX-WMS 데스크톱 홈 대시보드 (실 API KPI · 12거점 창고 테이블 · Outbox 관측 연동).
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState } from "react";

interface OutboxHealth {
  pending: number;
  dlq: number;
  unarchived: number;
}

interface WarehouseRow {
  id: string;
  code: string;
  name: string;
  plantCode: string;
  warehouseType: string;
  countryCode: string;
  timezone: string;
}

const FEATURES = [
  { title: "12개 글로벌 거점", desc: "공장 7 · 해외 판매법인 5 통합 재고 가시성 (Manhattan)" },
  { title: "이원화 SKU · Traceability", desc: "의료 UDI/FEFO · 배터리 S/N·SoC 구역제한 · 전장 릴 (Blue Yonder)" },
  { title: "대기업 라벨 · STO · 보세", desc: "삼성·LG ZPL/PDF 라벨 · 수출 패킹 · 사간이동 (G-WMS/Nexplant)" },
  { title: "초경량 산업용 PDA", desc: "/pda 5대 스캔 워크플로우 · p95 19.79ms 검증 (아세테크)" },
];

export default function WmsHomePage() {
  const [warehouses, setWarehouses] = useState<WarehouseRow[]>([]);
  const [orderCount, setOrderCount] = useState<number | null>(null);
  const [outbox, setOutbox] = useState<OutboxHealth | null>(null);

  useEffect(() => {
    wmsFetch<OutboxHealth>("/api/v1/health/outbox")
      .then((res) => setOutbox(res.data))
      .catch(() => {});
    wmsFetch<WarehouseRow[]>("/api/v1/warehouses")
      .then((res) => setWarehouses(res.data))
      .catch(() => {});
    wmsFetch<unknown[]>("/api/v1/outbound-orders")
      .then((res) => setOrderCount(res.data.length))
      .catch(() => {});
  }, []);

  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <div>
          <h1 className="text-xl font-bold">AX-WMS 통합 관제 (Rust &amp; Crate)</h1>
          <p className="text-sm text-[var(--wms-muted)] mt-1">
            중앙 PostgreSQL(axedp.wms) · Rust Axum(:4030) · Next.js standalone(:3002)
          </p>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <div className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)]">
            <div className="text-xs text-[var(--wms-muted)]">등록 창고 (SSOT)</div>
            <div className="text-2xl font-bold mt-1">{warehouses.length || "-"}</div>
          </div>
          <div className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)]">
            <div className="text-xs text-[var(--wms-muted)]">출하지시 건수</div>
            <div className="text-2xl font-bold mt-1">{orderCount ?? "-"}</div>
          </div>
          <div className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)]">
            <div className="text-xs text-[var(--wms-muted)]">Outbox 대기 / DLQ</div>
            <div className="text-2xl font-bold mt-1">
              {outbox ? `${outbox.pending} / ${outbox.dlq}` : "-"}
            </div>
          </div>
        </div>

        {warehouses.length > 0 && (
          <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] text-xs overflow-x-auto">
            <h2 className="font-semibold text-sm mb-2">12개 거점 창고 현황 (/api/v1/warehouses)</h2>
            <table className="w-full text-left border-collapse">
              <thead>
                <tr className="border-b border-[var(--wms-border)]">
                  <th className="py-1.5 pr-3">창고코드</th>
                  <th className="py-1.5 pr-3">명칭</th>
                  <th className="py-1.5 pr-3">사업장</th>
                  <th className="py-1.5 pr-3">유형</th>
                  <th className="py-1.5 pr-3">국가</th>
                  <th className="py-1.5">타임존</th>
                </tr>
              </thead>
              <tbody>
                {warehouses.map((w) => (
                  <tr key={w.id} className="border-b border-[var(--wms-border)]/50">
                    <td className="py-1.5 pr-3 font-medium">{w.code}</td>
                    <td className="py-1.5 pr-3">{w.name}</td>
                    <td className="py-1.5 pr-3">{w.plantCode}</td>
                    <td className="py-1.5 pr-3">{w.warehouseType}</td>
                    <td className="py-1.5 pr-3">{w.countryCode}</td>
                    <td className="py-1.5">{w.timezone}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        )}

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {FEATURES.map((card) => (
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
