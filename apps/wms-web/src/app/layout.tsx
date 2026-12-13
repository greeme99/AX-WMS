// AX-WMS 루트 레이아웃 (메타데이터 및 전역 스타일).
import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "AX-WMS — 글로벌 제조·유통 통합 창고관리",
  description: "12개 글로벌 거점 통합 재고·LOT/S/N·Wave·PDA 경량 WMS",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="ko">
      <body className="antialiased">{children}</body>
    </html>
  );
}
