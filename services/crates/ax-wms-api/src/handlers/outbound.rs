// 출고(O2C) 핸들러 — 결정적 SELECT FOR UPDATE 할당 · 피킹 · 전량/부분 출고 + Outbox 발행.

use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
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
use wms_domain::StockInvariant;

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OutboundOrderRow {
    pub id: Uuid,
    pub shipment_instruction_id: Uuid,
    pub shipment_instruction_no: String,
    pub company_code: String,
    pub warehouse_code: String,
    pub sales_order_id: Uuid,
    pub requested_ship_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, FromRow)]
struct OutboundLineRow {
    id: Uuid,
    source_line_id: Uuid,
    item_id: Uuid,
    instructed_qty: Decimal,
    allocated_qty: Decimal,
    picked_qty: Decimal,
    issued_qty: Decimal,
    uom: String,
}

#[derive(Debug, FromRow)]
struct BalanceLockRow {
    id: Uuid,
    warehouse_id: Uuid,
    location_id: Uuid,
    lot_no: String,
    uom: String,
    on_hand: Decimal,
    allocated: Decimal,
    hold: Decimal,
    version: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickLineInput {
    pub outbound_line_id: Uuid,
    pub quantity: Decimal,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickRequest {
    pub lines: Vec<PickLineInput>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoodsIssueResult {
    pub outbound_order_id: Uuid,
    pub status: String,
    pub issued_total: Decimal,
    pub backorder_total: Decimal,
}

pub async fn list_outbound_orders(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<OutboundOrderRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<OutboundOrderRow> = sqlx::query_as(
        "SELECT id, shipment_instruction_id, shipment_instruction_no, company_code, \
                warehouse_code, sales_order_id, requested_ship_at, status \
         FROM wms.outbound_orders WHERE company_code = $1 ORDER BY created_at DESC LIMIT 200",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list outbound orders"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboundOrderDetailResponse {
    #[serde(flatten)]
    pub order: OutboundOrderRow,
    pub lines: Vec<ReconcileOrderLine>,
}

pub async fn get_outbound_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<OutboundOrderDetailResponse>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let row: Option<OutboundOrderRow> = sqlx::query_as(
        "SELECT id, shipment_instruction_id, shipment_instruction_no, company_code, \
                warehouse_code, sales_order_id, requested_ship_at, status \
         FROM wms.outbound_orders WHERE id = $1 AND company_code = $2",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load outbound order"))?;

    let order = row.ok_or_else(|| ProblemDetails::bad_request("outbound order not found"))?;
    let lines: Vec<ReconcileOrderLine> = sqlx::query_as(
        "SELECT id, source_line_id, sales_order_line_id, item_id, instructed_qty, \
                allocated_qty, picked_qty, issued_qty, uom, lot_policy \
         FROM wms.outbound_order_lines WHERE outbound_order_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load outbound order lines"))?;

    Ok(Json(ApiResponse::ok(OutboundOrderDetailResponse {
        order,
        lines,
    })))
}

/// 결정적 정렬 + `SELECT ... FOR UPDATE` + `version + 1` 기반 재고 할당.
pub async fn allocate_outbound_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<OutboundOrderRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let order: Option<OutboundOrderRow> = sqlx::query_as(
        "SELECT id, shipment_instruction_id, shipment_instruction_no, company_code, \
                warehouse_code, sales_order_id, requested_ship_at, status \
         FROM wms.outbound_orders WHERE id = $1 AND company_code = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock outbound order"))?;

    let order = order.ok_or_else(|| ProblemDetails::bad_request("outbound order not found"))?;
    if order.status == "CANCELLED" || order.status == "ISSUED" {
        return Err(ProblemDetails::conflict("outbound order cannot be allocated in current status"));
    }

    let warehouse_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM wms.warehouses WHERE company_code = $1 AND code = $2",
    )
    .bind(&ctx.company_code)
    .bind(&order.warehouse_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lookup warehouse"))?;
    let warehouse_id =
        warehouse_id.ok_or_else(|| ProblemDetails::bad_request("target warehouse not found"))?;

    let lines: Vec<OutboundLineRow> = sqlx::query_as(
        "SELECT id, source_line_id, item_id, instructed_qty, allocated_qty, picked_qty, issued_qty, uom \
         FROM wms.outbound_order_lines WHERE outbound_order_id = $1 ORDER BY item_id, id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load outbound lines"))?;

