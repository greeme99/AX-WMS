// 옴니채널 Wave Picking(Manhattan) 및 산업용 PDA 스캔 작업(아세테크) 핸들러.

use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PickWaveRow {
    pub id: Uuid,
    pub company_code: String,
    pub warehouse_id: Uuid,
    pub wave_no: String,
    pub channel_type: String,
    pub priority: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PickTaskRow {
    pub id: Uuid,
    pub wave_id: Uuid,
    pub warehouse_id: Uuid,
    pub outbound_line_id: Uuid,
    pub location_id: Uuid,
    pub assigned_to: Option<String>,
    pub target_qty: Decimal,
    pub picked_qty: Decimal,
    pub scan_verified_at: Option<DateTime<Utc>>,
    pub status: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWaveTaskInput {
    pub outbound_line_id: Uuid,
    pub location_id: Uuid,
    pub target_qty: Decimal,
    pub assigned_to: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWaveRequest {
    pub warehouse_id: Uuid,
    pub wave_no: String,
    #[serde(default = "default_channel")]
    pub channel_type: String,
    #[serde(default = "default_priority")]
    pub priority: i32,
    pub tasks: Vec<CreateWaveTaskInput>,
}

fn default_channel() -> String {
    "B2B_ENTERPRISE".into()
}

fn default_priority() -> i32 {
    5
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdaScanPickRequest {
    pub scanned_qty: Decimal,
}

pub async fn list_waves(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<PickWaveRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<PickWaveRow> = sqlx::query_as(
        "SELECT id, company_code, warehouse_id, wave_no, channel_type, priority, status, created_at \
         FROM wms.pick_waves WHERE company_code = $1 ORDER BY priority ASC, created_at DESC LIMIT 100",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list pick waves"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

pub async fn create_wave(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateWaveRequest>,
) -> Result<(StatusCode, Json<ApiResponse<PickWaveRow>>), ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.tasks.is_empty() {
        return Err(ProblemDetails::bad_request("at least one pick task is required"));
    }
    if !matches!(
        req.channel_type.as_str(),
        "B2B_ENTERPRISE" | "PROCUREMENT" | "B2C"
    ) {
        return Err(ProblemDetails::bad_request(
            "channel_type must be B2B_ENTERPRISE, PROCUREMENT, or B2C",
        ));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let wave_id = Uuid::new_v4();
    let wave: PickWaveRow = sqlx::query_as(
        "INSERT INTO wms.pick_waves (id, company_code, warehouse_id, wave_no, channel_type, priority, status) \
         VALUES ($1, $2, $3, $4, $5, $6, 'RELEASED') \
         RETURNING id, company_code, warehouse_id, wave_no, channel_type, priority, status, created_at",
    )
    .bind(wave_id)
    .bind(&ctx.company_code)
    .bind(req.warehouse_id)
    .bind(req.wave_no.trim())
    .bind(&req.channel_type)
    .bind(req.priority)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::conflict("wave_no already exists"))?;

    for task in &req.tasks {
        if task.target_qty <= Decimal::ZERO {
            return Err(ProblemDetails::bad_request("target_qty must be positive"));
        }
        sqlx::query(
            "INSERT INTO wms.pick_tasks (id, wave_id, warehouse_id, outbound_line_id, location_id, assigned_to, target_qty) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(wave_id)
        .bind(req.warehouse_id)
        .bind(task.outbound_line_id)
        .bind(task.location_id)
        .bind(&task.assigned_to)
        .bind(task.target_qty)
        .execute(&mut *tx)
        .await
        .map_err(|_| ProblemDetails::internal("failed to create pick task"))?;
    }

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit wave"))?;

    Ok((StatusCode::CREATED, Json(ApiResponse::ok(wave))))
}

/// 산업용 PDA 초경량 스캔 피킹 확인 (`POST /api/v1/waves/tasks/:task_id/scan`).
pub async fn pda_scan_pick_task(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(task_id): Path<Uuid>,
    Json(req): Json<PdaScanPickRequest>,
) -> Result<Json<ApiResponse<PickTaskRow>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let pool = state.require_pool()?;

    if req.scanned_qty <= Decimal::ZERO {
        return Err(ProblemDetails::bad_request("scanned_qty must be positive"));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProblemDetails::internal("failed to start transaction"))?;

    let task: Option<PickTaskRow> = sqlx::query_as(
        "SELECT t.id, t.wave_id, t.warehouse_id, t.outbound_line_id, t.location_id, \
                t.assigned_to, t.target_qty, t.picked_qty, t.scan_verified_at, t.status \
         FROM wms.pick_tasks t \
         JOIN wms.pick_waves w ON w.id = t.wave_id \
         WHERE t.id = $1 AND w.company_code = $2 FOR UPDATE",
    )
    .bind(task_id)
    .bind(&ctx.company_code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to lock pick task"))?;

    let task = task.ok_or_else(|| ProblemDetails::bad_request("pick task not found"))?;
    let next_picked = task.picked_qty + req.scanned_qty;
    if next_picked > task.target_qty {
        return Err(ProblemDetails::unprocessable(
            "scanned quantity exceeds pick task target quantity",
        ));
    }
    let next_status = if next_picked == task.target_qty {
        "COMPLETED"
    } else {
        "IN_PROGRESS"
    };

    let updated: PickTaskRow = sqlx::query_as(
        "UPDATE wms.pick_tasks \
         SET picked_qty = $1, status = $2, scan_verified_at = NOW(), assigned_to = COALESCE(assigned_to, $3) \
         WHERE id = $4 \
         RETURNING id, wave_id, warehouse_id, outbound_line_id, location_id, assigned_to, target_qty, picked_qty, scan_verified_at, status",
    )
    .bind(next_picked)
    .bind(next_status)
    .bind(&ctx.sub)
    .bind(task_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ProblemDetails::internal("failed to update pick task"))?;

    tx.commit()
        .await
        .map_err(|_| ProblemDetails::internal("failed to commit pda scan"))?;

    Ok(Json(ApiResponse::ok(updated)))
}

/// 특정 Wave의 피킹 작업 목록 조회 (`GET /api/v1/waves/:wave_id/tasks`).
pub async fn list_wave_tasks(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(wave_id): Path<Uuid>,
) -> Result<Json<ApiResponse<Vec<PickTaskRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<PickTaskRow> = sqlx::query_as(
        "SELECT t.id, t.wave_id, t.warehouse_id, t.outbound_line_id, t.location_id, \
                t.assigned_to, t.target_qty, t.picked_qty, t.scan_verified_at, t.status \
         FROM wms.pick_tasks t \
         JOIN wms.pick_waves w ON w.id = t.wave_id \
         WHERE t.wave_id = $1 AND w.company_code = $2 \
         ORDER BY t.id",
    )
    .bind(wave_id)
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list wave tasks"))?;

    Ok(Json(ApiResponse::ok(rows)))
}
