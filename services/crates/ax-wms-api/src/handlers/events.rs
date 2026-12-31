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
    apply_mdm_item_deactivated, apply_mdm_item_upsert, apply_mdm_partner_upsert,
    apply_mdm_plant_upsert, pull_mdm_snapshot, MdmItemDeactivated, MdmItemUpsert,
    MdmPartnerUpsert, MdmPlantUpsert, SnapshotPullSummary, SyncDecision,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErpShipmentInstructionLine {
    #[serde(alias = "lineId")]
    pub source_line_id: Uuid,
    pub sales_order_line_id: Uuid,
    pub item_id: Uuid,
    #[serde(alias = "quantity")]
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
    #[serde(default = "default_ver", alias = "version")]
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

/// QMS 품질 보류/해제 페이로드 (`ADR-016` 소비-only: QMS가 판정 Owner, WMS는 Hold 실행).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QmsQualityHoldPayload {
    pub company_code: String,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub uom: String,
    pub quantity: Decimal,
    pub qms_case_id: Uuid,
}

/// QMS 품질 Hold 실행 (`POST /api/v1/internal/events/qms-hold-placed`).
pub async fn qms_hold_placed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<QmsQualityHoldPayload>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    apply_qms_hold_delta(state, headers, event, true).await
}

/// QMS 품질 Hold 해제 (`POST /api/v1/internal/events/qms-hold-released`).
pub async fn qms_hold_released(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<QmsQualityHoldPayload>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    apply_qms_hold_delta(state, headers, event, false).await
}

async fn apply_qms_hold_delta(
    state: AppState,
    headers: HeaderMap,
    event: CloudEvent<QmsQualityHoldPayload>,
    is_place: bool,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    if event.data.quantity <= Decimal::ZERO {
        return Err(ProblemDetails::bad_request("hold quantity must be positive"));
    }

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
    .bind(event.data.qms_case_id.to_string())
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(Json(ApiResponse::ok(SyncDecision::NoopDuplicateEvent)));
    }

    let bal: Option<(Uuid, Decimal, Decimal, Decimal, i32)> = sqlx::query_as(
        "SELECT b.id, b.on_hand, b.allocated, b.hold, b.version \
         FROM wms.stock_balances b \
         JOIN wms.warehouses w ON w.id = b.warehouse_id \
         WHERE w.company_code = $1 AND b.warehouse_id = $2 AND b.location_id = $3 \
           AND b.item_id = $4 AND b.lot_no = $5 AND b.uom = $6 \
         FOR UPDATE OF b",
    )
    .bind(&event.data.company_code)
    .bind(event.data.warehouse_id)
    .bind(event.data.location_id)
    .bind(event.data.item_id)
    .bind(event.data.lot_no.trim())
    .bind(event.data.uom.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock stock balance"))?;

    let (bal_id, on_hand, allocated, hold, ver) =
        bal.ok_or_else(|| ProblemDetails::bad_request("target stock balance not found"))?;

    let (next_hold, movement_type, ledger_qty) = if is_place {
        let available = on_hand - allocated - hold;
        if available < event.data.quantity {
            return Err(ProblemDetails::unprocessable(
                "insufficient available stock for quality hold",
            ));
        }
        (hold + event.data.quantity, "QUALITY_HOLD", -event.data.quantity)
    } else {
        if hold < event.data.quantity {
            return Err(ProblemDetails::unprocessable(
                "release quantity exceeds current hold quantity",
            ));
        }
        (hold - event.data.quantity, "QUALITY_RELEASE", event.data.quantity)
    };

    sqlx::query(
        "UPDATE wms.stock_balances SET hold = $1, version = version + 1, updated_at = NOW() \
         WHERE id = $2 AND version = $3",
    )
    .bind(next_hold)
    .bind(bal_id)
    .bind(ver)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("stock balance version conflict"))?;

    sqlx::query(
        "INSERT INTO wms.stock_ledger_entries \
         (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'QMS_HOLD', $10)",
    )
    .bind(Uuid::new_v4())
    .bind(event.data.warehouse_id)
    .bind(event.data.location_id)
    .bind(event.data.item_id)
    .bind(event.data.lot_no.trim())
    .bind(event.data.uom.trim())
    .bind(movement_type)
    .bind(ledger_qty)
    .bind(on_hand)
    .bind(event.data.qms_case_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to append quality hold ledger"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit quality hold"))?;

    Ok(Json(ApiResponse::ok(SyncDecision::Applied)))
}

