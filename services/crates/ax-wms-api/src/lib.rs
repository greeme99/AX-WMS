// AX-WMS REST API 라우터 빌더 라이브러리 (서버 바이너리 및 HTTP E2E 통합 테스트 공용).

pub mod handlers;
pub mod state;

use axum::extract::State;
use axum::http::{HeaderValue, Method};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use serde::Serialize;
use state::AppState;
use std::env;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use wms_core::ApiResponse;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthStatus {
    service: &'static str,
    status: &'static str,
    db: &'static str,
    timestamp_utc: String,
}

async fn health_ready(State(state): State<AppState>) -> Json<ApiResponse<HealthStatus>> {
    let db_status = match &state.pool {
        Some(pool) => match sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool).await {
            Ok(_) => "up",
            Err(_) => "degraded",
        },
        None => "unconfigured",
    };

    Json(ApiResponse::ok(HealthStatus {
        service: "ax-wms-api",
        status: "ok",
        db: db_status,
        timestamp_utc: Utc::now().to_rfc3339(),
    }))
}

async fn pda_ping() -> Json<ApiResponse<serde_json::Value>> {
    Json(ApiResponse::ok(serde_json::json!({
        "mode": "pda-lightweight",
        "serverTimeUtc": Utc::now().to_rfc3339(),
    })))
}

/// Outbox 관측 지표 (미발행 · 재시도 초과 DLQ · 미아카이브 건수).
async fn health_outbox(
    State(state): State<AppState>,
) -> Result<Json<ApiResponse<serde_json::Value>>, wms_core::problem::ProblemDetails> {
    let pool = state.require_pool()?;
    let (pending, dlq, unarchived): (i64, i64, i64) = sqlx::query_as(
        "SELECT \
            COUNT(*) FILTER (WHERE published_at IS NULL AND attempts < 10), \
            COUNT(*) FILTER (WHERE published_at IS NULL AND attempts >= 10), \
            COUNT(*) FILTER (WHERE archived_at IS NULL) \
         FROM wms.outbox",
    )
    .fetch_one(pool)
    .await
    .map_err(|_| wms_core::problem::ProblemDetails::internal("failed to query outbox metrics"))?;

    Ok(Json(ApiResponse::ok(serde_json::json!({
        "pending": pending,
        "dlq": dlq,
        "unarchived": unarchived,
        "timestampUtc": Utc::now().to_rfc3339(),
    }))))
}

fn build_cors_layer() -> CorsLayer {
    let origins_raw = env::var("CORS_ALLOWED_ORIGINS")
        .unwrap_or_else(|_| "http://localhost:3002,http://localhost:3010".to_string());
    let origins: Vec<HeaderValue> = origins_raw
        .split(',')
        .filter_map(|s| HeaderValue::from_str(s.trim()).ok())
        .collect();

    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderName::from_static("idempotency-key"),
        ])
}

