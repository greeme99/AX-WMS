// 내부 CloudEvents 1.0 수신 핸들러 (MDM 품목·조직 Projection + ERP 출하지시 수신/취소).

use crate::state::AppState;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use wms_core::events::CloudEvent;
use wms_core::idempotency::hash_payload;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_master_sync::{
    apply_mdm_item_deactivated, apply_mdm_item_upsert, apply_mdm_plant_upsert, pull_mdm_snapshot,
    MdmItemDeactivated, MdmItemUpsert, MdmPlantUpsert, SnapshotPullSummary, SyncDecision,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErpShipmentInstructionLine {
    pub source_line_id: Uuid,
    pub sales_order_line_id: Uuid,
    pub item_id: Uuid,
    pub instructed_qty: Decimal,
    pub uom: String,
    #[serde(default = "default_lot_policy")]
    pub lot_policy: String,
}

fn default_lot_policy() -> String {
    "NONE".into()
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErpShipmentInstructionIssued {
    pub shipment_instruction_id: Uuid,
    pub shipment_instruction_no: String,
    #[serde(default = "default_ver")]
    pub source_version: i32,
    pub company_code: String,
    pub warehouse_code: String,
    pub sales_order_id: Uuid,
    pub requested_ship_at: DateTime<Utc>,
    pub lines: Vec<ErpShipmentInstructionLine>,
}

fn default_ver() -> i32 {
    1
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErpShipmentInstructionCancelled {
    pub shipment_instruction_id: Uuid,
    pub company_code: String,
}

pub async fn mdm_item_upserted(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<MdmItemUpsert>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let decision =
        apply_mdm_item_upsert(pool, event.id, &event.event_type, &event.source, &event.data)
            .await?;
    Ok(Json(ApiResponse::ok(decision)))
}

pub async fn mdm_item_deactivated(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<MdmItemDeactivated>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let decision = apply_mdm_item_deactivated(pool, event.id, &event.source, &event.data).await?;
    Ok(Json(ApiResponse::ok(decision)))
}

pub async fn mdm_org_updated(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<MdmPlantUpsert>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let decision = apply_mdm_plant_upsert(pool, event.id, &event.source, &event.data).await?;
    Ok(Json(ApiResponse::ok(decision)))
}

pub async fn erp_shipment_instruction_issued(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<ErpShipmentInstructionIssued>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let payload_hash = hash_payload(&event.data)?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let inserted = sqlx::query(
        "INSERT INTO wms.processed_events (event_id, event_type, event_source, business_key, payload_hash) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event.id)
    .bind(&event.event_type)
    .bind(&event.source)
    .bind(&event.data.shipment_instruction_no)
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(Json(ApiResponse::ok(SyncDecision::NoopDuplicateEvent)));
    }

    let order_id = Uuid::new_v4();
    let res = sqlx::query(
        "INSERT INTO wms.outbound_orders \
         (id, shipment_instruction_id, shipment_instruction_no, source_version, company_code, warehouse_code, sales_order_id, requested_ship_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (shipment_instruction_id) DO NOTHING",
    )
    .bind(order_id)
    .bind(event.data.shipment_instruction_id)
    .bind(&event.data.shipment_instruction_no)
    .bind(event.data.source_version)
    .bind(&event.data.company_code)
    .bind(&event.data.warehouse_code)
    .bind(event.data.sales_order_id)
    .bind(event.data.requested_ship_at)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to insert outbound order"))?;

    if res.rows_affected() > 0 {
        for line in &event.data.lines {
            sqlx::query(
                "INSERT INTO wms.outbound_order_lines \
                 (id, outbound_order_id, source_line_id, sales_order_line_id, item_id, instructed_qty, uom, lot_policy) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(order_id)
            .bind(line.source_line_id)
            .bind(line.sales_order_line_id)
            .bind(line.item_id)
            .bind(line.instructed_qty)
            .bind(&line.uom)
            .bind(&line.lot_policy)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to insert outbound line"))?;
        }
    }

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit shipment instruction"))?;

    Ok(Json(ApiResponse::ok(SyncDecision::Applied)))
}

pub async fn erp_shipment_instruction_cancelled(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<ErpShipmentInstructionCancelled>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let payload_hash = hash_payload(&event.data)?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let inserted = sqlx::query(
        "INSERT INTO wms.processed_events (event_id, event_type, event_source, business_key, payload_hash) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event.id)
    .bind(&event.event_type)
    .bind(&event.source)
    .bind(event.data.shipment_instruction_id.to_string())
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(Json(ApiResponse::ok(SyncDecision::NoopDuplicateEvent)));
    }

    sqlx::query(
        "UPDATE wms.outbound_orders SET status = 'CANCELLED', updated_at = NOW() \
         WHERE shipment_instruction_id = $1 AND company_code = $2 AND status NOT IN ('ISSUED', 'PARTIALLY_ISSUED')",
    )
    .bind(event.data.shipment_instruction_id)
    .bind(&event.data.company_code)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to cancel outbound order"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit cancellation"))?;

    Ok(Json(ApiResponse::ok(SyncDecision::Applied)))
}

/// MDM Snapshot Pull 부트스트랩 트리거 (`POST /api/v1/internal/sync/mdm-snapshot`).
pub async fn trigger_mdm_snapshot_pull(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<SnapshotPullSummary>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let url = std::env::var("MDM_SNAPSHOT_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:4010/api/v1/mdm/snapshot".to_string());
    let summary = pull_mdm_snapshot(pool, &url, &state.internal_event_secret).await?;
    Ok(Json(ApiResponse::ok(summary)))
}
