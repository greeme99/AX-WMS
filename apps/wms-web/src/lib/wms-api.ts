// AX-WMS Rust API(:4030) 호출용 공통 클라이언트 (Bearer JWT · Idempotency-Key 지원).

const API_BASE =
  process.env.NEXT_PUBLIC_WMS_API_BASE?.replace(/\/$/, "") ?? "http://127.0.0.1:4030";

export interface ApiEnvelope<T> {
  success: boolean;
  data: T;
}

function getAccessToken(): string | null {
  if (typeof window === "undefined") return null;
  return (
    (window as unknown as { AX_ACCESS_TOKEN?: string }).AX_ACCESS_TOKEN ??
    window.sessionStorage.getItem("ax_access_token")
  );
}

export async function wmsFetch<T>(
  path: string,
  init: RequestInit = {},
): Promise<ApiEnvelope<T>> {
  const token = getAccessToken();
  const headers = new Headers(init.headers);
  headers.set("Content-Type", "application/json");
  if (token) {
    headers.set("Authorization", `Bearer ${token}`);
  }

  const res = await fetch(`${API_BASE}${path}`, { ...init, headers });
  if (!res.ok) {
    const text = await res.text().catch(() => res.statusText);
    let reason = text;
    try {
      reason = (JSON.parse(text) as { detail?: string }).detail ?? text;
    } catch {
      /* JSON 이 아니면 본문 그대로 */
    }
    const message = `HTTP ${res.status}: ${reason}`;
    if (typeof window !== "undefined") {
      window.dispatchEvent(new CustomEvent("wms-api-error", { detail: message }));
    }
    throw new Error(message);
  }
  return (await res.json()) as ApiEnvelope<T>;
}

export async function wmsFetchBlob(path: string, init: RequestInit = {}): Promise<Blob> {
  const token = getAccessToken();
  const headers = new Headers(init.headers);
  headers.set("Content-Type", "application/json");
  if (token) {
    headers.set("Authorization", `Bearer ${token}`);
  }
  const res = await fetch(`${API_BASE}${path}`, { ...init, headers });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status}: ${res.statusText}`);
  }
  return await res.blob();
}
