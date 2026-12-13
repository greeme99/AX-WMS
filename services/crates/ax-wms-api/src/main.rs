// AX-WMS REST API 및 PDA 경량 스캔 서버 엔트리포인트 (`:4030`, Axum 0.7 + SQLx 0.8).

mod handlers;
mod state;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use serde::Serialize;
use sqlx::postgres::PgPoolOptions;
use state::AppState;
use std::env;
use std::net::SocketAddr;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use wms_core::auth::{JwtVerifier, OidcConfig, WmsRole};
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_label::{render_zpl_label, ShippingLabelInput};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthStatus {
    service: &'static str,
    status: &'static str,
    db: &'static str,
    timestamp_utc: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LabelPreviewResponse {
    format: &'static str,
    zpl: String,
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

async fn preview_zpl_label(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ShippingLabelInput>,
) -> Result<Json<ApiResponse<LabelPreviewResponse>>, ProblemDetails> {
    state.authenticate(&headers, WmsRole::Operator, true).await?;
    let zpl = render_zpl_label(&input);
    Ok(Json(ApiResponse::ok(LabelPreviewResponse {
        format: "ZPL",
        zpl,
    })))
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .json()
        .init();

    let is_production = env::var("APP_ENV").unwrap_or_default() == "production";
    let issuer = env::var("OIDC_ISSUER")
        .unwrap_or_else(|_| "http://localhost:8080/realms/ax-enterprise".to_string());
    let jwks_url = env::var("OIDC_JWKS_URL")
        .unwrap_or_else(|_| format!("{issuer}/protocol/openid-connect/certs"));
    let audience = env::var("OIDC_AUDIENCE").ok();
    let internal_event_secret = env::var("INTERNAL_EVENT_SECRET")
        .unwrap_or_else(|_| "ax-internal-dev-secret".to_string());

    let verifier = JwtVerifier::new(OidcConfig {
        issuer,
        audience,
        jwks_url,
        is_production,
    })?;

    let pool = match env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            let p = PgPoolOptions::new()
                .max_connections(10)
                .connect_lazy(&url)?;
            Some(p)
        }
        _ => None,
    };

    let state = AppState {
        pool,
        verifier,
        internal_event_secret,
    };

    let app = Router::new()
        // Health & PDA
        .route("/api/v1/health", get(health_ready))
        .route("/api/v1/health/live", get(health_ready))
        .route("/api/v1/health/ready", get(health_ready))
        .route("/api/v1/pda/ping", get(pda_ping))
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
        .route(
            "/api/v1/stock/snapshot",
            get(handlers::inventory::get_stock_snapshot),
        )
        // 입고
        .route(
            "/api/v1/goods-receipts",
            post(handlers::inbound::create_goods_receipt),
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
        // 실사·승인조정
        .route(
            "/api/v1/cycle-counts",
            post(handlers::control::create_cycle_count),
        )
        .route(
            "/api/v1/cycle-counts/:id/approve",
            post(handlers::control::approve_cycle_count),
        )
        // 라벨
        .route("/api/v1/labels/zpl", post(preview_zpl_label))
        // Phase 2 하이브리드 도메인 (이원화 SKU, LOT/S/N 추적, Wave, 사간이동 STO)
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
        // 내부 이벤트 수신 (X-Internal-Event-Secret 검증)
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
            "/api/v1/internal/events/erp-shipment-instruction-issued",
            post(handlers::events::erp_shipment_instruction_issued),
        )
        .route(
            "/api/v1/internal/events/erp-shipment-instruction-cancelled",
            post(handlers::events::erp_shipment_instruction_cancelled),
        )
        .with_state(state)
        .layer(build_cors_layer())
        .layer(TraceLayer::new_for_http());

    let bind: SocketAddr = env::var("WMS_API_BIND")
        .unwrap_or_else(|_| "127.0.0.1:4030".to_string())
        .parse()?;
    tracing::info!(%bind, "starting ax-wms-api");
    let listener = tokio::net::TcpListener::bind(bind).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
