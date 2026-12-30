// 창고·로케이션 SSOT(STD-ARC-13) 및 재고 잔량·PP/MRP 스냅샷 조회 핸들러.

use crate::state::AppState;
use axum::extract::{Query, State};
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
pub struct WarehouseRow {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub company_code: String,
    pub plant_code: String,
    pub warehouse_type: String,
    pub country_code: String,
    pub timezone: String,
    pub status: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWarehouseRequest {
    pub code: String,
    pub name: String,
    #[serde(default = "default_plant")]
    pub plant_code: String,
    #[serde(default = "default_wh_type")]
    pub warehouse_type: String,
    #[serde(default = "default_country")]
    pub country_code: String,
    #[serde(default = "default_tz")]
    pub timezone: String,
}

fn default_plant() -> String {
    "P01".into()
}
fn default_wh_type() -> String {
    "MANUFACTURING".into()
}
fn default_country() -> String {
    "KR".into()
}
fn default_tz() -> String {
    "Asia/Seoul".into()
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LocationRow {
    pub id: Uuid,
    pub warehouse_id: Uuid,
    pub code: String,
    #[serde(rename = "type")]
    pub loc_type: String,
    pub status: String,
    pub zone_code: String,
    pub rack_code: Option<String>,
    pub hazmat_class: Option<String>,
    pub max_soc_pct: Option<Decimal>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLocationRequest {
    pub warehouse_id: Uuid,
    pub code: String,
    #[serde(rename = "type")]
    pub loc_type: String,
    #[serde(default = "default_zone")]
    pub zone_code: String,
    pub rack_code: Option<String>,
    pub hazmat_class: Option<String>,
    pub max_soc_pct: Option<Decimal>,
}

fn default_zone() -> String {
    "GEN".into()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListLocationsQuery {
    pub warehouse_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListStockQuery {
    pub warehouse_id: Option<Uuid>,
    pub item_id: Option<Uuid>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockBalanceRow {
    pub id: Uuid,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    pub lot_no: String,
    pub uom: String,
    pub on_hand: Decimal,
    pub allocated: Decimal,
    pub hold: Decimal,
    pub available: Decimal,
    pub version: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockSnapshotItem {
    pub warehouse_id: Uuid,
    pub item_id: Uuid,
    pub uom: String,
    pub total_on_hand: Decimal,
    pub total_allocated: Decimal,
    pub total_hold: Decimal,
    pub total_available: Decimal,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockSnapshotResponse {
    pub company_code: String,
    pub as_of_utc: DateTime<Utc>,
    pub items: Vec<StockSnapshotItem>,
}

pub async fn list_warehouses(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<WarehouseRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<WarehouseRow> = sqlx::query_as(
        "SELECT id, code, name, company_code, plant_code, warehouse_type, country_code, timezone, status \
         FROM wms.warehouses WHERE company_code = $1 ORDER BY code",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list warehouses"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn create_warehouse(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateWarehouseRequest>,
) -> Result<(StatusCode, Json<ApiResponse<WarehouseRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Admin, true).await?;
    let pool = state.require_pool()?;

    if req.code.trim().is_empty() || req.name.trim().is_empty() {
        return Err(ProblemDetails::bad_request("warehouse code and name are required"));
    }

    let id = Uuid::new_v4();
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to begin transaction"))?;

    let row: WarehouseRow = sqlx::query_as(
        "INSERT INTO wms.warehouses (id, code, name, company_code, plant_code, warehouse_type, country_code, timezone) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING id, code, name, company_code, plant_code, warehouse_type, country_code, timezone, status",
    )
    .bind(id)
    .bind(req.code.trim())
    .bind(req.name.trim())
    .bind(&ctx.company_code)
    .bind(req.plant_code.trim())
    .bind(req.warehouse_type.trim())
    .bind(req.country_code.trim())
    .bind(req.timezone.trim())
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("warehouse code already exists"))?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "WAREHOUSE_CREATED",
        "warehouse",
        Some(&row.id.to_string()),
        None,
    )
    .await?;

    // MES/ERP canonical Warehouse UUID 동기화용 Outbox 발행 (P63/P68 대응, STD-ARC-13 SSOT)
    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.warehouse.synced.v1",
        Some(row.code.clone()),
        &serde_json::json!({
            "warehouseId": row.id,
            "companyCode": row.company_code,
            "warehouseCode": row.code,
            "name": row.name,
            "plantCode": row.plant_code,
            "warehouseType": row.warehouse_type,
            "countryCode": row.country_code,
            "timezone": row.timezone,
            "status": row.status,
            "sourceVersion": 1,
        }),
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit warehouse"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

/// MES/ERP용 Canonical Warehouse UUID 스냅샷 Pull API (`GET /api/v1/internal/warehouses/snapshot`).
pub async fn get_internal_warehouses_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<WarehouseRow>>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;

    let rows: Vec<WarehouseRow> = sqlx::query_as(
        "SELECT id, code, name, company_code, plant_code, warehouse_type, country_code, timezone, status \
         FROM wms.warehouses ORDER BY company_code, code",
    )
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load warehouse snapshot"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn list_locations(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListLocationsQuery>,
) -> Result<Json<ApiResponse<Vec<LocationRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<LocationRow> = sqlx::query_as(
        "SELECT l.id, l.warehouse_id, l.code, l.type AS loc_type, l.status, l.zone_code, \
                l.rack_code, l.hazmat_class, l.max_soc_pct \
         FROM wms.locations l \
         JOIN wms.warehouses w ON w.id = l.warehouse_id \
         WHERE w.company_code = $1 AND ($2::uuid IS NULL OR l.warehouse_id = $2) \
         ORDER BY l.code",
    )
    .bind(&ctx.company_code)
    .bind(query.warehouse_id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list locations"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn create_location(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateLocationRequest>,
) -> Result<(StatusCode, Json<ApiResponse<LocationRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Admin, true).await?;
    let pool = state.require_pool()?;

    let wh_company: Option<String> =
        sqlx::query_scalar("SELECT company_code FROM wms.warehouses WHERE id = $1")
            .bind(req.warehouse_id)
            .fetch_optional(pool)
            .await
            .map_err(|_| ProblemDetails::internal("failed to verify warehouse"))?;

    let wh_company = wh_company.ok_or_else(|| ProblemDetails::bad_request("warehouse not found"))?;
    ctx.require_company(&wh_company)?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let row: LocationRow = sqlx::query_as(
        "INSERT INTO wms.locations \
         (id, warehouse_id, code, type, zone_code, rack_code, hazmat_class, max_soc_pct) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING id, warehouse_id, code, type AS loc_type, status, zone_code, rack_code, hazmat_class, max_soc_pct",
    )
    .bind(Uuid::new_v4())
    .bind(req.warehouse_id)
    .bind(req.code.trim())
    .bind(req.loc_type.trim())
    .bind(req.zone_code.trim())
    .bind(&req.rack_code)
    .bind(&req.hazmat_class)
    .bind(req.max_soc_pct)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("location code already exists in warehouse"))?;

    record_audit_tx(
        &mut tx,
        &ctx.sub,
        &ctx.company_code,
        "LOCATION_CREATED",
        "location",
        Some(&row.id.to_string()),
        None,
    )
    .await?;

    insert_outbox_tx(
        &mut tx,
        "com.ax.wms.location.synced.v1",
        Some(row.code.clone()),
        &serde_json::json!({
            "locationId": row.id,
            "warehouseId": row.warehouse_id,
            "companyCode": ctx.company_code,
            "locationCode": row.code,
            "type": row.loc_type,
            "zoneCode": row.zone_code,
            "status": row.status,
            "hazmatClass": row.hazmat_class,
            "maxSocPct": row.max_soc_pct,
        }),
    )
    .await?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit location"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

/// MES/ERP/EHS용 Canonical Location SSOT 스냅샷 Pull (`GET /api/v1/internal/locations/snapshot`).
pub async fn get_internal_locations_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<LocationRow>>>, ProblemDetails> {
    state.verify_internal(&headers)?;
    let pool = state.require_pool()?;

    let rows: Vec<LocationRow> = sqlx::query_as(
        "SELECT id, warehouse_id, code, type AS loc_type, status, zone_code, \
                rack_code, hazmat_class, max_soc_pct \
         FROM wms.locations ORDER BY warehouse_id, code",
    )
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to load location snapshot"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn list_stock(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListStockQuery>,
) -> Result<Json<ApiResponse<Vec<StockBalanceRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<StockBalanceRow> = sqlx::query_as(
        "SELECT b.id, b.warehouse_id, b.location_id, b.item_id, b.lot_no, b.uom, \
                b.on_hand, b.allocated, b.hold, (b.on_hand - b.allocated - b.hold) AS available, \
                b.version, b.updated_at \
         FROM wms.stock_balances b \
         JOIN wms.warehouses w ON w.id = b.warehouse_id \
         WHERE w.company_code = $1 \
           AND ($2::uuid IS NULL OR b.warehouse_id = $2) \
           AND ($3::uuid IS NULL OR b.item_id = $3) \
         ORDER BY b.item_id, b.lot_no",
    )
    .bind(&ctx.company_code)
    .bind(query.warehouse_id)
    .bind(query.item_id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list stock balances"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn get_stock_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListStockQuery>,
) -> Result<Json<ApiResponse<StockSnapshotResponse>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let items: Vec<StockSnapshotItem> = sqlx::query_as(
        "SELECT b.warehouse_id, b.item_id, b.uom, \
                SUM(b.on_hand) AS total_on_hand, \
                SUM(b.allocated) AS total_allocated, \
                SUM(b.hold) AS total_hold, \
                SUM(b.on_hand - b.allocated - b.hold) AS total_available \
         FROM wms.stock_balances b \
         JOIN wms.warehouses w ON w.id = b.warehouse_id \
         WHERE w.company_code = $1 \
           AND ($2::uuid IS NULL OR b.warehouse_id = $2) \
           AND ($3::uuid IS NULL OR b.item_id = $3) \
         GROUP BY b.warehouse_id, b.item_id, b.uom \
         ORDER BY b.warehouse_id, b.item_id",
    )
    .bind(&ctx.company_code)
    .bind(query.warehouse_id)
    .bind(query.item_id)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to build stock snapshot"))?;

    Ok(Json(ApiResponse::ok(StockSnapshotResponse {
        company_code: ctx.company_code,
        as_of_utc: Utc::now(),
        items,
    })))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerQuery {
    pub warehouse_id: Option<Uuid>,
    pub item_id: Option<Uuid>,
    pub movement_type: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockLedgerRow {
    pub id: Uuid,
    pub warehouse_id: Uuid,
    pub location_id: Uuid,
    pub item_id: Uuid,
    pub lot_no: String,
    pub uom: String,
    pub movement_type: String,
    pub quantity: Decimal,
    pub balance_after: Decimal,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub occurred_at: DateTime<Utc>,
}

/// Append-only 재고 이동 원장 조회 (`GET /api/v1/inventory/ledger`).
pub async fn list_stock_ledger(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<LedgerQuery>,
) -> Result<Json<ApiResponse<Vec<StockLedgerRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<StockLedgerRow> = sqlx::query_as(
        "SELECT l.id, l.warehouse_id, l.location_id, l.item_id, l.lot_no, l.uom, \
                l.movement_type, l.quantity, l.balance_after, l.reference_type, l.reference_id, l.occurred_at \
         FROM wms.stock_ledger_entries l \
         JOIN wms.warehouses w ON w.id = l.warehouse_id \
         WHERE w.company_code = $1 \
           AND ($2::uuid IS NULL OR l.warehouse_id = $2) \
           AND ($3::uuid IS NULL OR l.item_id = $3) \
           AND ($4::text IS NULL OR l.movement_type = $4) \
         ORDER BY l.occurred_at DESC LIMIT 200",
    )
    .bind(&ctx.company_code)
    .bind(q.warehouse_id)
    .bind(q.item_id)
    .bind(&q.movement_type)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list stock ledger"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ItemReferenceRow {
    pub item_id: Uuid,
    pub item_code: String,
    pub item_name: String,
    pub base_uom: String,
    pub status: String,
    pub company_code: String,
    pub revision: String,
}

/// MDM 품목 Projection 목록 조회 (`GET /api/v1/items`).
pub async fn list_items(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<ItemReferenceRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<ItemReferenceRow> = sqlx::query_as(
        "SELECT item_id, item_code, item_name, base_uom, status, company_code, revision \
         FROM wms.item_references WHERE company_code = $1 ORDER BY item_code LIMIT 200",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list item references"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PartnerProjectionRow {
    pub mdm_partner_id: Uuid,
    pub company_code: String,
    pub partner_code: String,
    pub partner_name: String,
    pub partner_type: String,
    pub source_version: i64,
}

/// MDM 거래처 Projection 목록 조회 (`GET /api/v1/partners`).
pub async fn list_partners(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<PartnerProjectionRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<PartnerProjectionRow> = sqlx::query_as(
        "SELECT mdm_partner_id, company_code, partner_code, partner_name, partner_type, source_version \
         FROM wms.partner_projections WHERE company_code = $1 ORDER BY partner_code LIMIT 200",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list partner projections"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct InventorySummaryRow {
    pub warehouse_id: Uuid,
    pub warehouse_code: String,
    pub total_on_hand: Decimal,
    pub total_allocated: Decimal,
    pub total_hold: Decimal,
    pub total_available: Decimal,
    pub distinct_items: i64,
}

/// 창고별 재고 총괄 요약 조회 (`GET /api/v1/inventory/summary`).
pub async fn get_inventory_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<InventorySummaryRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<InventorySummaryRow> = sqlx::query_as(
        "SELECT w.id AS warehouse_id, w.code AS warehouse_code, \
                COALESCE(SUM(b.on_hand), 0) AS total_on_hand, \
                COALESCE(SUM(b.allocated), 0) AS total_allocated, \
                COALESCE(SUM(b.hold), 0) AS total_hold, \
                COALESCE(SUM(b.on_hand - b.allocated - b.hold), 0) AS total_available, \
                COUNT(DISTINCT b.item_id) FILTER (WHERE b.on_hand > 0) AS distinct_items \
         FROM wms.warehouses w \
         LEFT JOIN wms.stock_balances b ON b.warehouse_id = w.id \
         WHERE w.company_code = $1 \
         GROUP BY w.id, w.code \
         ORDER BY w.code",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to query inventory summary"))?;

    Ok(Json(ApiResponse::ok(rows)))
}
