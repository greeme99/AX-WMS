// 실 PostgreSQL 격리 테스트 DB 대상 마이그레이션·50-task 동시성·FEFO·MDM 4대 불변식 통합 검증.

use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Executor, PgPool};
use std::env;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use uuid::Uuid;
use wms_master_sync::{apply_mdm_plant_upsert, MdmPlantUpsert, SyncDecision};

struct IsolatedTestDb {
    admin_url: String,
    db_name: String,
    pool: PgPool,
}

impl IsolatedTestDb {
    async fn create() -> Self {
        let admin_url = env::var("WMS_TEST_ADMIN_DATABASE_URL").unwrap_or_else(|_| {
            "postgresql://greeme:moon4606@127.0.0.1:15432/postgres".to_string()
        });
        let db_name = format!("ax_wms_test_{}", Uuid::new_v4().simple());

        let admin_pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&admin_url)
            .await
            .expect("failed to connect to PostgreSQL admin DB");

        admin_pool
            .execute(format!("CREATE DATABASE {db_name}").as_str())
            .await
            .expect("failed to create isolated test database");
        admin_pool.close().await;

        let base = admin_url
            .rsplit_once('/')
            .map(|(prefix, _)| prefix)
            .expect("invalid admin_url");
        let test_url = format!("{base}/{db_name}");

        let pool = PgPoolOptions::new()
            .max_connections(25)
            .connect(&test_url)
            .await
            .expect("failed to connect to isolated test database");

        let baseline_sql = include_str!("../migrations/202612140001_wms_baseline.sql");
        let hybrid_sql = include_str!("../migrations/202612140002_wms_hybrid_extensions.sql");
        pool.execute(baseline_sql)
            .await
            .expect("baseline migration failed");
        pool.execute(hybrid_sql)
            .await
            .expect("hybrid extension migration failed");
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
        if let Ok(admin_pool) = PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.admin_url)
            .await
        {
            let _ = admin_pool
                .execute(
                    format!(
                        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{}'",
                        self.db_name
                    )
                    .as_str(),
                )
                .await;
            let _ = admin_pool
                .execute(format!("DROP DATABASE IF EXISTS {}", self.db_name).as_str())
                .await;
            admin_pool.close().await;
        }
    }
}

#[tokio::test]
#[ignore = "requires local PostgreSQL at 127.0.0.1:15432 (run with --ignored)"]
async fn pg_50_concurrent_allocations_zero_negative_stock() {
    let db = IsolatedTestDb::create().await;
    let wh_id = Uuid::new_v4();
    let loc_id = Uuid::new_v4();
    let item_id = Uuid::new_v4();
    let bal_id = Uuid::new_v4();

    sqlx::query("INSERT INTO wms.warehouses (id, code, name, company_code) VALUES ($1, 'WH-CONC', 'Conc WH', 'AX')")
        .bind(wh_id)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO wms.locations (id, warehouse_id, code, type) VALUES ($1, $2, 'A-01', 'STORAGE')")
        .bind(loc_id)
        .bind(wh_id)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
         VALUES ($1, $2, $3, $4, 'LOT-1', 'EA', 20)",
    )
    .bind(bal_id)
    .bind(wh_id)
    .bind(loc_id)
    .bind(item_id)
    .execute(&db.pool)
    .await
    .unwrap();

    let succeeded = Arc::new(AtomicUsize::new(0));
    let rejected = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(50);

    for _ in 0..50 {
        let pool = db.pool.clone();
        let ok_cnt = succeeded.clone();
        let err_cnt = rejected.clone();
        handles.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let row: (Decimal, Decimal, Decimal, i32) = sqlx::query_as(
                "SELECT on_hand, allocated, hold, version FROM wms.stock_balances WHERE id = $1 FOR UPDATE",
            )
            .bind(bal_id)
            .fetch_one(&mut *tx)
            .await
            .unwrap();

            let available = row.0 - row.1 - row.2;
            if available >= Decimal::ONE {
                let res = sqlx::query(
                    "UPDATE wms.stock_balances SET allocated = allocated + 1, version = version + 1 \
                     WHERE id = $1 AND version = $2",
                )
                .bind(bal_id)
                .bind(row.3)
                .execute(&mut *tx)
                .await
                .unwrap();
                assert_eq!(res.rows_affected(), 1);
                tx.commit().await.unwrap();
                ok_cnt.fetch_add(1, Ordering::SeqCst);
            } else {
                tx.rollback().await.unwrap();
                err_cnt.fetch_add(1, Ordering::SeqCst);
            }
        }));
    }

    for h in handles {
        h.await.unwrap();
    }

    let final_row: (Decimal, Decimal, Decimal) =
        sqlx::query_as("SELECT on_hand, allocated, hold FROM wms.stock_balances WHERE id = $1")
            .bind(bal_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();

    assert_eq!(succeeded.load(Ordering::SeqCst), 20);
    assert_eq!(rejected.load(Ordering::SeqCst), 30);
    assert_eq!(final_row.0, Decimal::from(20));
    assert_eq!(final_row.1, Decimal::from(20));
    assert_eq!(final_row.0 - final_row.1 - final_row.2, Decimal::ZERO);

    db.cleanup().await;
}

