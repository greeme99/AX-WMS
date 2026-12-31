// 실 HTTP 서버 + RS256 JWKS + 격리 PostgreSQL 전체 비즈니스 관통 E2E 테스트 (RBAC·Idempotency·SoC·O2C 부분출고·STO·실사·랙·라벨).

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
use uuid::Uuid;
use wms_core::auth::{JwtVerifier, OidcConfig};

struct EphemeralRsa {
    pem: Vec<u8>,
    jwks_json: Value,
    kid: String,
}

impl EphemeralRsa {
    /// 테스트 실행 시 openssl+python3로 일회성 2048bit RSA 키쌍과 JWKS JSON을 생성한다(하드코딩 비밀키 0).
    fn generate() -> Self {
        let script = r#"
import base64, json, subprocess, sys
pem = subprocess.check_output(["openssl", "genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"], stderr=subprocess.DEVNULL)
txt = subprocess.check_output(["openssl", "pkey", "-text", "-noout"], input=pem, stderr=subprocess.DEVNULL).decode()
lines = txt.splitlines()
mod_hex = []
in_mod = False
for line in lines:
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
jwk = {"keys": [{"kty": "RSA", "use": "sig", "alg": "RS256", "kid": "e2e-kid-1", "n": b64u(n_bytes), "e": b64u(e_bytes)}]}
print(json.dumps({"pem": pem.decode(), "jwks": jwk}))
"#;
        let out = Command::new("python3")
            .arg("-c")
            .arg(script)
            .output()
            .expect("python3 + openssl required for E2E RSA keygen");
        assert!(out.status.success(), "RSA keygen failed");
        let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
        Self {
            pem: parsed["pem"].as_str().unwrap().as_bytes().to_vec(),
            jwks_json: parsed["jwks"].clone(),
            kid: "e2e-kid-1".into(),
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
            plant_code: "P02",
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
        let db_name = format!("ax_wms_e2e_{}", Uuid::new_v4().simple());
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
async fn http_e2e_full_wms_lifecycle() {
    let rsa = EphemeralRsa::generate();
    let jwks_payload = rsa.jwks_json.clone();

    // 1. 로컬 모의 JWKS 서버 기동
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

    // 2. 격리 PG + ax-wms-api 실 HTTP 서버 기동
    let db = IsolatedDb::create().await;
    let issuer = "http://localhost:8080/realms/ax-enterprise";
    let verifier = JwtVerifier::new(OidcConfig {
        issuer: issuer.into(),
        audience: Some("ax-wms-web".into()),
        jwks_url: format!("http://{jwks_addr}/certs"),
        is_production: true,
    })
    .unwrap();

    let app = build_router(AppState {
        pool: Some(db.pool.clone()),
        verifier,
        internal_event_secret: "e2e-secret".into(),
    });
    let api_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_addr = api_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(api_listener, app).await.unwrap();
    });

    let base = format!("http://{api_addr}");
    let http = reqwest::Client::new();
    let t_viewer = rsa.sign_token(issuer, "viewer-1", &["wms:viewer"]);
    let t_operator = rsa.sign_token(issuer, "op-1", &["wms:operator"]);
    let t_approver = rsa.sign_token(issuer, "appr-1", &["wms:approver"]);
    let t_admin = rsa.sign_token(issuer, "admin-1", &["wms:admin"]);

    // [1] RBAC 403 차단 + 창고 2개(P02 배터리 공장, US 판매법인) & 로케이션 생성
    let r = http
        .post(format!("{base}/api/v1/warehouses"))
        .bearer_auth(&t_viewer)
        .json(&json!({"code": "WH-P02-BAT", "name": "Battery Plant WH"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);

    let wh_src: Value = http
        .post(format!("{base}/api/v1/warehouses"))
        .bearer_auth(&t_admin)
        .json(&json!({
            "code": "WH-P02-BAT",
            "name": "Battery Plant WH",
            "plantCode": "P02",
            "warehouseType": "MANUFACTURING",
            "countryCode": "KR",
            "timezone": "Asia/Seoul"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let wh_src_id = wh_src["data"]["id"].as_str().unwrap().to_string();

    let wh_dst: Value = http
        .post(format!("{base}/api/v1/warehouses"))
        .bearer_auth(&t_admin)
        .json(&json!({
            "code": "WH-US-HUB",
            "name": "US Sales Hub",
            "plantCode": "S01",
            "warehouseType": "SALES_HUB",
            "countryCode": "US",
            "timezone": "America/Chicago"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let wh_dst_id = wh_dst["data"]["id"].as_str().unwrap().to_string();

    let loc_src: Value = http
        .post(format!("{base}/api/v1/locations"))
        .bearer_auth(&t_admin)
        .json(&json!({
            "warehouseId": wh_src_id,
            "code": "R01-01-01",
            "type": "STORAGE",
            "zoneCode": "HAZ-A",
            "rackCode": "R01",
            "hazmatClass": "LI-ION",
            "maxSocPct": "50.00"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let loc_src_id = loc_src["data"]["id"].as_str().unwrap().to_string();

    let loc_dst: Value = http
        .post(format!("{base}/api/v1/locations"))
        .bearer_auth(&t_admin)
        .json(&json!({
            "warehouseId": wh_dst_id,
            "code": "US-A01",
            "type": "STORAGE",
            "zoneCode": "GEN"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let loc_dst_id = loc_dst["data"]["id"].as_str().unwrap().to_string();

    // [2] 이원화 SKU 프로파일 + Box→EA 환산
    let item_id = Uuid::new_v4();
    let r = http
        .put(format!("{base}/api/v1/item-profiles/{item_id}"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "trackingMode": "SERIAL_LOT",
            "allocationRule": "FEFO",
            "packQtyBox": "24",
            "hazmatFlag": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    let conv: Value = http
        .post(format!("{base}/api/v1/item-profiles/{item_id}/convert"))
        .bearer_auth(&t_viewer)
        .json(&json!({"unit": "BOX", "quantity": "3"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conv["data"]["baseQty"], "72.000");

    // [3] 입고: SoC 65% → 422 차단, SoC 30% + Idempotency-Key Replay + 409 Conflict + 확정
    let r_soc_fail = http
        .post(format!("{base}/api/v1/goods-receipts"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "receiptNo": "GR-BAD-SOC",
            "warehouseId": wh_src_id,
            "referenceType": "PURCHASE_ORDER",
            "referenceNo": "PO-001",
            "lines": [{"locationId": loc_src_id, "itemId": item_id, "quantity": "15", "uom": "EA", "lotNo": "LOT-1", "socPct": "65"}]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_soc_fail.status(), 422);

    let gr_body = json!({
        "receiptNo": "GR-2026-001",
        "warehouseId": wh_src_id,
        "referenceType": "PURCHASE_ORDER",
        "referenceNo": "PO-001",
        "lines": [{"locationId": loc_src_id, "itemId": item_id, "quantity": "15", "uom": "EA", "lotNo": "LOT-1", "socPct": "30"}]
    });
    let r_gr = http
        .post(format!("{base}/api/v1/goods-receipts"))
        .bearer_auth(&t_operator)
        .header("idempotency-key", "idem-gr-1")
        .json(&gr_body)
        .send()
        .await
        .unwrap();
    assert_eq!(r_gr.status(), 201);
    let gr_json: Value = r_gr.json().await.unwrap();
    let gr_id = gr_json["data"]["id"].as_str().unwrap().to_string();

    // 동일 Idempotency-Key + 동일 본문 → Replay
    let r_replay = http
        .post(format!("{base}/api/v1/goods-receipts"))
        .bearer_auth(&t_operator)
        .header("idempotency-key", "idem-gr-1")
        .json(&gr_body)
        .send()
        .await
        .unwrap();
    assert_eq!(r_replay.status(), 201);

    // 동일 Idempotency-Key + 다른 본문 → 409 Conflict
    let mut bad_body = gr_body.clone();
    bad_body["receiptNo"] = json!("GR-DIFF");
    let r_conflict = http
        .post(format!("{base}/api/v1/goods-receipts"))
        .bearer_auth(&t_operator)
        .header("idempotency-key", "idem-gr-1")
        .json(&bad_body)
        .send()
        .await
        .unwrap();
    assert_eq!(r_conflict.status(), 409);

    let r_confirm = http
        .post(format!("{base}/api/v1/goods-receipts/{gr_id}/confirm"))
        .bearer_auth(&t_operator)
        .send()
        .await
        .unwrap();
    assert_eq!(r_confirm.status(), 200);

    // [4] ERP 출하지시(10 EA) → 할당 → 4 EA 부분 피킹 → 부분 출고(4+6 Backorder)
    let ship_id = Uuid::new_v4();
    let src_line_id = Uuid::new_v4();
    let r_si = http
        .post(format!("{base}/api/v1/internal/events/erp-shipment-instruction-issued"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&json!({
            "specversion": "1.0",
            "id": Uuid::new_v4(),
            "source": "urn:ax:erp",
            "type": "com.ax.erp.shipment-instruction.issued.v1",
            "time": Utc::now(),
            "data": {
                "shipmentInstructionId": ship_id,
                "shipmentInstructionNo": "SI-2026-001",
                "companyCode": "AX",
                "warehouseCode": "WH-P02-BAT",
                "salesOrderId": Uuid::new_v4(),
                "requestedShipAt": Utc::now(),
                "lines": [{
                    "sourceLineId": src_line_id,
                    "salesOrderLineId": Uuid::new_v4(),
                    "itemId": item_id,
                    "instructedQty": "10",
                    "uom": "EA",
                    "lotPolicy": "FEFO"
                }]
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_si.status(), 200);

    let orders: Value = http
        .get(format!("{base}/api/v1/outbound-orders"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let order_id = orders["data"][0]["id"].as_str().unwrap().to_string();

    let r_alloc = http
        .post(format!("{base}/api/v1/outbound-orders/{order_id}/allocate"))
        .bearer_auth(&t_operator)
        .send()
        .await
        .unwrap();
    assert_eq!(r_alloc.status(), 200);

    let line_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM wms.outbound_order_lines WHERE outbound_order_id = $1",
    )
    .bind(Uuid::parse_str(&order_id).unwrap())
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let r_pick = http
        .post(format!("{base}/api/v1/outbound-orders/{order_id}/picks"))
        .bearer_auth(&t_operator)
        .json(&json!({"lines": [{"outboundLineId": line_id, "quantity": "4"}]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r_pick.status(), 200);

    let gi: Value = http
        .post(format!("{base}/api/v1/outbound-orders/{order_id}/goods-issues"))
        .bearer_auth(&t_operator)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(gi["data"]["status"], "PARTIALLY_ISSUED");
    assert_eq!(gi["data"]["issuedTotal"], "4.000");
    assert_eq!(gi["data"]["backorderTotal"], "6.000");

    // [5] 12거점 사간이동(STO): P02 → US Hub (2 EA)
    let sto: Value = http
        .post(format!("{base}/api/v1/transfers"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "stoNo": "STO-KR-US-001",
            "fromWarehouseId": wh_src_id,
            "toWarehouseId": wh_dst_id,
            "customsDocNo": "EXP-2026-99",
            "lines": [{"itemId": item_id, "lotNo": "LOT-1", "quantity": "2", "uom": "EA"}]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sto_id = sto["data"]["id"].as_str().unwrap().to_string();

    let r_disp: Value = http
        .post(format!("{base}/api/v1/transfers/{sto_id}/dispatch"))
        .bearer_auth(&t_operator)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_disp["data"]["status"], "IN_TRANSIT");

    let r_recv: Value = http
        .post(format!("{base}/api/v1/transfers/{sto_id}/receive"))
        .bearer_auth(&t_operator)
        .json(&json!({"targetLocationId": loc_dst_id}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_recv["data"]["status"], "RECEIVED");

    // [6] 재고 실사: operator 승인 403 차단 → approver 승인 200
    let cc: Value = http
        .post(format!("{base}/api/v1/cycle-counts"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "countNo": "CC-US-001",
            "warehouseId": wh_dst_id,
            "locationId": loc_dst_id,
            "lines": [{"itemId": item_id, "lotNo": "LOT-1", "uom": "EA", "countedQty": "3"}]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let cc_id = cc["data"]["id"].as_str().unwrap().to_string();

    let r_cc_403 = http
        .post(format!("{base}/api/v1/cycle-counts/{cc_id}/approve"))
        .bearer_auth(&t_operator)
        .send()
        .await
        .unwrap();
    assert_eq!(r_cc_403.status(), 403);

    let r_cc_ok: Value = http
        .post(format!("{base}/api/v1/cycle-counts/{cc_id}/approve"))
        .bearer_auth(&t_approver)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_cc_ok["data"]["status"], "POSTED");

    // [7] 랙 시각화 · ZPL 라벨 · 수출 패킹 리스트
    let rack: Value = http
        .get(format!("{base}/api/v1/racks/map"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rack["data"].as_array().unwrap().len(), 2);

    let zpl: Value = http
        .post(format!("{base}/api/v1/labels/zpl"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "warehouseId": wh_src_id,
            "template": "SAMSUNG_STD",
            "itemCode": "BAT-21700",
            "itemName": "Cell",
            "lotNo": "LOT-1",
            "quantity": "4",
            "uom": "EA",
            "warehouseCode": "WH-P02-BAT"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(zpl["data"]["zpl"].as_str().unwrap().starts_with("^XA"));

    let outbox_cnt: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wms.outbox")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(outbox_cnt, 8); // 2 WH_SYNC + 2 LOC_SYNC + GR + GI + STO + ADJUSTMENT

    // [8] QMS 품질 Hold (2 EA 격리 + 중복 멱등) → Release (2 EA 복원)
    let hold_ev_id = Uuid::new_v4();
    let qms_case_id = Uuid::new_v4();
    let hold_payload = json!({
        "specversion": "1.0",
        "id": hold_ev_id,
        "source": "urn:ax:qms",
        "type": "com.ax.qms.hold.placed.v1",
        "time": Utc::now(),
        "data": {
            "companyCode": "AX",
            "warehouseId": wh_dst_id,
            "locationId": loc_dst_id,
            "itemId": item_id,
            "lotNo": "LOT-1",
            "uom": "EA",
            "quantity": "2",
            "qmsCaseId": qms_case_id
        }
    });
    let r_hold: Value = http
        .post(format!("{base}/api/v1/internal/events/qms-hold-placed"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&hold_payload)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_hold["data"], "APPLIED");

    // 동일 이벤트 재전송 → 멱등 NOOP
    let r_hold_dup: Value = http
        .post(format!("{base}/api/v1/internal/events/qms-hold-placed"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&hold_payload)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_hold_dup["data"], "NOOP_DUPLICATE_EVENT");

    // Hold 해제 → 가용재고 복원
    let r_rel: Value = http
        .post(format!("{base}/api/v1/internal/events/qms-hold-released"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&json!({
            "specversion": "1.0",
            "id": Uuid::new_v4(),
            "source": "urn:ax:qms",
            "type": "com.ax.qms.hold.released.v1",
            "time": Utc::now(),
            "data": {
                "companyCode": "AX",
                "warehouseId": wh_dst_id,
                "locationId": loc_dst_id,
                "itemId": item_id,
                "lotNo": "LOT-1",
                "uom": "EA",
                "quantity": "2",
                "qmsCaseId": qms_case_id
            }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_rel["data"], "APPLIED");

    let stock_dst: Value = http
        .get(format!("{base}/api/v1/stock?warehouseId={wh_dst_id}"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(stock_dst["data"][0]["hold"], "0");
    assert_eq!(stock_dst["data"][0]["available"], "3.000");

    // [9] 직접 재고조정(approver) · 원장 조회 · Outbox 관측 · EHS 규제 소비 · PDF 라벨
    let adj: Value = http
        .post(format!("{base}/api/v1/adjustments"))
        .bearer_auth(&t_approver)
        .json(&json!({
            "warehouseId": wh_dst_id,
            "locationId": loc_dst_id,
            "itemId": item_id,
            "lotNo": "LOT-1",
            "uom": "EA",
            "delta": "2",
            "reason": "Found extra units"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(adj["data"]["qtyAfter"], "5.000");

    let ledger: Value = http
        .get(format!("{base}/api/v1/inventory/ledger?warehouseId={wh_dst_id}"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!ledger["data"].as_array().unwrap().is_empty());

    let ob_health: Value = http
        .get(format!("{base}/api/v1/health/outbox"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ob_health["data"]["dlq"], 0);
    assert!(ob_health["data"]["pending"].as_i64().unwrap() >= 7);

    let ehs_res: Value = http
        .post(format!("{base}/api/v1/internal/events/ehs-chemical-regulated"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&json!({
            "specversion": "1.0",
            "id": Uuid::new_v4(),
            "source": "urn:ax:ehs",
            "type": "com.ax.ehs.chemical.regulated.v1",
            "time": Utc::now(),
            "data": {
                "companyCode": "AX",
                "itemId": item_id,
                "casNo": "12190-79-3",
                "ghsCodes": ["GHS02", "GHS07"],
                "hazmatFlag": true,
                "maxSocPct": "50.00",
                "regulations": {"rohs": true, "reach": true}
            }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ehs_res["data"], "APPLIED");

    let pdf_resp = http
        .post(format!("{base}/api/v1/labels/pdf"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "template": "LG_STD",
            "itemCode": "BAT-21700",
            "itemName": "Cell",
            "lotNo": "LOT-1",
            "quantity": "5",
            "uom": "EA",
            "warehouseCode": "WH-US-HUB"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(pdf_resp.status(), 200);
    let pdf_bytes = pdf_resp.bytes().await.unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));

    // [10] MDM 거래처 Projection(단조 버전 가드) · 품목/실사/감사로그 조회 · 패킹 리스트 PDF
    let partner_id = Uuid::new_v4();
    let p_v2: Value = http
        .post(format!("{base}/api/v1/internal/events/mdm-partner-upserted"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&json!({
            "specversion": "1.0",
            "id": Uuid::new_v4(),
            "source": "urn:ax:mdm",
            "type": "com.ax.mdm.partner.updated.v1",
            "time": Utc::now(),
            "data": {
                "mdmPartnerId": partner_id,
                "companyCode": "AX",
                "partnerCode": "SUP-BAT-01",
                "partnerName": "Samsung SDI Cell",
                "partnerType": "SUPPLIER",
                "sourceVersion": 2
            }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p_v2["data"], "APPLIED");

    let p_v1: Value = http
        .post(format!("{base}/api/v1/internal/events/mdm-partner-upserted"))
        .header("x-internal-event-secret", "e2e-secret")
        .json(&json!({
            "specversion": "1.0",
            "id": Uuid::new_v4(),
            "source": "urn:ax:mdm",
            "type": "com.ax.mdm.partner.updated.v1",
            "time": Utc::now(),
            "data": {
                "mdmPartnerId": partner_id,
                "companyCode": "AX",
                "partnerCode": "SUP-BAT-01",
                "partnerName": "Old Name",
                "partnerType": "SUPPLIER",
                "sourceVersion": 1
            }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p_v1["data"], "NOOP_STALE_VERSION");

    assert_eq!(
        http.get(format!("{base}/api/v1/items"))
            .bearer_auth(&t_viewer)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let ccs: Value = http
        .get(format!("{base}/api/v1/cycle-counts"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!ccs["data"].as_array().unwrap().is_empty());

    let audits: Value = http
        .get(format!("{base}/api/v1/audit-logs"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!audits["data"].as_array().unwrap().is_empty());

    let pl_pdf_resp = http
        .post(format!("{base}/api/v1/labels/packing-list/pdf"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "invoiceNo": "INV-E2E-01",
            "shipper": "AX KR",
            "consignee": "AX US",
            "destinationCountry": "US",
            "incoterms": "CIF",
            "lines": [{
                "cartonNo": "C1",
                "itemCode": "BAT-21700",
                "itemName": "Cell",
                "lotNo": "LOT-1",
                "quantity": "5",
                "uom": "EA",
                "netWeightKg": "1.0",
                "grossWeightKg": "1.2"
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(pl_pdf_resp.status(), 200);
    assert!(pl_pdf_resp.bytes().await.unwrap().starts_with(b"%PDF-1.4\n"));

    // [11] 입고 목록 · 거래처 목록 · Wave 생성 및 작업 목록 조회 검증
    let gr_list: Value = http
        .get(format!("{base}/api/v1/goods-receipts"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!gr_list["data"].as_array().unwrap().is_empty());

    let partners: Value = http
        .get(format!("{base}/api/v1/partners"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(partners["data"][0]["partnerCode"], "SUP-BAT-01");

    let wave_res: Value = http
        .post(format!("{base}/api/v1/waves"))
        .bearer_auth(&t_operator)
        .json(&json!({
            "warehouseId": wh_src_id,
            "waveNo": "WAVE-E2E-01",
            "channelType": "B2B_ENTERPRISE",
            "priority": 1,
            "tasks": [{
                "outboundLineId": line_id,
                "locationId": loc_src_id,
                "targetQty": "2"
            }]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let wave_id = wave_res["data"]["id"].as_str().unwrap();

    let tasks: Value = http
        .get(format!("{base}/api/v1/waves/{wave_id}/tasks"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(tasks["data"].as_array().unwrap().len(), 1);

    // [12] 입고/출고 단건 상세(라인 포함) · Outbox DLQ 조회(403/200) 및 재처리
    let gr_detail: Value = http
        .get(format!("{base}/api/v1/goods-receipts/{gr_id}"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(gr_detail["data"]["lines"].as_array().unwrap().len(), 1);

    let ord_detail: Value = http
        .get(format!("{base}/api/v1/outbound-orders/{order_id}"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ord_detail["data"]["lines"].as_array().unwrap().len(), 1);

    assert_eq!(
        http.get(format!("{base}/api/v1/outbox/dlq"))
            .bearer_auth(&t_operator)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    let dlq_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO wms.outbox (id, type, source, time, payload, attempts) \
         VALUES ($1, 'com.ax.wms.test.dlq.v1', 'urn:ax:wms', NOW(), '{}'::jsonb, 10)",
    )
    .bind(dlq_id)
    .execute(&db.pool)
    .await
    .unwrap();

    let dlq_list: Value = http
        .get(format!("{base}/api/v1/outbox/dlq"))
        .bearer_auth(&t_admin)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(dlq_list["data"].as_array().unwrap().len(), 1);

    let retry_res: Value = http
        .post(format!("{base}/api/v1/outbox/{dlq_id}/retry"))
        .bearer_auth(&t_admin)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(retry_res["data"]["status"], "QUEUED");

    // [13] 로케이션 SSOT 스냅샷 · 로케이션 목록 · 재고 스냅샷(PP/MRP) 조회
    let loc_snap: Value = http
        .get(format!("{base}/api/v1/internal/locations/snapshot"))
        .header("x-internal-event-secret", "e2e-secret")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(loc_snap["data"].as_array().unwrap().len(), 2);

    let locs: Value = http
        .get(format!("{base}/api/v1/locations?warehouseId={wh_src_id}"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(locs["data"].as_array().unwrap().len(), 1);

    let stock_snap: Value = http
        .get(format!("{base}/api/v1/stock/snapshot"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!stock_snap["data"]["items"].as_array().unwrap().is_empty());

    // [14] 창고별 재고 총괄 요약 조회
    let inv_summary: Value = http
        .get(format!("{base}/api/v1/inventory/summary"))
        .bearer_auth(&t_viewer)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inv_summary["data"].as_array().unwrap().len(), 2);

    db.cleanup().await;
}
