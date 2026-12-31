// Keycloak PKCE Authorization Code 콜백 처리 화면 (/auth/callback).
"use client";

import { completePkceCallback } from "@/lib/auth-pkce";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

export default function AuthCallbackPage() {
  const router = useRouter();
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const code = params.get("code");
    const state = params.get("state");
    const authErr = params.get("error");

    if (authErr) {
      setError(`Keycloak 인증 오류: ${authErr}`);
      return;
    }
    if (!code || !state) {
      setError("인가 코드(code) 또는 state 파라미터가 누락됐다.");
      return;
    }

    completePkceCallback(code, state)
      .then(() => router.replace("/"))
      .catch((err) => setError(err instanceof Error ? err.message : "토큰 교환 실패"));
  }, [router]);

  return (
    <div className="min-h-screen flex items-center justify-center bg-[#111b3d] text-white p-4">
      <div className="max-w-sm w-full rounded-lg bg-[#1b2a57] border border-slate-700 p-6 space-y-3 text-sm">
        <h1 className="font-bold text-base">AX-WMS SSO 인증 처리</h1>
        {error ? (
          <>
            <p className="text-red-300 text-xs">{error}</p>
            <Link href="/login" className="inline-block text-xs text-sky-300 underline">
              로그인 화면으로 돌아가기
            </Link>
          </>
        ) : (
          <p className="text-slate-300 text-xs">Keycloak 토큰을 검증하고 세션을 초기화하는 중이다...</p>
        )}
      </div>
    </div>
  );
}
