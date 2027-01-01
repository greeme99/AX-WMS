// AX-WMS 데스크톱 공통 셸 (STD-UI-00~09 준수, 실존 6탭 라우트, ax-common.js 연동, 12거점 전환 필터).
"use client";

import { GuideMenu } from "@/components/GuideMenu";
import {
  getCurrentSessionUser,
  logoutWithKeycloak,
  type WmsSessionUser,
} from "@/lib/auth-pkce";
import Link from "next/link";
import { usePathname } from "next/navigation";
import Script from "next/script";
import { useEffect, useState, type ReactNode } from "react";

declare global {
  interface Window {
    AX_USER?: {
      name: string;
      role: string;
      companyCode: string;
      plantCode: string;
    };
    AX_LOGOUT?: () => void;
    AX_NOTIFICATIONS?: Array<{ id: string; title: string; level: string }>;
  }
}

const SITES = [
  { code: "ALL", label: "전체 12거점 (공장 7 · 판매법인 5)" },
  { code: "P01", label: "P01 국내 본사공장 (KR)" },
  { code: "P02", label: "P02 배터리/ESS 공장 (KR)" },
  { code: "P03", label: "P03 의료/전장 공장 (KR)" },
  { code: "P04", label: "P04 중국 공장 (CN)" },
  { code: "P05", label: "P05 베트남 공장 (VN)" },
  { code: "P06", label: "P06 미국 공장 (US)" },
  { code: "P07", label: "P07 멕시코 공장 (MX)" },
  { code: "S01", label: "S01~S05 해외 판매거점 5개국" },
];

const TABS = [
  { key: "home", label: "WMS 홈", href: "/", isHome: true },
  { key: "inbound", label: "입고·적치", href: "/inbound" },
  { key: "outbound", label: "출고·Wave·라벨", href: "/outbound" },
  { key: "inventory", label: "재고·랙 시각화", href: "/inventory" },
  { key: "sto", label: "거점·STO·보세", href: "/sto" },
  { key: "pda", label: "PDA 모드", href: "/pda" },
];

export function DesktopShell({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const [site, setSite] = useState("P01");
  const [sessionUser, setSessionUser] = useState<WmsSessionUser | null>(null);

  const [apiError, setApiError] = useState("");
  useEffect(() => {
    const onError = (ev: Event) => setApiError((ev as CustomEvent<string>).detail);
    window.addEventListener("wms-api-error", onError);
    return () => window.removeEventListener("wms-api-error", onError);
  }, []);
  useEffect(() => setApiError(""), [pathname]);

  useEffect(() => {
    const user = getCurrentSessionUser();
    setSessionUser(user);
    if (user?.plantCode) {
      setSite(user.plantCode);
    }

    window.AX_USER = user
      ? {
          name: user.name,
          role: user.role,
          companyCode: user.companyCode,
          plantCode: user.plantCode,
        }
      : {
          name: "미인증 (로그인 필요)",
          role: "guest",
          companyCode: "AX",
          plantCode: site,
        };
    window.AX_NOTIFICATIONS = [
      { id: "n1", title: "P02 배터리 구역 SoC 임계치 모니터링 정상", level: "info" },
    ];
    window.AX_LOGOUT = () => {
      logoutWithKeycloak();
    };
    // pathname: 로그인 후 새로고침 없이 이동해도 인증 상태를 다시 읽는다.
  }, [site, pathname]);

  return (
    <div className="min-h-screen flex flex-col">
      <Script src="http://localhost:3010/ax-common.js" strategy="afterInteractive" />

      <header className="h-[60px] bg-[#111b3d] text-white px-4 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <span className="font-bold tracking-tight text-base">AX-WMS</span>
          <span className="text-xs px-2 py-0.5 rounded bg-[#1976d2]">GLOBAL 12-SITE</span>
          <select
            aria-label="거점 선택"
            value={site}
            onChange={(e) => setSite(e.target.value)}
            className="ml-2 text-xs bg-[#1b2a57] border border-slate-600 rounded px-2 py-1 text-white"
          >
            {SITES.map((s) => (
              <option key={s.code} value={s.code}>
                {s.label}
              </option>
            ))}
          </select>
        </div>
        <div className="flex items-center gap-2">
          <GuideMenu />
        <div data-ax-tools="true" className="flex items-center gap-2">
          {!sessionUser && (
            <Link
              href="/login"
              className="text-xs px-2.5 py-1 rounded bg-[#1976d2] hover:bg-[#1565c0] font-semibold"
            >
              SSO 로그인
            </Link>
          )}
        </div>
        </div>
      </header>

      <nav
        aria-label="주 메뉴"
        className="h-[52px] bg-[#1b2a57] text-slate-200 px-4 flex items-center gap-2"
      >
        {TABS.map((t) => {
          const isActive = t.href === "/" ? pathname === "/" : pathname.startsWith(t.href);
          return (
            <Link
              key={t.key}
              href={t.href}
              data-ax-current-menu={isActive ? t.label : undefined}
              aria-current={isActive ? "page" : undefined}
              className={`px-3 py-1.5 rounded text-[0.9rem] font-bold flex items-center gap-1.5 ${
                isActive ? "bg-[#1976d2] text-white" : "hover:bg-white/10"
              }`}
            >
              {t.isHome && (
                <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                  <path d="M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z" />
                </svg>
              )}
              <span>{t.label}</span>
            </Link>
          );
        })}
      </nav>

      <div className="flex flex-1">
        <aside className="w-56 bg-[#1b2a57] text-slate-200 p-4 border-t border-slate-700/60">
          <div className="text-xs uppercase tracking-wider text-slate-400 mb-3">
            WMS 업무 메뉴 ({site})
          </div>
          <ul className="space-y-1.5 text-sm">
            <li>
              <Link href="/" className="block px-2 py-1.5 rounded hover:bg-white/10">
                통합 재고 현황판
              </Link>
            </li>
            <li>
              <Link href="/inbound" className="block px-2 py-1.5 rounded hover:bg-white/10">
                입고·적치 · SoC 검증
              </Link>
            </li>
            <li>
              <Link href="/outbound" className="block px-2 py-1.5 rounded hover:bg-white/10">
                Wave · 삼성/LG 라벨
              </Link>
            </li>
            <li>
              <Link href="/inventory" className="block px-2 py-1.5 rounded hover:bg-white/10">
                창고 랙(Rack) 시각화
              </Link>
            </li>
            <li>
              <Link href="/sto" className="block px-2 py-1.5 rounded hover:bg-white/10">
                12거점 사간이동(STO)
              </Link>
            </li>
            <li>
              <Link href="/control" className="block px-2 py-1.5 rounded hover:bg-white/10">
                실사·조정·감사·DLQ
              </Link>
            </li>
            <li>
              <Link href="/master" className="block px-2 py-1.5 rounded hover:bg-white/10">
                창고·SKU 기준정보
              </Link>
            </li>
            <li>
              <Link href="/pda" className="block px-2 py-1.5 rounded text-sky-300 hover:bg-white/10">
                산업용 PDA 스캔 모드 →
              </Link>
            </li>
          </ul>
        </aside>

        <main className="flex-1 p-6">
          {apiError ? (
            <div role="alert" className="mb-3 flex items-center justify-between gap-3 rounded border border-red-300 bg-red-50 px-3 py-2 text-xs font-semibold text-red-700">
              <span>요청을 처리하지 못했습니다 — {apiError}</span>
              <button type="button" onClick={() => setApiError("")} className="underline">닫기</button>
            </div>
          ) : null}
          {children}
        </main>
      </div>
    </div>
  );
}
