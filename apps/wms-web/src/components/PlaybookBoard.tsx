"use client";
// 현장 플레이북 공통 화면 (AX-CAD 방식): 플레이북 메뉴 · 진도표 · 장 흐름도 · 사례 체크리스트.
// AX-EHS / AX-MES / AX-ERP 에 같은 파일을 복사해 쓴다. 고칠 때는 세 곳을 함께 고친다.
import { useCallback, useEffect, useRef, useState } from "react";

export type PbLink = { label: string; href?: string; onClick?: () => void };
export type PbCase = {
  id: string;
  question: string;
  path: PbLink[];
  prep?: { label: string; value: string }[];
  steps: { text: string; note?: string }[];
  check: string;
  more: { label: string; value: string | string[] }[];
};
export type PbChapter = { id: string; title: string; intro: string; cases: PbCase[] };
export type PbBook = { id: string; code: string; title: string; summary: string; audience: string; chapters: PbChapter[] };
/** case id → 체크한 항목 (단계 0..n-1, n은 확인 기준) */
export type PbProgress = Record<string, number[]>;
export type PbStore = {
  load: () => Promise<PbProgress>;
  save: (cases: PbProgress) => Promise<unknown>;
};

const items = (c: PbCase) => c.steps.length + 1;
const ticks = (p: PbProgress, c: PbCase) => (p[c.id] ?? []).filter((i) => i >= 0 && i < items(c));
type Status = "todo" | "doing" | "done";
const status = (p: PbProgress, c: PbCase): Status => {
  const n = ticks(p, c).length;
  return n === 0 ? "todo" : n === items(c) ? "done" : "doing";
};
const MARK: Record<Status, string> = { todo: "○", doing: "◐", done: "●" };
const LABEL: Record<Status, string> = { todo: "시작 전", doing: "진행 중", done: "완료" };
const casesOf = (b: PbBook) => b.chapters.flatMap((c) => c.cases);
const tally = (p: PbProgress, cs: PbCase[]) => {
  const done = cs.filter((c) => status(p, c) === "done").length;
  const ticked = cs.reduce((a, c) => a + ticks(p, c).length, 0);
  const all = cs.reduce((a, c) => a + items(c), 0);
  return { done, total: cs.length, ticked, all, pct: all ? Math.floor((ticked / all) * 100) : 0 };
};

/** 진도는 로그인 계정에 저장한다. 바뀐 사례만 보내 두 탭이 서로 덮어쓰지 않게 한다. */
function useProgress(store: PbStore) {
  const [progress, setProgress] = useState<PbProgress>({});
  const [state, setState] = useState<"loading" | "saved" | "error">("loading");
  const cur = useRef<PbProgress>({});
  const ref = useRef(store);
  ref.current = store;
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    let alive = true;
    ref.current.load().then(
      (p) => {
        if (!alive) return;
        cur.current = p;
        setProgress(p);
        setState("saved");
      },
      () => alive && setState("error"),
    );
    return () => {
      alive = false;
    };
  }, []);

  const change = useCallback((cases: PbProgress) => {
    cur.current = { ...cur.current, ...cases };
    setProgress(cur.current);
    queue.current = queue.current
      .then(() => ref.current.save(cases))
      .then(
        () => setState("saved"),
        () => setState("error"),
      );
  }, []);

  return { progress, change, state };
}

function Bar({ pct, label }: { pct: number; label: string }) {
  return (
    <div className="pb-barrow">
      <div className="pb-bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
        <div style={{ width: `${pct}%` }} />
      </div>
      <span className="pb-pct">{pct}%</span>
    </div>
  );
}

const go = (id: string) => document.getElementById(id)?.scrollIntoView({ behavior: "smooth" });

function Jump({ to, className, title, children }: { to: string; className?: string; title?: string; children: React.ReactNode }) {
  return (
    <button type="button" className={className} title={title} onClick={() => go(to)}>
      {children}
    </button>
  );
}

function Chips({ cases, p }: { cases: PbCase[]; p: PbProgress }) {
  return (
    <span className="pb-chips">
      {cases.map((c) => {
        const st = status(p, c);
        return (
          <Jump key={c.id} to={c.id} className={`pb-chip pb-${st}`} title={`${c.id} ${LABEL[st]}`}>
            <span aria-hidden="true">{MARK[st]}</span> {c.id}
          </Jump>
        );
      })}
    </span>
  );
}

function Path({ path }: { path: PbLink[] }) {
  return (
    <>
      {path.map((l, i) => (
        <span key={`${l.label}-${i}`}>
          {i > 0 ? " › " : null}
          {l.href ? (
            <a className="pb-link" href={l.href}>
              {l.label}
            </a>
          ) : l.onClick ? (
            <button type="button" className="pb-link" onClick={l.onClick}>
              {l.label}
            </button>
          ) : (
            l.label
          )}
        </span>
      ))}
    </>
  );
}

