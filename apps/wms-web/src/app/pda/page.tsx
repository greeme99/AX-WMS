// 산업용 PDA 초경량 5대 스캔 워크플로우 (입고·적치·피킹·이동·실사).
"use client";

import Link from "next/link";
import { useState, type FormEvent } from "react";

const PDA_TASKS = [
  { id: "inbound", label: "1. 입고 스캔" },
  { id: "putaway", label: "2. 적치 이동" },
  { id: "picking", label: "3. Wave 피킹" },
  { id: "move", label: "4. 로케이션 이동" },
  { id: "count", label: "5. 재고 실사" },
];

export default function PdaHomePage() {
  const [mode, setMode] = useState("inbound");
  const [barcode, setBarcode] = useState("");
  const [lastScan, setLastScan] = useState<string | null>(null);

  function handleScan(e: FormEvent) {
    e.preventDefault();
    const trimmed = barcode.trim();
    if (!trimmed) return;
    setLastScan(`[${mode.toUpperCase()}] ${trimmed}`);
    setBarcode("");
  }

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-2 gap-2">
        {PDA_TASKS.map((t) => (
          <button
            key={t.id}
            type="button"
            onClick={() => setMode(t.id)}
            className={`py-3 px-2 rounded text-sm font-bold border ${
              mode === t.id
                ? "bg-[#1976d2] border-sky-400 text-white"
                : "bg-slate-900 border-slate-700 text-slate-200"
            }`}
          >
            {t.label}
          </button>
        ))}
      </div>

      <form onSubmit={handleScan} className="space-y-2">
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
          최근 스캔: {lastScan}
        </div>
      )}

      <div className="pt-2 text-right">
        <Link href="/" className="text-xs text-sky-400 underline">
          데스크톱 관리 화면으로 돌아가기
        </Link>
      </div>
    </div>
  );
}
