// AX-WMS 비동기 외부 I/F 워커(Outbox→ERP/Archive 릴레이, 라벨 출력 큐, WCS/AGV 어댑터 격리).

use std::env;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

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

    tracing::info!(poll_ms, "starting ax-wms-worker (outbox/archive/label/wcs isolation)");

    let mut ticker = tokio::time::interval(Duration::from_millis(poll_ms));
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                // P1에서 wms.outbox SKIP LOCKED 폴링 및 ERP/Archive 릴레이를 연결한다.
                tracing::debug!("ax-wms-worker heartbeat");
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("ax-wms-worker shutting down gracefully");
                break;
            }
        }
    }
    Ok(())
}
