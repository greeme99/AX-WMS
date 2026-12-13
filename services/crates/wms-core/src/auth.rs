// Keycloak JWKS JWT 검증, WMS 역할 계층(viewer<operator<approver<admin), company_code 경계 가드.

use crate::problem::ProblemDetails;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

/// WMS 표준 역할 계층 (`REQ-WMS-02`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WmsRole {
    Viewer = 1,
    Operator = 2,
    Approver = 3,
    Admin = 4,
}

/// JWT에서 추출한 표준 사용자 컨텍스트 (`openid email profile ax-claims`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthContext {
    pub sub: String,
    pub company_code: String,
    pub plant_code: Option<String>,
    pub roles: Vec<String>,
}

impl AuthContext {
    /// 요구 역할 이상 보유 여부 검증 (`platform:auditor`는 읽기 전용 Viewer 허용).
    pub fn require_role(&self, required: WmsRole, is_write: bool) -> Result<(), ProblemDetails> {
        if !is_write && self.roles.iter().any(|r| r == "platform:auditor") {
            return Ok(());
        }
        let max_role = self
            .roles
            .iter()
            .filter_map(|r| match r.as_str() {
                "wms:admin" | "platform:admin" => Some(WmsRole::Admin),
                "wms:approver" => Some(WmsRole::Approver),
                "wms:operator" => Some(WmsRole::Operator),
                "wms:viewer" => Some(WmsRole::Viewer),
                _ => None,
            })
            .max();

        match max_role {
            Some(level) if level >= required => Ok(()),
            _ => Err(ProblemDetails::forbidden(format!(
                "wms:{:?} role or higher is required",
                required
            ))),
        }
    }

    /// 테넌트(`company_code`) 경계 위반 차단.
    pub fn require_company(&self, target_company: &str) -> Result<(), ProblemDetails> {
        if self.company_code == target_company {
            Ok(())
        } else {
            Err(ProblemDetails::forbidden(
                "Cross-company access is prohibited",
            ))
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawClaims {
    sub: String,
    #[serde(default)]
    company_code: Option<String>,
    #[serde(rename = "companyCode", default)]
    company_code_camel: Option<String>,
    #[serde(default)]
    plant_code: Option<String>,
    #[serde(default)]
    roles: Vec<String>,
}

/// OIDC 설정 (운영 환경에서는 `audience` 필수).
#[derive(Debug, Clone)]
pub struct OidcConfig {
    pub issuer: String,
    pub audience: Option<String>,
    pub jwks_url: String,
    pub is_production: bool,
}

impl OidcConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.is_production && self.audience.as_deref().unwrap_or("").trim().is_empty() {
            return Err("OIDC_AUDIENCE is required when APP_ENV=production".to_string());
        }
        Ok(())
    }
}

struct CachedJwks {
    jwks: JwkSet,
    fetched_at: Instant,
}

/// JWKS 캐시 기반 JWT 검증기.
#[derive(Clone)]
pub struct JwtVerifier {
    config: OidcConfig,
    http: reqwest::Client,
    cache: Arc<RwLock<Option<CachedJwks>>>,
}

impl JwtVerifier {
    pub fn new(config: OidcConfig) -> Result<Self, String> {
        config.validate()?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| format!("failed to build http client: {e}"))?;
        Ok(Self {
            config,
            http,
            cache: Arc::new(RwLock::new(None)),
        })
    }

    /// Authorization 헤더에서 Bearer 토큰을 검증해 `AuthContext`를 반환한다.
    pub async fn verify_bearer(&self, auth_header: Option<&str>) -> Result<AuthContext, ProblemDetails> {
        let token = auth_header
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| ProblemDetails::unauthorized("Bearer token is required"))?;

        let header = decode_header(token)
            .map_err(|_| ProblemDetails::unauthorized("Malformed JWT header"))?;
        let kid = header
            .kid
            .ok_or_else(|| ProblemDetails::unauthorized("JWT header missing kid"))?;

        let jwks = self.get_jwks().await?;
        let jwk = jwks
            .find(&kid)
            .ok_or_else(|| ProblemDetails::unauthorized("Unknown signing key"))?;
        let key = DecodingKey::from_jwk(jwk)
            .map_err(|_| ProblemDetails::unauthorized("Invalid JWK"))?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.config.issuer]);
        if let Some(aud) = self.config.audience.as_deref().filter(|a| !a.is_empty()) {
            validation.set_audience(&[aud]);
        } else {
            validation.validate_aud = false;
        }

        let data = decode::<RawClaims>(token, &key, &validation)
            .map_err(|_| ProblemDetails::unauthorized("Token verification failed"))?;

        let company_code = data
            .claims
            .company_code
            .or(data.claims.company_code_camel)
            .filter(|c| !c.trim().is_empty())
            .ok_or_else(|| ProblemDetails::unauthorized("Missing company_code claim"))?;

        Ok(AuthContext {
            sub: data.claims.sub,
            company_code,
            plant_code: data.claims.plant_code,
            roles: data.claims.roles,
        })
    }

    async fn get_jwks(&self) -> Result<JwkSet, ProblemDetails> {
        {
            let guard = self.cache.read().await;
            if let Some(cached) = guard.as_ref() {
                if cached.fetched_at.elapsed() < Duration::from_secs(300) {
                    return Ok(cached.jwks.clone());
                }
            }
        }
        let jwks = self
            .http
            .get(&self.config.jwks_url)
            .send()
            .await
            .map_err(|_| ProblemDetails::unauthorized("JWKS endpoint unreachable"))?
            .json::<JwkSet>()
            .await
            .map_err(|_| ProblemDetails::unauthorized("Invalid JWKS response"))?;

        let mut guard = self.cache.write().await;
        *guard = Some(CachedJwks {
            jwks: jwks.clone(),
            fetched_at: Instant::now(),
        });
        Ok(jwks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_requires_audience_in_production() {
        let cfg = OidcConfig {
            issuer: "http://localhost:8080/realms/ax-enterprise".into(),
            audience: None,
            jwks_url: "http://localhost:8080/jwks".into(),
            is_production: true,
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rbac_role_hierarchy_and_auditor() {
        let viewer = AuthContext {
            sub: "u1".into(),
            company_code: "AX".into(),
            plant_code: Some("P01".into()),
            roles: vec!["wms:viewer".into()],
        };
        assert!(viewer.require_role(WmsRole::Viewer, false).is_ok());
        assert!(viewer.require_role(WmsRole::Operator, true).is_err());

        let auditor = AuthContext {
            sub: "u2".into(),
            company_code: "AX".into(),
            plant_code: None,
            roles: vec!["platform:auditor".into()],
        };
        assert!(auditor.require_role(WmsRole::Viewer, false).is_ok());
        assert!(auditor.require_role(WmsRole::Operator, true).is_err());
    }

    #[test]
    fn company_boundary_enforced() {
        let ctx = AuthContext {
            sub: "u1".into(),
            company_code: "AX".into(),
            plant_code: Some("P01".into()),
            roles: vec!["wms:operator".into()],
        };
        assert!(ctx.require_company("AX").is_ok());
        assert!(ctx.require_company("OTHER").is_err());
    }
}
