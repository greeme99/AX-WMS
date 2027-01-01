"use client";
// 사용자 가이드 전체 화면(STD-UI-10 4.5절): E2E 시나리오 · Playbook · 사용설명서. 전 모듈 공통 구조.

import Script from "next/script";
import { Fragment, useCallback, useEffect, useState, type MouseEvent } from "react";
import "./guide-screen.css";

export type GuideLink = { label: string; href?: string; onClick?: () => void };
export type GuideScenario = {
  id: string; division: string; title: string; links: GuideLink[];
  steps: string[]; expected: string; actual?: string; status: string;
};
export type GuideCase = {
  id: string; question: string; path: GuideLink[];
  prep?: { label: string; value: string }[];
  steps: { text: string; note?: string }[];
  check: string;
  more: { label: string; value: string | string[] }[];
};
export type GuideBook = {
  id: string; code: string; title: string; summary: string; audience: string;
  chapters: { id: string; title: string; intro: string; cases: GuideCase[] }[];
};
export type GuideTopic = {
  id: string; title: string; purpose: string; links: GuideLink[];
  steps: string[]; terms: { term: string; meaning: string }[]; knowledge: string[];
};
type Progress = Record<string, number[]>;
export type GuideStore = { load: () => Promise<Progress>; save: (cases: Progress) => Promise<unknown> };

type Tab = "e2e" | "playbook" | "manual";
const TABS: [Tab, string][] = [["e2e", "E2E 시나리오"], ["playbook", "Playbook"], ["manual", "사용설명서"]];

const jump = (id: string) => document.getElementById(id)?.scrollIntoView({ behavior: "smooth" });

