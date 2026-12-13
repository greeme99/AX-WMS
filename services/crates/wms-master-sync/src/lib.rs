// MDM 품목·조직(12거점)·거래처 Projection 모델 및 소비자 4대 불변식(NOOP_STALE 단조 버전 가드).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// 마스터데이터 Projection 반영 결과 (`STD-ARC-13`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncDecision {
    Applied,
    NoopDuplicateEvent,
    NoopStaleVersion,
}

/// 단조 버전 가드 판정 — 기존 버전 이하 이벤트는 `NoopStaleVersion`으로 안전 무시한다.
pub fn evaluate_monotonic_version(current_version: Option<i64>, incoming_version: i64) -> SyncDecision {
    match current_version {
        Some(cur) if incoming_version <= cur => SyncDecision::NoopStaleVersion,
        _ => SyncDecision::Applied,
    }
}

/// MDM 품목 Projection 페이로드 (`com.ax.mdm.item.{created,updated}.v1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MdmItemUpsert {
    pub item_id: Uuid,
    pub item_code: String,
    pub item_name: String,
    pub base_uom: String,
    pub status: String,
    pub company_code: String,
    pub revision: String,
    pub source_version: i64,
    pub source_updated_at: DateTime<Utc>,
}

/// MDM 사업장/조직 Projection 페이로드 (`com.ax.mdm.org.updated.v1`, 12개 글로벌 거점).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MdmPlantUpsert {
    pub mdm_plant_id: Uuid,
    pub company_code: String,
    pub plant_code: String,
    pub plant_name: String,
    pub country_code: String,
    pub timezone: String,
    pub source_version: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_version_guard_blocks_stale_events() {
        assert_eq!(evaluate_monotonic_version(None, 1), SyncDecision::Applied);
        assert_eq!(evaluate_monotonic_version(Some(3), 4), SyncDecision::Applied);
        assert_eq!(
            evaluate_monotonic_version(Some(3), 3),
            SyncDecision::NoopStaleVersion
        );
        assert_eq!(
            evaluate_monotonic_version(Some(3), 2),
            SyncDecision::NoopStaleVersion
        );
    }
}
