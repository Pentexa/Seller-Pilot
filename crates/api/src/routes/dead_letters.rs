//! Ölü mektup uçları.

use axum::Json;
use axum::extract::{Query, State};
use sellerpilot_store::DeadLetterRecord;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::extractors::AuthTenant;
use crate::{ApiError, AppState};

/// Listeleme parametreleri.
#[derive(Debug, Deserialize)]
pub struct ListDeadLettersParams {
    limit: Option<i64>,
}

/// `GET /api/dead-letters` - tenant'ın yürütülemeyen eylemlerini listeler.
pub async fn list_dead_letters(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Query(params): Query<ListDeadLettersParams>,
) -> Result<Json<Vec<DeadLetterDto>>, ApiError> {
    let limit = params.limit.unwrap_or(50).clamp(1, 200);
    let records = state.dead_letters.list(&tenant, limit).await?;
    Ok(Json(records.into_iter().map(DeadLetterDto::from).collect()))
}

/// Ölü mektubun API temsili.
#[derive(Debug, Serialize)]
pub struct DeadLetterDto {
    pub id: Uuid,
    pub proposal_id: Uuid,
    pub attempts: i32,
    pub last_error: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl From<DeadLetterRecord> for DeadLetterDto {
    fn from(record: DeadLetterRecord) -> Self {
        Self {
            id: record.id,
            proposal_id: record.proposal.as_uuid(),
            attempts: record.attempts,
            last_error: record.last_error,
            created_at: record.created_at,
        }
    }
}
