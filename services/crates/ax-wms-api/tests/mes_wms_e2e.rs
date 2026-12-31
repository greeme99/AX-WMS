// AX-MES ↔ AX-WMS 연계 E2E 통합 테스트 (Canonical Warehouse UUID · Custody Point · QMS Hold 게이트 · Pre-dispatch 대사).

use ax_wms_api::build_router;
use ax_wms_api::state::AppState;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{Duration, Utc};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::{Executor, PgPool};
use std::env;
use std::process::Command;
use uuid::Uuid;
use wms_core::auth::{JwtVerifier, OidcConfig};

struct EphemeralRsa {
    pem: Vec<u8>,
    jwks_json: Value,
    kid: String,
}

impl EphemeralRsa {
    fn generate() -> Self {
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
jwk = {"keys": [{"kty": "RSA", "use": "sig", "alg": "RS256", "kid": "mes-e2e-kid", "n": b64u(n_bytes), "e": b64u(e_bytes)}]}
print(json.dumps({"pem": pem.decode(), "jwks": jwk}))
"#;
        let out = Command::new("python3")
            .arg("-c")
            .arg(script)
            .output()
            .expect("python3 + openssl required");
        assert!(out.status.success());
        let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
        Self {
            pem: parsed["pem"].as_str().unwrap().as_bytes().to_vec(),
            jwks_json: parsed["jwks"].clone(),
            kid: "mes-e2e-kid".into(),
        }
    }

    fn sign_token(&self, issuer: &str, sub: &str, roles: &[&str]) -> String {
        #[derive(Serialize)]
        struct Claims<'a> {
            iss: &'a str,
            aud: &'a str,
            sub: &'a str,
            exp: usize,
            company_code: &'a str,
            plant_code: &'a str,
            roles: &'a [&'a str],
        }
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.kid.clone());
        let claims = Claims {
            iss: issuer,
            aud: "ax-wms-web",
            sub,
            exp: (Utc::now().timestamp() + 3600) as usize,
            company_code: "AX",
            plant_code: "P01",
            roles,
        };
        let key = EncodingKey::from_rsa_pem(&self.pem).unwrap();
        encode(&header, &claims, &key).unwrap()
    }
}

struct IsolatedDb {
    admin_url: String,
    db_name: String,
    pool: PgPool,
}

impl IsolatedDb {
    async fn create() -> Self {
        let admin_url = env::var("WMS_TEST_ADMIN_DATABASE_URL").unwrap_or_else(|_| {
            "postgresql://greeme:moon4606@127.0.0.1:15432/postgres".to_string()
        });
        let db_name = format!("ax_wms_mes_e2e_{}", Uuid::new_v4().simple());
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect(&admin_url)
            .await
            .unwrap();
        admin
            .execute(format!("CREATE DATABASE {db_name}").as_str())
            .await
            .unwrap();
        admin.close().await;

        let base = admin_url.rsplit_once('/').unwrap().0;
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(&format!("{base}/{db_name}"))
            .await
            .unwrap();
        pool.execute(include_str!("../migrations/202612140001_wms_baseline.sql"))
            .await
            .unwrap();
        pool.execute(include_str!("../migrations/202612140002_wms_hybrid_extensions.sql"))
            .await
            .unwrap();
        for sql in [
            include_str!("../migrations/202612300001_wms_timestamp_alignment.sql"),
            include_str!("../migrations/202612300002_outbox_retry_backoff.sql"),
            include_str!("../migrations/202612300003_stock_balances_updated_at_default.sql"),
        ] {
            pool.execute(sql).await.expect("follow-up migration failed");
        }

        Self {
            admin_url,
            db_name,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        if let Ok(admin) = PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.admin_url)
            .await
        {
            let _ = admin
                .execute(
                    format!(
                        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{}'",
                        self.db_name
                    )
                    .as_str(),
                )
                .await;
            let _ = admin
                .execute(format!("DROP DATABASE IF EXISTS {}", self.db_name).as_str())
                .await;
            admin.close().await;
        }
    }
}

