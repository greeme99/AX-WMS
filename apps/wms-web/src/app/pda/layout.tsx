// 산업용 PDA 전용 초경량 레이아웃 (데스크톱 셸·차트 미로드로 스캔 지연 차단).
import type { ReactNode } from "react";

export default function PdaLayout({ children }: { children: ReactNode }) {
  return (
    <div className="min-h-screen bg-slate-950 text-white max-w-md mx-auto flex flex-col">
      <div className="px-3 py-2 bg-[#111b3d] flex items-center justify-between text-xs font-bold">
        <span>AX-WMS PDA</span>
        <span className="text-emerald-400">SCAN READY</span>
      </div>
      <main className="flex-1 p-3">{children}</main>
    </div>
  );
}