    let mut fully_allocated = true;

    for line in &lines {
        let mut remaining = line.instructed_qty - line.allocated_qty;
        if remaining <= Decimal::ZERO {
            continue;
        }

        // FEFO(유효기간 우선) / FIFO 정책에 따라 결정적 순서로 FOR UPDATE 잠금
        let use_fefo: bool = sqlx::query_scalar(
            "SELECT COALESCE( \
                (SELECT allocation_rule = 'FEFO' FROM wms.item_wms_profiles WHERE item_id = $1), \
                FALSE \
             )",
        )
        .bind(line.item_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap_or(false);

        let balances: Vec<BalanceLockRow> = if use_fefo {
            sqlx::query_as(
                "SELECT b.id, b.warehouse_id, b.location_id, b.lot_no, b.uom, b.on_hand, b.allocated, b.hold, b.version \
                 FROM wms.stock_balances b \
                 LEFT JOIN wms.stock_lots l \
                   ON l.warehouse_id = b.warehouse_id AND l.item_id = b.item_id AND l.lot_no = b.lot_no \
                 WHERE b.warehouse_id = $1 AND b.item_id = $2 AND b.uom = $3 AND (b.on_hand - b.allocated - b.hold) > 0 \
                 ORDER BY l.expires_at ASC NULLS LAST, b.warehouse_id, b.location_id, b.item_id, b.lot_no \
                 FOR UPDATE OF b",
            )
            .bind(warehouse_id)
            .bind(line.item_id)
            .bind(&line.uom)
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to lock stock balances (FEFO)"))?
        } else {
            sqlx::query_as(
                "SELECT id, warehouse_id, location_id, lot_no, uom, on_hand, allocated, hold, version \
                 FROM wms.stock_balances \
                 WHERE warehouse_id = $1 AND item_id = $2 AND uom = $3 AND (on_hand - allocated - hold) > 0 \
                 ORDER BY warehouse_id, location_id, item_id, lot_no \
                 FOR UPDATE",
            )
            .bind(warehouse_id)
            .bind(line.item_id)
            .bind(&line.uom)
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to lock stock balances"))?
        };

        let mut added = Decimal::ZERO;
        for bal in balances {
            if remaining <= Decimal::ZERO {
                break;
            }
            let inv = StockInvariant {
                on_hand: bal.on_hand,
                allocated: bal.allocated,
                hold: bal.hold,
            };
            let take = remaining.min(inv.available());
            if take <= Decimal::ZERO {
                continue;
            }
            inv.try_allocate(take)
                .map_err(ProblemDetails::unprocessable)?;

            let updated = sqlx::query(
                "UPDATE wms.stock_balances \
                 SET allocated = allocated + $1, version = version + 1, updated_at = NOW() \
                 WHERE id = $2 AND version = $3",
            )
            .bind(take)
            .bind(bal.id)
            .bind(bal.version)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::conflict("concurrent stock update conflict"))?;

            if updated.rows_affected() != 1 {
                return Err(ProblemDetails::conflict("optimistic lock mismatch on stock_balances"));
            }

            sqlx::query(
                "INSERT INTO wms.stock_allocations (id, outbound_line_id, stock_balance_id, quantity) \
                 VALUES ($1, $2, $3, $4) \
                 ON CONFLICT (outbound_line_id, stock_balance_id) \
                 DO UPDATE SET quantity = wms.stock_allocations.quantity + EXCLUDED.quantity",
            )
            .bind(Uuid::new_v4())
            .bind(line.id)
            .bind(bal.id)
            .bind(take)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to record stock allocation"))?;

            added += take;
            remaining -= take;
        }

        if added > Decimal::ZERO {
            sqlx::query(
                "UPDATE wms.outbound_order_lines SET allocated_qty = allocated_qty + $1 WHERE id = $2",
            )
            .bind(added)
            .bind(line.id)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to update allocated_qty"))?;
        }
        if remaining > Decimal::ZERO {
            fully_allocated = false;
        }
    }

