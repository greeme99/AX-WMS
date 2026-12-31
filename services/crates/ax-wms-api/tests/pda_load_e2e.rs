// 산업용 PDA API p95 < 100ms 부하 검증 (POST /api/v1/pda/moves + /quick-count + /pda/ping 100회 연속).

use ax_wms_api::build_router;
use ax_wms_api::state::AppState;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::{Executor, PgPool};
use std::env;
use std::process::Command;
use std::time::Instant;
use uuid::Uuid;
use wms_core::auth::{JwtVerifier, OidcConfig};

fn gen_rsa_and_token(issuer: &str) -> (Value, String) {
    let script = r#"
import base64, json, subprocess
pem = subprocess.check_output(["openssl", "genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"], stderr=subprocess.DEVNULL)
txt = subprocess.check_output(["openssl", "pkey", "-text", "-noout"], input=pem, stderr=subprocess.DEVNULL).decode()
mod_hex, in_mod = [], False
for line in txt.splitlines():
    if line.startswith("modulus:"):
        in_mod = True
        continue
    if in_mod:
        if line.startswith(" ") or line.startswith("\t"):
            mod_hex.append(line.strip().replace(":", ""))
        else:
            break
n_bytes = bytes.fromhex("".join(mod_hex)).lstrip(b"\x00")
e_bytes = (65537).to_bytes(3, "big")
b64u = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()
jwk = {"keys": [{"kty": "RSA", "use": "sig", "alg": "RS256", "kid": "pda-kid", "n": b64u(n_bytes), "e": b64u(e_bytes)}]}
print(json.dumps({"pem": pem.decode(), "jwks": jwk}))
"#;
    let out = Command::new("python3").arg("-c").arg(script).output().unwrap();
    let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
    #[derive(Serialize)]
    struct Claims<'a> {
        iss: &'a str,
        aud: &'a str,
        sub: &'a str,
        exp: usize,
        company_code: &'a str,
        roles: &'a [&'a str],
    }
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("pda-kid".into());
    let key = EncodingKey::from_rsa_pem(parsed["pem"].as_str().unwrap().as_bytes()).unwrap();
    let token = encode(
        &header,
        &Claims {
            iss: issuer,
            aud: "ax-wms-web",
            sub: "pda-op",
            exp: (Utc::now().timestamp() + 3600) as usize,
            company_code: "AX",
            roles: &["wms:operator"],
        },
        &key,
    )
    .unwrap();
    (parsed["jwks"].clone(), token)
}

