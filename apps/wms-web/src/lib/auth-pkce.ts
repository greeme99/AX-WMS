// Keycloak Authorization Code + PKCE(S256) 인증·토큰 파싱·로그아웃 모듈 (STD-AUTH-01, STD-UI-06).

const KEYCLOAK_BASE =
  process.env.NEXT_PUBLIC_KEYCLOAK_URL?.replace(/\/$/, "") ?? "http://localhost:8081";
const REALM = process.env.NEXT_PUBLIC_KEYCLOAK_REALM ?? "ax-enterprise";
const CLIENT_ID = process.env.NEXT_PUBLIC_KEYCLOAK_CLIENT_ID ?? "ax-wms-web";
const SCOPE = "openid email profile ax-claims";

const VERIFIER_KEY = "ax_wms_pkce_verifier";
const STATE_KEY = "ax_wms_pkce_state";
const ACCESS_TOKEN_KEY = "ax_access_token";
const ID_TOKEN_KEY = "ax_id_token";

export interface WmsSessionUser {
  sub: string;
  name: string;
  role: string;
  roles: string[];
  companyCode: string;
  plantCode: string;
}

function base64UrlEncode(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function randomBase64Url(byteLen: number): string {
  const buf = new Uint8Array(byteLen);
  crypto.getRandomValues(buf);
  return base64UrlEncode(buf);
}

async function sha256Base64Url(plain: string): Promise<string> {
  const data = new TextEncoder().encode(plain);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return base64UrlEncode(new Uint8Array(digest));
}

function decodeJwtPayload(token: string): Record<string, unknown> | null {
  try {
    const part = token.split(".")[1];
    if (!part) return null;
    const padded = part.replace(/-/g, "+").replace(/_/g, "/");
    const json = atob(padded.padEnd(padded.length + ((4 - (padded.length % 4)) % 4), "="));
    return JSON.parse(json) as Record<string, unknown>;
  } catch {
    return null;
  }
}

export async function startPkceLogin(): Promise<void> {
  const verifier = randomBase64Url(32);
  const state = randomBase64Url(16);
  const challenge = await sha256Base64Url(verifier);
  const redirectUri = `${window.location.origin}/auth/callback`;

  window.sessionStorage.setItem(VERIFIER_KEY, verifier);
  window.sessionStorage.setItem(STATE_KEY, state);

  const params = new URLSearchParams({
    client_id: CLIENT_ID,
    response_type: "code",
    scope: SCOPE,
    redirect_uri: redirectUri,
    code_challenge: challenge,
    code_challenge_method: "S256",
    state,
  });

  window.location.href = `${KEYCLOAK_BASE}/realms/${REALM}/protocol/openid-connect/auth?${params.toString()}`;
}

export async function completePkceCallback(code: string, state: string): Promise<WmsSessionUser> {
  const expectedState = window.sessionStorage.getItem(STATE_KEY);
  const verifier = window.sessionStorage.getItem(VERIFIER_KEY);
  if (!verifier || !expectedState || expectedState !== state) {
    throw new Error("PKCE state or verifier mismatch");
  }

  const redirectUri = `${window.location.origin}/auth/callback`;
  const body = new URLSearchParams({
    grant_type: "authorization_code",
    client_id: CLIENT_ID,
    code,
    redirect_uri: redirectUri,
    code_verifier: verifier,
  });

  const res = await fetch(
    `${KEYCLOAK_BASE}/realms/${REALM}/protocol/openid-connect/token`,
    {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body,
    },
  );
  if (!res.ok) {
    throw new Error(`Token exchange failed (HTTP ${res.status})`);
  }

  const tokens = (await res.json()) as { access_token: string; id_token?: string };
  window.sessionStorage.setItem(ACCESS_TOKEN_KEY, tokens.access_token);
  if (tokens.id_token) {
    window.sessionStorage.setItem(ID_TOKEN_KEY, tokens.id_token);
  }
  window.sessionStorage.removeItem(VERIFIER_KEY);
  window.sessionStorage.removeItem(STATE_KEY);

  (window as unknown as { AX_ACCESS_TOKEN?: string }).AX_ACCESS_TOKEN = tokens.access_token;

  const user = getCurrentSessionUser();
  if (!user) {
    throw new Error("Failed to parse user claims from access token");
  }
  return user;
}

export function getCurrentSessionUser(): WmsSessionUser | null {
  if (typeof window === "undefined") return null;
  const token = window.sessionStorage.getItem(ACCESS_TOKEN_KEY);
  if (!token) return null;

  const claims = decodeJwtPayload(token);
  if (!claims) return null;

  const exp = typeof claims.exp === "number" ? claims.exp : 0;
  if (exp > 0 && exp * 1000 < Date.now()) {
    clearLocalSession();
    return null;
  }

  const roles = Array.isArray(claims.roles)
    ? claims.roles.filter((r): r is string => typeof r === "string")
    : [];
  const primaryRole =
    roles.find((r) => r.startsWith("wms:")) ?? roles[0] ?? "wms:viewer";

  (window as unknown as { AX_ACCESS_TOKEN?: string }).AX_ACCESS_TOKEN = token;

  return {
    sub: String(claims.sub ?? "unknown"),
    name: String(claims.name ?? claims.preferred_username ?? claims.email ?? "WMS 사용자"),
    role: primaryRole,
    roles,
    companyCode: String(claims.company_code ?? claims.companyCode ?? "AX"),
    plantCode: String(claims.plant_code ?? "P01"),
  };
}

export function clearLocalSession(): void {
  if (typeof window === "undefined") return;
  window.sessionStorage.removeItem(ACCESS_TOKEN_KEY);
  window.sessionStorage.removeItem(ID_TOKEN_KEY);
  delete (window as unknown as { AX_ACCESS_TOKEN?: string }).AX_ACCESS_TOKEN;
}

export function logoutWithKeycloak(): void {
  if (typeof window === "undefined") return;
  const idToken = window.sessionStorage.getItem(ID_TOKEN_KEY);
  clearLocalSession();

  const params = new URLSearchParams({
    post_logout_redirect_uri: `${window.location.origin}/login`,
    client_id: CLIENT_ID,
  });
  if (idToken) {
    params.set("id_token_hint", idToken);
  }
  window.location.href = `${KEYCLOAK_BASE}/realms/${REALM}/protocol/openid-connect/logout?${params.toString()}`;
}
