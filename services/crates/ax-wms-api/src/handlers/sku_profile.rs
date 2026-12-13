// 제품군별 WMS 물류 속성 Extension 핸들러 (이원화 SKU: SERIAL_LOT / LOT_REEL / BOX_PLT, Box·PLT 환산).

use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_domain::convert_to_base_qty;

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ItemWmsProfileRow {
    pub item_id: Uuid,
    pub company_code: String,
    pub tracking_mode: String,
    pub allocation_rule: String,
    pub shelf_life_days: Option<i32>,
    pub pack_qty_box: Option<Decimal>,
    pub pack_qty_pallet: Option<Decimal>,
    pub hazmat_flag: bool,
    pub storage_rules: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertItemProfileRequest {
    pub tracking_mode: String,
    #[serde(default = "default_rule")]
    pub allocation_rule: String,
    pub shelf_life_days: Option<i32>,
    pub pack_qty_box: Option<Decimal>,
    pub pack_qty_pallet: Option<Decimal>,
    #[serde(default)]
    pub hazmat_flag: bool,
    #[serde(default = "default_json_obj")]
    pub storage_rules: Value,
}

fn default_rule() -> String {
    "FIFO".into()
}

fn default_json_obj() -> Value {
    serde_json::json!({})
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertPackRequest {
    pub unit: String,
    pub quantity: Decimal,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertPackResponse {
    pub item_id: Uuid,
    pub unit: String,
    pub input_qty: Decimal,
    pub base_qty: Decimal,
}

pub async fn list_item_profiles(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<ItemWmsProfileRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<ItemWmsProfileRow> = sqlx::query_as(
        "SELECT item_id, company_code, tracking_mode, allocation_rule, shelf_life_days, \
                pack_qty_box, pack_qty_pallet, hazmat_flag, storage_rules \
         FROM wms.item_wms_profiles WHERE company_code = $1 ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list item WMS profiles"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn upsert_item_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(item_id): Path<Uuid>,
    Json(req): Json<UpsertItemProfileRequest>,
) -> Result<Json<ApiResponse<ItemWmsProfileRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if !matches!(
        req.tracking_mode.as_str(),
        "SERIAL_LOT" | "LOT_REEL" | "BOX_PLT"
    ) {
        return Err(ProblemDetails::bad_request(
            "tracking_mode must be SERIAL_LOT, LOT_REEL, or BOX_PLT",
        ));
    }
    if !matches!(req.allocation_rule.as_str(), "FEFO" | "FIFO") {
        return Err(ProblemDetails::bad_request(
            "allocation_rule must be FEFO or FIFO",
        ));
    }

    let row: ItemWmsProfileRow = sqlx::query_as(
        "INSERT INTO wms.item_wms_profiles \
         (item_id, company_code, tracking_mode, allocation_rule, shelf_life_days, pack_qty_box, pack_qty_pallet, hazmat_flag, storage_rules) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
         ON CONFLICT (item_id) DO UPDATE SET \
         tracking_mode = EXCLUDED.tracking_mode, allocation_rule = EXCLUDED.allocation_rule, \
         shelf_life_days = EXCLUDED.shelf_life_days, pack_qty_box = EXCLUDED.pack_qty_box, \
         pack_qty_pallet = EXCLUDED.pack_qty_pallet, hazmat_flag = EXCLUDED.hazmat_flag, \
         storage_rules = EXCLUDED.storage_rules, updated_at = NOW() \
         RETURNING item_id, company_code, tracking_mode, allocation_rule, shelf_life_days, \
                   pack_qty_box, pack_qty_pallet, hazmat_flag, storage_rules",
    )
    .bind(item_id)
    .bind(&ctx.company_code)
    .bind(&req.tracking_mode)
    .bind(&req.allocation_rule)
    .bind(req.shelf_life_days)
    .bind(req.pack_qty_box)
    .bind(req.pack_qty_pallet)
    .bind(req.hazmat_flag)
    .bind(&req.storage_rules)
    .fetch_one(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to upsert item WMS profile"))?;

    Ok(Json(ApiResponse::ok(row)))
}

/// 소비재·수처리 필터 Box/PLT 입수량 → 기본 EA 수량 환산.
pub async fn convert_pack_quantity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(item_id): Path<Uuid>,
    Json(req): Json<ConvertPackRequest>,
) -> Result<Json<ApiResponse<ConvertPackResponse>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let profile: Option<(Option<Decimal>, Option<Decimal>)> = sqlx::query_as(
        "SELECT pack_qty_box, pack_qty_pallet FROM wms.item_wms_profiles \
         WHERE item_id = $1 AND company_code = $2",
    )
    .bind(item_id)
    .bind(&ctx.company_code)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load item profile"))?;

    let (box_qty, plt_qty) =
        profile.ok_or_else(|| ProblemDetails::bad_request("item WMS profile not found"))?;

    let factor = match req.unit.to_uppercase().as_str() {
        "BOX" => box_qty.ok_or_else(|| ProblemDetails::unprocessable("pack_qty_box is not configured"))?,
        "PLT" | "PALLET" => {
            plt_qty.ok_or_else(|| ProblemDetails::unprocessable("pack_qty_pallet is not configured"))?
        }
        "EA" => Decimal::ONE,
        _ => return Err(ProblemDetails::bad_request("unit must be EA, BOX, or PLT")),
    };

    let base_qty = convert_to_base_qty(req.quantity, factor).map_err(ProblemDetails::bad_request)?;
    Ok(Json(ApiResponse::ok(ConvertPackResponse {
        item_id,
        unit: req.unit.to_uppercase(),
        input_qty: req.quantity,
        base_qty,
    })))
}