    let next_status = if fully_allocated {
        "ALLOCATED"
    } else {
        "PARTIALLY_ALLOCATED"
    };

    let updated_order: OutboundOrderRow = sqlx::query_as(
        "UPDATE wms.outbound_orders SET status = $1, updated_at = NOW() WHERE id = $2 \
         RETURNING id, shipment_instruction_id, shipment_instruction_no, company_code, \
                   warehouse_code, sales_order_id, requested_ship_at, status",
    )
    .bind(next_status)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to update outbound order status"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit allocation"))?;

    Ok(Json(ApiResponse::ok(updated_order)))
}

/// 피킹 확인 핸들러 (`POST /api/v1/outbound-orders/:id/picks`).
pub async fn record_picks(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<PickRequest>,
) -> Result<Json<ApiResponse<OutboundOrderRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.lines.is_empty() {
        return Err(ProblemDetails::bad_request("pick lines cannot be empty"));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    for item in &req.lines {
        if item.quantity <= Decimal::ZERO {
            return Err(ProblemDetails::bad_request("pick quantity must be positive"));
        }
        let updated = sqlx::query(
            "UPDATE wms.outbound_order_lines \
             SET picked_qty = picked_qty + $1 \
             WHERE id = $2 AND outbound_order_id = $3 AND (picked_qty + $1) <= allocated_qty",
        )
        .bind(item.quantity)
        .bind(item.outbound_line_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to update picked_qty"))?;

        if updated.rows_affected() != 1 {
            return Err(ProblemDetails::unprocessable(
                "pick quantity exceeds allocated quantity or line not found",
            ));
        }
    }

    let order: OutboundOrderRow = sqlx::query_as(
        "UPDATE wms.outbound_orders SET status = 'PICKED', updated_at = NOW() \
         WHERE id = $1 AND company_code = $2 \
         RETURNING id, shipment_instruction_id, shipment_instruction_no, company_code, \
                   warehouse_code, sales_order_id, requested_ship_at, status",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::bad_request("outbound order not found"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit picks"))?;

    Ok(Json(ApiResponse::ok(order)))
}

/// 전량/부분 출고 확정 (`POST /api/v1/outbound-orders/:id/goods-issues`).
pub async fn confirm_goods_issue(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<GoodsIssueResult>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let order: Option<OutboundOrderRow> = sqlx::query_as(
        "SELECT id, shipment_instruction_id, shipment_instruction_no, company_code, \
                warehouse_code, sales_order_id, requested_ship_at, status \
         FROM wms.outbound_orders WHERE id = $1 AND company_code = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock outbound order"))?;

    let order = order.ok_or_else(|| ProblemDetails::bad_request("outbound order not found"))?;

    let lines: Vec<OutboundLineRow> = sqlx::query_as(
        "SELECT id, source_line_id, item_id, instructed_qty, allocated_qty, picked_qty, issued_qty, uom \
         FROM wms.outbound_order_lines WHERE outbound_order_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load outbound lines"))?;

    let mut issued_total = Decimal::ZERO;
    let mut backorder_total = Decimal::ZERO;
    let mut event_lines = Vec::new();

    for line in &lines {
        let to_issue = line.picked_qty - line.issued_qty;
        if to_issue > Decimal::ZERO {
            let allocs: Vec<(Uuid, Uuid, Decimal, Decimal)> = sqlx::query_as(
                "SELECT id, stock_balance_id, quantity, issued_qty \
                 FROM wms.stock_allocations \
                 WHERE outbound_line_id = $1 AND quantity > issued_qty \
                 ORDER BY stock_balance_id FOR UPDATE",
            )
            .bind(line.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to lock allocations"))?;

            let mut rem = to_issue;
            for (alloc_id, balance_id, qty, already_issued) in allocs {
                if rem <= Decimal::ZERO {
                    break;
                }
                let take = rem.min(qty - already_issued);
                if take <= Decimal::ZERO {
                    continue;
                }

                let bal: BalanceLockRow = sqlx::query_as(
                    "SELECT id, warehouse_id, location_id, lot_no, uom, on_hand, allocated, hold, version \
                     FROM wms.stock_balances WHERE id = $1 FOR UPDATE",
                )
                .bind(balance_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|_| ProblemDetails::internal("failed to lock stock balance"))?;

                let next_on_hand = bal.on_hand - take;
                let next_alloc = bal.allocated - take;
                if next_on_hand < Decimal::ZERO || next_alloc < Decimal::ZERO {
                    return Err(ProblemDetails::unprocessable("insufficient stock balance for issue"));
                }

                sqlx::query(
                    "UPDATE wms.stock_balances \
                     SET on_hand = $1, allocated = $2, version = version + 1, updated_at = NOW() \
                     WHERE id = $3 AND version = $4",
                )
                .bind(next_on_hand)
                .bind(next_alloc)
                .bind(bal.id)
                .bind(bal.version)
                .execute(&mut *tx)
                .await
                .map_err(|_| ProblemDetails::conflict("stock balance version conflict"))?;

                sqlx::query(
                    "UPDATE wms.stock_allocations SET issued_qty = issued_qty + $1 WHERE id = $2",
                )
                .bind(take)
                .bind(alloc_id)
                .execute(&mut *tx)
                .await
                .map_err(|_| ProblemDetails::internal("failed to update allocation issued_qty"))?;

                sqlx::query(
                    "INSERT INTO wms.stock_ledger_entries \
                     (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id, reference_line_id) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'GOODS_ISSUE', $7, $8, 'SHIPMENT_INSTRUCTION', $9, $10)",
                )
                .bind(Uuid::new_v4())
                .bind(bal.warehouse_id)
                .bind(bal.location_id)
                .bind(line.item_id)
                .bind(&bal.lot_no)
                .bind(&bal.uom)
                .bind(-take)
                .bind(next_on_hand)
                .bind(order.shipment_instruction_id)
                .bind(line.source_line_id)
                .execute(&mut *tx)
                .await
                .map_err(|_| ProblemDetails::internal("failed to append issue ledger"))?;

                rem -= take;
            }

            sqlx::query(
                "UPDATE wms.outbound_order_lines SET issued_qty = issued_qty + $1 WHERE id = $2",
            )
            .bind(to_issue)
            .bind(line.id)
            .execute(&mut *tx)
            .await
            .map_err(|_| ProblemDetails::internal("failed to update line issued_qty"))?;

            issued_total += to_issue;
            event_lines.push(serde_json::json!({
                "refType": "SHIPMENT_INSTRUCTION",
                "refId": line.source_line_id,
                "itemId": line.item_id,
                "quantity": to_issue,
                "uom": line.uom,
            }));
        }

        let unissued = line.instructed_qty - (line.issued_qty + to_issue);
        if unissued > Decimal::ZERO {
            backorder_total += unissued;
        }
    }

    if issued_total <= Decimal::ZERO {
        return Err(ProblemDetails::unprocessable("no picked quantity ready for goods issue"));
    }

    let next_status = if backorder_total == Decimal::ZERO {
        "ISSUED"
    } else {
        "PARTIALLY_ISSUED"
    };

    sqlx::query("UPDATE wms.outbound_orders SET status = $1, updated_at = NOW() WHERE id = $2")
        .bind(next_status)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to update outbound order status"))?;

    // ERP 통합계약(GoodsIssuePayload): 출고 라인마다 refType/refId/quantity를 최상위에 둔 이벤트 1건.
    for mut data in event_lines {
        data["outboundOrderId"] = serde_json::json!(order.id);
        data["shipmentInstructionId"] = serde_json::json!(order.shipment_instruction_id);
        data["shipmentInstructionNo"] = serde_json::json!(order.shipment_instruction_no);
        data["companyCode"] = serde_json::json!(order.company_code);
        data["warehouseCode"] = serde_json::json!(order.warehouse_code);
        data["status"] = serde_json::json!(next_status);
        insert_outbox_tx(
            &mut tx,
            "com.ax.wms.goods-issue.recorded.v1",
            Some(order.shipment_instruction_no.clone()),
            &data,
        )
        .await?;
    }

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "GOODS_ISSUE_CONFIRMED",
        "outbound_order",
        Some(&order.id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit goods issue"))?;

    Ok(Json(ApiResponse::ok(GoodsIssueResult {
        outbound_order_id: id,
        status: next_status.to_string(),
        issued_total,
        backorder_total,
    })))
}

/// Pre-dispatch / Unknown-Outcome 대사용 LOT별 할당 상세 (MES P63/P68 대응).
#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileLotAllocation {
    pub allocation_id: Uuid,
    pub outbound_line_id: Uuid,
    pub stock_balance_id: Uuid,
    pub location_id: Uuid,
    pub lot_no: String,
    pub allocated_qty: Decimal,
    pub issued_qty: Decimal,
    pub current_hold_qty: Decimal,
    pub status: String,
}

/// Pre-dispatch 대사용 출고 라인 요약.
#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileOrderLine {
    pub id: Uuid,
    pub source_line_id: Uuid,
    pub sales_order_line_id: Uuid,
    pub item_id: Uuid,
    pub instructed_qty: Decimal,
    pub allocated_qty: Decimal,
    pub picked_qty: Decimal,
    pub issued_qty: Decimal,
    pub uom: String,
    pub lot_policy: String,
}

/// ERP `shipmentInstructionId` 기반 Pre-dispatch / Unknown-Outcome 대사 응답.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShipmentReconciliationResponse {
    pub order: OutboundOrderRow,
    pub canonical_warehouse_id: Option<Uuid>,
    pub lines: Vec<ReconcileOrderLine>,
    pub lot_allocations: Vec<ReconcileLotAllocation>,
}

