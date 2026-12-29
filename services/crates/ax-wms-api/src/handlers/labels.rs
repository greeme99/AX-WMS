// 대기업 납품 라벨(ZPL) · 수출 패킹 리스트 생성 및 wms.shipping_labels 이력 관리 핸들러.

use crate::state::AppState;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;
use wms_core::auth::WmsRole;
use wms_core::problem::ProblemDetails;
use wms_core::ApiResponse;
use wms_label::{
    render_packing_list, render_packing_list_pdf, render_pdf_label, render_zpl_label,
    PackingListDocument, PackingListInput, ShippingLabelInput,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateZplRequest {
    pub warehouse_id: Option<Uuid>,
    #[serde(flatten)]
    pub label: ShippingLabelInput,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZplLabelResponse {
    pub label_id: Option<Uuid>,
    pub format: &'static str,
    pub zpl: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratePackingListRequest {
    pub warehouse_id: Option<Uuid>,
    #[serde(flatten)]
    pub packing: PackingListInput,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShippingLabelHistoryRow {
    pub id: Uuid,
    pub company_code: String,
    pub warehouse_id: Uuid,
    pub template_type: String,
    pub format: String,
    pub payload_json: Value,
    pub created_at: DateTime<Utc>,
}

pub async fn generate_zpl_label(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GenerateZplRequest>,
) -> Result<Json<ApiResponse<ZplLabelResponse>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    let zpl = render_zpl_label(&req.label);

    let mut label_id = None;
    if let (Some(pool), Some(wh_id)) = (&state.pool, req.warehouse_id) {
        let id = Uuid::new_v4();
        let payload = serde_json::to_value(&req.label)
            .map_err(|_| ProblemDetails::internal("failed to serialize label payload"))?;
        let tpl = format!("{:?}", req.label.template).to_uppercase();
        sqlx::query(
            "INSERT INTO wms.shipping_labels (id, company_code, warehouse_id, template_type, format, payload_json, printed_at) \
             VALUES ($1, $2, $3, $4, 'ZPL', $5, NOW())",
        )
        .bind(id)
        .bind(&ctx.company_code)
        .bind(wh_id)
        .bind(tpl)
        .bind(payload)
        .execute(pool)
        .await
        .map_err(|_| ProblemDetails::internal("failed to store label history"))?;
        label_id = Some(id);
    }

    Ok(Json(ApiResponse::ok(ZplLabelResponse {
        label_id,
        format: "ZPL",
        zpl,
    })))
}

pub async fn generate_packing_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GeneratePackingListRequest>,
) -> Result<Json<ApiResponse<PackingListDocument>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Operator, true).await?;
    if req.packing.lines.is_empty() {
        return Err(ProblemDetails::bad_request("packing list lines cannot be empty"));
    }

    let doc = render_packing_list(&req.packing);

    if let (Some(pool), Some(wh_id)) = (&state.pool, req.warehouse_id) {
        let payload = serde_json::to_value(&req.packing)
            .map_err(|_| ProblemDetails::internal("failed to serialize packing list"))?;
        sqlx::query(
            "INSERT INTO wms.shipping_labels (id, company_code, warehouse_id, template_type, format, payload_json, printed_at) \
             VALUES ($1, $2, $3, 'EXPORT_PL', 'CSV', $4, NOW())",
        )
        .bind(Uuid::new_v4())
        .bind(&ctx.company_code)
        .bind(wh_id)
        .bind(payload)
        .execute(pool)
        .await
        .map_err(|_| ProblemDetails::internal("failed to store packing list history"))?;
    }

    Ok(Json(ApiResponse::ok(doc)))
}

pub async fn list_label_history(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<Vec<ShippingLabelHistoryRow>>>, ProblemDetails> {
    let ctx = state.authenticate(&headers, WmsRole::Viewer, false).await?;
    let pool = state.require_pool()?;

    let rows: Vec<ShippingLabelHistoryRow> = sqlx::query_as(
        "SELECT id, company_code, warehouse_id, template_type, format, payload_json, created_at \
         FROM wms.shipping_labels WHERE company_code = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind(&ctx.company_code)
    .fetch_all(pool)
    .await
    .map_err(|_| ProblemDetails::internal("failed to list label history"))?;

    Ok(Json(ApiResponse::ok(rows)))
}

/// 납품 라벨 PDF 다운로드 (`POST /api/v1/labels/pdf`, `application/pdf`).
pub async fn generate_pdf_label(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GenerateZplRequest>,
) -> Result<impl IntoResponse, ProblemDetails> {
    state.authenticate(&headers, WmsRole::Operator, true).await?;
    let bytes = render_pdf_label(&req.label);
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "inline; filename=\"shipping-label.pdf\"",
            ),
        ],
        bytes,
    ))
}

/// 수출 패킹 리스트 PDF 다운로드 (`POST /api/v1/labels/packing-list/pdf`, `application/pdf`).
pub async fn generate_packing_list_pdf(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GeneratePackingListRequest>,
) -> Result<impl IntoResponse, ProblemDetails> {
    state.authenticate(&headers, WmsRole::Operator, true).await?;
    if req.packing.lines.is_empty() {
        return Err(ProblemDetails::bad_request("packing list lines cannot be empty"));
    }
    let bytes = render_packing_list_pdf(&req.packing);
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "inline; filename=\"export-packing-list.pdf\"",
            ),
        ],
        bytes,
    ))
}
