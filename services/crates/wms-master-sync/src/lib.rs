// MDM 품목·조직(12거점)·거래처 Projection 모델 및 소비자 4대 불변식(멱등·이중키·NOOP_STALE).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use wms_core::idempotency::hash_payload;
use wms_core::problem::ProblemDetails;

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
    #[serde(alias = "id")]
    pub item_id: Uuid,
    pub item_code: String,
    pub item_name: String,
    pub base_uom: String,
    pub status: String,
    pub company_code: String,
    #[serde(default = "default_revision")]
    pub revision: String,
    #[serde(default = "default_version")]
    pub source_version: i64,
    #[serde(default = "Utc::now")]
    pub source_updated_at: DateTime<Utc>,
}

/// MDM 품목 비활성화 페이로드 (`com.ax.mdm.item.deactivated.v1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MdmItemDeactivated {
    #[serde(alias = "id")]
    pub item_id: Uuid,
    pub item_code: String,
    pub company_code: String,
    #[serde(default = "Utc::now")]
    pub source_updated_at: DateTime<Utc>,
}

/// MDM 사업장/조직 Projection 페이로드 (`com.ax.mdm.org.updated.v1`, 12개 글로벌 거점).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MdmPlantUpsert {
    #[serde(default)]
    pub mdm_plant_id: Option<Uuid>,
    #[serde(default)]
    pub entity: Option<String>,
    pub company_code: String,
    #[serde(default)]
    pub plant_code: Option<String>,
    #[serde(alias = "name")]
    pub plant_name: String,
    #[serde(default = "default_country")]
    pub country_code: String,
    #[serde(default = "default_tz")]
    pub timezone: String,
    #[serde(alias = "version", default = "default_version")]
    pub source_version: i64,
}

fn default_version() -> i64 {
    1
}
fn default_revision() -> String {
    "A".into()
}
fn default_country() -> String {
    "KR".into()
}
fn default_tz() -> String {
    "Asia/Seoul".into()
}

/// MDM 품목 생성/갱신 이벤트를 `wms.processed_events` 멱등 + `wms.item_references` Upsert로 반영한다.
pub async fn apply_mdm_item_upsert(
    pool: &PgPool,
    event_id: Uuid,
    event_type: &str,
    event_source: &str,
    payload: &MdmItemUpsert,
) -> Result<SyncDecision, ProblemDetails> {
    let payload_hash = hash_payload(payload)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let inserted = sqlx::query(
        "INSERT INTO wms.processed_events (event_id, event_type, event_source, business_key, payload_hash) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event_id)
    .bind(event_type)
    .bind(event_source)
    .bind(&payload.item_code)
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(SyncDecision::NoopDuplicateEvent);
    }

    let existing_updated: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT source_updated_at FROM wms.item_references WHERE item_id = $1 FOR UPDATE",
    )
    .bind(payload.item_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to query item reference"))?;

    if let Some(prev) = existing_updated {
        if payload.source_updated_at < prev {
            tx.commit().await.ok();
            return Ok(SyncDecision::NoopStaleVersion);
        }
    }

    sqlx::query(
        "INSERT INTO wms.item_references \
         (item_id, item_code, item_name, base_uom, status, company_code, revision, source_updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (item_id) DO UPDATE SET \
         item_code = EXCLUDED.item_code, item_name = EXCLUDED.item_name, \
         base_uom = EXCLUDED.base_uom, status = EXCLUDED.status, \
         company_code = EXCLUDED.company_code, revision = EXCLUDED.revision, \
         source_updated_at = EXCLUDED.source_updated_at",
    )
    .bind(payload.item_id)
    .bind(&payload.item_code)
    .bind(&payload.item_name)
    .bind(&payload.base_uom)
    .bind(&payload.status)
    .bind(&payload.company_code)
    .bind(&payload.revision)
    .bind(payload.source_updated_at)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to upsert item reference"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit item upsert"))?;
    Ok(SyncDecision::Applied)
}

