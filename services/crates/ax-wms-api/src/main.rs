// AX-WMS REST API 및 PDA 경량 스캔 서버 엔트리포인트 (`:4030`, Axum 0.7 + SQLx 0.8).

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Serialize;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::env;
use std::net::SocketAddr;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use wms_core::auth::{JwtVerifier, OidcConfig, WmsRole};
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_label::{render_zpl_label, ShippingLabelInput};

#[derive(Clone)]
struct AppState {
    pool: Option<PgPool>,
    verifier: JwtVerifier,
}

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
    let auth_header = headers.get("authorization").and_then(|v| v.to_str().ok());
    let ctx = state.verifier.verify_bearer(auth_header).await?;
    ctx.require_role(WmsRole::Operator, true)?;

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

    let state = AppState { pool, verifier };

    let app = Router::new()
        .route("/api/v1/health/ready", get(health_ready))
        .route("/api/v1/pda/ping", get(pda_ping))
        .route("/api/v1/labels/zpl", post(preview_zpl_label))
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
