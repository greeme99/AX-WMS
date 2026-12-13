// AX-WMS 공통 DTO, RFC 9457 오류, CloudEvents, Keycloak JWKS JWT 및 RBAC·회사경계 가드.

pub mod auth;
pub mod events;
pub mod idempotency;
pub mod problem;

use serde::{Deserialize, Serialize};

/// 공통 API 성공 응답 래퍼 (camelCase JSON 표준).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<PageMeta>,
}

impl<T> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            success: true,
            data,
            meta: None,
        }
    }

    pub fn paged(data: T, page: u64, size: u64, total: u64) -> Self {
        Self {
            success: true,
            data,
            meta: Some(PageMeta { page, size, total }),
        }
    }
}

/// 공통 페이징 메타데이터.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMeta {
    pub page: u64,
    pub size: u64,
    pub total: u64,
}
