// 출고 · 옴니채널 Wave Picking · 할당/출고 확정 · 삼성/LG ZPL 및 PDF 납품 라벨 다운로드 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch, wmsFetchBlob } from "@/lib/wms-api";
import { useEffect, useState, type FormEvent } from "react";

interface OutboundRow {
  id: string;
  shipmentInstructionNo: string;
  warehouseCode: string;
  status: string;
}

interface WaveRow {
  id: string;
  waveNo: string;
  channelType: string;
  priority: number;
  status: string;
}

export default function OutboundWaveLabelPage() {
  const [orders, setOrders] = useState<OutboundRow[]>([]);
  const [waves, setWaves] = useState<WaveRow[]>([]);
  const [template, setTemplate] = useState("SAMSUNG_STD");
  const [itemCode, setItemCode] = useState("BAT-CELL-21700");
  const [lotNo, setLotNo] = useState("LOT-2026-12");
  const [zplOutput, setZplOutput] = useState<string>("");
  const [actionMsg, setActionMsg] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  function loadOrders() {
    wmsFetch<OutboundRow[]>("/api/v1/outbound-orders")
      .then((res) => setOrders(res.data))
      .catch(() => {});
    wmsFetch<WaveRow[]>("/api/v1/waves")
      .then((res) => setWaves(res.data))
      .catch(() => {});
  }

  useEffect(() => {
    loadOrders();
  }, []);

  async function handleOrderAction(orderId: string, action: "allocate" | "goods-issues") {
    setError(null);
    setActionMsg(null);
    try {
      await wmsFetch(`/api/v1/outbound-orders/${orderId}/${action}`, { method: "POST" });
      setActionMsg(`출하지시 ${action === "allocate" ? "할당" : "출고 확정"} 완료`);
      loadOrders();
    } catch (err) {
      setError(err instanceof Error ? err.message : "출고 처리 실패");
    }
  }

  // 할당 수량에서 아직 피킹하지 않은 만큼을 라인별로 피킹 처리한다.
  async function handlePick(orderId: string) {
    setError(null);
    setActionMsg(null);
    try {
      const res = await wmsFetch<{ lines: { id: string; allocatedQty: string; pickedQty: string }[] }>(
        `/api/v1/outbound-orders/${orderId}`,
      );
      const lines = res.data.lines
        .map((l) => ({ outboundLineId: l.id, quantity: Number(l.allocatedQty) - Number(l.pickedQty) }))
        .filter((l) => l.quantity > 0)
        .map((l) => ({ ...l, quantity: String(l.quantity) }));
      if (lines.length === 0) {
        setError("피킹할 할당 수량이 없습니다.");
        return;
      }
      await wmsFetch(`/api/v1/outbound-orders/${orderId}/picks`, { method: "POST", body: JSON.stringify({ lines }) });
      setActionMsg("피킹 완료");
      loadOrders();
    } catch (err) {
      setError(err instanceof Error ? err.message : "피킹 실패");
    }
  }

  function buildPayload() {
    return {
      template,
      itemCode,
      itemName: "21700 Cylindrical Cell",
      lotNo,
      quantity: "100",
      uom: "EA",
      warehouseCode: "WH-P02-BAT",
    };
  }

  async function handleGenerateZpl(e: FormEvent) {
    e.preventDefault();
    setError(null);
    try {
      const res = await wmsFetch<{ zpl: string }>("/api/v1/labels/zpl", {
        method: "POST",
        body: JSON.stringify(buildPayload()),
      });
      setZplOutput(res.data.zpl);
    } catch (err) {
      setError(err instanceof Error ? err.message : "ZPL 생성 실패");
    }
  }

  async function handleDownloadPdf() {
    setError(null);
    try {
      const blob = await wmsFetchBlob("/api/v1/labels/pdf", {
        method: "POST",
        body: JSON.stringify(buildPayload()),
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${itemCode}-${lotNo}-label.pdf`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setError(err instanceof Error ? err.message : "PDF 다운로드 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <h1 className="text-xl font-bold">출고 · 옴니채널 Wave · 대기업 표준 라벨(ZPL/PDF)</h1>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-sm">
          <h2 className="font-semibold">ERP 출하지시 목록 (/api/v1/outbound-orders)</h2>
          {actionMsg && <p className="text-xs text-emerald-600">{actionMsg}</p>}
          {orders.length === 0 ? (
            <p className="text-xs text-[var(--wms-muted)]">
              수신된 출하지시가 없거나 SSO 로그인이 필요하다.
            </p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {orders.map((o) => (
                <li key={o.id} className="py-2 flex items-center justify-between gap-2">
                  <span className="font-medium">
                    {o.shipmentInstructionNo} ({o.warehouseCode})
                  </span>
                  <div className="flex items-center gap-2">
                    <span className="text-xs px-2 py-0.5 rounded bg-sky-100 text-sky-900">
                      {o.status}
                    </span>
                    <button
                      type="button"
                      onClick={() => handleOrderAction(o.id, "allocate")}
                      disabled={o.status === "ISSUED" || o.status === "CANCELLED"}
                      className="text-xs px-2 py-1 rounded bg-[#1976d2] text-white disabled:opacity-40"
                    >
                      할당
                    </button>
                    <button
                      type="button"
                      onClick={() => handlePick(o.id)}
                      disabled={!o.status.includes("ALLOCATED")}
                      className="text-xs px-2 py-1 rounded bg-amber-600 text-white disabled:opacity-40"
                    >
                      피킹 완료
                    </button>
                    <button
                      type="button"
                      onClick={() => handleOrderAction(o.id, "goods-issues")}
                      disabled={o.status !== "PICKED"}
                      className="text-xs px-2 py-1 rounded bg-emerald-600 text-white disabled:opacity-40"
                    >
                      출고확정
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-sm">
          <h2 className="font-semibold">옴니채널 Wave 현황 (/api/v1/waves)</h2>
          {waves.length === 0 ? (
            <p className="text-xs text-[var(--wms-muted)]">
              편성된 Wave가 없거나 SSO 로그인이 필요하다.
            </p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {waves.map((w) => (
                <li key={w.id} className="py-2 flex items-center justify-between">
                  <span className="font-medium">
                    {w.waveNo} ({w.channelType} · P{w.priority})
                  </span>
                  <span className="text-xs px-2 py-0.5 rounded bg-slate-200 text-slate-800">
                    {w.status}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>

        <form
          onSubmit={handleGenerateZpl}
          className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-3"
        >
          <h2 className="font-semibold text-sm">삼성·LG 납품 라벨 즉시 생성 (ZPL / PDF)</h2>
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3 text-sm">
            <select
              value={template}
              onChange={(e) => setTemplate(e.target.value)}
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            >
              <option value="SAMSUNG_STD">삼성 표준 (SAMSUNG_STD)</option>
              <option value="LG_STD">LG 표준 (LG_STD)</option>
              <option value="INTERNAL">사내 표준 (INTERNAL)</option>
            </select>
            <input
              value={itemCode}
              onChange={(e) => setItemCode(e.target.value)}
              placeholder="품목코드"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <input
              value={lotNo}
              onChange={(e) => setLotNo(e.target.value)}
              placeholder="LOT 번호"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
          </div>
          <div className="flex gap-2">
            <button
              type="submit"
              className="px-4 py-2 rounded bg-[#1976d2] text-white text-sm font-semibold"
            >
              ZPL 미리보기
            </button>
            <button
              type="button"
              onClick={handleDownloadPdf}
              className="px-4 py-2 rounded bg-emerald-600 text-white text-sm font-semibold"
            >
              PDF 라벨 다운로드
            </button>
          </div>
          {error && <p className="text-xs text-red-500">{error}</p>}
          {zplOutput && (
            <pre className="p-3 rounded bg-slate-900 text-emerald-300 text-xs overflow-x-auto">
              {zplOutput}
            </pre>
          )}
        </form>
      </div>
    </DesktopShell>
  );
}
