// AX-WMS 비동기 외부 I/F 워커 — wms.outbox SKIP LOCKED 폴링 → ERP 및 Event Archive(4050) 릴레이.

use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::env;
use std::time::Duration;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

struct WorkerConfig {
    goods_issue_url: Option<String>,
    archive_url: Option<String>,
    internal_secret: String,
}

async fn relay_business_outbox(pool: &PgPool, http: &reqwest::Client, cfg: &WorkerConfig) {
    let Some(target_url) = cfg.goods_issue_url.as_deref().filter(|u| !u.is_empty()) else {
        return;
    };

    let Ok(mut tx) = pool.begin().await else {
        return;
    };

    let rows: Vec<(Uuid, String, Value)> = match sqlx::query_as(
        "SELECT id, type, payload FROM wms.outbox \
         WHERE published_at IS NULL AND type = 'com.ax.wms.goods-issue.recorded.v1' AND attempts < 10 \
         ORDER BY created_at ASC LIMIT 20 FOR UPDATE SKIP LOCKED",
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "failed to poll business outbox");
            return;
        }
    };

    for (id, event_type, payload) in rows {
        // ERP expects one DomainEventEnvelope<GoodsIssuePayload> per SI line,
        // but WMS stores a single event with data.lines[]. Split here.
        let lines = payload
            .pointer("/data/lines")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        if lines.is_empty() {
            tracing::warn!(%id, "goods-issue event has no lines, skipping");
            let _ = sqlx::query("UPDATE wms.outbox SET attempts = attempts + 1 WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await;
            continue;
        }

        let source = payload.get("source").and_then(|v| v.as_str()).unwrap_or("urn:ax:wms");
        let time = payload.get("time").cloned().unwrap_or(Value::Null);

        let mut all_ok = true;
        for (idx, line) in lines.iter().enumerate() {
            // Deterministic id: same outbox event + same line index → same UUID on retry.
            // ERP uses this as inbox_events PK to block duplicates.
            let line_id = Uuid::new_v5(&id, idx.to_be_bytes().as_slice());
            let per_line_envelope = serde_json::json!({
                "id": line_id,
                "type": &event_type,
                "source": source,
                "time": time,
                "data": line,
            });

            let res = http
                .post(target_url)
                .header("x-internal-event-secret", &cfg.internal_secret)
                .json(&per_line_envelope)
                .send()
                .await;

            match res {
                Ok(resp) if resp.status().is_success() => {}
                Ok(resp) => {
                    let status = resp.status();
                    tracing::warn!(%id, %event_type, %status, "ERP relay returned non-2xx for line");
                    all_ok = false;
                    break;
                }
                Err(e) => {
                    tracing::warn!(%id, %event_type, error = %e, "ERP relay request failed for line");
                    all_ok = false;
                    break;
                }
            }
        }

        if all_ok {
            let _ = sqlx::query(
                "UPDATE wms.outbox SET published_at = NOW(), attempts = attempts + 1 WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await;
            tracing::info!(%id, %event_type, lines = lines.len(), "relayed goods-issue lines to ERP");
        } else {
            let _ = sqlx::query("UPDATE wms.outbox SET attempts = attempts + 1 WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await;
        }
    }

    let _ = tx.commit().await;
}

async fn relay_archive_outbox(pool: &PgPool, http: &reqwest::Client, cfg: &WorkerConfig) {
    let Some(archive_url) = cfg.archive_url.as_deref().filter(|u| !u.is_empty()) else {
        return;
    };

    let Ok(mut tx) = pool.begin().await else {
        return;
    };

    let rows: Vec<(Uuid, String, Value)> = match sqlx::query_as(
        "SELECT id, type, payload FROM wms.outbox \
         WHERE archived_at IS NULL \
         ORDER BY created_at ASC LIMIT 50 FOR UPDATE SKIP LOCKED",
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "failed to poll archive outbox");
            return;
        }
    };

    for (id, event_type, payload) in rows {
        let res = http
            .post(archive_url)
            .header("x-internal-event-secret", &cfg.internal_secret)
            .json(&payload)
            .send()
            .await;

        if matches!(res, Ok(resp) if resp.status().is_success()) {
            let _ = sqlx::query("UPDATE wms.outbox SET archived_at = NOW() WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await;
            tracing::debug!(%id, %event_type, "archived outbox event");
        }
    }

    let _ = tx.commit().await;
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .json()
        .init();

    let poll_ms: u64 = env::var("WMS_WORKER_POLL_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);

    let cfg = WorkerConfig {
        goods_issue_url: env::var("OUTBOX_HTTP_GOODS_ISSUE_URL").ok(),
        archive_url: env::var("ARCHIVE_URL").ok(),
        internal_secret: env::var("INTERNAL_EVENT_SECRET")
            .unwrap_or_else(|_| "ax-internal-dev-secret".to_string()),
    };

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?;

    let pool = match env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => Some(
            PgPoolOptions::new()
                .max_connections(5)
                .connect_lazy(&url)?,
        ),
        _ => None,
    };

    tracing::info!(
        poll_ms,
        has_db = pool.is_some(),
        "starting ax-wms-worker (outbox/archive/label/wcs isolation)"
    );

    let mut ticker = tokio::time::interval(Duration::from_millis(poll_ms));
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if let Some(ref p) = pool {
                    relay_business_outbox(p, &http, &cfg).await;
                    relay_archive_outbox(p, &http, &cfg).await;
                }
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("ax-wms-worker shutting down gracefully");
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;
    #[test]
    fn test_deterministic_line_id() {
        let id = Uuid::parse_str("110ecb35-0f66-4c74-8d7d-c35a2cd208be").unwrap();
        let id0a = Uuid::new_v5(&id, 0usize.to_be_bytes().as_slice());
        let id0b = Uuid::new_v5(&id, 0usize.to_be_bytes().as_slice());
        let id1 = Uuid::new_v5(&id, 1usize.to_be_bytes().as_slice());
        assert_eq!(id0a, id0b, "same input should produce same UUID");
        assert_ne!(id0a, id1, "different index should produce different UUID");
        assert_eq!(id0a.get_version_num(), 5, "should be v5");
        println!("v5 idx=0: {}", id0a);
        println!("v5 idx=1: {}", id1);
    }
}