#[tokio::test]
#[ignore = "requires local PostgreSQL at 127.0.0.1:15432 (run with --ignored)"]
async fn pg_fefo_and_mdm_4_invariants() {
    let db = IsolatedTestDb::create().await;
    let wh_id = Uuid::new_v4();
    let loc_id = Uuid::new_v4();
    let item_id = Uuid::new_v4();

    sqlx::query("INSERT INTO wms.warehouses (id, code, name, company_code) VALUES ($1, 'WH-MED', 'Med WH', 'AX')")
        .bind(wh_id)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO wms.locations (id, warehouse_id, code, type) VALUES ($1, $2, 'C-01', 'STORAGE')")
        .bind(loc_id)
        .bind(wh_id)
        .execute(&db.pool)
        .await
        .unwrap();

    let now = Utc::now();
    for (lot, days) in [("LOT-LATE", 90), ("LOT-SOON", 10)] {
        sqlx::query(
            "INSERT INTO wms.stock_lots (id, company_code, warehouse_id, item_id, lot_no, expires_at) \
             VALUES ($1, 'AX', $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(wh_id)
        .bind(item_id)
        .bind(lot)
        .bind(now + Duration::days(days))
        .execute(&db.pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO wms.stock_balances (id, warehouse_id, location_id, item_id, lot_no, uom, on_hand) \
             VALUES ($1, $2, $3, $4, $5, 'EA', 10)",
        )
        .bind(Uuid::new_v4())
        .bind(wh_id)
        .bind(loc_id)
        .bind(item_id)
        .bind(lot)
        .execute(&db.pool)
        .await
        .unwrap();
    }

    // FEFO 정렬 + FOR UPDATE OF b 실 DB 검증
    let mut tx = db.pool.begin().await.unwrap();
    let ordered: Vec<String> = sqlx::query_scalar(
        "SELECT b.lot_no FROM wms.stock_balances b \
         LEFT JOIN wms.stock_lots l \
           ON l.warehouse_id = b.warehouse_id AND l.item_id = b.item_id AND l.lot_no = b.lot_no \
         WHERE b.warehouse_id = $1 AND b.item_id = $2 \
         ORDER BY l.expires_at ASC NULLS LAST, b.lot_no \
         FOR UPDATE OF b",
    )
    .bind(wh_id)
    .bind(item_id)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(ordered, vec!["LOT-SOON", "LOT-LATE"]);

    // MDM 4대 불변식 (멱등 + NOOP_STALE) 실 DB 검증
    let plant_id = Uuid::new_v4();
    let ev1 = Uuid::new_v4();
    let p_v2 = MdmPlantUpsert {
        mdm_plant_id: Some(plant_id),
        entity: Some("plant".into()),
        company_code: "AX".into(),
        plant_code: Some("P02".into()),
        plant_name: "Battery Plant".into(),
        country_code: "KR".into(),
        timezone: "Asia/Seoul".into(),
        source_version: 2,
    };
    assert_eq!(
        apply_mdm_plant_upsert(&db.pool, ev1, "urn:ax:mdm", &p_v2)
            .await
            .unwrap(),
        SyncDecision::Applied
    );
    assert_eq!(
        apply_mdm_plant_upsert(&db.pool, ev1, "urn:ax:mdm", &p_v2)
            .await
            .unwrap(),
        SyncDecision::NoopDuplicateEvent
    );
    let mut p_v1 = p_v2.clone();
    p_v1.source_version = 1;
    assert_eq!(
        apply_mdm_plant_upsert(&db.pool, Uuid::new_v4(), "urn:ax:mdm", &p_v1)
            .await
            .unwrap(),
        SyncDecision::NoopStaleVersion
    );

    db.cleanup().await;
}
