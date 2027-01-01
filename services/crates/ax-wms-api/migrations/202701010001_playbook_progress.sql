-- 플레이북 진도: 로그인 계정(sub)마다 한 행. progress = { "사례ID": [체크한 항목] }
CREATE TABLE IF NOT EXISTS wms.playbook_progress (
    user_sub   TEXT PRIMARY KEY,
    progress   JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
