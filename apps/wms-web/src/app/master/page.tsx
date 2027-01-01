// 창고·로케이션 SSOT 관리, 이원화 SKU 프로파일 및 Box/PLT 입수량 환산 화면.
"use client";

import { DesktopShell } from "@/components/desktop-shell";
import { MasterPick } from "@/components/master-pick";
import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState, type FormEvent } from "react";

interface ItemProfileRow {
  itemId: string;
  trackingMode: string;
  allocationRule: string;
  packQtyBox?: string;
}

export default function MasterPage() {
  const [profiles, setProfiles] = useState<ItemProfileRow[]>([]);
  const [whCode, setWhCode] = useState("WH-P01-NEW");
  const [whName, setWhName] = useState("신규 거점 창고");
  const [plantCode, setPlantCode] = useState("P01");

  const [locWhId, setLocWhId] = useState("");
  const [locCode, setLocCode] = useState("R01-01-01");
  const [zoneCode, setZoneCode] = useState("HAZ-BAT");
  const [maxSocPct, setMaxSocPct] = useState("50.00");

  const [itemId, setItemId] = useState("");
  const [trackingMode, setTrackingMode] = useState("SERIAL_LOT");
  const [allocationRule, setAllocationRule] = useState("FEFO");
  const [packQtyBox, setPackQtyBox] = useState("24");
  const [convertQty, setConvertQty] = useState("3");
  const [msg, setMsg] = useState<string | null>(null);
  const [itemNames, setItemNames] = useState<Record<string, string>>({});

  useEffect(() => {
    wmsFetch<{ itemId: string; itemCode: string; itemName: string }[]>("/api/v1/items")
      .then((res) => setItemNames(Object.fromEntries(res.data.map((i) => [i.itemId, `${i.itemCode} ${i.itemName}`]))))
      .catch(() => {});
  }, []);

  function loadProfiles() {
    wmsFetch<ItemProfileRow[]>("/api/v1/item-profiles")
      .then((res) => setProfiles(res.data))
      .catch(() => {});
  }

  useEffect(() => {
    loadProfiles();
  }, []);

  async function handleCreateWarehouse(e: FormEvent) {
    e.preventDefault();
    setMsg(null);
    try {
      const res = await wmsFetch<{ id: string; code: string }>("/api/v1/warehouses", {
        method: "POST",
        body: JSON.stringify({ code: whCode, name: whName, plantCode }),
      });
      setLocWhId(res.data.id);
      setMsg(`창고 생성 완료: ${res.data.code} (${res.data.id})`);
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "창고 생성 실패 (wms:admin 필요)");
    }
  }

  async function handleCreateLocation(e: FormEvent) {
    e.preventDefault();
    setMsg(null);
    try {
      const res = await wmsFetch<{ id: string; code: string }>("/api/v1/locations", {
        method: "POST",
        body: JSON.stringify({
          warehouseId: locWhId,
          code: locCode,
          type: "STORAGE",
          zoneCode,
          rackCode: locCode.split("-")[0] ?? "R01",
          maxSocPct: maxSocPct.trim() ? maxSocPct.trim() : null,
        }),
      });
      setMsg(`로케이션 생성 완료: ${res.data.code} (${res.data.id})`);
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "로케이션 생성 실패 (wms:admin 필요)");
    }
  }

  async function handleUpsertProfile(e: FormEvent) {
    e.preventDefault();
    setMsg(null);
    if (!itemId.trim()) {
      setMsg("품목을 선택하세요.");
      return;
    }
    try {
      await wmsFetch(`/api/v1/item-profiles/${itemId.trim()}`, {
        method: "PUT",
        body: JSON.stringify({
          trackingMode,
          allocationRule,
          packQtyBox: packQtyBox.trim() ? packQtyBox.trim() : null,
          hazmatFlag: trackingMode === "SERIAL_LOT",
        }),
      });
      setMsg("이원화 SKU 프로파일 저장 완료");
      loadProfiles();
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "SKU 프로파일 저장 실패");
    }
  }

  async function handleConvertBox() {
    setMsg(null);
    if (!itemId.trim()) return;
    try {
      const res = await wmsFetch<{ baseQty: string }>(
        `/api/v1/item-profiles/${itemId.trim()}/convert`,
        {
          method: "POST",
          body: JSON.stringify({ unit: "BOX", quantity: convertQty }),
        },
      );
      setMsg(`${convertQty} BOX = ${res.data.baseQty} EA 환산 완료`);
    } catch (err) {
      setMsg(err instanceof Error ? err.message : "환산 실패");
    }
  }

  return (
    <DesktopShell>
      <div className="max-w-5xl space-y-6">
        <h1 className="text-xl font-bold">창고·로케이션 SSOT · 이원화 SKU 프로파일</h1>
        {msg && <p className="text-xs text-sky-600">{msg}</p>}

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <form
            onSubmit={handleCreateWarehouse}
            className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2.5 text-sm"
          >
            <h2 className="font-semibold">창고 SSOT 등록 (wms:admin)</h2>
            <input
              value={whCode}
              onChange={(e) => setWhCode(e.target.value)}
              placeholder="창고 코드"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <input
              value={whName}
              onChange={(e) => setWhName(e.target.value)}
              placeholder="창고 명칭"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <input
              value={plantCode}
              onChange={(e) => setPlantCode(e.target.value)}
              placeholder="사업장 코드 (P01~P07, S01~S05)"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <button
              type="submit"
              className="px-3 py-1.5 rounded bg-[#1976d2] text-white text-xs font-semibold"
            >
              창고 생성
            </button>
          </form>

          <form
            onSubmit={handleCreateLocation}
            className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2.5 text-sm"
          >
            <h2 className="font-semibold">로케이션 SSOT 등록 (위험물 SoC 제한)</h2>
            <MasterPick key={msg} kind="warehouse" value={locWhId} onChange={setLocWhId} />
            <div className="grid grid-cols-2 gap-2 text-xs">
              <input
                value={locCode}
                onChange={(e) => setLocCode(e.target.value)}
                placeholder="로케이션 코드"
                className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
              />
              <input
                value={zoneCode}
                onChange={(e) => setZoneCode(e.target.value)}
                placeholder="존 코드"
                className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
              />
            </div>
            <input
              value={maxSocPct}
              onChange={(e) => setMaxSocPct(e.target.value)}
              placeholder="최대 SoC % (선택)"
              className="w-full px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent text-xs"
            />
            <button
              type="submit"
              className="px-3 py-1.5 rounded bg-[#1976d2] text-white text-xs font-semibold"
            >
              로케이션 생성
            </button>
          </form>
        </div>

        <form
          onSubmit={handleUpsertProfile}
          className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] space-y-2.5 text-sm"
        >
          <h2 className="font-semibold">이원화 SKU 프로파일 및 Box→EA 환산</h2>
          <div className="grid grid-cols-1 md:grid-cols-4 gap-2 text-xs">
            <MasterPick kind="item" value={itemId} onChange={setItemId} />
            <select
              value={trackingMode}
              onChange={(e) => setTrackingMode(e.target.value)}
              className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
            >
              <option value="SERIAL_LOT">SERIAL_LOT (의료·배터리)</option>
              <option value="LOT_REEL">LOT_REEL (전장부품)</option>
              <option value="BOX_PLT">BOX_PLT (소비재·필터)</option>
            </select>
            <select
              value={allocationRule}
              onChange={(e) => setAllocationRule(e.target.value)}
              className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
            >
              <option value="FEFO">FEFO (유효기간 우선)</option>
              <option value="FIFO">FIFO (선입선출)</option>
            </select>
            <input
              value={packQtyBox}
              onChange={(e) => setPackQtyBox(e.target.value)}
              placeholder="박스 입수량 (EA)"
              className="px-3 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
            />
          </div>
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <button
              type="submit"
              className="px-3 py-1.5 rounded bg-emerald-600 text-white font-semibold"
            >
              프로파일 저장
            </button>
            <input
              value={convertQty}
              onChange={(e) => setConvertQty(e.target.value)}
              placeholder="BOX 수량"
              className="w-24 px-2 py-1.5 rounded border border-[var(--wms-border)] bg-transparent"
            />
            <button
              type="button"
              onClick={handleConvertBox}
              className="px-3 py-1.5 rounded border border-[var(--wms-border)] font-semibold"
            >
              BOX→EA 환산 테스트
            </button>
          </div>
        </form>

        <section className="p-4 rounded-lg border border-[var(--wms-border)] bg-[var(--wms-card)] text-xs space-y-2">
          <h2 className="font-semibold text-sm">등록된 SKU 물류 프로파일 ({profiles.length})</h2>
          {profiles.length === 0 ? (
            <p className="text-[var(--wms-muted)]">등록된 프로파일이 없거나 로그인 필요.</p>
          ) : (
            <ul className="divide-y divide-[var(--wms-border)]">
              {profiles.map((p) => (
                <li key={p.itemId} className="py-1.5 flex justify-between">
                  <span className="font-mono">{itemNames[p.itemId] ?? p.itemId}</span>
                  <span>
                    {p.trackingMode} · {p.allocationRule} {p.packQtyBox ? `· BOX=${p.packQtyBox}` : ""}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </DesktopShell>
  );
}
