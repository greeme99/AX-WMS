// 산업용 PDA 전용 초경량 API 핸들러 (로케이션 즉시 이동/적치 · 단일 스캔 실사 등록).

use crate::state::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::idempotency::{
    build_idempotency_scope, check_idempotency, hash_payload, record_audit_tx, save_idempotency_tx,
    IdempotencyLookup,
};
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_domain::validate_hazmat_putaway;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdaLocationMoveRequest {
    pub warehouse_id: Uuid,
    pub from_location_id: Uuid,
    pub to_location_id: Uuid,
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub quantity: Decimal,
    pub uom: String,
    pub soc_pct: Option<Decimal>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdaLocationMoveResponse {
    pub move_id: Uuid,
    pub from_balance_after: Decimal,
    pub to_balance_after: Decimal,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdaQuickCountRequest {
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub uom: String,
    pub counted_qty: Decimal,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdaQuickCountResponse {
    pub cycle_count_id: Uuid,
    pub count_no: String,
    pub system_qty: Decimal,
    pub counted_qty: Decimal,
}

/// 산업용 PDA 로케이션 간 즉시 이동 / 적치 이동 (`POST /api/v1/pda/moves`).
pub async fn pda_location_move(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PdaLocationMoveRequest>,
) -> Result<(StatusCode, Json<ApiResponse<Value>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.from_location_id == req.to_location_id {
        return Err(ProblemDetails::bad_request(
            "from_location_id and to_location_id must differ",
        ));
    }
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
        let scope = build_idempotency_scope(&ctx.sub, &ctx.company_code, "POST:/pda/moves", key);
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

    // 도착 로케이션 소속 및 배터리 SoC 위험물 구역 한도 검증
    let dest_soc: Option<Option<Decimal>> = sqlx::query_scalar(
        "SELECT l.max_soc_pct FROM wms.locations l \
         JOIN wms.warehouses w ON w.id = l.warehouse_id \
         WHERE l.id = $1 AND l.warehouse_id = $2 AND w.company_code = $3",
    )
    .bind(req.to_location_id)
    .bind(req.warehouse_id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to verify destination location"))?;
    let dest_soc =
        dest_soc.ok_or_else(|| ProblemDetails::bad_request("destination location not found"))?;
    validate_hazmat_putaway(req.soc_pct, dest_soc).map_err(ProblemDetails::unprocessable)?;

    // 출발 로케이션 재고 잠금 및 가용재고 검증
    let src: Option<(Uuid, Decimal, Decimal, Decimal, i32)> = sqlx::query_as(
        "SELECT b.id, b.on_hand, b.allocated, b.hold, b.version \
         FROM wms.stock_balances b \
         JOIN wms.warehouses w ON w.id = b.warehouse_id \
         WHERE w.company_code = $1 AND b.warehouse_id = $2 AND b.location_id = $3 \
           AND b.item_id = $4 AND b.lot_no = $5 AND b.uom = $6 \
         FOR UPDATE OF b",
    )
    .bind(&ctx.company_code)
    .bind(req.warehouse_id)
    .bind(req.from_location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock source balance"))?;

    let (src_id, src_on_hand, src_alloc, src_hold, src_ver) =
        src.ok_or_else(|| ProblemDetails::unprocessable("source stock balance not found"))?;
    let available = src_on_hand - src_alloc - src_hold;
    if available < req.quantity {
        return Err(ProblemDetails::unprocessable(
            "insufficient available stock at source location",
        ));
    }

    let from_balance_after = src_on_hand - req.quantity;
    sqlx::query(
        "UPDATE wms.stock_balances SET on_hand = $1, version = version + 1, updated_at = NOW() \
         WHERE id = $2 AND version = $3",
    )
    .bind(from_balance_after)
    .bind(src_id)
    .bind(src_ver)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("source stock version conflict"))?;

    let to_balance_after: Decimal = sqlx::query_scalar(
        "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (warehouse_id, location_id, item_id, lot_no, uom) \
         DO UPDATE SET on_hand = wms.stock_balances.on_hand + EXCLUDED.on_hand, \
                       version = wms.stock_balances.version + 1, updated_at = NOW() \
         RETURNING on_hand",
    )
    .bind(Uuid::new_v4())
    .bind(req.warehouse_id)
    .bind(req.to_location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .bind(req.quantity)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to upsert destination stock"))?;

    let move_id = Uuid::new_v4();
    for (loc_id, mtype, qty, bal_after) in [
        (req.from_location_id, "LOCATION_MOVE_OUT", -req.quantity, from_balance_after),
        (req.to_location_id, "LOCATION_MOVE_IN", req.quantity, to_balance_after),
    ] {
        sqlx::query(
            "INSERT INTO wms.stock_ledger_entries \
             (id, warehouse_id, location_id, item_id, lot_no, uom, movement_type, quantity, balance_after, reference_type, reference_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'PDA_MOVE', $10)",
        )
        .bind(Uuid::new_v4())
        .bind(req.warehouse_id)
        .bind(loc_id)
        .bind(req.item_id)
        .bind(req.lot_no.trim())
        .bind(req.uom.trim())
        .bind(mtype)
        .bind(qty)
        .bind(bal_after)
        .bind(move_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to append move ledger"))?;
    }

    let resp = serde_json::to_value(PdaLocationMoveResponse {
        move_id,
        from_balance_after,
        to_balance_after,
    })
    .map_err(|_| ProblemDetails::internal("failed to serialize move response"))?;

    if let Some(key) = idem_key {
        let scope = build_idempotency_scope(&ctx.sub, &ctx.company_code, "POST:/pda/moves", key);
        save_idempotency_tx(&mut tx, &scope, &req_hash, 200, &resp).await?;
    }

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "PDA_LOCATION_MOVED",
        "location_move",
        Some(&move_id.to_string()),
        None,
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit PDA move"))?;

    Ok((StatusCode::OK, Json(ApiResponse::ok(resp))))
}

/// 산업용 PDA 단일 스캔 실사 즉시 등록 (`POST /api/v1/pda/quick-count`).
pub async fn pda_quick_count(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PdaQuickCountRequest>,
) -> Result<(StatusCode, Json<ApiResponse<PdaQuickCountResponse>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.counted_qty < Decimal::ZERO {
        return Err(ProblemDetails::bad_request("counted_qty cannot be negative"));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let sys_qty: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(on_hand, 0) FROM wms.stock_balances \
         WHERE warehouse_id = $1 AND location_id = $2 AND item_id = $3 AND lot_no = $4 AND uom = $5",
    )
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to query system qty"))?
    .unwrap_or(Decimal::ZERO);

    let cc_id = Uuid::new_v4();
    let count_no = format!("PDA-CC-{}", cc_id.simple().to_string()[..8].to_uppercase());

    sqlx::query(
        "INSERT INTO wms.cycle_counts (id, count_no, warehouse_id, location_id, company_code, counted_at, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(cc_id)
    .bind(&count_no)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(&ctx.company_code)
    .bind(Utc::now())
    .bind(&ctx.sub)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to insert cycle count"))?;

    sqlx::query(
        "INSERT INTO wms.cycle_count_lines (id, cycle_count_id, item_id, lot_no, uom, system_qty, counted_qty) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::new_v4())
    .bind(cc_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.uom.trim())
    .bind(sys_qty)
    .bind(req.counted_qty)
    .execute(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to insert cycle count line"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit quick count"))?;

    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::ok(PdaQuickCountResponse {
            cycle_count_id: cc_id,
            count_no,
            system_qty: sys_qty,
            counted_qty: req.counted_qty,
        })),
    ))
}
