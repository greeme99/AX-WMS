"use client";
// 사용자 가이드 (STD-UI-10): E2E 시나리오 · Playbook · 사용설명서 3탭.

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { PlaybookBoard, type PbProgress } from "@/components/PlaybookBoard";
import { E2E_SCENARIOS, MANUAL_TOPICS, PLAYBOOK_BOOKS, type ScreenLink } from "@/data/guide";
import { wmsFetch } from "@/lib/wms-api";

type Tab = "scenarios" | "playbook" | "manual";

const TABS: { id: Tab; label: string }[] = [
  { id: "scenarios", label: `E2E 시나리오 (${E2E_SCENARIOS.length})` },
  { id: "playbook", label: `Playbook (${PLAYBOOK_BOOKS.flatMap((b) => b.chapters.flatMap((c) => c.cases)).length})` },
  { id: "manual", label: `사용설명서 (${MANUAL_TOPICS.length})` },
];

const STATUS = { 통과: "bg-emerald-50 text-emerald-700", 수정됨: "bg-blue-50 text-blue-700", 미확인: "bg-amber-50 text-amber-700" };

const URL = "/api/v1/me/playbook-progress";
const playbookStore = {
  load: () => wmsFetch<{ progress: PbProgress }>(URL).then((r) => r.data.progress),
  save: (cases: PbProgress) => wmsFetch(URL, { method: "PATCH", body: JSON.stringify({ cases }) }),
};

function Screens({ path, onGo }: { path: ScreenLink[]; onGo: () => void }) {
  return (
    <span className="flex flex-wrap gap-2">
      {path.map((p) => (
        <Link key={p.to} href={p.to} onClick={onGo} className="rounded-lg border border-blue-200 bg-white px-2 py-1 text-xs font-semibold text-blue-700 hover:bg-blue-50">
          {p.label} →
        </Link>
      ))}
    </span>
  );
}

export function GuideMenu() {
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<Tab>("scenarios");
  const trigger = useRef<HTMLButtonElement>(null);
  const close = () => setOpen(false);

  useEffect(() => {
    if (!open) return;
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
        trigger.current?.focus();
      }
    };
    document.addEventListener("keydown", escape);
    return () => document.removeEventListener("keydown", escape);
  }, [open]);

  return (
    <>
      <button ref={trigger} type="button" aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(true)}
        className="rounded border border-[#2e437d] bg-[#1b2a57] px-2.5 py-1 text-xs font-bold text-white hover:bg-[#233770]">
        사용자 가이드
      </button>
      {open && createPortal(
        <div className="fixed inset-0 z-[300] flex items-start justify-center bg-black/40 p-3 pt-14" onClick={close}>
          <div role="dialog" aria-modal="true" aria-label="사용자 가이드" onClick={(e) => e.stopPropagation()}
            className={`flex max-h-[85vh] w-full ${tab === "playbook" ? "max-w-6xl" : "max-w-3xl"} flex-col overflow-hidden rounded-xl bg-white text-slate-800 shadow-2xl`}>
            <div className="flex items-center justify-between bg-[#111b3d] px-5 py-3 text-white">
              <h2 className="text-sm font-bold">사용자 가이드</h2>
              <button type="button" aria-label="가이드 닫기" onClick={close} className="rounded px-2 hover:bg-white/15">✕</button>
            </div>
            <div role="tablist" aria-label="가이드 종류" className="flex gap-1 border-b border-slate-200 bg-slate-50 px-5 pt-2">
              {TABS.map((t) => (
                <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} onClick={() => setTab(t.id)}
                  className={`rounded-t-lg px-4 py-2 text-xs font-bold ${tab === t.id ? "border border-b-0 border-slate-200 bg-white text-blue-700" : "text-slate-500 hover:text-slate-800"}`}>
                  {t.label}
                </button>
              ))}
            </div>
            <div role="tabpanel" className="flex-1 overflow-y-auto bg-slate-50 p-4">
              {tab === "scenarios" && (
                <div className="space-y-3">
                  {E2E_SCENARIOS.map((s) => (
                    <article key={s.id} className="space-y-2 rounded-xl border border-slate-200 bg-white p-4 text-xs">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="rounded bg-blue-50 px-2 py-0.5 font-mono font-bold text-blue-700">{s.id}</span>
                        <span className="rounded bg-slate-100 px-2 py-0.5 font-semibold text-slate-600">{s.division}</span>
                        <span className={`rounded px-2 py-0.5 font-bold ${STATUS[s.status]}`}>{s.status}</span>
                      </div>
                      <h3 className="text-sm font-bold">{s.title}</h3>
                      <ol className="list-decimal space-y-1 pl-5">{s.steps.map((x) => <li key={x}>{x}</li>)}</ol>
                      <p className="rounded-lg bg-slate-50 px-3 py-1.5"><b>기대 결과</b> — {s.expected}</p>
                      <p className="rounded-lg bg-blue-50 px-3 py-1.5"><b>실측 결과</b> — {s.actual}</p>
                      <Screens path={s.path} onGo={close} />
                    </article>
                  ))}
                  <p className="text-[11px] text-slate-500">실측 결과는 2027-01-01 개발 환경에서 확인한 값입니다. 운영 환경 검증은 별도입니다.</p>
                </div>
              )}
              {tab === "playbook" && (
                <div onClick={(e) => { if ((e.target as HTMLElement).closest("a")) close(); }}>
                  <PlaybookBoard books={PLAYBOOK_BOOKS} store={playbookStore} />
                </div>
              )}
              {tab === "manual" && (
                <div className="space-y-3">
                  <nav aria-label="사용설명서 목차" className="rounded-xl border border-slate-200 bg-white p-4 text-xs">
                    <ol className="grid list-decimal gap-1 pl-5 sm:grid-cols-2">
                      {MANUAL_TOPICS.map((t) => (
                        <li key={t.id}>
                          <button type="button" className="text-blue-700 hover:underline" onClick={() => document.getElementById(`guide-${t.id}`)?.scrollIntoView({ behavior: "smooth" })}>
                            {t.title}
                          </button>
                        </li>
                      ))}
                    </ol>
                  </nav>
                  {MANUAL_TOPICS.map((t) => (
                    <section key={t.id} id={`guide-${t.id}`} className="space-y-2 rounded-xl border border-slate-200 bg-white p-4 text-xs">
                      <h3 className="text-sm font-bold">{t.title}</h3>
                      <p><b>목적</b> — {t.purpose}</p>
                      <Screens path={t.path} onGo={close} />
                      <div><b>사용법</b><ol className="list-decimal pl-5">{t.steps.map((x) => <li key={x}>{x}</li>)}</ol></div>
                      <dl><b>용어</b>{t.terms.map((x) => <div key={x.term}><dt className="inline font-semibold">{x.term}</dt> <dd className="inline text-slate-600">— {x.meaning}</dd></div>)}</dl>
                      <div><b>알아 둘 지식</b><ul className="list-disc pl-5">{t.knowledge.map((x) => <li key={x}>{x}</li>)}</ul></div>
                    </section>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}