#[tokio::test]
#[ignore = "requires local PostgreSQL at 127.0.0.1:15432 (run with --ignored)"]
async fn mes_wms_full_custody_and_reconciliation_e2e() {
    let rsa = EphemeralRsa::generate();
    let jwks_payload = rsa.jwks_json.clone();

    let jwks_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let jwks_addr = jwks_listener.local_addr().unwrap();
    let jwks_app = Router::new().route(
        "/certs",
        get(move || {
            let body = jwks_payload.clone();
            async move { Json(body) }
        }),
    );
    tokio::spawn(async move {
        axum::serve(jwks_listener, jwks_app).await.unwrap();
    });

    let db = IsolatedDb::create().await;
    let issuer = "http://localhost:8080/realms/ax-enterprise";
    let verifier = JwtVerifier::new(OidcConfig {
        issuer: issuer.into(),
        audience: Some("ax-wms-web".into()),
        jwks_url: format!("http://{jwks_addr}/certs"),
        is_production: true,
    })
    .unwrap();

    let secret = "mes-wms-e2e-secret";
    let app = build_router(AppState {
        pool: Some(db.pool.clone()),
        verifier,
        internal_event_secret: secret.into(),
    });
    let api_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_addr = api_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(api_listener, app).await.unwrap();
    });

    let base = format!("http://{api_addr}");
    let http = reqwest::Client::new();
    let t_admin = rsa.sign_token(issuer, "admin-1", &["wms:admin"]);
    let t_op = rsa.sign_token(issuer, "op-1", &["wms:operator"]);

    // [1] 창고 생성 → com.ax.wms.warehouse.synced.v1 Outbox + Internal Snapshot Canonical UUID 일치
    let wh: Value = http
        .post(format!("{base}/api/v1/warehouses"))
        .bearer_auth(&t_admin)
        .json(&json!({
            "code": "WH-P01-MAIN",
            "name": "P01 Main Factory WH",
            "plantCode": "P01"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let wh_id = wh["data"]["id"].as_str().unwrap().to_string();

    let wh_outbox: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM wms.outbox WHERE type = 'com.ax.wms.warehouse.synced.v1'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(wh_outbox, 1);

    let snap: Value = http
        .get(format!("{base}/api/v1/internal/warehouses/snapshot"))
        .header("x-internal-event-secret", secret)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(snap["data"][0]["id"], wh_id);
    assert_eq!(snap["data"][0]["code"], "WH-P01-MAIN");

    let loc: Value = http
        .post(format!("{base}/api/v1/locations"))
        .bearer_auth(&t_admin)
        .json(&json!({
            "warehouseId": wh_id,
            "code": "RAW-01",
            "type": "STORAGE",
            "zoneCode": "RAW",
            "maxSocPct": "50.00"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let loc_id = loc["data"]["id"].as_str().unwrap().to_string();

    // [2] 원자재 10 EA 입고 → QMS Hold 4 EA → MES 자재투입 7 EA 차단(422) → 5 EA 성공 + Replay + 409
    let raw_item = Uuid::new_v4();
    let gr: Value = http
        .post(format!("{base}/api/v1/goods-receipts"))
        .bearer_auth(&t_op)
        .json(&json!({
            "receiptNo": "GR-RAW-001",
            "warehouseId": wh_id,
            "referenceType": "PURCHASE_ORDER",
            "referenceNo": "PO-RAW-1",
            "lines": [{"locationId": loc_id, "itemId": raw_item, "quantity": "10", "uom": "EA", "lotNo": "RAW-LOT-1"}]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let gr_id = gr["data"]["id"].as_str().unwrap();
    assert_eq!(
        http.post(format!("{base}/api/v1/goods-receipts/{gr_id}/confirm"))
            .bearer_auth(&t_op)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    assert_eq!(
        http.post(format!("{base}/api/v1/internal/events/qms-hold-placed"))
            .header("x-internal-event-secret", secret)
            .json(&json!({
                "specversion": "1.0",
                "id": Uuid::new_v4(),
                "source": "urn:ax:qms",
                "type": "com.ax.qms.hold.placed.v1",
                "time": Utc::now(),
                "data": {
                    "companyCode": "AX",
                    "warehouseId": wh_id,
                    "locationId": loc_id,
                    "itemId": raw_item,
                    "lotNo": "RAW-LOT-1",
                    "uom": "EA",
                    "quantity": "4",
                    "qmsCaseId": Uuid::new_v4()
                }
            }))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    let wo_id = Uuid::new_v4();
    let r_over = http
        .post(format!("{base}/api/v1/mes/material-issues"))
        .header("x-internal-event-secret", secret)
        .json(&json!({
            "workOrderId": wo_id,
            "workOrderNo": "WO-2026-001",
            "operationCode": "OP-SMT-10",
            "warehouseId": wh_id,
            "locationId": loc_id,
            "itemId": raw_item,
            "lotNo": "RAW-LOT-1",
            "quantity": "7",
            "uom": "EA"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_over.status(), 422);

    let mat_body = json!({
        "workOrderId": wo_id,
        "workOrderNo": "WO-2026-001",
        "operationCode": "OP-SMT-10",
        "warehouseId": wh_id,
        "locationId": loc_id,
        "itemId": raw_item,
        "lotNo": "RAW-LOT-1",
        "quantity": "5",
        "uom": "EA"
    });
    let r_mat = http
        .post(format!("{base}/api/v1/mes/material-issues"))
        .header("x-internal-event-secret", secret)
        .header("idempotency-key", "mes-mat-1")
        .json(&mat_body)
        .send()
        .await
        .unwrap();
    assert_eq!(r_mat.status(), 201);
    let r_mat_json: Value = r_mat.json().await.unwrap();
    assert_eq!(r_mat_json["data"]["balanceAfter"], "5.000");

    // 멱등 Replay + 다른 본문 409
    assert_eq!(
        http.post(format!("{base}/api/v1/mes/material-issues"))
            .header("x-internal-event-secret", secret)
            .header("idempotency-key", "mes-mat-1")
            .json(&mat_body)
            .send()
            .await
            .unwrap()
            .status(),
        201
    );
    let mut diff_mat = mat_body.clone();
    diff_mat["quantity"] = json!("4");
    assert_eq!(
        http.post(format!("{base}/api/v1/mes/material-issues"))
            .header("x-internal-event-secret", secret)
            .header("idempotency-key", "mes-mat-1")
            .json(&diff_mat)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );

    // [3] MES 완제품 입고 인계 (생산 LOT + UDI + 유효기간 + SoC 30%)
    let fg_item = Uuid::new_v4();
    let r_fg = http
        .post(format!("{base}/api/v1/mes/finished-goods-receipts"))
        .header("x-internal-event-secret", secret)
        .header("idempotency-key", "mes-fg-1")
        .json(&json!({
            "workOrderId": wo_id,
            "workOrderNo": "WO-2026-001",
            "productionLotNo": "PROD-LOT-2026-01",
            "warehouseId": wh_id,
            "locationId": loc_id,
            "itemId": fg_item,
            "quantity": "10",
            "uom": "EA",
            "expiresAt": Utc::now() + Duration::days(180),
            "udiCode": "(01)08801234567890",
            "socPct": "30"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_fg.status(), 201);

    // [4] ERP 출하지시 수신(8 EA) → 할당 → Pre-dispatch 대사 API 검증
    let si_id = Uuid::new_v4();
    let src_line_id = Uuid::new_v4();
    assert_eq!(
        http.post(format!("{base}/api/v1/internal/events/erp-shipment-instruction-issued"))
            .header("x-internal-event-secret", secret)
            .json(&json!({
                "specversion": "1.0",
                "id": Uuid::new_v4(),
                "source": "urn:ax:erp",
                "type": "com.ax.erp.shipment-instruction.issued.v1",
                "time": Utc::now(),
                "data": {
                    "shipmentInstructionId": si_id,
                    "shipmentInstructionNo": "SI-MES-001",
                    "companyCode": "AX",
                    "warehouseCode": "WH-P01-MAIN",
                    "salesOrderId": Uuid::new_v4(),
                    "requestedShipAt": Utc::now(),
                    "lines": [{
                        "sourceLineId": src_line_id,
                        "salesOrderLineId": Uuid::new_v4(),
                        "itemId": fg_item,
                        "instructedQty": "8",
                        "uom": "EA",
                        "lotPolicy": "FEFO"
                    }]
                }
            }))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    let pre: Value = http
        .get(format!("{base}/api/v1/outbound-orders/by-instruction/{si_id}"))
        .header("x-internal-event-secret", secret)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let order_id = pre["data"]["order"]["id"].as_str().unwrap().to_string();
    let line_id = pre["data"]["lines"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(pre["data"]["canonicalWarehouseId"], wh_id);

    assert_eq!(
        http.post(format!("{base}/api/v1/outbound-orders/{order_id}/allocate"))
            .bearer_auth(&t_op)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    let pre_alloc: Value = http
        .get(format!("{base}/api/v1/outbound-orders/by-instruction/{si_id}"))
        .header("x-internal-event-secret", secret)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pre_alloc["data"]["order"]["status"], "ALLOCATED");
    assert_eq!(pre_alloc["data"]["lotAllocations"][0]["lotNo"], "PROD-LOT-2026-01");
    assert_eq!(pre_alloc["data"]["lotAllocations"][0]["allocatedQty"], "8.000");

    // [5] 부분 피킹(3 EA) → 부분 출고 → Unknown-Outcome 재대사 확인
    assert_eq!(
        http.post(format!("{base}/api/v1/outbound-orders/{order_id}/picks"))
            .bearer_auth(&t_op)
            .json(&json!({"lines": [{"outboundLineId": line_id, "quantity": "3"}]}))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        http.post(format!("{base}/api/v1/outbound-orders/{order_id}/goods-issues"))
            .bearer_auth(&t_op)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    let post_issue: Value = http
        .get(format!("{base}/api/v1/outbound-orders/by-instruction/{si_id}"))
        .header("x-internal-event-secret", secret)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(post_issue["data"]["order"]["status"], "PARTIALLY_ISSUED");
    assert_eq!(post_issue["data"]["lines"][0]["issuedQty"], "3.000");
    assert_eq!(post_issue["data"]["lotAllocations"][0]["issuedQty"], "3.000");

    db.cleanup().await;
}
