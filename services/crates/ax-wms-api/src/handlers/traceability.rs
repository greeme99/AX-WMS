// 의료기기(UDI·FEFO)·배터리(S/N·Grade·SoC 구역제한)·전장부품(릴 번호) 이력추적(Traceability) 핸들러.

use crate::state::AppState;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_domain::validate_hazmat_putaway;

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockLotRow {
    pub id: Uuid,
    pub company_code: String,
    pub warehouse_id: Uuid,
    pub item_id: Uuid,
    pub lot_no: String,
    pub manufactured_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub udi_code: Option<String>,
    pub reel_no: Option<String>,
    pub attributes: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateStockLotRequest {
    pub warehouse_id: Uuid,
    pub item_id: Uuid,
    pub lot_no: String,
    pub manufactured_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub udi_code: Option<String>,
    pub reel_no: Option<String>,
    #[serde(default = "default_json_obj")]
    pub attributes: Value,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockSerialRow {
    pub id: Uuid,
    pub company_code: String,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    pub lot_no: String,
    pub serial_no: String,
    pub grade: Option<String>,
    pub soc_pct: Option<Decimal>,
    pub status: String,
    pub attributes: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateStockSerialRequest {
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    #[serde(default)]
    pub lot_no: String,
    pub serial_no: String,
    pub grade: Option<String>,
    pub soc_pct: Option<Decimal>,
    #[serde(default = "default_json_obj")]
    pub attributes: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceabilityQuery {
    pub warehouse_id: Option<Uuid>,
    pub item_id: Option<Uuid>,
    pub serial_no: Option<String>,
}

fn default_json_obj() -> Value {
    serde_json::json!({})
}

pub async fn create_stock_lot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateStockLotRequest>,
) -> Result<(StatusCode, Json<ApiResponse<StockLotRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.lot_no.trim().is_empty() {
        return Err(ProblemDetails::bad_request("lot_no is required"));
    }

    let row: StockLotRow = sqlx::query_as(
        "INSERT INTO wms.stock_lots \
         (id, company_code, warehouse_id, item_id, lot_no, manufactured_at, expires_at, udi_code, reel_no, attributes) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         RETURNING id, company_code, warehouse_id, item_id, lot_no, manufactured_at, expires_at, udi_code, reel_no, attributes",
    )
    .bind(Uuid::new_v4())
    .bind(&ctx.company_code)
    .bind(req.warehouse_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.manufactured_at)
    .bind(req.expires_at)
    .bind(&req.udi_code)
    .bind(&req.reel_no)
    .bind(&req.attributes)
    .fetch_one(pool)
    .await
    .map_err(|_| ProblemDetails::conflict("lot_no already exists for item in warehouse"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

pub async fn list_stock_lots(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TraceabilityQuery>,
) -> Result<Json<ApiResponse<Vec<StockLotRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<StockLotRow> = sqlx::query_as(
        "SELECT id, company_code, warehouse_id, item_id, lot_no, manufactured_at, expires_at, udi_code, reel_no, attributes \
         FROM wms.stock_lots \
         WHERE company_code = $1 \
           AND ($2::uuid IS NULL OR warehouse_id = $2) \
           AND ($3::uuid IS NULL OR item_id = $3) \
         ORDER BY expires_at ASC NULLS LAST, created_at ASC LIMIT 200",
    )
    .bind(&ctx.company_code)
    .bind(q.warehouse_id)
    .bind(q.item_id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list stock lots"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

/// 개별 시리얼(S/N) 등록 — 배터리 SoC가 로케이션 위험물 한도를 초과하면 422로 즉시 차단한다.
pub async fn create_stock_serial(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateStockSerialRequest>,
) -> Result<(StatusCode, Json<ApiResponse<StockSerialRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.serial_no.trim().is_empty() {
        return Err(ProblemDetails::bad_request("serial_no is required"));
    }

    let max_soc: Option<Option<Decimal>> = sqlx::query_scalar(
        "SELECT l.max_soc_pct FROM wms.locations l \
         JOIN wms.warehouses w ON w.id = l.warehouse_id \
         WHERE l.id = $1 AND l.warehouse_id = $2 AND w.company_code = $3",
    )
    .bind(req.location_id)
    .bind(req.warehouse_id)
    .bind(&ctx.company_code)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to verify location"))?;

    let max_soc = max_soc.ok_or_else(|| ProblemDetails::bad_request("location not found"))?;
    validate_hazmat_putaway(req.soc_pct, max_soc).map_err(ProblemDetails::unprocessable)?;

    let row: StockSerialRow = sqlx::query_as(
        "INSERT INTO wms.stock_serials \
         (id, company_code, warehouse_id, location_id, item_id, lot_no, serial_no, grade, soc_pct, attributes) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         RETURNING id, company_code, warehouse_id, location_id, item_id, lot_no, serial_no, grade, soc_pct, status, attributes",
    )
    .bind(Uuid::new_v4())
    .bind(&ctx.company_code)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.item_id)
    .bind(req.lot_no.trim())
    .bind(req.serial_no.trim())
    .bind(&req.grade)
    .bind(req.soc_pct)
    .bind(&req.attributes)
    .fetch_one(pool)
    .await
    .map_err(|_| ProblemDetails::conflict("serial_no already exists for item"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

pub async fn list_stock_serials(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TraceabilityQuery>,
) -> Result<Json<ApiResponse<Vec<StockSerialRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<StockSerialRow> = sqlx::query_as(
        "SELECT id, company_code, warehouse_id, location_id, item_id, lot_no, serial_no, grade, soc_pct, status, attributes \
         FROM wms.stock_serials \
         WHERE company_code = $1 \
           AND ($2::uuid IS NULL OR warehouse_id = $2) \
           AND ($3::uuid IS NULL OR item_id = $3) \
           AND ($4::text IS NULL OR serial_no = $4) \
         ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(&ctx.company_code)
    .bind(q.warehouse_id)
    .bind(q.item_id)
    .bind(&q.serial_no)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list stock serials"))?;

    Ok(Json(ApiResponse::ok(rows)))
}