export function PlaybookBoard({ books, store }: { books: PbBook[]; store: PbStore }) {
  const [selected, setSelected] = useState(books[0].id);
  const { progress: p, change, state } = useProgress(store);
  const book = books.find((b) => b.id === selected) ?? books[0];
  const all = tally(p, casesOf(book));
  const next = casesOf(book).find((c) => status(p, c) === "doing") ?? casesOf(book).find((c) => status(p, c) === "todo");

  return (
    <div className="pb">
      <style>{CSS}</style>
      <nav className="pb-nav" aria-label="플레이북 목차">
        <p className="pb-muted">플레이북</p>
        {books.map((b) => (
          <div key={b.id}>
            <button type="button" className={`pb-item ${b.id === book.id ? "pb-on" : ""}`} onClick={() => setSelected(b.id)}>
              <span className="pb-row">
                <span className="pb-code">{b.code}</span>
                <span className="pb-muted">{tally(p, casesOf(b)).pct}%</span>
              </span>
              {b.title}
            </button>
            {b.id === book.id ? (
              <ol className="pb-toc">
                {b.chapters.map((c) => {
                  const t = tally(p, c.cases);
                  return (
                    <li key={c.id}>
                      <Jump to={`${b.id}-${c.id}`} className="pb-item">
                        {c.title}
                      </Jump>
                      <span className="pb-muted">
                        {t.done}/{t.total} 완료
                      </span>
                      <Chips cases={c.cases} p={p} />
                    </li>
                  );
                })}
              </ol>
            ) : null}
          </div>
        ))}
      </nav>

      <div className="pb-main">
        <header className="pb-card">
          <p className="pb-code pb-muted">{book.code}</p>
          <h2 className="pb-h2">{book.title}</h2>
          <p>{book.summary}</p>
          <p>
            <span className="pb-muted">대상</span> {book.audience}
          </p>
          <section className="pb-box" aria-label="진도표">
            <div className="pb-row">
              <strong>
                진도표{" "}
                <span className="pb-muted">
                  · 사례 {all.done}/{all.total} 완료, 단계 {all.ticked}/{all.all}
                </span>
              </strong>
              <span className="pb-actions">
                {next ? (
                  <Jump to={next.id} className="pb-btn">
                    {all.ticked ? "이어서 하기" : "처음부터 시작"}: {next.id} →
                  </Jump>
                ) : (
                  <span className="pb-done">● 모든 사례 완료</span>
                )}
                <button
                  type="button"
                  className="pb-btn"
                  disabled={all.ticked === 0}
                  onClick={() => {
                    if (window.confirm(`${book.code}에서 체크한 단계를 모두 지웁니다. 계속할까요?`))
                      change(Object.fromEntries(casesOf(book).map((c) => [c.id, [] as number[]])));
                  }}
                >
                  진도 초기화
                </button>
              </span>
            </div>
            <Bar pct={all.pct} label={`${book.code} 전체 진도`} />
            <table className="pb-table">
              <thead>
                <tr>
                  <th scope="col">장</th>
                  <th scope="col">사례</th>
                  <th scope="col">진도</th>
                </tr>
              </thead>
              <tbody>
                {book.chapters.map((c) => {
                  const t = tally(p, c.cases);
                  return (
                    <tr key={c.id}>
                      <th scope="row">
                        <Jump to={`${book.id}-${c.id}`}>{c.title}</Jump>{" "}
                        <span className="pb-muted">
                          {t.done}/{t.total}
                        </span>
                      </th>
                      <td>
                        <Chips cases={c.cases} p={p} />
                      </td>
                      <td>
                        <Bar pct={t.pct} label={`${c.title} 진도`} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            <p className={state === "error" ? "pb-warn" : "pb-muted"} role="status">
              {state === "error"
                ? "진도를 계정에 저장하지 못했습니다. 로그인 상태를 확인하고 새로고침해 주세요."
                : state === "loading"
                  ? "진도를 불러오는 중..."
                  : "진도는 로그인한 계정에 저장됩니다. 다른 PC나 브라우저에서 같은 계정으로 열어도 이어집니다."}
            </p>
          </section>
        </header>

        {book.chapters.map((ch) => {
          const ct = tally(p, ch.cases);
          return (
            <section key={ch.id} id={`${book.id}-${ch.id}`} className="pb-chapter">
              <h3 className="pb-h3">{ch.title}</h3>
              <p>{ch.intro}</p>
              <p className="pb-muted">
                사례 {ct.done}/{ct.total} 완료
              </p>
              <Bar pct={ct.pct} label={`${ch.title} 진도`} />
              <ol className="pb-flow" aria-label={`${ch.title} 흐름`}>
                {ch.cases.map((c, i) => {
                  const st = status(p, c);
                  return (
                    <li key={c.id}>
                      {i > 0 ? <span aria-hidden="true">→</span> : null}
                      <Jump to={c.id} className={`pb-step pb-${st}`}>
                        <span className="pb-row pb-code">
                          <span>
                            {MARK[st]} {c.id}
                          </span>
                          <span>
                            {LABEL[st]} {ticks(p, c).length}/{items(c)}
                          </span>
                        </span>
                        <span className="pb-q">{c.question}</span>
                      </Jump>
                    </li>
                  );
                })}
              </ol>

              {ch.cases.map((c) => {
                const st = status(p, c);
                const done = new Set(ticks(p, c));
                const set = (i: number) =>
                  change({ [c.id]: done.has(i) ? [...done].filter((x) => x !== i) : [...done, i].sort((a, b) => a - b) });
                const row = (i: number, body: React.ReactNode, extra = "") => (
                  <li key={i} className={`${extra} ${done.has(i) ? "pb-checked" : ""}`}>
                    <label>
                      <input type="checkbox" checked={done.has(i)} onChange={() => set(i)} disabled={state === "loading"} />
                      <span>{body}</span>
                    </label>
                  </li>
                );
                return (
                  <article key={c.id} id={c.id} className={`pb-card pb-case pb-edge-${st}`}>
                    <div className="pb-row">
                      <h4>
                        <span className="pb-id">{c.id}</span> {c.question}
                      </h4>
                      <span className={`pb-badge pb-${st}`}>
                        {MARK[st]} {LABEL[st]}
                        {st === "doing" ? ` ${done.size}/${items(c)}` : ""}
                      </span>
                    </div>
                    <Bar pct={tally(p, [c]).pct} label={`${c.id} 진도`} />
                    <div className="pb-box">
                      <p className="pb-muted">준비</p>
                      <dl>
                        <dt>화면</dt>
                        <dd>
                          <Path path={c.path} />
                        </dd>
                        {(c.prep ?? []).map((x) => (
                          <div key={x.label} className="pb-contents">
                            <dt>{x.label}</dt>
                            <dd>{x.value}</dd>
                          </div>
                        ))}
                      </dl>
                    </div>
                    <div className="pb-row">
                      <span className="pb-muted">따라 하기 체크리스트</span>
                      <button
                        type="button"
                        className="pb-link"
                        onClick={() => change({ [c.id]: done.size < items(c) ? Array.from({ length: items(c) }, (_, i) => i) : [] })}
                      >
                        {done.size < items(c) ? "모두 체크" : "모두 해제"}
                      </button>
                    </div>
                    <ol className="pb-list">
                      {c.steps.map((s, i) =>
                        row(
                          i,
                          <>
                            <span className="pb-muted">{i + 1}.</span> {s.text}
                            {s.note ? <small>기대 결과: {s.note}</small> : null}
                          </>,
                        ),
                      )}
                      {row(
                        c.steps.length,
                        <>
                          <strong>확인 기준</strong> {c.check}
                        </>,
                        "pb-criteria",
                      )}
                    </ol>
                    <details>
                      <summary>더 알아보기: {c.more.map((m) => m.label).join(" · ")}</summary>
                      <dl>
                        {c.more.map((m) => (
                          <div key={m.label} className="pb-contents">
                            <dt>{m.label}</dt>
                            <dd>
                              {Array.isArray(m.value) ? (
                                <ul>
                                  {m.value.map((v) => (
                                    <li key={v}>{v}</li>
                                  ))}
                                </ul>
                              ) : (
                                m.value
                              )}
                            </dd>
                          </div>
                        ))}
                      </dl>
                    </details>
                  </article>
                );
              })}
            </section>
          );
        })}
      </div>
    </div>
  );
}

const CSS = `
.pb{display:flex;gap:16px;align-items:flex-start;color:#1f2937;font-size:13px;line-height:1.6;text-align:left}
.pb button{font:inherit;color:inherit;background:none;border:0;padding:0;cursor:pointer;text-align:left}
.pb button:disabled{opacity:.45;cursor:default}
.pb :focus-visible{outline:2px solid #2563eb;outline-offset:2px}
.pb h2,.pb h3,.pb h4,.pb p,.pb ol,.pb ul,.pb dl,.pb dd{margin:0;padding:0}
.pb ol{list-style:none}
.pb-nav{position:sticky;top:0;width:230px;flex:none;max-height:85vh;overflow:auto;background:#fff;border:1px solid #e5e7eb;border-radius:12px;padding:8px}
.pb .pb-item{display:block;width:100%;padding:4px 8px;border-radius:8px}
.pb .pb-item:hover{background:#f3f4f6}
.pb .pb-item.pb-on{background:#eff6ff;color:#1d4ed8;font-weight:600}
.pb-toc{margin:4px 0 8px 8px;border-left:1px solid #e5e7eb;padding-left:8px}
.pb-toc li>span{display:block;padding:0 8px}
.pb-main{flex:1;min-width:0;display:flex;flex-direction:column;gap:14px}
.pb-card{background:#fff;border:1px solid #e5e7eb;border-radius:14px;padding:16px;display:flex;flex-direction:column;gap:10px}
.pb .pb-h2{font-size:19px;font-weight:700}
.pb .pb-h3{font-size:16px;font-weight:700}
.pb h4{font-size:14px;font-weight:600}
.pb-muted{color:#6b7280;font-size:12px;font-weight:400}
.pb-warn{color:#b45309;font-size:12px}
.pb-code,.pb-id{font-family:ui-monospace,Consolas,monospace;font-size:12px}
.pb-id{color:#2563eb;font-weight:700;margin-right:6px}
.pb-row{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:8px}
.pb-actions{display:flex;gap:8px;flex-wrap:wrap}
.pb .pb-btn{border:1px solid #d1d5db;background:#fff;border-radius:10px;padding:5px 12px;font-weight:600}
.pb .pb-link{color:#2563eb}
.pb .pb-link:hover{text-decoration:underline}
.pb-box{background:#f3f4f6;border-radius:10px;padding:12px;display:flex;flex-direction:column;gap:8px}
.pb-barrow{display:flex;align-items:center;gap:8px}
.pb-bar{flex:1;height:7px;border-radius:99px;background:#e5e7eb;overflow:hidden}
.pb-bar>div{height:100%;background:#2563eb;transition:width .3s}
.pb-pct{width:38px;text-align:right;font-size:11px;color:#6b7280;font-family:ui-monospace,Consolas,monospace}
.pb-table{width:100%;border-collapse:collapse}
.pb-table th,.pb-table td{border-bottom:1px solid #e5e7eb;padding:6px 8px 6px 0;font-weight:400;text-align:left;vertical-align:middle}
.pb-table thead th{color:#6b7280;font-size:12px}
.pb-table td:last-child{width:170px}
.pb-chips{display:flex;flex-wrap:wrap;gap:4px}
.pb .pb-chip{border:1px solid;border-radius:6px;padding:0 6px;font-family:ui-monospace,Consolas,monospace;font-size:12px;background:#fff}
.pb .pb-todo{color:#6b7280;border-color:#d1d5db}
.pb .pb-doing{color:#b45309;border-color:#f59e0b}
.pb .pb-done{color:#047857;border-color:#10b981}
.pb-chapter{display:flex;flex-direction:column;gap:10px;scroll-margin-top:12px}
.pb-flow{display:flex;flex-wrap:wrap;gap:6px}
.pb-flow li{display:flex;align-items:center;gap:6px;flex:1 1 200px;max-width:300px}
.pb .pb-step{flex:1;border:2px solid;border-radius:10px;background:#fff;padding:6px 10px;display:flex;flex-direction:column;gap:2px;align-self:stretch}
.pb-q{color:#374151;font-size:12px;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.pb-case{border-left-width:4px;scroll-margin-top:12px}
.pb-edge-doing{border-left-color:#f59e0b}
.pb-edge-done{border-left-color:#10b981}
.pb-badge{border:1px solid;border-radius:99px;padding:0 8px;font-size:12px;white-space:nowrap}
.pb-box dl,.pb details dl{display:grid;grid-template-columns:110px 1fr;gap:6px 10px}
.pb-contents{display:contents}
.pb dt{color:#6b7280;font-weight:600;font-size:12px}
.pb-list li{padding:5px 8px;border-radius:8px}
.pb-list label{display:flex;gap:8px;cursor:pointer}
.pb-list input{margin-top:4px;width:15px;height:15px;flex:none;accent-color:#047857}
.pb-list small{display:block;color:#6b7280;font-size:12px}
.pb-checked{background:#f3f4f6}
.pb-checked label>span{text-decoration:line-through;color:#6b7280}
.pb-list li.pb-criteria{border:1px dashed #10b981}
.pb details{border:1px solid #e5e7eb;border-radius:10px;padding:8px 12px}
.pb summary{cursor:pointer;font-weight:600}
.pb details dl{margin-top:8px}
.pb details ul{padding-left:18px}
@media (max-width:900px){.pb{flex-direction:column}.pb-nav{position:static;width:100%;max-height:260px}.pb-box dl,.pb details dl{grid-template-columns:1fr}}
`;
