// 12개 글로벌 거점 사간이동(STO) 출발 처리 및 수출 패킹 리스트 CSV/PDF 다운로드 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch, wmsFetchBlob } from "@/lib/wms-api";
import { useEffect, useState, type FormEvent } from "react";

interface TransferRow {
  id: string;
  stoNo: string;
  status: string;
  customsDocNo?: string;
}

export default function StoPage() {
  const [transfers, setTransfers] = useState<TransferRow[]>([]);
  const [invoiceNo, setInvoiceNo] = useState("INV-2026-US-01");
  const [csvPreview, setCsvPreview] = useState("");
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  function loadTransfers() {
    wmsFetch<TransferRow[]>("/api/v1/transfers")
      .then((res) => setTransfers(res.data))
      .catch(() => setStatusMsg("인증 전 또는 API 오프라인 상태"));
  }

  useEffect(() => {
    loadTransfers();
  }, []);

  async function handleDispatch(stoId: string) {
    setStatusMsg(null);
    try {
      await wmsFetch(`/api/v1/transfers/${stoId}/dispatch`, { method: "POST" });
      setStatusMsg("사간이동 출발(IN_TRANSIT) 처리 완료");
      loadTransfers();
    } catch (err) {
      setStatusMsg(err instanceof Error ? err.message : "출발 처리 실패");
    }
  }

  function buildPackingPayload() {
    return {
      invoiceNo,
      shipper: "AX Corp KR (P02)",
      consignee: "AX USA Hub (S01)",
      destinationCountry: "US",
      incoterms: "CIF",
      lines: [
        {
          cartonNo: "CTN-01",
          itemCode: "BAT-CELL-21700",
          itemName: "21700 Cell Pack",
          lotNo: "LOT-2026-12",
          quantity: "100",
          uom: "EA",
          netWeightKg: "18.5",
          grossWeightKg: "20.0",
        },
      ],
    };
  }

  async function handleGeneratePackingList(e: FormEvent) {
    e.preventDefault();
    setStatusMsg(null);
    try {
      const res = await wmsFetch<{ csv: string; totalGrossWeightKg: string }>(
        "/api/v1/labels/packing-list",
        {
          method: "POST",
          body: JSON.stringify(buildPackingPayload()),
        },
      );
      setCsvPreview(res.data.csv);
      setStatusMsg(`패킹 리스트 생성 완료 (총 중량 ${res.data.totalGrossWeightKg} kg)`);
    } catch (err) {
      setStatusMsg(err instanceof Error ? err.message : "패킹 리스트 생성 실패");
    }
  }

  async function handleDownloadPackingPdf() {
    setStatusMsg(null);
    try {
      const blob = await wmsFetchBlob("/api/v1/labels/packing-list/pdf", {
        method: "POST",
        body: JSON.stringify(buildPackingPayload()),
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${invoiceNo}-packing-list.pdf`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setStatusMsg(err instanceof Error ? err.message : "패킹 리스트 PDF 다운로드 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <h1 className="text-xl font-bold">12개 거점 사간이동(STO) · 보세 · 수출 패킹</h1>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-sm">
          <h2 className="font-semibold">사간이동(STO) 현황 (/api/v1/transfers)</h2>
          {transfers.length === 0 ? (
            <p className="text-xs text-[var(--wms-muted)]">
              등록된 사간이동이 없거나 인증 토큰이 필요합니다.
            </p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {transfers.map((t) => (
                <li key={t.id} className="py-2 flex items-center justify-between gap-2">
                  <span className="font-medium">
                    {t.stoNo} {t.customsDocNo ? `(${t.customsDocNo})` : ""}
                  </span>
                  <div className="flex items-center gap-2">
                    <span className="text-xs px-2 py-0.5 rounded bg-slate-200 text-slate-800">
                      {t.status}
                    </span>
                    {t.status === "DRAFT" && (
                      <button
                        type="button"
                        onClick={() => handleDispatch(t.id)}
                        className="text-xs px-2 py-1 rounded bg-[#1976d2] text-white"
                      >
                        출발확정
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>

        <form
          onSubmit={handleGeneratePackingList}
          className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-3 text-sm"
        >
          <h2 className="font-semibold">수출 패킹 리스트 생성 (CSV / PDF)</h2>
          <div className="flex flex-wrap gap-2">
            <input
              value={invoiceNo}
              onChange={(e) => setInvoiceNo(e.target.value)}
              placeholder="인보이스 번호"
              className="flex-1 min-w-48 px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <button
              type="submit"
              className="px-4 py-2 rounded bg-[#1976d2] text-white font-semibold"
            >
              CSV 생성
            </button>
            <button
              type="button"
              onClick={handleDownloadPackingPdf}
              className="px-4 py-2 rounded bg-emerald-600 text-white font-semibold"
            >
              PDF 다운로드
            </button>
          </div>
          {statusMsg && <p className="text-xs text-sky-600">{statusMsg}</p>}
          {csvPreview && (
            <pre className="p-3 rounded bg-slate-900 text-emerald-300 text-xs overflow-x-auto">
              {csvPreview}
            </pre>
          )}
        </form>
      </div>
    </DesktopShell>
  );
}
