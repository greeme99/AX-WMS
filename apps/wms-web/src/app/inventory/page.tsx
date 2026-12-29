// 창고 랙(Rack) 시각화 · 재고 잔량 · Append-only 이동 원장 통합 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState } from "react";

interface RackCell {
  locationId: string;
  warehouseCode: string;
  zoneCode: string;
  rackCode?: string;
  locationCode: string;
  status: string;
  hazmatClass?: string;
  maxSocPct?: string;
  totalOnHand: string;
  totalAvailable: string;
  skuCount: number;
}

interface LedgerRow {
  id: string;
  movementType: string;
  lotNo: string;
  quantity: string;
  balanceAfter: string;
  referenceType: string;
  occurredAt: string;
}

const PREVIEW_CELLS: RackCell[] = [
  {
    locationId: "demo-1",
    warehouseCode: "WH-P02-BAT",
    zoneCode: "HAZ-A",
    rackCode: "R01",
    locationCode: "R01-01-01",
    status: "AVAILABLE",
    hazmatClass: "LI-ION",
    maxSocPct: "50.00",
    totalOnHand: "420.000",
    totalAvailable: "380.000",
    skuCount: 3,
  },
  {
    locationId: "demo-2",
    warehouseCode: "WH-P03-MED",
    zoneCode: "CLEAN-B",
    rackCode: "R02",
    locationCode: "R02-01-02",
    status: "AVAILABLE",
    totalOnHand: "150.000",
    totalAvailable: "150.000",
    skuCount: 2,
  },
];

export default function InventoryRackPage() {
  const [tab, setTab] = useState<"rack" | "ledger">("rack");
  const [cells, setCells] = useState<RackCell[]>(PREVIEW_CELLS);
  const [ledger, setLedger] = useState<LedgerRow[]>([]);
  const [sourceNote, setSourceNote] = useState("API 미연결 — 프리뷰 데이터 표시");

  useEffect(() => {
    wmsFetch<RackCell[]>("/api/v1/racks/map")
      .then((res) => {
        if (res.data.length > 0) {
          setCells(res.data);
          setSourceNote(`실시간 연동 완료 (${res.data.length}개 로케이션)`);
        }
      })
      .catch(() => {
        setSourceNote("인증 전 또는 오프라인 — 프리뷰 랙 맵 표시");
      });

    wmsFetch<LedgerRow[]>("/api/v1/inventory/ledger")
      .then((res) => setLedger(res.data))
      .catch(() => {});
  }, []);

  return (
    <DesktopShell>
      <div className="max-w-6xl space-y-4">
        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-xl font-bold">창고 랙(Rack) 현황 시각화 · 재고 원장</h1>
            <p className="text-xs text-[var(--wms-muted)] mt-0.5">{sourceNote}</p>
          </div>
          <div className="flex gap-2 text-xs">
            <button
              type="button"
              onClick={() => setTab("rack")}
              className={`px-3 py-1.5 rounded font-semibold ${
                tab === "rack" ? "bg-[#1976d2] text-white" : "border border-[var(--wms-border)]"
              }`}
            >
              랙 시각화
            </button>
            <button
              type="button"
              onClick={() => setTab("ledger")}
              className={`px-3 py-1.5 rounded font-semibold ${
                tab === "ledger" ? "bg-[#1976d2] text-white" : "border border-[var(--wms-border)]"
              }`}
            >
              재고 원장 ({ledger.length})
            </button>
          </div>
        </div>

        {tab === "rack" ? (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
            {cells.map((c) => (
              <div
                key={c.locationId}
                className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2"
              >
                <div className="flex items-center justify-between">
                  <span className="font-bold text-sm">
                    {c.warehouseCode} / {c.locationCode}
                  </span>
                  <span className="text-xs px-2 py-0.5 rounded bg-sky-100 text-sky-800 font-semibold">
                    {c.zoneCode}
                  </span>
                </div>
                <div className="text-xs text-[var(--wms-muted)] flex gap-3">
                  <span>재고: {c.totalOnHand}</span>
                  <span>가용: {c.totalAvailable}</span>
                  <span>SKU: {c.skuCount}종</span>
                </div>
                {c.maxSocPct && (
                  <div className="text-xs px-2 py-1 rounded bg-amber-100 text-amber-900 font-medium">
                    위험물 구역 ({c.hazmatClass ?? "HAZMAT"}) · 최대 SoC {c.maxSocPct}%
                  </div>
                )}
              </div>
            ))}
          </div>
        ) : (
          <div className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] text-xs overflow-x-auto">
            {ledger.length === 0 ? (
              <p className="text-[var(--wms-muted)]">원장 이력이 없거나 SSO 로그인이 필요하다.</p>
            ) : (
              <table className="w-full text-left border-collapse">
                <thead>
                  <tr className="border-b border-[var(--wms-border)]">
                    <th className="py-2 pr-3">이동유형</th>
                    <th className="py-2 pr-3">LOT</th>
                    <th className="py-2 pr-3">수량</th>
                    <th className="py-2 pr-3">잔량</th>
                    <th className="py-2 pr-3">참조</th>
                    <th className="py-2">시각(UTC)</th>
                  </tr>
                </thead>
                <tbody>
                  {ledger.map((l) => (
                    <tr key={l.id} className="border-b border-[var(--wms-border)]/50">
                      <td className="py-1.5 pr-3 font-medium">{l.movementType}</td>
                      <td className="py-1.5 pr-3">{l.lotNo || "-"}</td>
                      <td className="py-1.5 pr-3">{l.quantity}</td>
                      <td className="py-1.5 pr-3">{l.balanceAfter}</td>
                      <td className="py-1.5 pr-3">{l.referenceType}</td>
                      <td className="py-1.5">{l.occurredAt.slice(0, 19)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}
      </div>
    </DesktopShell>
  );
}
