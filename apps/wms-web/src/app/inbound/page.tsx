// 입고·적치 관리 화면 (POST /api/v1/goods-receipts 등록·Idempotency-Key·SoC 검증 및 확정 연동).
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useState, type FormEvent } from "react";

interface ReceiptResponse {
  id: string;
  receiptNo: string;
  status: string;
}

export default function InboundPage() {
  const [receiptNo, setReceiptNo] = useState("GR-2026-101");
  const [warehouseId, setWarehouseId] = useState("");
  const [locationId, setLocationId] = useState("");
  const [itemId, setItemId] = useState("");
  const [lotNo, setLotNo] = useState("LOT-2026-A");
  const [quantity, setQuantity] = useState("10");
  const [socPct, setSocPct] = useState("30");
  const [created, setCreated] = useState<ReceiptResponse | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  async function handleCreate(e: FormEvent) {
    e.preventDefault();
    setMessage(null);
    try {
      const idemKey = `web-gr-${Date.now()}`;
      const res = await wmsFetch<ReceiptResponse>("/api/v1/goods-receipts", {
        method: "POST",
        headers: { "Idempotency-Key": idemKey },
        body: JSON.stringify({
          receiptNo,
          warehouseId,
          referenceType: "PURCHASE_ORDER",
          referenceNo: `PO-${receiptNo}`,
          lines: [
            {
              locationId,
              itemId,
              quantity,
              uom: "EA",
              lotNo,
              socPct: socPct.trim() ? socPct.trim() : null,
            },
          ],
        }),
      });
      setCreated(res.data);
      setMessage(`입고 등록 완료: ${res.data.receiptNo} (${res.data.status})`);
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "입고 등록 실패");
    }
  }

  async function handleConfirm() {
    if (!created) return;
    setMessage(null);
    try {
      const res = await wmsFetch<ReceiptResponse>(
        `/api/v1/goods-receipts/${created.id}/confirm`,
        { method: "POST" },
      );
      setCreated(res.data);
      setMessage(`입고 확정 완료: ${res.data.receiptNo} (${res.data.status})`);
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "입고 확정 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-4xl space-y-6">
        <h1 className="text-xl font-bold">입고 · 검수 · 적치(Putaway)</h1>

        <form
          onSubmit={handleCreate}
          className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-3 text-sm"
        >
          <h2 className="font-semibold">신규 입고 등록 (/api/v1/goods-receipts)</h2>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <input
              value={receiptNo}
              onChange={(e) => setReceiptNo(e.target.value)}
              placeholder="입고번호 (예: GR-2026-101)"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <input
              value={warehouseId}
              onChange={(e) => setWarehouseId(e.target.value)}
              placeholder="창고 UUID"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <input
              value={locationId}
              onChange={(e) => setLocationId(e.target.value)}
              placeholder="로케이션 UUID"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <input
              value={itemId}
              onChange={(e) => setItemId(e.target.value)}
              placeholder="품목 UUID"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <input
              value={lotNo}
              onChange={(e) => setLotNo(e.target.value)}
              placeholder="LOT 번호"
              className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <div className="grid grid-cols-2 gap-2">
              <input
                value={quantity}
                onChange={(e) => setQuantity(e.target.value)}
                placeholder="수량"
                className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
              />
              <input
                value={socPct}
                onChange={(e) => setSocPct(e.target.value)}
                placeholder="배터리 SoC %"
                className="px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
              />
            </div>
          </div>

          <div className="flex gap-2">
            <button
              type="submit"
              className="px-4 py-2 rounded bg-[#1976d2] text-white font-semibold"
            >
              입고 등록 (SoC 검증)
            </button>
            {created && created.status !== "CONFIRMED" && (
              <button
                type="button"
                onClick={handleConfirm}
                className="px-4 py-2 rounded bg-emerald-600 text-white font-semibold"
              >
                입고 확정 (Ledger/Outbox)
              </button>
            )}
          </div>
          {message && <p className="text-xs text-sky-600">{message}</p>}
        </form>
      </div>
    </DesktopShell>
  );
}
