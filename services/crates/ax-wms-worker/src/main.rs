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
    warehouse_sync_url: Option<String>,
    location_sync_url: Option<String>,
    material_issue_url: Option<String>,
    sto_dispatched_url: Option<String>,
    archive_url: Option<String>,
    internal_secret: String,
    max_attempts: i32,
    backoff_base_ms: u64,
    backoff_cap_ms: u64,
}

fn compute_backoff_ms(attempts: i32, base_ms: u64, cap_ms: u64) -> u64 {
    let exp = (attempts - 1).clamp(0, 20) as u32;
    base_ms.saturating_mul(2u64.pow(exp)).min(cap_ms)
}

/// 전송 실패 기록: attempts 증가 + 지수 백오프로 다음 재시도 시각 예약.
async fn schedule_retry(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cfg: &WorkerConfig,
    id: Uuid,
    attempts: i32,
) {
    let next_attempts = attempts.saturating_add(1);
    let backoff_ms = compute_backoff_ms(next_attempts, cfg.backoff_base_ms, cfg.backoff_cap_ms);
    if let Err(e) = sqlx::query(
        "UPDATE wms.outbox SET attempts = $2, \
         next_retry_at = NOW() + $3 * INTERVAL '1 millisecond' WHERE id = $1",
    )
    .bind(id)
    .bind(next_attempts)
    .bind(backoff_ms as f64)
    .execute(&mut **tx)
    .await
    {
        tracing::error!(%id, error = %e, "failed to schedule outbox retry");
    }
    if cfg.max_attempts > 0 && next_attempts >= cfg.max_attempts {
        tracing::error!(%id, attempts = next_attempts, "outbox event reached max attempts, relay stopped");
    }
}

async fn relay_event_type(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &WorkerConfig,
    event_type: &str,
    target_url: &str,
) {
    let Ok(mut tx) = pool.begin().await else {
        return;
    };

    let rows: Vec<(Uuid, String, Value, i32)> = match sqlx::query_as(
        "SELECT id, type, payload, attempts FROM wms.outbox \
         WHERE published_at IS NULL AND type = $1 \
         AND ($2 <= 0 OR attempts < $2) \
         AND (next_retry_at IS NULL OR next_retry_at <= NOW()) \
         ORDER BY created_at ASC LIMIT 20 FOR UPDATE SKIP LOCKED",
    )
    .bind(event_type)
    .bind(cfg.max_attempts)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, %event_type, "failed to poll business outbox");
            return;
        }
    };

    for (id, ev_type, payload, attempts) in rows {
        let res = http
            .post(target_url)
            .header("x-internal-event-secret", &cfg.internal_secret)
            .json(&payload)
            .send()
            .await;

        match res {
            Ok(resp) if resp.status().is_success() => {
                let _ = sqlx::query(
                    "UPDATE wms.outbox SET published_at = NOW(), attempts = attempts + 1 WHERE id = $1",
                )
                .bind(id)
                .execute(&mut *tx)
                .await;
                tracing::info!(%id, %ev_type, %target_url, "relayed outbox event");
            }
            Ok(resp) => {
                let status = resp.status();
                schedule_retry(&mut tx, cfg, id, attempts).await;
                tracing::warn!(%id, %ev_type, %status, "outbox relay returned non-2xx");
            }
            Err(e) => {
                schedule_retry(&mut tx, cfg, id, attempts).await;
                tracing::warn!(%id, %ev_type, error = %e, "outbox relay request failed");
            }
        }
    }

    let _ = tx.commit().await;
}

async fn relay_business_outbox(pool: &PgPool, http: &reqwest::Client, cfg: &WorkerConfig) {
    if let Some(url) = cfg.goods_issue_url.as_deref().filter(|u| !u.is_empty()) {
        relay_event_type(
            pool,
            http,
            cfg,
            "com.ax.wms.goods-issue.recorded.v1",
            url,
        )
        .await;
    }
    if let Some(url) = cfg.warehouse_sync_url.as_deref().filter(|u| !u.is_empty()) {
        relay_event_type(
            pool,
            http,
            cfg,
            "com.ax.wms.warehouse.synced.v1",
            url,
        )
        .await;
    }
    if let Some(url) = cfg.location_sync_url.as_deref().filter(|u| !u.is_empty()) {
        relay_event_type(
            pool,
            http,
            cfg,
            "com.ax.wms.location.synced.v1",
            url,
        )
        .await;
    }
    if let Some(url) = cfg.material_issue_url.as_deref().filter(|u| !u.is_empty()) {
        relay_event_type(
            pool,
            http,
            cfg,
            "com.ax.wms.material-issue.recorded.v1",
            url,
        )
        .await;
    }
    if let Some(url) = cfg.sto_dispatched_url.as_deref().filter(|u| !u.is_empty()) {
        relay_event_type(
            pool,
            http,
            cfg,
            "com.ax.wms.sto.dispatched.v1",
            url,
        )
        .await;
    }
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

    // 0 = 무제한 재시도
    let max_attempts: i32 = env::var("WMS_WORKER_MAX_ATTEMPTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let backoff_base_ms: u64 = env::var("WMS_WORKER_BACKOFF_BASE_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000);
    let backoff_cap_ms: u64 = env::var("WMS_WORKER_BACKOFF_CAP_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60_000);

    let cfg = WorkerConfig {
        goods_issue_url: env::var("OUTBOX_HTTP_GOODS_ISSUE_URL").ok(),
        warehouse_sync_url: env::var("OUTBOX_HTTP_WAREHOUSE_SYNC_URL").ok(),
        location_sync_url: env::var("OUTBOX_HTTP_LOCATION_SYNC_URL").ok(),
        material_issue_url: env::var("OUTBOX_HTTP_MATERIAL_ISSUE_URL").ok(),
        sto_dispatched_url: env::var("OUTBOX_HTTP_STO_DISPATCHED_URL").ok(),
        archive_url: env::var("ARCHIVE_URL").ok(),
        internal_secret: env::var("INTERNAL_EVENT_SECRET")
            .unwrap_or_else(|_| "ax-internal-dev-secret".to_string()),
        max_attempts,
        backoff_base_ms,
        backoff_cap_ms,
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
    use super::compute_backoff_ms;

    #[test]
    fn backoff_doubles_and_caps() {
        assert_eq!(compute_backoff_ms(0, 1000, 60_000), 1000);
        assert_eq!(compute_backoff_ms(1, 1000, 60_000), 1000);
        assert_eq!(compute_backoff_ms(2, 1000, 60_000), 2000);
        assert_eq!(compute_backoff_ms(3, 1000, 60_000), 4000);
        assert_eq!(compute_backoff_ms(7, 1000, 60_000), 60_000);
        assert_eq!(compute_backoff_ms(i32::MAX, u64::MAX, 60_000), 60_000);
    }
}
