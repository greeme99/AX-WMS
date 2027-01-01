"use client";
// AX-WMS 사용자 가이드 전체 화면.
import { GuideScreen } from "@/components/GuideScreen";
import { E2E_SCENARIOS, MANUAL_TOPICS, PLAYBOOK_BOOKS, type ScreenLink } from "@/data/guide";
import { wmsFetch } from "@/lib/wms-api";

const URL = "/api/v1/me/playbook-progress";
const store = {
  load: () => wmsFetch<{ progress: Record<string, number[]> }>(URL).then((r) => r.data.progress),
  save: (cases: Record<string, number[]>) => wmsFetch(URL, { method: "PATCH", body: JSON.stringify({ cases }) }),
};
const links = (path: ScreenLink[]) => path.map((p) => ({ label: p.label, href: p.to }));
const scenarios = E2E_SCENARIOS.map((s) => ({ ...s, links: links(s.path) }));
const manual = MANUAL_TOPICS.map((t) => ({ ...t, links: links(t.path) }));

export default function GuidePage() {
  return <GuideScreen brand="AX-WMS" badge="WMS HQ" mainName="ax-wms-main" scenarios={scenarios} books={PLAYBOOK_BOOKS}
    manual={manual} store={store} note="실측 결과는 2027-01-01 개발 환경 기준이며 운영 환경 검증은 별도입니다." />;
}
