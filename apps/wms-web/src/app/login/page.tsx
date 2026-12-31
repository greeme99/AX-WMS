// AX-WMS Keycloak SSO 전용 로그인 화면 (STD-AUTH-01: Keycloak 로그인 버튼 단일 구성).
"use client";

import { startPkceLogin } from "@/lib/auth-pkce";
import { useState } from "react";

export default function LoginPage() {
  const [loading, setLoading] = useState(false);

  async function handleLogin() {
    setLoading(true);
    await startPkceLogin();
  }

  return (
    <div className="min-h-screen flex items-center justify-center bg-[#111b3d] text-white p-4">
      <div className="w-full max-w-sm rounded-xl bg-[#1b2a57] border border-slate-700 p-6 space-y-5 shadow-xl">
        <div className="space-y-1">
          <div className="text-xs font-bold tracking-wider text-sky-300">ENTERPRISE DIGITAL OS</div>
          <h1 className="text-xl font-bold">AX-WMS 로그인</h1>
          <p className="text-xs text-slate-300">
            Keycloak SSO (Authorization Code + PKCE S256)로 인증한다.
          </p>
        </div>

        <button
          type="button"
          disabled={loading}
          onClick={handleLogin}
          className="w-full py-2.5 px-4 rounded-lg bg-[#1976d2] hover:bg-[#1565c0] disabled:opacity-60 font-bold text-sm"
        >
          {loading ? "Keycloak 인증 페이지로 이동 중..." : "Keycloak SSO 로그인"}
        </button>
      </div>
    </div>
  );
}
