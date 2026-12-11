use chrono::{DateTime, Utc};
use servitec_contracts::{
    CreateWorkerRequest, ListWorkersQuery, Page, UpdateWorkerRequest, Worker,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct WorkerRow {
    id: Uuid,
    name: String,
    phone: Option<String>,
    email: Option<String>,
    is_active: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<WorkerRow> for Worker {
    fn from(row: WorkerRow) -> Self {
        Worker {
            id: row.id,
            name: row.name,
            phone: row.phone,
            email: row.email,
            is_active: row.is_active,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

const SELECT: &str =
    "SELECT id, name, phone, email, is_active, created_at, updated_at FROM workers";

pub async fn list(pool: &PgPool, query: &ListWorkersQuery) -> ApiResult<Page<Worker>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM workers
         WHERE ($1::text IS NULL OR name ILIKE '%' || $1 || '%' OR coalesce(phone,'') ILIKE '%' || $1 || '%')
           AND ($2::bool IS NULL OR is_active = $2)",
    )
    .bind(&query.q)
    .bind(query.is_active)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, WorkerRow>(&format!(
        "{SELECT}
         WHERE ($1::text IS NULL OR name ILIKE '%' || $1 || '%' OR coalesce(phone,'') ILIKE '%' || $1 || '%')
           AND ($2::bool IS NULL OR is_active = $2)
         ORDER BY name LIMIT $3 OFFSET $4"
    ))
    .bind(&query.q)
    .bind(query.is_active)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let items = rows.into_iter().map(Worker::from).collect();
    Ok(Page::new(items, page, page_size, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Worker> {
    let row = sqlx::query_as::<_, WorkerRow>(&format!("{SELECT} WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Trabajador no encontrado"))?;
    Ok(row.into())
}

pub async fn create(pool: &PgPool, request: &CreateWorkerRequest) -> ApiResult<Worker> {
    let name = request.name.trim();
    if name.is_empty() {
        return Err(ApiError::validation("El nombre del trabajador es obligatorio"));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO workers (name, phone, email) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(name)
    .bind(clean(&request.phone))
    .bind(clean(&request.email))
    .fetch_one(pool)
    .await?;
    get(pool, id).await
}

pub async fn update(pool: &PgPool, id: Uuid, request: &UpdateWorkerRequest) -> ApiResult<Worker> {
    if let Some(name) = &request.name {
        if name.trim().is_empty() {
            return Err(ApiError::validation("El nombre del trabajador es obligatorio"));
        }
    }
    let result = sqlx::query(
        "UPDATE workers SET
            name = COALESCE($2, name),
            phone = CASE WHEN $3 THEN $4 ELSE phone END,
            email = CASE WHEN $3 THEN $5 ELSE email END,
            is_active = COALESCE($6, is_active)
         WHERE id = $1",
    )
    .bind(id)
    .bind(request.name.as_deref().map(str::trim))
    .bind(request.phone.is_some() || request.email.is_some())
    .bind(clean(&request.phone))
    .bind(clean(&request.email))
    .bind(request.is_active)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("Trabajador no encontrado"));
    }
    get(pool, id).await
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
