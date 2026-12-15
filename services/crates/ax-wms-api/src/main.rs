// AX-WMS REST API 및 PDA 경량 스캔 서버 엔트리포인트 (`:4030`, Axum 0.7 + SQLx 0.8).

use ax_wms_api::build_router;
use ax_wms_api::state::AppState;
use sqlx::postgres::PgPoolOptions;
use std::env;
use std::net::SocketAddr;
use tracing_subscriber::EnvFilter;
use wms_core::auth::{JwtVerifier, OidcConfig};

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

    let app = build_router(AppState {
        pool,
        verifier,
        internal_event_secret,
    });

    let bind: SocketAddr = env::var("WMS_API_BIND")
        .unwrap_or_else(|_| "127.0.0.1:4030".to_string())
        .parse()?;
    tracing::info!(%bind, "starting ax-wms-api");
    let listener = tokio::net::TcpListener::bind(bind).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
