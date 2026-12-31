// 재고실사 승인 · 직접 재고조정 · 감사로그 · Outbox DLQ 재처리 운영 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState, type FormEvent } from "react";

interface CycleCountRow {
  id: string;
  countNo: string;
  status: string;
}

interface AuditLogRow {
  id: string;
  actorId: string;
  action: string;
  resource: string;
  createdAt: string;
}

interface DlqRow {
  id: string;
  type: string;
  attempts: number;
  createdAt: string;
}

export default function ControlPage() {
  const [counts, setCounts] = useState<CycleCountRow[]>([]);
  const [audits, setAudits] = useState<AuditLogRow[]>([]);
  const [dlq, setDlq] = useState<DlqRow[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [locationId, setLocationId] = useState("");
  const [itemId, setItemId] = useState("");
  const [delta, setDelta] = useState("1");
  const [reason, setReason] = useState("현장 실사 차이 보정");
  const [msg, setMsg] = useState<string | null>(null);

  function loadAll() {
    wmsFetch<CycleCountRow[]>("/api/v1/cycle-counts")
      .then((res) => setCounts(res.data))
      .catch(() => {});
    wmsFetch<AuditLogRow[]>("/api/v1/audit-logs")
      .then((res) => setAudits(res.data))
      .catch(() => {});
    wmsFetch<DlqRow[]>("/api/v1/outbox/dlq")
      .then((res) => setDlq(res.data))
      .catch(() => {});
  }

  useEffect(() => {
    loadAll();
  }, []);

  async function handleApproveCount(id: string) {
    setMsg(null);
    try {
      await wmsFetch(`/api/v1/cycle-counts/${id}/approve`, { method: "POST" });
      setMsg("실사 승인 및 재고조정 확정 완료");
      loadAll();
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "실사 승인 실패 (wms:approver 필요)");
    }
  }

  async function handleDirectAdjustment(e: FormEvent) {
    e.preventDefault();
    setMsg(null);
    try {
      const res = await wmsFetch<{ qtyAfter: string }>("/api/v1/adjustments", {
        method: "POST",
        body: JSON.stringify({
          warehouseId,
          locationId,
          itemId,
          lotNo: "",
          uom: "EA",
          delta,
          reason,
        }),
      });
      setMsg(`직접 재고조정 완료 (조정 후 잔량: ${res.data.qtyAfter})`);
      loadAll();
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "직접 조정 실패");
    }
  }

  async function handleRetryDlq(id: string) {
    setMsg(null);
    try {
      await wmsFetch(`/api/v1/outbox/${id}/retry`, { method: "POST" });
      setMsg("Outbox DLQ 재처리 큐 등록 완료");
      loadAll();
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "DLQ 재처리 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <h1 className="text-xl font-bold">재고 실사 · 직접 조정 · 감사 로그 · Outbox DLQ</h1>
        {msg && <p className="text-xs text-sky-600">{msg}</p>}

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-sm">
            <h2 className="font-semibold">재고 실사 목록 (/api/v1/cycle-counts)</h2>
            {counts.length === 0 ? (
              <p className="text-xs text-[var(--wms-muted)]">실사 이력이 없거나 로그인 필요.</p>
            ) : (
              <ul className="divide-y divide-[var(--wms-border)]">
                {counts.map((c) => (
                  <li key={c.id} className="py-1.5 flex items-center justify-between">
                    <span>{c.countNo}</span>
                    <div className="flex items-center gap-2">
                      <span className="text-xs px-2 py-0.5 rounded bg-slate-200 text-slate-800">
                        {c.status}
                      </span>
                      {c.status !== "POSTED" && (
                        <button
                          type="button"
                          onClick={() => handleApproveCount(c.id)}
                          className="text-xs px-2 py-1 rounded bg-emerald-600 text-white"
                        >
                          승인
                        </button>
                      )}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <form
            onSubmit={handleDirectAdjustment}
            className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-sm"
          >
            <h2 className="font-semibold">직접 재고조정 (wms:approver)</h2>
            <input
              value={warehouseId}
              onChange={(e) => setWarehouseId(e.target.value)}
              placeholder="창고 UUID"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <input
              value={locationId}
              onChange={(e) => setLocationId(e.target.value)}
              placeholder="로케이션 UUID"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <input
              value={itemId}
              onChange={(e) => setItemId(e.target.value)}
              placeholder="품목 UUID"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <div className="grid grid-cols-2 gap-2">
              <input
                value={delta}
                onChange={(e) => setDelta(e.target.value)}
                placeholder="증감 수량 (+/-)"
                className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
              />
              <input
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder="조정 사유"
                className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
              />
            </div>
            <button
              type="submit"
              className="px-3 py-1.5 rounded bg-[#1976d2] text-white text-xs font-semibold"
            >
              조정 확정
            </button>
          </form>
        </div>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-xs">
          <h2 className="font-semibold text-sm">Outbox DLQ (/api/v1/outbox/dlq, wms:admin)</h2>
          {dlq.length === 0 ? (
            <p className="text-[var(--wms-muted)]">재시도 초과 DLQ 항목 없음 (정상).</p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {dlq.map((d) => (
                <li key={d.id} className="py-1.5 flex items-center justify-between">
                  <span>
                    {d.type} (attempts: {d.attempts})
                  </span>
                  <button
                    type="button"
                    onClick={() => handleRetryDlq(d.id)}
                    className="px-2 py-1 rounded bg-[#1976d2] text-white"
                  >
                    재시도
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2 text-xs">
          <h2 className="font-semibold text-sm">최근 감사 로그 (/api/v1/audit-logs)</h2>
          {audits.length === 0 ? (
            <p className="text-[var(--wms-muted)]">감사 로그가 없거나 로그인 필요.</p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {audits.slice(0, 20).map((a) => (
                <li key={a.id} className="py-1 flex justify-between">
                  <span>
                    [{a.action}] {a.resource} · {a.actorId}
                  </span>
                  <span className="text-[var(--wms-muted)]">{a.createdAt.slice(0, 19)}</span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </DesktopShell>
  );
}
