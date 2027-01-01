"use client";
// 사용자 가이드 버튼: 새 창의 전체 화면(/guide)으로 연다(STD-UI-10).

export function GuideMenu() {
  // 이 창에 이름을 붙여 가이드가 돌아올 수 있게 한다.
  const open = () => {
    window.name = "ax-wms-main";
    window.open("/guide#playbook", "ax-wms-guide")?.focus();
  };
  return (
    <button type="button" aria-label="사용자 가이드" title="사용자 가이드 (E2E 시나리오 · Playbook · 사용설명서)" onClick={open}
      className="flex shrink-0 items-center gap-1 whitespace-nowrap rounded bg-white/10 px-2.5 py-1.5 text-xs font-semibold text-white hover:bg-white/20">
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className="h-3.5 w-3.5">
        <path d="M12 7v14" /><path d="M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z" />
      </svg>
      <span className="hidden xl:inline">사용자 가이드</span>
    </button>
  );
}