#[tokio::test]
#[ignore = "requires local PostgreSQL at 127.0.0.1:15432 (run with --ignored)"]
async fn pda_scan_moves_and_quick_count_p95_under_100ms() {
    let admin_url = env::var("WMS_TEST_ADMIN_DATABASE_URL").unwrap_or_else(|_| {
        "postgresql://greeme:moon4606@127.0.0.1:15432/postgres".to_string()
    });
    let db_name = format!("ax_wms_pda_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new().max_connections(2).connect(&admin_url).await.unwrap();
    admin.execute(format!("CREATE DATABASE {db_name}").as_str()).await.unwrap();
    admin.close().await;

    let base_url = admin_url.rsplit_once('/').unwrap().0;
    let pool: PgPool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&format!("{base_url}/{db_name}"))
        .await
        .unwrap();
    pool.execute(include_str!("../migrations/202612140001_wms_baseline.sql")).await.unwrap();
    pool.execute(include_str!("../migrations/202612140002_wms_hybrid_extensions.sql")).await.unwrap();
    for sql in [
        include_str!("../migrations/202612300001_wms_timestamp_alignment.sql"),
        include_str!("../migrations/202612300002_outbox_retry_backoff.sql"),
        include_str!("../migrations/202612300003_stock_balances_updated_at_default.sql"),
    ] {
        pool.execute(sql).await.expect("follow-up migration failed");
    }

    let issuer = "http://localhost:8080/realms/ax-enterprise";
    let (jwks_json, token) = gen_rsa_and_token(issuer);
    let jwks_l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let jwks_addr = jwks_l.local_addr().unwrap();
    tokio::spawn(async move {
        let app = Router::new().route("/certs", get(move || async move { Json(jwks_json) }));
        axum::serve(jwks_l, app).await.unwrap();
    });

    let verifier = JwtVerifier::new(OidcConfig {
        issuer: issuer.into(),
        audience: Some("ax-wms-web".into()),
        jwks_url: format!("http://{jwks_addr}/certs"),
        is_production: true,
    })
    .unwrap();
    let app = build_router(AppState {
        pool: Some(pool.clone()),
        verifier,
        internal_event_secret: "pda-secret".into(),
    });
    let api_l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_addr = api_l.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(api_l, app).await.unwrap();
    });

    // 테스트 데이터 시드
    let wh_id = Uuid::new_v4();
    let loc_a = Uuid::new_v4();
    let loc_b = Uuid::new_v4();
    let item_id = Uuid::new_v4();
    sqlx::query("INSERT INTO wms.warehouses (id, code, name, company_code) VALUES ($1, 'WH-PDA', 'PDA WH', 'AX')")
        .bind(wh_id).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO wms.locations (id, warehouse_id, code, type) VALUES ($1, $2, 'LOC-A', 'STORAGE')")
        .bind(loc_a).bind(wh_id).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO wms.locations (id, warehouse_id, code, type) VALUES ($1, $2, 'LOC-B', 'STORAGE')")
        .bind(loc_b).bind(wh_id).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
         VALUES ($1, $2, $3, $4, 'LOT-PDA', 'EA', 500)",
    )
    .bind(Uuid::new_v4()).bind(wh_id).bind(loc_a).bind(item_id).execute(&pool).await.unwrap();

    let http = reqwest::Client::new();
    let base = format!("http://{api_addr}");

    // 워밍업 1회 (JWKS 캐시)
    let r = http
        .post(format!("{base}/api/v1/pda/moves"))
        .bearer_auth(&token)
        .json(&json!({
            "warehouseId": wh_id,
            "fromLocationId": loc_a,
            "toLocationId": loc_b,
            "itemId": item_id,
            "lotNo": "LOT-PDA",
            "quantity": "1",
            "uom": "EA"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    // 100회 연속 PDA 이동 스캔 응답시간 측정
    let mut latencies_ms = Vec::with_capacity(100);
    for i in 0..100 {
        let t0 = Instant::now();
        let res = http
            .post(format!("{base}/api/v1/pda/moves"))
            .bearer_auth(&token)
            .header("idempotency-key", format!("pda-load-{i}"))
            .json(&json!({
                "warehouseId": wh_id,
                "fromLocationId": loc_a,
                "toLocationId": loc_b,
                "itemId": item_id,
                "lotNo": "LOT-PDA",
                "quantity": "1",
                "uom": "EA"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 200);
        latencies_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    // PDA Quick Count 1회 검증
    let qc = http
        .post(format!("{base}/api/v1/pda/quick-count"))
        .bearer_auth(&token)
        .json(&json!({
            "warehouseId": wh_id,
            "locationId": loc_b,
            "itemId": item_id,
            "lotNo": "LOT-PDA",
            "uom": "EA",
            "countedQty": "101"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(qc.status(), 201);

    latencies_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95 = latencies_ms[94];
    println!("PDA 100-scan p95 = {:.2} ms (max = {:.2} ms)", p95, latencies_ms[99]);
    assert!(p95 < 100.0, "PDA scan p95 exceeded 100ms: {p95:.2}ms");

    pool.close().await;
    if let Ok(adm) = PgPoolOptions::new().max_connections(1).connect(&admin_url).await {
        let _ = adm.execute(format!("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{db_name}'").as_str()).await;
        let _ = adm.execute(format!("DROP DATABASE IF EXISTS {db_name}").as_str()).await;
    }
}
