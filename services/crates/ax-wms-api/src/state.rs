// ax-wms-api 공유 애플리케이션 상태 및 인증·DB 풀·내부 이벤트 시크릿 헬퍼.

use axum::http::HeaderMap;
use sqlx::PgPool;
use wms_core::auth::{AuthContext, JwtVerifier, WmsRole};
use wms_core::events::verify_internal_secret;
use wms_core::problem::ProblemDetails;

#[derive(Clone)]
pub struct AppState {
    pub pool: Option<PgPool>,
    pub verifier: JwtVerifier,
    pub internal_event_secret: String,
}

impl AppState {
    pub fn require_pool(&self) -> Result<&PgPool, ProblemDetails> {
        self.pool
            .as_ref()
            .ok_or_else(|| ProblemDetails::internal("DATABASE_URL is not configured"))
    }

    pub async fn authenticate(
        &self,
        headers: &HeaderMap,
        required: WmsRole,
        is_write: bool,
    ) -> Result<AuthContext, ProblemDetails> {
        let auth_header = headers.get("authorization").and_then(|v| v.to_str().ok());
        let ctx = self.verifier.verify_bearer(auth_header).await?;
        ctx.require_role(required, is_write)?;
        Ok(ctx)
    }

    pub fn verify_internal(&self, headers: &HeaderMap) -> Result<(), ProblemDetails> {
        let provided = headers
            .get("x-internal-event-secret")
            .and_then(|v| v.to_str().ok());
        if verify_internal_secret(&self.internal_event_secret, provided) {
            Ok(())
        } else {
            Err(ProblemDetails::unauthorized("Invalid internal event secret"))
        }
    }
}
