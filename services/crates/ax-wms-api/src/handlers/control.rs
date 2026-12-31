// 재고실사(Cycle Count) 등록 및 wms:approver 승인조정 + Outbox stock.adjusted.v1 발행 핸들러.

use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::events::insert_outbox_tx;
use wms_core::idempotency::record_audit_tx;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CycleCountLineInput {
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub uom: String,
    pub counted_qty: Decimal,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCycleCountRequest {
    pub count_no: String,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub lines: Vec<CycleCountLineInput>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CycleCountRow {
    pub id: Uuid,
    pub count_no: String,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub company_code: String,
    pub status: String,
}

pub async fn create_cycle_count(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateCycleCountRequest>,
) -> Result<(StatusCode, Json<ApiResponse<CycleCountRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.lines.is_empty() {
        return Err(ProblemDetails::bad_request("cycle count lines cannot be empty"));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let id = Uuid::new_v4();
    let row: CycleCountRow = sqlx::query_as(
        "INSERT INTO wms.cycle_counts (id, count_no, warehouse_id, location_id, company_code, counted_at, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         RETURNING id, count_no, warehouse_id, location_id, company_code, status",
    )
    .bind(id)
    .bind(req.count_no.trim())
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(&ctx.company_code)
    .bind(Utc::now())
    .bind(&ctx.sub)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("count_no already exists"))?;

    for line in &req.lines {
        if line.counted_qty < Decimal::ZERO {
            return Err(ProblemDetails::bad_request("counted_qty cannot be negative"));
        }
        let sys_qty: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(on_hand, 0) FROM wms.stock_balances \
             WHERE warehouse_id = $1 AND location_id = $2 AND item_id = $3 AND lot_no = $4 AND uom = $5",
        )
        .bind(req.warehouse_id)
        .bind(req.location_id)
        .bind(line.item_id)
        .bind(line.lot_no.trim())
        .bind(line.uom.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to read system stock"))?
        .unwrap_or(Decimal::ZERO);

        sqlx::query(
            "INSERT INTO wms.cycle_count_lines (id, cycle_count_id, item_id, lot_no, uom, system_qty, counted_qty) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(id)
        .bind(line.item_id)
        .bind(line.lot_no.trim())
        .bind(line.uom.trim())
        .bind(sys_qty)
        .bind(line.counted_qty)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to insert cycle count line"))?;
    }

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit cycle count"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

/// 실사 승인 및 차이분 재고조정 확정 (`wms:approver` 이상 필수).
pub async fn approve_cycle_count(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<CycleCountRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Approver, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let cc: Option<CycleCountRow> = sqlx::query_as(
        "SELECT id, count_no, warehouse_id, location_id, company_code, status \
         FROM wms.cycle_counts WHERE id = $1 AND company_code = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock cycle count"))?;

    let cc = cc.ok_or_else(|| ProblemDetails::bad_request("cycle count not found"))?;
    if cc.status == "POSTED" {
        return Err(ProblemDetails::conflict("cycle count already approved and posted"));
    }

    let lines: Vec<(Uuid, String, String, Decimal, Decimal)> = sqlx::query_as(
        "SELECT item_id, lot_no, uom, system_qty, counted_qty \
         FROM wms.cycle_count_lines WHERE cycle_count_id = $1 ORDER BY item_id, lot_no",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load cycle count lines"))?;

    for (item_id, lot_no, uom, _sys_qty, counted_qty) in lines {
        let cur: Option<(Uuid, Decimal, Decimal, Decimal, i32)> = sqlx::query_as(
            "SELECT id, on_hand, allocated, hold, version FROM wms.stock_balances \
             WHERE warehouse_id = $1 AND location_id = $2 AND item_id = $3 AND lot_no = $4 AND uom = $5 \
             FOR UPDATE",
        )
        .bind(cc.warehouse_id)
        .bind(cc.location_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to lock stock balance"))?;

        let (qty_before, allocated, hold) = match cur {
            Some((_bid, on_hand, alloc, h, _v)) => (on_hand, alloc, h),
            None => (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO),
        };
        if counted_qty < allocated + hold {
            return Err(ProblemDetails::unprocessable(
                "counted quantity cannot be less than allocated + hold",
            ));
        }
        let delta = counted_qty - qty_before;
        if delta == Decimal::ZERO {
            continue;
        }

        sqlx::query(
            "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (warehouse_id, location_id, item_id, lot_no, uom) \
             DO UPDATE SET on_hand = $7, version = wms.stock_balances.version + 1, updated_at = NOW()",
        )
        .bind(Uuid::new_v4())
        .bind(cc.warehouse_id)
        .bind(cc.location_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .bind(counted_qty)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to adjust stock balance"))?;

        let adj_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO wms.stock_adjustments \
             (id, warehouse_id, location_id, item_id, lot_no, uom, delta, qty_before, qty_after, reason, cycle_count_id, approved_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'CYCLE_COUNT_APPROVAL', $10, $11)",
        )
        .bind(adj_id)
        .bind(cc.warehouse_id)
        .bind(cc.location_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .bind(delta)
        .bind(qty_before)
        .bind(counted_qty)
        .bind(cc.id)
        .bind(&ctx.sub)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to insert stock adjustment"))?;

        sqlx::query(
            "INSERT INTO wms.stock_ledger_entries \
             (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'ADJUSTMENT', $7, $8, 'CYCLE_COUNT', $9)",
        )
        .bind(Uuid::new_v4())
        .bind(cc.warehouse_id)
        .bind(cc.location_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .bind(delta)
        .bind(counted_qty)
        .bind(cc.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to append adjustment ledger"))?;

        insert_outbox_tx(
            &mut tx,
            "com.ax.wms.stock.adjusted.v1",
            Some(cc.count_no.clone()),
            &serde_json::json!({
                "adjustmentId": adj_id,
                "cycleCountId": cc.id,
                "companyCode": cc.company_code,
                "warehouseId": cc.warehouse_id,
                "itemId": item_id,
                "delta": delta,
                "qtyAfter": counted_qty,
            }),
        )
        .await?;
    }

    let posted: CycleCountRow = sqlx::query_as(
        "UPDATE wms.cycle_counts \
         SET status = 'POSTED', approved_by = $2, approved_at = NOW(), posted_at = NOW() \
         WHERE id = $1 \
         RETURNING id, count_no, warehouse_id, location_id, company_code, status",
    )
    .bind(id)
    .bind(&ctx.sub)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to mark cycle count posted"))?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "CYCLE_COUNT_APPROVED",
        "cycle_count",
        Some(&posted.id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit cycle count approval"))?;

    Ok(Json(ApiResponse::ok(posted)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectAdjustmentRequest {
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub uom: String,
    pub delta: Decimal,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectAdjustmentResponse {
    pub adjustment_id: Uuid,
    pub qty_before: Decimal,
    pub delta: Decimal,
    pub qty_after: Decimal,
}

/// 직접 재고조정 (`POST /api/v1/adjustments`, `wms:approver` 이상 필수, 음수재고 차단).
pub async fn create_direct_adjustment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<DirectAdjustmentRequest>,
) -> Result<(StatusCode, Json<ApiResponse<DirectAdjustmentResponse>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Approver, true).await?;
    let pool = state.require_pool()?;

    if req.delta == Decimal::ZERO {
        return Err(ProblemDetails::bad_request("delta cannot be zero"));
    }
    if req.reason.trim().is_empty() {
        return Err(ProblemDetails::bad_request("reason is required"));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let wh_ok: Option<String> =
        sqlx::query_scalar("SELECT company_code FROM wms.warehouses WHERE id = $1")
            .bind(req.warehouse_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to verify warehouse"))?;
    let wh_company = wh_ok.ok_or_else(|| ProblemDetails::bad_request("warehouse not found"))?;
    ctx.require_company(&wh_company)?;

    let cur: Option<(Uuid, Decimal, Decimal, Decimal, i32)> = sqlx::query_as(
        "SELECT id, on_hand, allocated, hold, version FROM wms.stock_balances \
         WHERE warehouse_id = $1 AND location_id = $2 AND item_id = $3 AND lot_no = $4 AND uom = $5 \
         FOR UPDATE",
    )
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock stock balance"))?;

    let (qty_before, allocated, hold) = match cur {
        Some((_id, oh, alloc, h, _v)) => (oh, alloc, h),
        None => (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO),
    };
    let qty_after = qty_before + req.delta;
    if qty_after < Decimal::ZERO || qty_after < allocated + hold {
        return Err(ProblemDetails::unprocessable(
            "adjustment would result in negative available stock",
        ));
    }

    sqlx::query(
        "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (warehouse_id, location_id, item_id, lot_no, uom) \
         DO UPDATE SET on_hand = $7, version = wms.stock_balances.version + 1, updated_at = NOW()",
    )
    .bind(Uuid::new_v4())
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .bind(qty_after)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to update stock balance"))?;

    let adj_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO wms.stock_adjustments \
         (id, warehouse_id, location_id, item_id, lot_no, uom, delta, qty_before, qty_after, reason, approved_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(adj_id)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .bind(req.delta)
    .bind(qty_before)
    .bind(qty_after)
    .bind(req.reason.trim())
    .bind(&ctx.sub)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to insert stock adjustment"))?;

    sqlx::query(
        "INSERT INTO wms.stock_ledger_entries \
         (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
         VALUES ($1, $2, $3, $4, $5, $6, 'DIRECT_ADJUSTMENT', $7, $8, 'ADJUSTMENT', $9)",
    )
    .bind(Uuid::new_v4())
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .bind(req.delta)
    .bind(qty_after)
    .bind(adj_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to append adjustment ledger"))?;

    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.stock.adjusted.v1",
        Some(adj_id.to_string()),
        &serde_json::json!({
            "adjustmentId": adj_id,
            "companyCode": ctx.company_code,
            "warehouseId": req.warehouse_id,
            "locationId": req.location_id,
            "itemId": req.item_id,
            "delta": req.delta,
            "qtyAfter": qty_after,
            "reason": req.reason.trim(),
        }),
    )
    .await?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "DIRECT_ADJUSTMENT_POSTED",
        "stock_adjustment",
        Some(&adj_id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit direct adjustment"))?;

    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::ok(DirectAdjustmentResponse {
            adjustment_id: adj_id,
            qty_before,
            delta: req.delta,
            qty_after,
        })),
    ))
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogRow {
    pub id: Uuid,
    pub actor_id: String,
    pub action: String,
    pub resource: String,
    pub resource_id: Option<String>,
    pub company_code: String,
    pub created_at: chrono::DateTime<Utc>,
}

/// 재고실사 목록 조회 (`GET /api/v1/cycle-counts`).
pub async fn list_cycle_counts(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<CycleCountRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<CycleCountRow> = sqlx::query_as(
        "SELECT id, count_no, warehouse_id, location_id, company_code, status \
         FROM wms.cycle_counts WHERE company_code = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list cycle counts"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

/// 감사 로그 조회 (`GET /api/v1/audit-logs`, `wms:viewer` 또는 `platform:auditor`).
pub async fn list_audit_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<AuditLogRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<AuditLogRow> = sqlx::query_as(
        "SELECT id, actor_id, action, resource, resource_id, company_code, created_at \
         FROM wms.audit_logs WHERE company_code = $1 ORDER BY created_at DESC LIMIT 200",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list audit logs"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OutboxDlqRow {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub event_type: String,
    pub source: String,
    pub attempts: i32,
    pub created_at: chrono::DateTime<Utc>,
}

/// Outbox 재시도 초과(DLQ, `attempts >= 10`) 목록 조회 (`GET /api/v1/outbox/dlq`, `wms:admin`).
pub async fn list_outbox_dlq(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<OutboxDlqRow>>>, ProblemDetails> {
    state.authenticate(&headers, WmsRole::Admin, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<OutboxDlqRow> = sqlx::query_as(
        "SELECT id, type AS event_type, source, attempts, created_at \
         FROM wms.outbox WHERE published_at IS NULL AND attempts >= 10 \
         ORDER BY created_at DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list outbox DLQ"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

/// Outbox DLQ 단건 재처리 초기화 (`POST /api/v1/outbox/:id/retry`, `wms:admin`).
pub async fn retry_outbox_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<serde_json::Value>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Admin, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let updated = sqlx::query(
        "UPDATE wms.outbox SET attempts = 0, next_retry_at = NULL WHERE id = $1 AND published_at IS NULL",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to reset outbox attempts"))?;

    if updated.rows_affected() == 0 {
        return Err(ProblemDetails::bad_request(
            "pending outbox event not found",
        ));
    }

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "OUTBOX_DLQ_RETRIED",
        "outbox",
        Some(&id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit outbox retry"))?;

    Ok(Json(ApiResponse::ok(serde_json::json!({
        "id": id,
        "attempts": 0,
        "status": "QUEUED"
    }))))
}
