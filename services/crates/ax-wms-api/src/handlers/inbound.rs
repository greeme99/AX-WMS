// 입고 등록·확정 핸들러 (배터리 SoC 구역 검증 + Append-only Ledger + Outbox goods-receipt.recorded.v1).

use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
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
pub struct CreateGoodsReceiptLine {
    pub location_id: Uuid,
    pub item_id: Uuid,
    pub quantity: Decimal,
    pub uom: String,
    #[serde(default)]
    pub lot_no: String,
    pub soc_pct: Option<Decimal>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGoodsReceiptRequest {
    pub receipt_no: String,
    pub warehouse_id: Uuid,
    pub reference_type: String,
    pub reference_no: String,
    pub lines: Vec<CreateGoodsReceiptLine>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct GoodsReceiptRow {
    pub id: Uuid,
    pub receipt_no: String,
    pub warehouse_id: Uuid,
    pub company_code: String,
    pub reference_type: String,
    pub reference_no: String,
    pub status: String,
    pub confirmed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptLineRow {
    id: Uuid,
    location_id: Uuid,
    item_id: Uuid,
    quantity: Decimal,
    uom: String,
    lot_no: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoodsReceiptDetailResponse {
    #[serde(flatten)]
    pub receipt: GoodsReceiptRow,
    pub lines: Vec<ReceiptLineRow>,
}

pub async fn create_goods_receipt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateGoodsReceiptRequest>,
) -> Result<(StatusCode, Json<ApiResponse<serde_json::Value>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.lines.is_empty() {
        return Err(ProblemDetails::bad_request("at least one receipt line is required"));
    }
    for line in &req.lines {
        if line.quantity <= Decimal::ZERO {
            return Err(ProblemDetails::bad_request("line quantity must be positive"));
        }
    }

    let idem_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let req_hash = hash_payload(&req)?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(&ctx.sub, &ctx.company_code, "POST:/goods-receipts", key);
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

    // 배터리 SoC 등 위험물 구역 제한 선행 검증
    for line in &req.lines {
        let max_soc: Option<Option<Decimal>> = sqlx::query_scalar(
            "SELECT max_soc_pct FROM wms.locations WHERE id = $1 AND warehouse_id = $2",
        )
        .bind(line.location_id)
        .bind(req.warehouse_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to verify location"))?;

        let max_soc = max_soc.ok_or_else(|| ProblemDetails::bad_request("location not found in warehouse"))?;
        validate_hazmat_putaway(line.soc_pct, max_soc).map_err(ProblemDetails::unprocessable)?;
    }

    let receipt_id = Uuid::new_v4();
    let row: GoodsReceiptRow = sqlx::query_as(
        "INSERT INTO wms.goods_receipts (id, receipt_no, warehouse_id, company_code, reference_type, reference_no) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id, receipt_no, warehouse_id, company_code, reference_type, reference_no, status, confirmed_at",
    )
    .bind(receipt_id)
    .bind(req.receipt_no.trim())
    .bind(req.warehouse_id)
    .bind(&ctx.company_code)
    .bind(req.reference_type.trim())
    .bind(req.reference_no.trim())
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("receipt_no already exists"))?;

    for line in &req.lines {
        sqlx::query(
            "INSERT INTO wms.goods_receipt_lines (id, goods_receipt_id, location_id, item_id, quantity, uom, lot_no) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(receipt_id)
        .bind(line.location_id)
        .bind(line.item_id)
        .bind(line.quantity)
        .bind(line.uom.trim())
        .bind(line.lot_no.trim())
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to insert receipt line"))?;
    }

    let response = serde_json::to_value(&row)
        .map_err(|_| ProblemDetails::internal("failed to serialize receipt"))?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(&ctx.sub, &ctx.company_code, "POST:/goods-receipts", key);
        save_idempotency_tx(&mut tx, &scope, &req_hash, 201, &response).await?;
    }

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "GOODS_RECEIPT_CREATED",
        "goods_receipt",
        Some(&receipt_id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit goods receipt"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(response))))
}

pub async fn get_goods_receipt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<GoodsReceiptDetailResponse>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let row: Option<GoodsReceiptRow> = sqlx::query_as(
        "SELECT id, receipt_no, warehouse_id, company_code, reference_type, reference_no, status, confirmed_at \
         FROM wms.goods_receipts WHERE id = $1 AND company_code = $2",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to fetch goods receipt"))?;

    let receipt = row.ok_or_else(|| ProblemDetails::bad_request("goods receipt not found"))?;
    let lines: Vec<ReceiptLineRow> = sqlx::query_as(
        "SELECT id, location_id, item_id, quantity, uom, lot_no \
         FROM wms.goods_receipt_lines WHERE goods_receipt_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load goods receipt lines"))?;

    Ok(Json(ApiResponse::ok(GoodsReceiptDetailResponse {
        receipt,
        lines,
    })))
}

pub async fn confirm_goods_receipt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<GoodsReceiptRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let receipt: Option<GoodsReceiptRow> = sqlx::query_as(
        "SELECT id, receipt_no, warehouse_id, company_code, reference_type, reference_no, status, confirmed_at \
         FROM wms.goods_receipts WHERE id = $1 AND company_code = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock goods receipt"))?;

    let receipt = receipt.ok_or_else(|| ProblemDetails::bad_request("goods receipt not found"))?;
    if receipt.status == "CONFIRMED" {
        return Err(ProblemDetails::conflict("goods receipt already confirmed"));
    }

    let lines: Vec<ReceiptLineRow> = sqlx::query_as(
        "SELECT id, location_id, item_id, quantity, uom, lot_no \
         FROM wms.goods_receipt_lines WHERE goods_receipt_id = $1 \
         ORDER BY location_id, item_id, lot_no",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load receipt lines"))?;

    for line in &lines {
        let balance_after: Decimal = sqlx::query_scalar(
            "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (warehouse_id, location_id, item_id, lot_no, uom) \
             DO UPDATE SET on_hand = wms.stock_balances.on_hand + EXCLUDED.on_hand, \
                           version = wms.stock_balances.version + 1, \
                           updated_at = NOW() \
             RETURNING on_hand",
        )
        .bind(Uuid::new_v4())
        .bind(receipt.warehouse_id)
        .bind(line.location_id)
        .bind(line.item_id)
        .bind(&line.lot_no)
        .bind(&line.uom)
        .bind(line.quantity)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to update stock balance"))?;

        sqlx::query(
            "INSERT INTO wms.stock_ledger_entries \
             (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id, reference_line_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'GOODS_RECEIPT', $7, $8, $9, $10, $11)",
        )
        .bind(Uuid::new_v4())
        .bind(receipt.warehouse_id)
        .bind(line.location_id)
        .bind(line.item_id)
        .bind(&line.lot_no)
        .bind(&line.uom)
        .bind(line.quantity)
        .bind(balance_after)
        .bind(&receipt.reference_type)
        .bind(receipt.id)
        .bind(line.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to append stock ledger"))?;
    }

    let confirmed: GoodsReceiptRow = sqlx::query_as(
        "UPDATE wms.goods_receipts SET status = 'CONFIRMED', confirmed_at = NOW() \
         WHERE id = $1 \
         RETURNING id, receipt_no, warehouse_id, company_code, reference_type, reference_no, status, confirmed_at",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to confirm goods receipt"))?;

    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.goods-receipt.recorded.v1",
        Some(confirmed.receipt_no.clone()),
        &serde_json::json!({
            "receiptId": confirmed.id,
            "receiptNo": confirmed.receipt_no,
            "companyCode": confirmed.company_code,
            "warehouseId": confirmed.warehouse_id,
            "refType": confirmed.reference_type,
            "refDoc": confirmed.reference_no,
        }),
    )
    .await?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "GOODS_RECEIPT_CONFIRMED",
        "goods_receipt",
        Some(&confirmed.id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit confirmation"))?;

    Ok(Json(ApiResponse::ok(confirmed)))
}

/// 입고 목록 조회 (`GET /api/v1/goods-receipts`).
pub async fn list_goods_receipts(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<GoodsReceiptRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<GoodsReceiptRow> = sqlx::query_as(
        "SELECT id, receipt_no, warehouse_id, company_code, reference_type, reference_no, status, confirmed_at \
         FROM wms.goods_receipts WHERE company_code = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list goods receipts"))?;

    Ok(Json(ApiResponse::ok(rows)))
}
