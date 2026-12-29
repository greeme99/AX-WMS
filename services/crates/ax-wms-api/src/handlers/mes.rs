// MES Custody Point 연계 핸들러 (ADR-016: 원자재 창고출고→MES 인수, 완제품 생산완료→WMS 입고).

use crate::state::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::events::insert_outbox_tx;
use wms_core::idempotency::{
    build_idempotency_scope, check_idempotency, hash_payload, record_audit_tx, save_idempotency_tx,
    IdempotencyLookup,
};
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_domain::validate_hazmat_putaway;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MesMaterialIssueRequest {
    #[serde(default = "default_company")]
    pub company_code: String,
    pub work_order_id: Uuid,
    pub work_order_no: String,
    pub operation_code: Option<String>,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub quantity: Decimal,
    pub uom: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MesMaterialIssueResponse {
    pub ledger_id: Uuid,
    pub work_order_id: Uuid,
    pub work_order_no: String,
    pub issued_qty: Decimal,
    pub balance_after: Decimal,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MesFinishedGoodsReceiptRequest {
    #[serde(default = "default_company")]
    pub company_code: String,
    pub work_order_id: Uuid,
    pub work_order_no: String,
    pub production_lot_no: String,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    pub quantity: Decimal,
    pub uom: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub udi_code: Option<String>,
    pub soc_pct: Option<Decimal>,
    #[serde(default = "default_json_obj")]
    pub attributes: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MesFinishedGoodsReceiptResponse {
    pub ledger_id: Uuid,
    pub work_order_id: Uuid,
    pub production_lot_no: String,
    pub received_qty: Decimal,
    pub balance_after: Decimal,
}

fn default_company() -> String {
    "AX".into()
}

fn default_json_obj() -> Value {
    serde_json::json!({})
}

/// JWT(`wms:operator`) 또는 내부 서비스 시크릿(`X-Internal-Event-Secret`) 인증을 해석한다.
async fn resolve_mes_actor(
    state: &AppState,
    headers: &HeaderMap,
    fallback_company: &str,
) -> Result<(String, String), ProblemDetails> {
    if state.verify_internal(headers).is_ok() {
        return Ok(("mes-service".to_string(), fallback_company.to_string()));
    }
    let ctx = state.authenticate(headers, WmsRole::Operator, true).await?;
    Ok((ctx.sub, ctx.company_code))
}

/// MES 자재투입용 원자재 창고 출고 인계 (`POST /api/v1/mes/material-issues`).
pub async fn issue_material_to_mes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MesMaterialIssueRequest>,
) -> Result<(StatusCode, Json<ApiResponse<Value>>), ProblemDetails> {
    let (actor, company_code) = resolve_mes_actor(&state, &headers, &req.company_code).await?;
    let pool = state.require_pool()?;

    if req.quantity <= Decimal::ZERO {
        return Err(ProblemDetails::bad_request("quantity must be positive"));
    }

    let idem_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let req_hash = hash_payload(&req)?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(&actor, &company_code, "POST:/mes/material-issues", key);
        if let IdempotencyLookup::Replay {
            status_code,
            response,
        } = check_idempotency(pool, &scope, &req_hash).await?
        {
            let code = StatusCode::from_u16(status_code as u16).unwrap_or(StatusCode::OK);
            return Ok((code, Json(ApiResponse::ok(response))));
        }
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let bal: Option<(Uuid, Decimal, Decimal, Decimal, i32)> = sqlx::query_as(
        "SELECT b.id, b.on_hand, b.allocated, b.hold, b.version \
         FROM wms.stock_balances b \
         JOIN wms.warehouses w ON w.id = b.warehouse_id \
         WHERE w.company_code = $1 AND b.warehouse_id = $2 AND b.location_id = $3 \
           AND b.item_id = $4 AND b.lot_no = $5 AND b.uom = $6 \
         FOR UPDATE OF b",
    )
    .bind(&company_code)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock stock balance"))?;

    let (bal_id, on_hand, allocated, hold, ver) =
        bal.ok_or_else(|| ProblemDetails::unprocessable("stock balance not found for material issue"))?;

    let available = on_hand - allocated - hold;
    if available < req.quantity {
        return Err(ProblemDetails::unprocessable(
            "insufficient available stock (allocated or QMS-held stock cannot be issued to MES)",
        ));
    }

    let next_on_hand = on_hand - req.quantity;
    let updated = sqlx::query(
        "UPDATE wms.stock_balances SET on_hand = $1, version = version + 1, updated_at = NOW() \
         WHERE id = $2 AND version = $3",
    )
    .bind(next_on_hand)
    .bind(bal_id)
    .bind(ver)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("stock balance version conflict"))?;

    if updated.rows_affected() != 1 {
        return Err(ProblemDetails::conflict("optimistic lock mismatch on stock_balances"));
    }

    let ledger_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO wms.stock_ledger_entries \
         (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
         VALUES ($1, $2, $3, $4, $5, $6, 'MES_MATERIAL_ISSUE', $7, $8, 'WORK_ORDER', $9)",
    )
    .bind(ledger_id)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .bind(-req.quantity)
    .bind(next_on_hand)
    .bind(req.work_order_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to append MES material issue ledger"))?;

    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.material-issue.recorded.v1",
        Some(req.work_order_no.clone()),
        &serde_json::json!({
            "ledgerId": ledger_id,
            "companyCode": company_code,
            "workOrderId": req.work_order_id,
            "workOrderNo": req.work_order_no,
            "operationCode": req.operation_code,
            "warehouseId": req.warehouse_id,
            "locationId": req.location_id,
            "itemId": req.item_id,
            "lotNo": req.lot_no.trim(),
            "quantity": req.quantity,
            "uom": req.uom.trim(),
        }),
    )
    .await?;

    let resp = serde_json::to_value(MesMaterialIssueResponse {
        ledger_id,
        work_order_id: req.work_order_id,
        work_order_no: req.work_order_no.clone(),
        issued_qty: req.quantity,
        balance_after: next_on_hand,
    })
    .map_err(|_| ProblemDetails::internal("failed to serialize response"))?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(&actor, &company_code, "POST:/mes/material-issues", key);
        save_idempotency_tx(&mut tx, &scope, &req_hash, 201, &resp).await?;
    }

    record_audit_tx(
        &mut tx,
        &actor,
        &company_code,
        "MES_MATERIAL_ISSUED",
        "work_order",
        Some(&req.work_order_id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit MES material issue"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(resp))))
}

/// MES 생산 완제품 창고 입고 인계 (`POST /api/v1/mes/finished-goods-receipts`).
pub async fn receive_finished_goods_from_mes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MesFinishedGoodsReceiptRequest>,
) -> Result<(StatusCode, Json<ApiResponse<Value>>), ProblemDetails> {
    let (actor, company_code) = resolve_mes_actor(&state, &headers, &req.company_code).await?;
    let pool = state.require_pool()?;

    if req.quantity <= Decimal::ZERO {
        return Err(ProblemDetails::bad_request("quantity must be positive"));
    }
    if req.production_lot_no.trim().is_empty() {
        return Err(ProblemDetails::bad_request("production_lot_no is required"));
    }

    let idem_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let req_hash = hash_payload(&req)?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(
            &actor,
            &company_code,
            "POST:/mes/finished-goods-receipts",
            key,
        );
        if let IdempotencyLookup::Replay {
            status_code,
            response,
        } = check_idempotency(pool, &scope, &req_hash).await?
        {
            let code = StatusCode::from_u16(status_code as u16).unwrap_or(StatusCode::OK);
            return Ok((code, Json(ApiResponse::ok(response))));
        }
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let max_soc: Option<Option<Decimal>> = sqlx::query_scalar(
        "SELECT l.max_soc_pct FROM wms.locations l \
         JOIN wms.warehouses w ON w.id = l.warehouse_id \
         WHERE l.id = $1 AND l.warehouse_id = $2 AND w.company_code = $3",
    )
    .bind(req.location_id)
    .bind(req.warehouse_id)
    .bind(&company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to verify location"))?;

    let max_soc = max_soc.ok_or_else(|| ProblemDetails::bad_request("location not found in warehouse"))?;
    validate_hazmat_putaway(req.soc_pct, max_soc).map_err(ProblemDetails::unprocessable)?;

    // 생산 LOT 등록/갱신 (의료기기 UDI·유효기간 FEFO 연계)
    sqlx::query(
        "INSERT INTO wms.stock_lots \
         (id, company_code, warehouse_id, item_id, lot_no, manufactured_at, expires_at, udi_code, attributes) \
         VALUES ($1, $2, $3, $4, $5, NOW(), $6, $7, $8) \
         ON CONFLICT (company_code, warehouse_id, item_id, lot_no) DO UPDATE SET \
         expires_at = COALESCE(EXCLUDED.expires_at, wms.stock_lots.expires_at), \
         udi_code = COALESCE(EXCLUDED.udi_code, wms.stock_lots.udi_code), \
         attributes = wms.stock_lots.attributes || EXCLUDED.attributes",
    )
    .bind(Uuid::new_v4())
    .bind(&company_code)
    .bind(req.warehouse_id)
    .bind(req.item_id)
    .bind(req.production_lot_no.trim())
    .bind(req.expires_at)
    .bind(&req.udi_code)
    .bind(&req.attributes)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to upsert production lot"))?;

    let balance_after: Decimal = sqlx::query_scalar(
        "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (warehouse_id, location_id, item_id, lot_no, uom) \
         DO UPDATE SET on_hand = wms.stock_balances.on_hand + EXCLUDED.on_hand, \
                       version = wms.stock_balances.version + 1, updated_at = NOW() \
         RETURNING on_hand",
    )
    .bind(Uuid::new_v4())
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.production_lot_no.trim())
    .bind(req.uom.trim())
    .bind(req.quantity)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to update stock balance"))?;

    let ledger_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO wms.stock_ledger_entries \
         (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
         VALUES ($1, $2, $3, $4, $5, $6, 'MES_FG_RECEIPT', $7, $8, 'WORK_ORDER', $9)",
    )
    .bind(ledger_id)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.production_lot_no.trim())
    .bind(req.uom.trim())
    .bind(req.quantity)
    .bind(balance_after)
    .bind(req.work_order_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to append MES FG receipt ledger"))?;

    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.goods-receipt.recorded.v1",
        Some(req.work_order_no.clone()),
        &serde_json::json!({
            "ledgerId": ledger_id,
            "companyCode": company_code,
            "warehouseId": req.warehouse_id,
            "locationId": req.location_id,
            "itemId": req.item_id,
            "lotNo": req.production_lot_no.trim(),
            "quantity": req.quantity,
            "uom": req.uom.trim(),
            "refType": "WORK_ORDER",
            "refId": req.work_order_id,
            "refDoc": req.work_order_no,
        }),
    )
    .await?;

    let resp = serde_json::to_value(MesFinishedGoodsReceiptResponse {
        ledger_id,
        work_order_id: req.work_order_id,
        production_lot_no: req.production_lot_no.trim().to_string(),
        received_qty: req.quantity,
        balance_after,
    })
    .map_err(|_| ProblemDetails::internal("failed to serialize response"))?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(
            &actor,
            &company_code,
            "POST:/mes/finished-goods-receipts",
            key,
        );
        save_idempotency_tx(&mut tx, &scope, &req_hash, 201, &resp).await?;
    }

    record_audit_tx(
        &mut tx,
        &actor,
        &company_code,
        "MES_FG_RECEIVED",
        "work_order",
        Some(&req.work_order_id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit MES FG receipt"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(resp))))
}
