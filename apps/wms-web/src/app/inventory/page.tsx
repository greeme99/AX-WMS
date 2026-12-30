// 창고 랙(Rack) 시각화 · Append-only 이동 원장 · LOT/S/N·UDI 이력추적 통합 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState, type FormEvent } from "react";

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

interface LotRow {
  id: string;
  lotNo: string;
  expiresAt?: string;
  udiCode?: string;
  reelNo?: string;
}

interface SerialRow {
  id: string;
  serialNo: string;
  lotNo: string;
  grade?: string;
  socPct?: string;
  status: string;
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
  const [tab, setTab] = useState<"rack" | "ledger" | "trace">("rack");
  const [cells, setCells] = useState<RackCell[]>(PREVIEW_CELLS);
  const [ledger, setLedger] = useState<LedgerRow[]>([]);
  const [lots, setLots] = useState<LotRow[]>([]);
  const [serials, setSerials] = useState<SerialRow[]>([]);
  const [sourceNote, setSourceNote] = useState("API 미연결 — 프리뷰 데이터 표시");
  const [traceWhId, setTraceWhId] = useState("");
  const [traceLocId, setTraceLocId] = useState("");
  const [traceItemId, setTraceItemId] = useState("");
  const [traceLotNo, setTraceLotNo] = useState("LOT-2026-01");
  const [traceSerialNo, setTraceSerialNo] = useState("SN-2026-001");
  const [traceSocPct, setTraceSocPct] = useState("30");
  const [traceMsg, setTraceMsg] = useState<string | null>(null);

  function loadTrace() {
    wmsFetch<LotRow[]>("/api/v1/lots")
      .then((res) => setLots(res.data))
      .catch(() => {});
    wmsFetch<SerialRow[]>("/api/v1/serials")
      .then((res) => setSerials(res.data))
      .catch(() => {});
  }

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
    loadTrace();
  }, []);

  async function handleRegisterSerial(e: FormEvent) {
    e.preventDefault();
    setTraceMsg(null);
    try {
      await wmsFetch("/api/v1/serials", {
        method: "POST",
        body: JSON.stringify({
          warehouseId: traceWhId,
          locationId: traceLocId,
          itemId: traceItemId,
          lotNo: traceLotNo,
          serialNo: traceSerialNo,
          grade: "A",
          socPct: traceSocPct.trim() ? traceSocPct.trim() : null,
        }),
      });
      setTraceMsg(`시리얼 등록 완료: ${traceSerialNo}`);
      loadTrace();
    } catch (err) {
      setTraceMsg(err instanceof Error ? err.message : "시리얼 등록 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-6xl space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h1 className="text-xl font-bold">창고 랙(Rack) 현황 · 원장 · LOT/S/N 추적</h1>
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
            <button
              type="button"
              onClick={() => setTab("trace")}
              className={`px-3 py-1.5 rounded font-semibold ${
                tab === "trace" ? "bg-[#1976d2] text-white" : "border border-[var(--wms-border)]"
              }`}
            >
              LOT/S/N ({lots.length}/{serials.length})
            </button>
          </div>
        </div>

        {tab === "rack" && (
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
        )}

        {tab === "ledger" && (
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

        {tab === "trace" && (
          <div className="space-y-4 text-xs">
            <form
              onSubmit={handleRegisterSerial}
              className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2"
            >
              <h2 className="font-semibold text-sm">개별 시리얼(S/N) 등록 (배터리 SoC 검증)</h2>
              <div className="grid grid-cols-2 md:grid-cols-3 gap-2">
                <input
                  value={traceWhId}
                  onChange={(e) => setTraceWhId(e.target.value)}
                  placeholder="창고 UUID"
                  className="px-2.5 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
                />
                <input
                  value={traceLocId}
                  onChange={(e) => setTraceLocId(e.target.value)}
                  placeholder="로케이션 UUID"
                  className="px-2.5 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
                />
                <input
                  value={traceItemId}
                  onChange={(e) => setTraceItemId(e.target.value)}
                  placeholder="품목 UUID"
                  className="px-2.5 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
                />
                <input
                  value={traceLotNo}
                  onChange={(e) => setTraceLotNo(e.target.value)}
                  placeholder="LOT 번호"
                  className="px-2.5 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
                />
                <input
                  value={traceSerialNo}
                  onChange={(e) => setTraceSerialNo(e.target.value)}
                  placeholder="시리얼 번호 (S/N)"
                  className="px-2.5 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
                />
                <input
                  value={traceSocPct}
                  onChange={(e) => setTraceSocPct(e.target.value)}
                  placeholder="배터리 SoC %"
                  className="px-2.5 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
                />
              </div>
              <button
                type="submit"
                className="px-3 py-1.5 rounded bg-[#1976d2] text-white font-semibold"
              >
                시리얼 등록
              </button>
              {traceMsg && <p className="text-sky-600">{traceMsg}</p>}
            </form>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2">
                <h2 className="font-semibold text-sm">LOT · UDI · 릴 번호 (/api/v1/lots)</h2>
              {lots.length === 0 ? (
                <p className="text-[var(--wms-muted)]">등록된 LOT가 없거나 SSO 로그인이 필요하다.</p>
              ) : (
                <ul className="divide-y divide-[var(--wms-border)]">
                  {lots.map((lot) => (
                    <li key={lot.id} className="py-1.5 flex justify-between">
                      <span className="font-medium">{lot.lotNo}</span>
                      <span className="text-[var(--wms-muted)]">
                        {lot.udiCode ?? lot.reelNo ?? lot.expiresAt?.slice(0, 10) ?? "-"}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </section>
            <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2">
              <h2 className="font-semibold text-sm">개별 시리얼 · 배터리 SoC (/api/v1/serials)</h2>
              {serials.length === 0 ? (
                <p className="text-[var(--wms-muted)]">등록된 S/N이 없거나 SSO 로그인이 필요하다.</p>
              ) : (
                <ul className="divide-y divide-[var(--wms-border)]">
                  {serials.map((sn) => (
                    <li key={sn.id} className="py-1.5 flex justify-between">
                      <span className="font-medium">{sn.serialNo}</span>
                      <span className="text-[var(--wms-muted)]">
                        {sn.grade ?? "-"} / SoC {sn.socPct ?? "-"}% ({sn.status})
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </section>
            </div>
          </div>
        )}
      </div>
    </DesktopShell>
  );
}
