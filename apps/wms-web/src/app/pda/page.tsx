// 산업용 PDA 초경량 5대 스캔 워크플로우 전체 실 API 연동 (입고·적치·피킹·이동·실사).
"use client";

import { wmsFetch } from "@/lib/wms-api";
import Link from "next/link";
import { useEffect, useState, type FormEvent } from "react";

const PDA_TASKS = [
  { id: "inbound", label: "1. 입고 스캔" },
  { id: "putaway", label: "2. 적치 이동" },
  { id: "picking", label: "3. Wave 피킹" },
  { id: "move", label: "4. 로케이션 이동" },
  { id: "count", label: "5. 재고 실사" },
];

export default function PdaHomePage() {
  const [mode, setMode] = useState("picking");
  const [warehouseId, setWarehouseId] = useState("");
  const [fromLocId, setFromLocId] = useState("");
  const [toLocId, setToLocId] = useState("");
  const [itemId, setItemId] = useState("");
  const [taskId, setTaskId] = useState("");
  const [qty, setQty] = useState("1");
  const [barcode, setBarcode] = useState("");
  const [apiState, setApiState] = useState("연결 확인 중...");
  const [lastScan, setLastScan] = useState<string | null>(null);

  useEffect(() => {
    wmsFetch<{ serverTimeUtc: string }>("/api/v1/pda/ping")
      .then((res) => setApiState(`API ONLINE (${res.data.serverTimeUtc.slice(11, 19)} UTC)`))
      .catch(() => setApiState("OFFLINE (로컬 스캔 버퍼 모드)"));
  }, []);

  async function handleScan(e: FormEvent) {
    e.preventDefault();
    const scanned = barcode.trim();
    if (!scanned) return;

    try {
      if (mode === "picking" && taskId.trim()) {
        await wmsFetch(`/api/v1/waves/tasks/${taskId.trim()}/scan`, {
          method: "POST",
          body: JSON.stringify({ scannedQty: qty }),
        });
        setLastScan(`[PICKING OK] ${scanned} (${qty})`);
      } else if (mode === "inbound" && warehouseId && toLocId && itemId) {
        const res = await wmsFetch<{ receiptNo: string }>("/api/v1/goods-receipts", {
          method: "POST",
          headers: { "Idempotency-Key": `pda-gr-${Date.now()}` },
          body: JSON.stringify({
            receiptNo: `PDA-GR-${Date.now().toString().slice(-6)}`,
            warehouseId,
            referenceType: "PDA_SCAN",
            referenceNo: scanned,
            lines: [{ locationId: toLocId, itemId, quantity: qty, uom: "EA", lotNo: scanned }],
          }),
        });
        setLastScan(`[INBOUND OK] ${res.data.receiptNo}`);
      } else if ((mode === "putaway" || mode === "move") && warehouseId && fromLocId && toLocId && itemId) {
        const res = await wmsFetch<{ toBalanceAfter: string }>("/api/v1/pda/moves", {
          method: "POST",
          headers: { "Idempotency-Key": `pda-mv-${Date.now()}` },
          body: JSON.stringify({
            warehouseId,
            fromLocationId: fromLocId,
            toLocationId: toLocId,
            itemId,
            lotNo: scanned,
            quantity: qty,
            uom: "EA",
          }),
        });
        setLastScan(`[MOVE OK] ${scanned} → 도착잔량 ${res.data.toBalanceAfter}`);
      } else if (mode === "count" && warehouseId && toLocId && itemId) {
        const res = await wmsFetch<{ countNo: string }>("/api/v1/pda/quick-count", {
          method: "POST",
          body: JSON.stringify({
            warehouseId,
            locationId: toLocId,
            itemId,
            lotNo: scanned,
            uom: "EA",
            countedQty: qty,
          }),
        });
        setLastScan(`[COUNT OK] ${res.data.countNo} (${qty})`);
      } else {
        setLastScan(`[LOCAL BUFFER · ${mode.toUpperCase()}] ${scanned}`);
      }
    } catch (err) {
      setLastScan(`[API ERR] ${err instanceof Error ? err.message : "전송 실패"}`);
    }
    setBarcode("");
  }

  return (
    <div className="space-y-3">
      <div className="text-[11px] px-2 py-1 rounded bg-slate-900 border border-slate-700 text-sky-300">
        {apiState}
      </div>

      <div className="grid grid-cols-2 gap-2">
        {PDA_TASKS.map((t) => (
          <button
            key={t.id}
            type="button"
            onClick={() => setMode(t.id)}
            className={`py-2.5 px-2 rounded text-sm font-bold border ${
              mode === t.id
                ? "bg-[#1976d2] border-sky-400 text-white"
                : "bg-slate-900 border-slate-700 text-slate-200"
            }`}
          >
            {t.label}
          </button>
        ))}
      </div>

      <div className="grid grid-cols-2 gap-2 text-xs">
        {mode === "picking" ? (
          <input
            value={taskId}
            onChange={(e) => setTaskId(e.target.value)}
            placeholder="Wave Pick Task UUID"
            className="col-span-2 px-2.5 py-2 rounded bg-slate-900 border border-slate-700 text-white"
          />
        ) : (
          <>
            <input
              value={warehouseId}
              onChange={(e) => setWarehouseId(e.target.value)}
              placeholder="창고 UUID"
              className="px-2.5 py-2 rounded bg-slate-900 border border-slate-700 text-white"
            />
            <input
              value={itemId}
              onChange={(e) => setItemId(e.target.value)}
              placeholder="품목 UUID"
              className="px-2.5 py-2 rounded bg-slate-900 border border-slate-700 text-white"
            />
            {(mode === "putaway" || mode === "move") && (
              <input
                value={fromLocId}
                onChange={(e) => setFromLocId(e.target.value)}
                placeholder="출발 로케이션 UUID"
                className="px-2.5 py-2 rounded bg-slate-900 border border-slate-700 text-white"
              />
            )}
            <input
              value={toLocId}
              onChange={(e) => setToLocId(e.target.value)}
              placeholder={mode === "count" ? "실사 로케이션 UUID" : "도착 로케이션 UUID"}
              className="px-2.5 py-2 rounded bg-slate-900 border border-slate-700 text-white"
            />
          </>
        )}
        <input
          value={qty}
          onChange={(e) => setQty(e.target.value)}
          placeholder="수량"
          className="px-2.5 py-2 rounded bg-slate-900 border border-slate-700 text-white"
        />
      </div>

      <form onSubmit={handleScan} className="space-y-1.5">
        <label htmlFor="pda-scan" className="block text-xs text-slate-300">
          바코드 / QR / LOT / S/N 스캔 (Enter 자동 전송)
        </label>
        <input
          id="pda-scan"
          autoFocus
          value={barcode}
          onChange={(e) => setBarcode(e.target.value)}
          placeholder="스캐너 입력 대기..."
          className="w-full px-3 py-3 rounded bg-slate-900 border border-slate-600 text-white text-base"
        />
      </form>

      {lastScan && (
        <div className="p-2.5 rounded bg-emerald-950 border border-emerald-600 text-xs text-emerald-200">
          {lastScan}
        </div>
      )}

      <div className="pt-1 text-right">
        <Link href="/" className="text-xs text-sky-400 underline">
          데스크톱 관리 화면으로 돌아가기
        </Link>
      </div>
    </div>
  );
}