/// AX-WMS 전체 HTTP 라우터를 조립한다.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        // Health & PDA
        .route("/api/v1/health", get(health_ready))
        .route("/api/v1/health/live", get(health_ready))
        .route("/api/v1/health/ready", get(health_ready))
        .route("/api/v1/health/outbox", get(health_outbox))
        .route(
            "/api/v1/me/playbook-progress",
            get(handlers::playbook::get).patch(handlers::playbook::patch),
        )
        .route("/api/v1/pda/ping", get(pda_ping))
        .route("/api/v1/pda/moves", post(handlers::pda::pda_location_move))
        .route("/api/v1/pda/quick-count", post(handlers::pda::pda_quick_count))
        // 창고·로케이션 SSOT & 재고
        .route(
            "/api/v1/warehouses",
            get(handlers::inventory::list_warehouses).post(handlers::inventory::create_warehouse),
        )
        .route(
            "/api/v1/locations",
            get(handlers::inventory::list_locations).post(handlers::inventory::create_location),
        )
        .route("/api/v1/stock", get(handlers::inventory::list_stock))
        .route("/api/v1/items", get(handlers::inventory::list_items))
        .route("/api/v1/partners", get(handlers::inventory::list_partners))
        .route(
            "/api/v1/stock/snapshot",
            get(handlers::inventory::get_stock_snapshot),
        )
        .route(
            "/api/v1/inventory/ledger",
            get(handlers::inventory::list_stock_ledger),
        )
        .route(
            "/api/v1/inventory/summary",
            get(handlers::inventory::get_inventory_summary),
        )
        // 입고
        .route(
            "/api/v1/goods-receipts",
            get(handlers::inbound::list_goods_receipts)
                .post(handlers::inbound::create_goods_receipt),
        )
        .route(
            "/api/v1/goods-receipts/:id",
            get(handlers::inbound::get_goods_receipt),
        )
        .route(
            "/api/v1/goods-receipts/:id/confirm",
            post(handlers::inbound::confirm_goods_receipt),
        )
        // 출고 (O2C)
        .route(
            "/api/v1/outbound-orders",
            get(handlers::outbound::list_outbound_orders),
        )
        .route(
            "/api/v1/outbound-orders/:id",
            get(handlers::outbound::get_outbound_order),
        )
        .route(
            "/api/v1/outbound-orders/by-instruction/:shipment_instruction_id",
            get(handlers::outbound::reconcile_by_shipment_instruction),
        )
        .route(
            "/api/v1/outbound-orders/:id/allocate",
            post(handlers::outbound::allocate_outbound_order),
        )
        .route(
            "/api/v1/outbound-orders/:id/picks",
            post(handlers::outbound::record_picks),
        )
        .route(
            "/api/v1/outbound-orders/:id/goods-issues",
            post(handlers::outbound::confirm_goods_issue),
        )
        // 실사·승인조정·감사로그
        .route(
            "/api/v1/cycle-counts",
            get(handlers::control::list_cycle_counts)
                .post(handlers::control::create_cycle_count),
        )
        .route(
            "/api/v1/cycle-counts/:id/approve",
            post(handlers::control::approve_cycle_count),
        )
        .route(
            "/api/v1/adjustments",
            post(handlers::control::create_direct_adjustment),
        )
        .route("/api/v1/audit-logs", get(handlers::control::list_audit_logs))
        .route("/api/v1/outbox/dlq", get(handlers::control::list_outbox_dlq))
        .route(
            "/api/v1/outbox/:id/retry",
            post(handlers::control::retry_outbox_event),
        )
        // 라벨 · 패킹 리스트 · 랙 시각화
        .route("/api/v1/labels", get(handlers::labels::list_label_history))
        .route("/api/v1/labels/zpl", post(handlers::labels::generate_zpl_label))
        .route("/api/v1/labels/pdf", post(handlers::labels::generate_pdf_label))
        .route(
            "/api/v1/labels/packing-list",
            post(handlers::labels::generate_packing_list),
        )
        .route(
            "/api/v1/labels/packing-list/pdf",
            post(handlers::labels::generate_packing_list_pdf),
        )
        .route("/api/v1/racks/map", get(handlers::racks::get_rack_map))
        // 하이브리드 도메인 (이원화 SKU, LOT/S/N 추적, Wave, 사간이동 STO)
        .route(
            "/api/v1/item-profiles",
            get(handlers::sku_profile::list_item_profiles),
        )
        .route(
            "/api/v1/item-profiles/:item_id",
            put(handlers::sku_profile::upsert_item_profile),
        )
        .route(
            "/api/v1/item-profiles/:item_id/convert",
            post(handlers::sku_profile::convert_pack_quantity),
        )
        .route(
            "/api/v1/lots",
            get(handlers::traceability::list_stock_lots)
                .post(handlers::traceability::create_stock_lot),
        )
        .route(
            "/api/v1/serials",
            get(handlers::traceability::list_stock_serials)
                .post(handlers::traceability::create_stock_serial),
        )
        .route(
            "/api/v1/waves",
            get(handlers::waves::list_waves).post(handlers::waves::create_wave),
        )
        .route(
            "/api/v1/waves/:wave_id/tasks",
            get(handlers::waves::list_wave_tasks),
        )
        .route(
            "/api/v1/waves/tasks/:task_id/scan",
            post(handlers::waves::pda_scan_pick_task),
        )
        .route(
            "/api/v1/transfers",
            get(handlers::transfers::list_transfers).post(handlers::transfers::create_transfer),
        )
        .route(
            "/api/v1/transfers/:id/dispatch",
            post(handlers::transfers::dispatch_transfer),
        )
        .route(
            "/api/v1/transfers/:id/receive",
            post(handlers::transfers::receive_transfer),
        )
        // 내부 이벤트 수신 및 Snapshot Pull (X-Internal-Event-Secret 검증)
        .route(
            "/api/v1/internal/events/mdm-item-upserted",
            post(handlers::events::mdm_item_upserted),
        )
        .route(
            "/api/v1/internal/events/mdm-item-deactivated",
            post(handlers::events::mdm_item_deactivated),
        )
        .route(
            "/api/v1/internal/events/mdm-org-updated",
            post(handlers::events::mdm_org_updated),
        )
        .route(
            "/api/v1/internal/events/mdm-partner-upserted",
            post(handlers::events::mdm_partner_upserted),
        )
        .route(
            "/api/v1/internal/events/erp-shipment-instruction-issued",
            post(handlers::events::erp_shipment_instruction_issued),
        )
        .route(
            "/api/v1/internal/events/erp-shipment-instruction-cancelled",
            post(handlers::events::erp_shipment_instruction_cancelled),
        )
        .route(
            "/api/v1/internal/events/qms-hold-placed",
            post(handlers::events::qms_hold_placed),
        )
        .route(
            "/api/v1/internal/events/qms-hold-released",
            post(handlers::events::qms_hold_released),
        )
        .route(
            "/api/v1/internal/events/ehs-chemical-regulated",
            post(handlers::events::ehs_chemical_regulated),
        )
        .route(
            "/api/v1/internal/sync/mdm-snapshot",
            post(handlers::events::trigger_mdm_snapshot_pull),
        )
        // MES Custody Point & Canonical Warehouse Snapshot (P63/P68/ADR-016 대응)
        .route(
            "/api/v1/internal/warehouses/snapshot",
            get(handlers::inventory::get_internal_warehouses_snapshot),
        )
        .route(
            "/api/v1/internal/locations/snapshot",
            get(handlers::inventory::get_internal_locations_snapshot),
        )
        .route(
            "/api/v1/mes/material-issues",
            post(handlers::mes::issue_material_to_mes),
        )
        .route(
            "/api/v1/mes/finished-goods-receipts",
            post(handlers::mes::receive_finished_goods_from_mes),
        )
        .with_state(state)
        .layer(build_cors_layer())
        .layer(TraceLayer::new_for_http())
}
