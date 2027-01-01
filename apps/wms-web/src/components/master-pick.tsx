"use client";
// 창고·로케이션·품목을 UUID 직접 입력 대신 목록에서 고른다.

import { wmsFetch } from "@/lib/wms-api";
import { useEffect, useState } from "react";

type Option = { value: string; label: string };
type Kind = "warehouse" | "location" | "item";

const NAMES: Record<Kind, string> = { warehouse: "창고", location: "로케이션", item: "품목" };

async function loadOptions(kind: Kind, warehouseId: string): Promise<Option[]> {
  if (kind === "warehouse") {
    const res = await wmsFetch<{ id: string; code: string; name: string }[]>("/api/v1/warehouses");
    return res.data.map((w) => ({ value: w.id, label: `${w.code} ${w.name}` }));
  }
  if (kind === "location") {
    if (!warehouseId) return [];
    const res = await wmsFetch<{ id: string; code: string; zoneCode: string }[]>(
      `/api/v1/locations?warehouseId=${warehouseId}`,
    );
    return res.data.map((l) => ({ value: l.id, label: `${l.code} (${l.zoneCode})` }));
  }
  const res = await wmsFetch<{ itemId: string; itemCode: string; itemName: string }[]>("/api/v1/items");
  return res.data.map((i) => ({ value: i.itemId, label: `${i.itemCode} ${i.itemName}` }));
}

export function MasterPick({
  kind, value, onChange, warehouseId = "", label, className,
}: {
  kind: Kind;
  value: string;
  onChange: (value: string) => void;
  warehouseId?: string;
  label?: string;
  className?: string;
}) {
  const [options, setOptions] = useState<Option[]>([]);
  const name = label ?? NAMES[kind];

  useEffect(() => {
    let alive = true;
    loadOptions(kind, warehouseId)
      .then((next) => { if (alive) setOptions(next); })
      .catch(() => { if (alive) setOptions([]); });
    return () => { alive = false; };
  }, [kind, warehouseId]);

  return (
    <select aria-label={name} value={value} onChange={(e) => onChange(e.target.value)}
      className={className ?? "w-full px-3 py-2 rounded border border-[var(--wms-border)] bg-transparent"}>
      <option value="">
        {kind === "location" && !warehouseId ? `${name} — 창고 먼저 선택` : `${name} 선택`}
      </option>
      {options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
    </select>
  );
}
