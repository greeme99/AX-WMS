// 창고 랙(Rack) · 존(Zone) 현황 시각화 조회 핸들러 (아세테크 랙 시각화 + 배터리 위험물 구역).

use crate::state::AppState;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RackMapQuery {
    pub warehouse_id: Option<Uuid>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct RackCellRow {
    pub location_id: Uuid,
    pub warehouse_id: Uuid,
    pub warehouse_code: String,
    pub zone_code: String,
    pub rack_code: Option<String>,
    pub bay_no: Option<i32>,
    pub level_no: Option<i32>,
    pub location_code: String,
    pub status: String,
    pub hazmat_class: Option<String>,
    pub max_soc_pct: Option<Decimal>,
    pub total_on_hand: Decimal,
    pub total_available: Decimal,
    pub sku_count: i64,
}

pub async fn get_rack_map(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RackMapQuery>,
) -> Result<Json<ApiResponse<Vec<RackCellRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<RackCellRow> = sqlx::query_as(
        "SELECT l.id AS location_id, l.warehouse_id, w.code AS warehouse_code, \
                l.zone_code, l.rack_code, l.bay_no, l.level_no, l.code AS location_code, \
                l.status, l.hazmat_class, l.max_soc_pct, \
                COALESCE(SUM(b.on_hand), 0) AS total_on_hand, \
                COALESCE(SUM(b.on_hand - b.allocated - b.hold), 0) AS total_available, \
                COUNT(DISTINCT b.item_id) AS sku_count \
         FROM wms.locations l \
         JOIN wms.warehouses w ON w.id = l.warehouse_id \
         LEFT JOIN wms.stock_balances b ON b.location_id = l.id AND b.on_hand > 0 \
         WHERE w.company_code = $1 \
           AND ($2::uuid IS NULL OR l.warehouse_id = $2) \
         GROUP BY l.id, w.code \
         ORDER BY w.code, l.zone_code, l.rack_code NULLS LAST, l.bay_no NULLS LAST, l.level_no NULLS LAST, l.code",
    )
    .bind(&ctx.company_code)
    .bind(q.warehouse_id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load rack map"))?;

    Ok(Json(ApiResponse::ok(rows)))
}
