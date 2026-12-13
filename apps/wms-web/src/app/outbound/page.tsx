// 출고 · 옴니채널 Wave Picking · 삼성/LG ZPL 납품 라벨 미리보기 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useState, type FormEvent } from "react";

export default function OutboundWaveLabelPage() {
  const [template, setTemplate] = useState("SAMSUNG_STD");
  const [itemCode, setItemCode] = useState("BAT-CELL-21700");
  const [lotNo, setLotNo] = useState("LOT-2026-12");
  const [zplOutput, setZplOutput] = useState<string>("");
  const [error, setError] = useState<string | null>(null);

  async function handleGenerateZpl(e: FormEvent) {
    e.preventDefault();
    setError(null);
    try {
      const res = await wmsFetch<{ zpl: string }>("/api/v1/labels/zpl", {
        method: "POST",
        body: JSON.stringify({
          template,
          itemCode,
          itemName: "21700 Cylindrical Cell",
          lotNo,
          quantity: "100",
          uom: "EA",
          warehouseCode: "WH-P02-BAT",
        }),
      });
      setZplOutput(res.data.zpl);
    } catch (err) {
      setError(err instanceof Error ? err.message : "ZPL 생성 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-4xl space-y-6">
        <h1 className="text-xl font-bold">출고 · 옴니채널 Wave · 대기업 표준 라벨(ZPL)</h1>

        <form
          onSubmit={handleGenerateZpl}
          className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-3"
        >
          <h2 className="font-semibold text-sm">삼성·LG 납품 라벨 즉시 생성 (/api/v1/labels/zpl)</h2>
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
          <button
            type="submit"
            className="px-4 py-2 rounded bg-[#1976d2] text-white text-sm font-semibold"
          >
            ZPL 라벨 생성
          </button>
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
