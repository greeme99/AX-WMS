// Idempotency-Key SHA-256 검증·캐시 저장 및 AuditLog 기록 헬퍼 (wms.idempotency_records, wms.audit_logs).

use crate::problem::ProblemDetails;
use chrono::{Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

/// 요청 페이로드의 결정적 SHA-256 해시를 반환한다.
pub fn hash_payload<T: Serialize>(payload: &T) -> Result<String, ProblemDetails> {
    let bytes = serde_json::to_vec(payload)
        .map_err(|_| ProblemDetails::internal("failed to serialize payload for hashing"))?;
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    Ok(hex::encode(hasher.finalize()))
}

/// 멱등성 스코프 생성 (`actor:company:method:path:key`).
pub fn build_idempotency_scope(
    actor_id: &str,
    company_code: &str,
    operation: &str,
    key: &str,
) -> String {
    format!("{actor_id}:{company_code}:{operation}:{key}")
}

/// 기존 멱등성 레코드 조회 결과.
pub enum IdempotencyLookup {
    New,
    Replay { status_code: i32, response: Value },
}

/// 동일 `Idempotency-Key` 재요청 여부를 확인한다 (다른 본문이면 409 Conflict).
pub async fn check_idempotency(
    pool: &PgPool,
    scope: &str,
    request_hash: &str,
) -> Result<IdempotencyLookup, ProblemDetails> {
    let row: Option<(String, String, Option<i32>, Option<Value>)> = sqlx::query_as(
        "SELECT request_hash, state, status_code, response \
         FROM wms.idempotency_records \
         WHERE scope = $1 AND expires_at > NOW()",
    )
    .bind(scope)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to query idempotency record"))?;

    match row {
        None => Ok(IdempotencyLookup::New),
        Some((stored_hash, state, status_code, response)) => {
            if stored_hash != request_hash {
                return Err(ProblemDetails::conflict(
                    "Idempotency-Key reused with different request payload",
                ));
            }
            if state == "COMPLETED" {
                if let (Some(code), Some(resp)) = (status_code, response) {
                    return Ok(IdempotencyLookup::Replay {
                        status_code: code,
                        response: resp,
                    });
                }
            }
            Err(ProblemDetails::conflict(
                "Request with same Idempotency-Key is currently in progress",
            ))
        }
    }
}

/// 트랜잭션 내에서 완료된 멱등성 응답을 저장한다 (24시간 보관).
pub async fn save_idempotency_tx(
    tx: &mut Transaction<'_, Postgres>,
    scope: &str,
    request_hash: &str,
    status_code: i32,
    response: &Value,
) -> Result<(), ProblemDetails> {
    let expires_at = Utc::now() + Duration::hours(24);
    sqlx::query(
        "INSERT INTO wms.idempotency_records (scope, request_hash, state, status_code, response, expires_at) \
         VALUES ($1, $2, 'COMPLETED', $3, $4, $5) \
         ON CONFLICT (scope) DO UPDATE SET state = 'COMPLETED', status_code = $3, response = $4, expires_at = $5",
    )
    .bind(scope)
    .bind(request_hash)
    .bind(status_code)
    .bind(response)
    .bind(expires_at)
    .execute(&mut **tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to store idempotency record"))?;
    Ok(())
}

/// 트랜잭션 내에서 감사 로그를 기록한다.
pub async fn record_audit_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor_id: &str,
    company_code: &str,
    action: &str,
    resource: &str,
    resource_id: Option<&str>,
    detail: Option<Value>,
) -> Result<(), ProblemDetails> {
    sqlx::query(
        "INSERT INTO wms.audit_logs (id, actor_id, action, resource, resource_id, company_code, detail) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::new_v4())
    .bind(actor_id)
    .bind(action)
    .bind(resource)
    .bind(resource_id)
    .bind(company_code)
    .bind(detail)
    .execute(&mut **tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to write audit log"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_hash_is_deterministic() {
        let a = hash_payload(&serde_json::json!({"qty": 10, "item": "A"})).unwrap();
        let b = hash_payload(&serde_json::json!({"qty": 10, "item": "A"})).unwrap();
        let c = hash_payload(&serde_json::json!({"qty": 11, "item": "A"})).unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
    }
}