export function GuideScreen({ brand, badge, mainName, home = "/", scenarios, books, manual, store, note }: {
  brand: string; badge: string; mainName: string; home?: string;
  scenarios: GuideScenario[]; books: GuideBook[]; manual: GuideTopic[]; store: GuideStore; note: string;
}) {
  const [tab, setTab] = useState<Tab>("playbook");
  const [bookId, setBookId] = useState(books[0]?.id);
  const [progress, setProgress] = useState<Progress>({});
  const [error, setError] = useState("");

  useEffect(() => {
    const route = () => {
      const next = window.location.hash.slice(1) as Tab;
      if (TABS.some(([id]) => id === next)) { setTab(next); document.querySelector(".g-page")?.scrollIntoView(); }
    };
    route();
    window.addEventListener("hashchange", route);
    return () => window.removeEventListener("hashchange", route);
  }, []);

  useEffect(() => {
    store.load()
      .then((saved) => setProgress(saved ?? {}))
      .catch((e: Error) => setError(`진도를 불러오지 못했습니다 — ${e.message}`));
  }, [store]);

  const save = useCallback((changed: Progress) => {
    setProgress((prev) => ({ ...prev, ...changed }));
    setError("");
    store.save(changed).catch((e: Error) => setError(`진도를 저장하지 못했습니다 — ${e.message}`));
  }, [store]);

  // 업무 창에서 연 가이드는 창을 닫고 돌아간다. 같은 탭에 열렸거나 직접 연 경우에는 메인으로 이동한다.
  const goMain = (e: MouseEvent) => {
    e.preventDefault();
    const main = window.opener as Window | null;
    if (main && main !== window && !main.closed) { main.focus(); window.close(); }
    else window.location.href = home;
  };

  const links = (list: GuideLink[]) => (
    <p className="g-links">
      {list.map((l) => (
        <button key={l.label} type="button" className="btn"
          onClick={() => (l.onClick ? l.onClick() : window.open(l.href, mainName)?.focus())}>
          {l.label.endsWith("→") ? l.label : `${l.label} →`}
        </button>
      ))}
    </p>
  );

  const done = (c: GuideCase) => (progress[c.id] ?? []).filter((i) => i < c.steps.length).length;
  const mark = (c: GuideCase) => (done(c) === 0 ? ["○", "시작 전"] : done(c) >= c.steps.length ? ["●", "완료"] : ["◐", "진행 중"]);
  const casesOf = (b: GuideBook) => b.chapters.flatMap((c) => c.cases);
  const sum = (list: GuideCase[], f: (c: GuideCase) => number) => list.reduce((n, c) => n + f(c), 0);
  const ratio = (list: GuideCase[]) => {
    const total = sum(list, (c) => c.steps.length);
    return total ? Math.round((sum(list, done) / total) * 100) : 0;
  };
  const complete = (list: GuideCase[]) => list.filter((c) => done(c) >= c.steps.length).length;
  const bar = (pct: number) => (<span><span className="g-bar"><span style={{ width: `${pct}%` }} /></span>{pct}%</span>);
  const chips = (cases: GuideCase[]) => (
    <span className="g-chips">
      {cases.map((c) => <button key={c.id} type="button" className="g-chip" onClick={() => jump(`case-${c.id}`)}>{mark(c)[0]} {c.id}</button>)}
    </span>
  );
  const sideItem = (key: string, label: string, target: string, sub?: string) => (
    <button key={key} type="button" className="g-item" onClick={() => jump(target)}>{label}{sub ? <small>{sub}</small> : null}</button>
  );

  const book = books.find((b) => b.id === bookId) ?? books[0];
  const all = book ? casesOf(book) : [];
  const next = all.find((c) => done(c) < c.steps.length) ?? all[0];
  const started = all.some((c) => done(c) > 0);

  return (
    <div className="g-page">
      <header className="ep-header" data-ax-current-menu="사용자 가이드">
        <a className="ep-brand" href="#playbook"><strong>{brand}</strong> <span className="ep-badge">{badge}</span></a>
        <div className="g-tools" data-ax-tools="true" />
      </header>
      <nav className="g-tabs" aria-label="가이드 종류">
        <a className="home-link" href={home} title={`${brand} 업무 화면`} aria-label={`${brand} 업무 화면`} onClick={goMain}>
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M3 10.5 12 3l9 7.5" /><path d="M5 9.5V21h14V9.5" /><path d="M9.5 21v-6h5v6" /></svg>
        </a>
        {TABS.map(([id, label]) => <a key={id} href={`#${id}`} aria-current={tab === id ? "page" : undefined}>{label}</a>)}
        <a className="g-return" href={home} onClick={goMain}>← 메인 화면</a>
      </nav>

      <div className="g-layout">
        <aside className="g-side">
          <a className="g-back" href={home} onClick={goMain}>← 메인 화면</a>
          {tab === "e2e" && (<><h2>E2E 시나리오</h2>{scenarios.map((s) => sideItem(s.id, `${s.id} ${s.title}`, s.id, `${s.division} · ${s.status}`))}</>)}
          {tab === "manual" && (<><h2>사용설명서 목차</h2>{manual.map((t) => sideItem(t.id, t.title, t.id))}</>)}
          {tab === "playbook" && (<><h2>플레이북</h2>{books.map((b) => (
            <Fragment key={b.id}>
              <button type="button" className="g-item" aria-current={b.id === book.id ? "true" : undefined}
                onClick={() => { setBookId(b.id); window.scrollTo(0, 0); }}>
                <span className="g-code"><span>{b.code}</span><span>{ratio(casesOf(b))}%</span></span>{b.title}
              </button>
              {b.id === book.id ? (
                <div className="g-chapters">
                  {b.chapters.map((ch) => (
                    <Fragment key={ch.id}>
                      {sideItem(ch.id, ch.title, `ch-${ch.id}`, `${complete(ch.cases)}/${ch.cases.length} 완료`)}
                      {chips(ch.cases)}
                    </Fragment>
                  ))}
                </div>
              ) : null}
            </Fragment>
          ))}</>)}
        </aside>

        <main className="g-main">
          {error ? <p className="g-error" role="alert">{error}</p> : null}

          {tab === "e2e" && (<>
            <h1>E2E 시나리오</h1>
            <p className="g-lead">업무가 처음부터 끝까지 이어지는지 확인한 결과입니다. {note}</p>
            {scenarios.map((s) => (
              <article key={s.id} className="g-card" id={s.id}>
                <p><code>{s.id}</code> {s.division} <strong className={`g-status ${s.status === "통과" ? "g-ok" : s.status === "수정됨" ? "g-fix" : "g-no"}`}>{s.status}</strong></p>
                <h3>{s.title}</h3>
                <ol>{s.steps.map((x) => <li key={x}>{x}</li>)}</ol>
                <p><b>기대 결과</b> — {s.expected}</p>
                <p><b>실측 결과</b> — {s.actual || "기록 없음"}</p>
                {links(s.links)}
              </article>
            ))}
          </>)}

          {tab === "playbook" && book && (<>
            <h1>플레이북</h1>
            <p className="g-lead">현장에서 실제로 묻는 질문을 화면 순서와 테스트 데이터로 풉니다. 왼쪽 메뉴에서 플레이북과 장을 고르세요. 화면 하나하나의 사용법은 <a href="#manual">사용설명서</a>에 있습니다.</p>
            <section className="g-card">
              <code>{book.code}</code>
              <h2>{book.title}</h2>
              <p>{book.summary}</p>
              <p><b>대상</b> {book.audience}</p>
              <div className="g-progress">
                <div className="g-progress-head">
                  <span><b>진도표</b> · 사례 {complete(all)}/{all.length} 완료, 단계 {sum(all, done)}/{sum(all, (c) => c.steps.length)}</span>
                  <span className="g-links">
                    {next ? <button type="button" className="btn btn-primary" onClick={() => jump(`case-${next.id}`)}>{started ? "이어서 하기" : "처음부터 시작"}: {next.id} →</button> : null}
                    <button type="button" className="btn" disabled={!started}
                      onClick={() => { if (window.confirm("이 플레이북의 진도를 지울까요?")) save(Object.fromEntries(all.map((c) => [c.id, []]))); }}>진도 초기화</button>
                  </span>
                </div>
                <p>{bar(ratio(all))}</p>
                <table>
                  <thead><tr><th>장</th><th>사례</th><th>진도</th></tr></thead>
                  <tbody>{book.chapters.map((ch) => (
                    <tr key={ch.id}><td>{ch.title} {complete(ch.cases)}/{ch.cases.length}</td><td>{chips(ch.cases)}</td><td>{bar(ratio(ch.cases))}</td></tr>
                  ))}</tbody>
                </table>
                <p className="g-muted">진도는 로그인한 계정에 저장됩니다. 다른 PC나 브라우저에서 같은 계정으로 열어도 이어집니다.</p>
              </div>
            </section>

            {book.chapters.map((ch) => (
              <section key={ch.id} id={`ch-${ch.id}`}>
                <h2>{ch.title}</h2>
                {ch.intro ? <p>{ch.intro}</p> : null}
                <p>사례 {complete(ch.cases)}/{ch.cases.length} 완료 {bar(ratio(ch.cases))}</p>
                <div className="g-flow">
                  {ch.cases.map((c, i) => (
                    <Fragment key={c.id}>
                      {i ? <span aria-hidden="true">→</span> : null}
                      <button type="button" className="g-node" onClick={() => jump(`case-${c.id}`)}>
                        <span className="g-code"><span>{mark(c)[0]} {c.id}</span><span>{mark(c)[1]} {done(c)}/{c.steps.length}</span></span>{c.question}
                      </button>
                    </Fragment>
                  ))}
                </div>
                {ch.cases.map((c) => {
                  const checked = new Set(progress[c.id] ?? []);
                  return (
                    <article key={c.id} className="g-card" id={`case-${c.id}`}>
                      <h3><code>{c.id}</code> {c.question} <span className="g-state">{mark(c)[0]} {mark(c)[1]} {done(c)}/{c.steps.length}</span></h3>
                      <h4>준비</h4>
                      <dl>{(c.prep ?? []).map((p) => <Fragment key={p.label}><dt>{p.label}</dt><dd>{p.value}</dd></Fragment>)}</dl>
                      {links(c.path)}
                      <h4>따라 하기 체크리스트 <button type="button" className="btn" onClick={() => save({ [c.id]: c.steps.map((_, i) => i) })}>모두 체크</button></h4>
                      <ul className="g-check">
                        {c.steps.map((s, i) => (
                          <li key={i}>
                            <label>
                              <input type="checkbox" checked={checked.has(i)} onChange={(e) => {
                                const nextSet = new Set(checked);
                                if (e.target.checked) nextSet.add(i); else nextSet.delete(i);
                                save({ [c.id]: [...nextSet].sort((a, b) => a - b) });
                              }} /> {s.text}
                            </label>
                            {s.note ? <small className="g-note">{s.note}</small> : null}
                          </li>
                        ))}
                      </ul>
                      <p><b>확인 기준</b> — {c.check}</p>
                      <details>
                        <summary>더 알아보기</summary>
                        <dl>{c.more.map((m) => <Fragment key={m.label}><dt>{m.label}</dt><dd>{Array.isArray(m.value) ? m.value.join(" ") : m.value}</dd></Fragment>)}</dl>
                      </details>
                    </article>
                  );
                })}
              </section>
            ))}
          </>)}

          {tab === "manual" && (<>
            <h1>사용설명서</h1>
            <p className="g-lead">화면별 목적, 메뉴 경로, 사용법, 용어, 알아 둘 지식입니다.</p>
            {manual.map((t) => (
              <section key={t.id} className="g-card" id={t.id}>
                <h2>{t.title}</h2>
                <p><b>목적</b> — {t.purpose}</p>
                {links(t.links)}
                <h4>사용법</h4>
                <ol>{t.steps.map((x) => <li key={x}>{x}</li>)}</ol>
                <h4>용어</h4>
                <dl>{t.terms.map((x) => <Fragment key={x.term}><dt>{x.term}</dt><dd>{x.meaning}</dd></Fragment>)}</dl>
                <h4>알아 둘 지식</h4>
                <ul>{t.knowledge.map((x) => <li key={x}>{x}</li>)}</ul>
              </section>
            ))}
          </>)}
        </main>
      </div>
      <Script src="http://localhost:3010/ax-common.js" strategy="afterInteractive" />
    </div>
  );
}
