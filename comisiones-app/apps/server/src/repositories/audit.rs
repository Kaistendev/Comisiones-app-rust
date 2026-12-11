use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use servitec_contracts::{AuditLog, ListAuditQuery, Page};
use sqlx::PgPool;
use uuid::Uuid;

use super::pagination;

pub async fn log(
    pool: &PgPool,
    user_id: Option<Uuid>,
    entity_type: &str,
    entity_id: Option<Uuid>,
    action: &str,
    before: Option<Value>,
    after: Option<Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_logs (user_id, entity_type, entity_id, action, before_data, after_data)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user_id)
    .bind(entity_type)
    .bind(entity_id)
    .bind(action)
    .bind(before)
    .bind(after)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct AuditRow {
    id: Uuid,
    user_id: Option<Uuid>,
    username: Option<String>,
    entity_type: String,
    entity_id: Option<Uuid>,
    action: String,
    before_data: Option<Value>,
    after_data: Option<Value>,
    ip_address: Option<String>,
    created_at: DateTime<Utc>,
}

pub async fn list(pool: &PgPool, query: &ListAuditQuery) -> Result<Page<AuditLog>, sqlx::Error> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let from = query.from.and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc());
    let to = query.to.and_then(|d| d.and_hms_opt(23, 59, 59)).map(|d| d.and_utc());
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs
         WHERE ($1::text IS NULL OR entity_type = $1)
           AND ($2::uuid IS NULL OR entity_id = $2)
           AND ($3::text IS NULL OR action = $3)
           AND ($4::timestamptz IS NULL OR created_at >= $4)
           AND ($5::timestamptz IS NULL OR created_at <= $5)",
    )
    .bind(&query.entity_type)
    .bind(query.entity_id)
    .bind(&query.action)
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, AuditRow>(
        "SELECT a.id, a.user_id, u.username, a.entity_type, a.entity_id, a.action,
                a.before_data, a.after_data, a.ip_address, a.created_at
         FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
         WHERE ($1::text IS NULL OR a.entity_type = $1)
           AND ($2::uuid IS NULL OR a.entity_id = $2)
           AND ($3::text IS NULL OR a.action = $3)
           AND ($4::timestamptz IS NULL OR a.created_at >= $4)
           AND ($5::timestamptz IS NULL OR a.created_at <= $5)
         ORDER BY a.created_at DESC LIMIT $6 OFFSET $7",
    )
    .bind(&query.entity_type)
    .bind(query.entity_id)
    .bind(&query.action)
    .bind(from)
    .bind(to)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(|row| AuditLog {
            id: row.id,
            user_id: row.user_id,
            username: row.username,
            entity_type: row.entity_type,
            entity_id: row.entity_id,
            action: row.action,
            before_data: row.before_data,
            after_data: row.after_data,
            ip_address: row.ip_address,
            created_at: row.created_at,
        })
        .collect();
    Ok(Page::new(items, page, page_size, total))
}

pub fn parse_date(value: NaiveDate) -> DateTime<Utc> {
    value.and_hms_opt(0, 0, 0).unwrap().and_utc()
}