/// MDM 품목 비활성화 이벤트를 멱등 반영한다.
pub async fn apply_mdm_item_deactivated(
    pool: &PgPool,
    event_id: Uuid,
    event_source: &str,
    payload: &MdmItemDeactivated,
) -> Result<SyncDecision, ProblemDetails> {
    let payload_hash = hash_payload(payload)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let inserted = sqlx::query(
        "INSERT INTO wms.processed_events (event_id, event_type, event_source, business_key, payload_hash) \
         VALUES ($1, 'com.ax.mdm.item.deactivated.v1', $2, $3, $4) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event_id)
    .bind(event_source)
    .bind(&payload.item_code)
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(SyncDecision::NoopDuplicateEvent);
    }

    sqlx::query(
        "UPDATE wms.item_references SET status = 'INACTIVE', source_updated_at = $2 \
         WHERE item_id = $1 AND source_updated_at <= $2",
    )
    .bind(payload.item_id)
    .bind(payload.source_updated_at)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to deactivate item reference"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit item deactivation"))?;
    Ok(SyncDecision::Applied)
}

/// MDM 사업장/조직(12개 거점) 이벤트를 단조 버전 가드로 Upsert한다.
pub async fn apply_mdm_plant_upsert(
    pool: &PgPool,
    event_id: Uuid,
    event_source: &str,
    payload: &MdmPlantUpsert,
) -> Result<SyncDecision, ProblemDetails> {
    let payload_hash = hash_payload(payload)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let plant_code_opt = payload
        .plant_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let business_key = plant_code_opt.unwrap_or(&payload.company_code);

    let inserted = sqlx::query(
        "INSERT INTO wms.processed_events (event_id, event_type, event_source, business_key, payload_hash) \
         VALUES ($1, 'com.ax.mdm.org.updated.v1', $2, $3, $4) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event_id)
    .bind(event_source)
    .bind(business_key)
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(SyncDecision::NoopDuplicateEvent);
    }

    let Some(plant_code) = plant_code_opt else {
        tx.commit()
            .await
            .map_err(|_| ProblemDetails::internal("failed to commit company org noop"))?;
        return Ok(SyncDecision::Applied);
    };

    let mdm_plant_id = payload.mdm_plant_id.unwrap_or_else(|| {
        Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("ax-mdm-plant-{}-{}", payload.company_code, plant_code).as_bytes(),
        )
    });

    let current_ver: Option<i64> = sqlx::query_scalar(
        "SELECT source_version FROM wms.plant_projections WHERE company_code = $1 AND plant_code = $2 FOR UPDATE",
    )
    .bind(&payload.company_code)
    .bind(plant_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to query plant projection"))?;

    if evaluate_monotonic_version(current_ver, payload.source_version)
        == SyncDecision::NoopStaleVersion
    {
        tx.commit().await.ok();
        return Ok(SyncDecision::NoopStaleVersion);
    }

    sqlx::query(
        "INSERT INTO wms.plant_projections \
         (mdm_plant_id, company_code, plant_code, plant_name, country_code, timezone, source_version) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (company_code, plant_code) DO UPDATE SET \
         mdm_plant_id = EXCLUDED.mdm_plant_id, plant_name = EXCLUDED.plant_name, \
         country_code = EXCLUDED.country_code, timezone = EXCLUDED.timezone, \
         source_version = EXCLUDED.source_version, updated_at = NOW()",
    )
    .bind(mdm_plant_id)
    .bind(&payload.company_code)
    .bind(plant_code)
    .bind(&payload.plant_name)
    .bind(&payload.country_code)
    .bind(&payload.timezone)
    .bind(payload.source_version)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to upsert plant projection"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit plant upsert"))?;
    Ok(SyncDecision::Applied)
}

/// `GET /api/v1/mdm/snapshot` 응답 래퍼 (`STD-ARC-13` Snapshot Pull 부트스트랩).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MdmSnapshotEnvelope {
    #[serde(default)]
    items: Vec<MdmItemUpsert>,
    #[serde(default)]
    plants: Vec<MdmPlantUpsert>,
}

/// Snapshot Pull 부트스트랩 반영 결과.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPullSummary {
    pub items_applied: usize,
    pub plants_applied: usize,
}

