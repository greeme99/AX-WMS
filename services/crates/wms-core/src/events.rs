// CloudEvents 1.0 표준 봉투 및 내부 이벤트 시크릿 검증 유틸리티.

use crate::problem::ProblemDetails;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

/// CloudEvents 1.0 표준 봉투 (`STD-ARC-05`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudEvent<T> {
    pub specversion: String,
    pub id: Uuid,
    pub source: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub time: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub data: T,
}

impl<T> CloudEvent<T> {
    pub fn new(event_type: impl Into<String>, subject: Option<String>, data: T) -> Self {
        Self {
            specversion: "1.0".to_string(),
            id: Uuid::new_v4(),
            source: "urn:ax:wms".to_string(),
            event_type: event_type.into(),
            time: Utc::now(),
            subject,
            data,
        }
    }
}

/// 내부 이벤트 릴레이 `X-Internal-Event-Secret` 상수 시간 비교 검증.
pub fn verify_internal_secret(expected: &str, provided: Option<&str>) -> bool {
    let Some(given) = provided else {
        return false;
    };
    if expected.is_empty() || expected.len() != given.len() {
        return false;
    }
    expected
        .bytes()
        .zip(given.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// 동일 트랜잭션 내에서 `wms.outbox`에 CloudEvents 1.0 레코드를 기록한다.
pub async fn insert_outbox_tx<T: Serialize>(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    subject: Option<String>,
    data: &T,
) -> Result<Uuid, ProblemDetails> {
    let envelope = CloudEvent::new(event_type, subject, data);
    let payload: Value = serde_json::to_value(&envelope)
        .map_err(|_| ProblemDetails::internal("failed to serialize outbox event"))?;

    sqlx::query(
        "INSERT INTO wms.outbox (id, type, source, time, payload) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(envelope.id)
    .bind(&envelope.event_type)
    .bind(&envelope.source)
    .bind(envelope.time)
    .bind(payload)
    .execute(&mut **tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to insert outbox record"))?;

    Ok(envelope.id)
}