/// AX-EHS 유해화학물질 규제 변경 이벤트 페이로드 (`com.ax.ehs.chemical.regulated.v1`).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EhsChemicalRegulatedPayload {
    pub company_code: String,
    pub item_id: Uuid,
    pub cas_no: Option<String>,
    pub ghs_codes: Vec<String>,
    #[serde(default)]
    pub hazmat_flag: bool,
    pub max_soc_pct: Option<Decimal>,
    #[serde(default)]
    pub regulations: serde_json::Value,
}

/// AX-EHS 유해화학물질 규제 판정 소비 (`POST /api/v1/internal/events/ehs-chemical-regulated`).
pub async fn ehs_chemical_regulated(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<EhsChemicalRegulatedPayload>>,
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
    .bind(event.data.item_id.to_string())
    .bind(&payload_hash)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to record processed event"))?;

    if inserted.rows_affected() == 0 {
        tx.commit().await.ok();
        return Ok(Json(ApiResponse::ok(SyncDecision::NoopDuplicateEvent)));
    }

    let rules = serde_json::json!({
        "ehs": {
            "casNo": event.data.cas_no,
            "ghsCodes": event.data.ghs_codes,
            "maxSocPct": event.data.max_soc_pct,
            "regulations": event.data.regulations,
        }
    });

    sqlx::query(
        "INSERT INTO wms.item_wms_profiles (item_id, company_code, hazmat_flag, storage_rules) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (item_id) DO UPDATE SET \
         hazmat_flag = EXCLUDED.hazmat_flag, \
         storage_rules = wms.item_wms_profiles.storage_rules || EXCLUDED.storage_rules, \
         updated_at = NOW()",
    )
    .bind(event.data.item_id)
    .bind(&event.data.company_code)
    .bind(event.data.hazmat_flag)
    .bind(rules)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to apply EHS chemical regulation"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit EHS chemical regulation"))?;

    Ok(Json(ApiResponse::ok(SyncDecision::Applied)))
}

/// MDM 거래처 생성/갱신 이벤트 수신 (`POST /api/v1/internal/events/mdm-partner-upserted`).
pub async fn mdm_partner_upserted(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<CloudEvent<MdmPartnerUpsert>>,
) -> Result<Json<ApiResponse<SyncDecision>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;
    let decision = apply_mdm_partner_upsert(
        pool,
        event.id,
        &event.event_type,
        &event.source,
        &event.data,
    )
    .await?;
    Ok(Json(ApiResponse::ok(decision)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ax-erp-worker가 실제로 보내는 필드명(lineId/quantity/version) 계약 회귀 테스트.
    #[test]
    fn accepts_erp_shipment_instruction_contract() {
        let line_id = Uuid::new_v4();
        let e: CloudEvent<ErpShipmentInstructionIssued> =
            serde_json::from_value(serde_json::json!({
                "specversion": "1.0", "id": Uuid::new_v4(), "source": "ax-erp", "time": "2026-12-30T00:00:00Z",
                "type": "com.ax.erp.shipment-instruction.issued.v1",
                "data": {
                    "shipmentInstructionId": Uuid::new_v4(), "shipmentInstructionNo": "SI-1",
                    "version": 2, "companyCode": "AX", "warehouseCode": "WH-FG-01",
                    "salesOrderId": Uuid::new_v4(), "requestedShipAt": "2026-12-30T00:00:00Z",
                    "lines": [{"lineId": line_id, "salesOrderLineId": Uuid::new_v4(),
                        "itemId": Uuid::new_v4(), "quantity": "5.000", "uom": "EA", "lotPolicy": "NONE"}]
                }
            }))
            .unwrap();
        assert_eq!(e.data.source_version, 2);
        assert_eq!(e.data.lines[0].source_line_id, line_id);
        assert_eq!(e.data.lines[0].instructed_qty, Decimal::new(5, 0));
    }
}