/// MDM Snapshot 엔드포인트에서 품목·사업장 원장을 Pull해 Projection을 부트스트랩한다.
pub async fn pull_mdm_snapshot(
    pool: &PgPool,
    snapshot_url: &str,
    internal_secret: &str,
) -> Result<SnapshotPullSummary, ProblemDetails> {
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| ProblemDetails::internal("failed to build http client"))?;

    let resp = http
        .get(snapshot_url)
        .header("x-internal-event-secret", internal_secret)
        .send()
        .await
        .map_err(|_| ProblemDetails::internal("MDM snapshot endpoint unreachable"))?;

    if !resp.status().is_success() {
        return Err(ProblemDetails::internal(format!(
            "MDM snapshot endpoint returned HTTP {}",
            resp.status()
        )));
    }

    let snapshot: MdmSnapshotEnvelope = resp
        .json()
        .await
        .map_err(|_| ProblemDetails::internal("invalid MDM snapshot payload"))?;

    let mut items_applied = 0usize;
    for item in &snapshot.items {
        let decision = apply_mdm_item_upsert(
            pool,
            Uuid::new_v4(),
            "com.ax.mdm.snapshot.item.v1",
            "urn:ax:mdm:snapshot",
            item,
        )
        .await?;
        if decision == SyncDecision::Applied {
            items_applied += 1;
        }
    }

    let mut plants_applied = 0usize;
    for plant in &snapshot.plants {
        let decision =
            apply_mdm_plant_upsert(pool, Uuid::new_v4(), "urn:ax:mdm:snapshot", plant).await?;
        if decision == SyncDecision::Applied {
            plants_applied += 1;
        }
    }

    Ok(SnapshotPullSummary {
        items_applied,
        plants_applied,
    })
}

/// MDM 거래처 Projection 페이로드 (`com.ax.mdm.partner.{created,updated}.v1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MdmPartnerUpsert {
    #[serde(alias = "id")]
    pub mdm_partner_id: Uuid,
    pub company_code: String,
    pub partner_code: String,
    pub partner_name: String,
    #[serde(default = "default_partner_type")]
    pub partner_type: String,
    #[serde(alias = "version", default = "default_version")]
    pub source_version: i64,
}

fn default_partner_type() -> String {
    "SUPPLIER".into()
}

/// MDM 거래처 생성/갱신 이벤트를 멱등 + 단조 버전 가드로 `wms.partner_projections`에 반영한다.
pub async fn apply_mdm_partner_upsert(
    pool: &PgPool,
    event_id: Uuid,
    event_type: &str,
    event_source: &str,
    payload: &MdmPartnerUpsert,
) -> Result<SyncDecision, ProblemDetails> {
    let payload_hash = hash_payload(payload)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let inserted = sqlx::query(
        "INSERT INTO wms.processed_events (event_id, event_type, event_source, business_key, payload_hash) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event_id)
    .bind(event_type)
    .bind(event_source)
    .bind(&payload.partner_code)
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(SyncDecision::NoopDuplicateEvent);
    }

    let current_ver: Option<i64> = sqlx::query_scalar(
        "SELECT source_version FROM wms.partner_projections WHERE mdm_partner_id = $1 FOR UPDATE",
    )
    .bind(payload.mdm_partner_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to query partner projection"))?;

    if evaluate_monotonic_version(current_ver, payload.source_version)
        == SyncDecision::NoopStaleVersion
    {
        tx.commit().await.ok();
        return Ok(SyncDecision::NoopStaleVersion);
    }

    sqlx::query(
        "INSERT INTO wms.partner_projections \
         (mdm_partner_id, company_code, partner_code, partner_name, partner_type, source_version) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (mdm_partner_id) DO UPDATE SET \
         partner_code = EXCLUDED.partner_code, partner_name = EXCLUDED.partner_name, \
         partner_type = EXCLUDED.partner_type, source_version = EXCLUDED.source_version, \
         updated_at = NOW()",
    )
    .bind(payload.mdm_partner_id)
    .bind(&payload.company_code)
    .bind(&payload.partner_code)
    .bind(&payload.partner_name)
    .bind(&payload.partner_type)
    .bind(payload.source_version)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to upsert partner projection"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit partner upsert"))?;
    Ok(SyncDecision::Applied)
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
