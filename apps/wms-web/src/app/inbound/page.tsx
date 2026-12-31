// 입고·적치 관리 화면 (입고 목록·신규 등록·Idempotency-Key·SoC 검증 및 확정 연동).
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState, type FormEvent } from "react";

interface ReceiptResponse {
  id: string;
  receiptNo: string;
  referenceType: string;
  referenceNo: string;
  status: string;
}

export default function InboundPage() {
  const [receipts, setReceipts] = useState<ReceiptResponse[]>([]);
  const [receiptNo, setReceiptNo] = useState("GR-2026-101");
  const [warehouseId, setWarehouseId] = useState("");
  const [locationId, setLocationId] = useState("");
  const [itemId, setItemId] = useState("");
  const [lotNo, setLotNo] = useState("LOT-2026-A");
  const [quantity, setQuantity] = useState("10");
  const [socPct, setSocPct] = useState("30");
  const [message, setMessage] = useState<string | null>(null);

  function loadReceipts() {
    wmsFetch<ReceiptResponse[]>("/api/v1/goods-receipts")
      .then((res) => setReceipts(res.data))
      .catch(() => {});
  }

  useEffect(() => {
    loadReceipts();
  }, []);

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
      setMessage(`입고 등록 완료: ${res.data.receiptNo} (${res.data.status})`);
      loadReceipts();
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "입고 등록 실패");
    }
  }

  async function handleConfirm(id: string) {
    setMessage(null);
    try {
      const res = await wmsFetch<ReceiptResponse>(
        `/api/v1/goods-receipts/${id}/confirm`,
        { method: "POST" },
      );
      setMessage(`입고 확정 완료: ${res.data.receiptNo} (${res.data.status})`);
      loadReceipts();
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "입고 확정 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <h1 className="text-xl font-bold">입고 · 검수 · 적치(Putaway)</h1>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-sm">
          <h2 className="font-semibold">입고 전표 목록 (/api/v1/goods-receipts)</h2>
          {receipts.length === 0 ? (
            <p className="text-xs text-[var(--wms-muted)]">
              등록된 입고 전표가 없거나 SSO 로그인이 필요하다.
            </p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {receipts.map((r) => (
                <li key={r.id} className="py-2 flex items-center justify-between gap-2">
                  <span className="font-medium">
                    {r.receiptNo} ({r.referenceType}: {r.referenceNo})
                  </span>
                  <div className="flex items-center gap-2">
                    <span className="text-xs px-2 py-0.5 rounded bg-slate-200 text-slate-800">
                      {r.status}
                    </span>
                    {r.status !== "CONFIRMED" && (
                      <button
                        type="button"
                        onClick={() => handleConfirm(r.id)}
                        className="text-xs px-2 py-1 rounded bg-emerald-600 text-white"
                      >
                        확정
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>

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

          <button
            type="submit"
            className="px-4 py-2 rounded bg-[#1976d2] text-white font-semibold"
          >
            입고 등록 (SoC 검증)
          </button>
          {message && <p className="text-xs text-sky-600">{message}</p>}
        </form>
      </div>
    </DesktopShell>
  );
}