/// `GET /api/v1/outbound-orders/by-instruction/:shipment_instruction_id` (MES/ERP 대사용).
pub async fn reconcile_by_shipment_instruction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(shipment_instruction_id): Path<Uuid>,
) -> Result<Json<ApiResponse<ShipmentReconciliationResponse>>, ProblemDetails> {
    let company_filter: Option<String> = if state.verify_internal(&headers).is_ok() {
        None
    } else {
        let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
        Some(ctx.company_code)
    };
    let pool = state.require_pool()?;

    let order: Option<OutboundOrderRow> = sqlx::query_as(
        "SELECT id, shipment_instruction_id, shipment_instruction_no, company_code, \
                warehouse_code, sales_order_id, requested_ship_at, status \
         FROM wms.outbound_orders \
         WHERE shipment_instruction_id = $1 AND ($2::text IS NULL OR company_code = $2)",
    )
    .bind(shipment_instruction_id)
    .bind(company_filter)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lookup outbound order by instruction"))?;

    let order = order.ok_or_else(|| {
        ProblemDetails::bad_request("outbound order not found for shipment_instruction_id")
    })?;

    let canonical_warehouse_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM wms.warehouses WHERE company_code = $1 AND code = $2",
    )
    .bind(&order.company_code)
    .bind(&order.warehouse_code)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to resolve canonical warehouse id"))?;

    let lines: Vec<ReconcileOrderLine> = sqlx::query_as(
        "SELECT id, source_line_id, sales_order_line_id, item_id, instructed_qty, \
                allocated_qty, picked_qty, issued_qty, uom, lot_policy \
         FROM wms.outbound_order_lines WHERE outbound_order_id = $1 ORDER BY id",
    )
    .bind(order.id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load reconciliation lines"))?;

    let lot_allocations: Vec<ReconcileLotAllocation> = sqlx::query_as(
        "SELECT a.id AS allocation_id, a.outbound_line_id, a.stock_balance_id, \
                b.location_id, b.lot_no, a.quantity AS allocated_qty, a.issued_qty, \
                b.hold AS current_hold_qty, a.status \
         FROM wms.stock_allocations a \
         JOIN wms.outbound_order_lines l ON l.id = a.outbound_line_id \
         JOIN wms.stock_balances b ON b.id = a.stock_balance_id \
         WHERE l.outbound_order_id = $1 \
         ORDER BY l.id, b.lot_no",
    )
    .bind(order.id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load lot allocations"))?;

    Ok(Json(ApiResponse::ok(ShipmentReconciliationResponse {
        order,
        canonical_warehouse_id,
        lines,
        lot_allocations,
    })))
}
