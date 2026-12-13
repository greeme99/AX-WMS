// 12개 거점(공장 7 ↔ 해외 판매법인 5) 사간이동(STO) · 보세 · In-Transit 추적 핸들러 (G-WMS / Nexplant).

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
use wms_core::idempotency::record_audit_tx;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockTransferRow {
    pub id: Uuid,
    pub company_code: String,
    pub sto_no: String,
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub customs_doc_no: Option<String>,
    pub status: String,
    pub in_transit_at: Option<DateTime<Utc>>,
    pub received_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTransferLineInput {
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub quantity: Decimal,
    pub uom: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTransferRequest {
    pub sto_no: String,
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub customs_doc_no: Option<String>,
    pub lines: Vec<CreateTransferLineInput>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveTransferRequest {
    pub target_location_id: Uuid,
}

pub async fn list_transfers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<StockTransferRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<StockTransferRow> = sqlx::query_as(
        "SELECT id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no, \
                status, in_transit_at, received_at \
         FROM wms.stock_transfers WHERE company_code = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list stock transfers"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn create_transfer(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateTransferRequest>,
) -> Result<(StatusCode, Json<ApiResponse<StockTransferRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.from_warehouse_id == req.to_warehouse_id {
        return Err(ProblemDetails::bad_request(
            "from_warehouse_id and to_warehouse_id must differ",
        ));
    }
    if req.lines.is_empty() {
        return Err(ProblemDetails::bad_request("transfer lines cannot be empty"));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let id = Uuid::new_v4();
    let row: StockTransferRow = sqlx::query_as(
        "INSERT INTO wms.stock_transfers (id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no, status, in_transit_at, received_at",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .bind(req.sto_no.trim())
    .bind(req.from_warehouse_id)
    .bind(req.to_warehouse_id)
    .bind(&req.customs_doc_no)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("sto_no already exists"))?;

    for line in &req.lines {
        if line.quantity <= Decimal::ZERO {
            return Err(ProblemDetails::bad_request("transfer quantity must be positive"));
        }
        sqlx::query(
            "INSERT INTO wms.stock_transfer_lines (id, transfer_id, item_id, lot_no, quantity, uom) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(id)
        .bind(line.item_id)
        .bind(line.lot_no.trim())
        .bind(line.quantity)
        .bind(line.uom.trim())
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to insert transfer line"))?;
    }

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit transfer"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

/// 사간이동 출고 확정 (`FOR UPDATE` 재고 차감 → `IN_TRANSIT` + Outbox `com.ax.wms.sto.dispatched.v1`).
pub async fn dispatch_transfer(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<StockTransferRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let sto: Option<StockTransferRow> = sqlx::query_as(
        "SELECT id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no, \
                status, in_transit_at, received_at \
         FROM wms.stock_transfers WHERE id = $1 AND company_code = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock transfer"))?;

    let sto = sto.ok_or_else(|| ProblemDetails::bad_request("transfer not found"))?;
    if sto.status != "DRAFT" {
        return Err(ProblemDetails::conflict("transfer can only be dispatched from DRAFT"));
    }

    let lines: Vec<(Uuid, String, Decimal, String)> = sqlx::query_as(
        "SELECT item_id, lot_no, quantity, uom FROM wms.stock_transfer_lines \
         WHERE transfer_id = $1 ORDER BY item_id, lot_no",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load transfer lines"))?;

    for (item_id, lot_no, qty, uom) in lines {
        let balances: Vec<(Uuid, Uuid, Decimal, Decimal, Decimal, i32)> = sqlx::query_as(
            "SELECT id, location_id, on_hand, allocated, hold, version FROM wms.stock_balances \
             WHERE warehouse_id = $1 AND item_id = $2 AND lot_no = $3 AND uom = $4 \
               AND (on_hand - allocated - hold) > 0 \
             ORDER BY location_id FOR UPDATE",
        )
        .bind(sto.from_warehouse_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to lock source stock"))?;

        let mut remaining = qty;
        for (bal_id, loc_id, on_hand, allocated, hold, ver) in balances {
            if remaining <= Decimal::ZERO {
                break;
            }
            let avail = on_hand - allocated - hold;
            let take = remaining.min(avail);
            if take <= Decimal::ZERO {
                continue;
            }
            let next_on_hand = on_hand - take;
            sqlx::query(
                "UPDATE wms.stock_balances SET on_hand = $1, version = version + 1, updated_at = NOW() \
                 WHERE id = $2 AND version = $3",
            )
            .bind(next_on_hand)
            .bind(bal_id)
            .bind(ver)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::conflict("concurrent stock conflict during STO dispatch"))?;

            sqlx::query(
                "INSERT INTO wms.stock_ledger_entries \
                 (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, 'STO_OUT', $7, $8, 'STO', $9)",
            )
            .bind(Uuid::new_v4())
            .bind(sto.from_warehouse_id)
            .bind(loc_id)
            .bind(item_id)
            .bind(&lot_no)
            .bind(&uom)
            .bind(-take)
            .bind(next_on_hand)
            .bind(sto.id)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to append STO_OUT ledger"))?;

            remaining -= take;
        }

        if remaining > Decimal::ZERO {
            return Err(ProblemDetails::unprocessable(
                "insufficient available stock in source warehouse for STO",
            ));
        }
    }

    let dispatched: StockTransferRow = sqlx::query_as(
        "UPDATE wms.stock_transfers SET status = 'IN_TRANSIT', in_transit_at = NOW() \
         WHERE id = $1 \
         RETURNING id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no, status, in_transit_at, received_at",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to mark transfer IN_TRANSIT"))?;

    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.sto.dispatched.v1",
        Some(dispatched.sto_no.clone()),
        &serde_json::json!({
            "transferId": dispatched.id,
            "stoNo": dispatched.sto_no,
            "companyCode": dispatched.company_code,
            "fromWarehouseId": dispatched.from_warehouse_id,
            "toWarehouseId": dispatched.to_warehouse_id,
            "customsDocNo": dispatched.customs_doc_no,
        }),
    )
    .await?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "STO_DISPATCHED",
        "stock_transfer",
        Some(&dispatched.id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit STO dispatch"))?;

    Ok(Json(ApiResponse::ok(dispatched)))
}

/// 사간이동 도착 입고 확정 (`IN_TRANSIT` → `RECEIVED` + 도착 창고 재고 증가 + `STO_IN` Ledger).
pub async fn receive_transfer(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ReceiveTransferRequest>,
) -> Result<Json<ApiResponse<StockTransferRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let sto: Option<StockTransferRow> = sqlx::query_as(
        "SELECT id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no, \
                status, in_transit_at, received_at \
         FROM wms.stock_transfers WHERE id = $1 AND company_code = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock transfer"))?;

    let sto = sto.ok_or_else(|| ProblemDetails::bad_request("transfer not found"))?;
    if sto.status != "IN_TRANSIT" {
        return Err(ProblemDetails::conflict("transfer must be IN_TRANSIT to receive"));
    }

    let valid_loc: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM wms.locations WHERE id = $1 AND warehouse_id = $2",
    )
    .bind(req.target_location_id)
    .bind(sto.to_warehouse_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to verify target location"))?;
    if valid_loc.is_none() {
        return Err(ProblemDetails::bad_request(
            "target_location_id does not belong to destination warehouse",
        ));
    }

    let lines: Vec<(Uuid, String, Decimal, String)> = sqlx::query_as(
        "SELECT item_id, lot_no, quantity, uom FROM wms.stock_transfer_lines \
         WHERE transfer_id = $1 ORDER BY item_id, lot_no",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load transfer lines"))?;

    for (item_id, lot_no, qty, uom) in lines {
        let balance_after: Decimal = sqlx::query_scalar(
            "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (warehouse_id, location_id, item_id, lot_no, uom) \
             DO UPDATE SET on_hand = wms.stock_balances.on_hand + EXCLUDED.on_hand, \
                           version = wms.stock_balances.version + 1, updated_at = NOW() \
             RETURNING on_hand",
        )
        .bind(Uuid::new_v4())
        .bind(sto.to_warehouse_id)
        .bind(req.target_location_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .bind(qty)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to upsert destination stock"))?;

        sqlx::query(
            "INSERT INTO wms.stock_ledger_entries \
             (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'STO_IN', $7, $8, 'STO', $9)",
        )
        .bind(Uuid::new_v4())
        .bind(sto.to_warehouse_id)
        .bind(req.target_location_id)
        .bind(item_id)
        .bind(&lot_no)
        .bind(&uom)
        .bind(qty)
        .bind(balance_after)
        .bind(sto.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to append STO_IN ledger"))?;
    }

    let received: StockTransferRow = sqlx::query_as(
        "UPDATE wms.stock_transfers SET status = 'RECEIVED', received_at = NOW() \
         WHERE id = $1 \
         RETURNING id, company_code, sto_no, from_warehouse_id, to_warehouse_id, customs_doc_no, status, in_transit_at, received_at",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to mark transfer RECEIVED"))?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "STO_RECEIVED",
        "stock_transfer",
        Some(&received.id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit STO receipt"))?;

    Ok(Json(ApiResponse::ok(received)))
}
