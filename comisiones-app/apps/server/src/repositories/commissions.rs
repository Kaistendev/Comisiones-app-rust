use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    Commission, CommissionBalance, CommissionStatus, ListCommissionsQuery, Page,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct CommissionRow {
    id: Uuid,
    payment_application_id: Uuid,
    payment_id: Uuid,
    payment_number: String,
    service_id: Uuid,
    service_code: String,
    worker_id: Uuid,
    worker_name: String,
    commission_rule_id: Uuid,
    calculation_base_usd: Decimal,
    workers_percentage_snapshot: Decimal,
    participant_count_snapshot: i32,
    amount_usd: Decimal,
    adjusted_usd: Decimal,
    settled_usd: Decimal,
    pending_usd: Decimal,
    effective_status: String,
    generated_at: DateTime<Utc>,
}

const BASE: &str = "WITH data AS (
    SELECT c.id, c.payment_application_id, pa.payment_id, p.payment_number,
           c.service_id, COALESCE(s.invoice_number, s.code) AS service_code,
           c.worker_id, w.name AS worker_name,
           c.commission_rule_id, c.calculation_base_usd, c.workers_percentage_snapshot,
           c.participant_count_snapshot, c.amount_usd, c.generated_at, c.status AS stored_status,
           COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca WHERE ca.commission_id = c.id), 0) AS adjusted_usd,
           COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                     JOIN settlements st ON st.id = sd.settlement_id
                     WHERE sd.commission_id = c.id AND sd.is_active
                       AND st.status = 'paid'), 0) AS settled_usd
    FROM commissions c
    JOIN payment_applications pa ON pa.id = c.payment_application_id
    JOIN payments p ON p.id = pa.payment_id
    JOIN services s ON s.id = c.service_id
    JOIN workers w ON w.id = c.worker_id
), computed AS (
    SELECT *, amount_usd + adjusted_usd - settled_usd AS pending_usd,
           CASE
             WHEN stored_status = 'reversed' THEN 'reversed'
             WHEN amount_usd + adjusted_usd - settled_usd <= 0 THEN 'settled'
             WHEN settled_usd > 0 THEN 'partially_settled'
             ELSE 'generated'
           END AS effective_status
    FROM data
)";

fn row_to_contract(row: CommissionRow) -> ApiResult<Commission> {
    let status = CommissionStatus::parse(&row.effective_status)
        .ok_or_else(|| ApiError::internal("Estado de comisión inválido"))?;
    Ok(Commission {
        id: row.id,
        payment_application_id: row.payment_application_id,
        payment_id: row.payment_id,
        payment_number: row.payment_number,
        service_id: row.service_id,
        service_code: row.service_code,
        worker_id: row.worker_id,
        worker_name: row.worker_name,
        commission_rule_id: row.commission_rule_id,
        calculation_base_usd: row.calculation_base_usd,
        workers_percentage_snapshot: row.workers_percentage_snapshot,
        participant_count_snapshot: row.participant_count_snapshot,
        amount_usd: row.amount_usd,
        adjusted_usd: row.adjusted_usd,
        settled_usd: row.settled_usd,
        pending_usd: row.pending_usd,
        status,
        generated_at: row.generated_at,
    })
}

pub async fn list(pool: &PgPool, query: &ListCommissionsQuery) -> ApiResult<Page<Commission>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let status = query.status.map(|value| value.as_str());
    let from = query
        .from
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|value| value.and_utc());
    let to = query
        .to
        .and_then(|date| date.and_hms_opt(23, 59, 59))
        .map(|value| value.and_utc());
    let total: i64 = sqlx::query_scalar(&format!(
        "{BASE}
         SELECT count(*) FROM computed
         WHERE ($1::uuid IS NULL OR worker_id = $1)
           AND ($2::uuid IS NULL OR service_id = $2)
           AND ($3::text IS NULL OR effective_status = $3)
           AND ($4::timestamptz IS NULL OR generated_at >= $4)
           AND ($5::timestamptz IS NULL OR generated_at <= $5)"
    ))
    .bind(query.worker_id)
    .bind(query.service_id)
    .bind(status)
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, CommissionRow>(&format!(
        "{BASE}
         SELECT id, payment_application_id, payment_id, payment_number, service_id, service_code,
                worker_id, worker_name, commission_rule_id, calculation_base_usd,
                workers_percentage_snapshot, participant_count_snapshot, amount_usd,
                adjusted_usd, settled_usd, pending_usd, effective_status, generated_at
         FROM computed
         WHERE ($1::uuid IS NULL OR worker_id = $1)
           AND ($2::uuid IS NULL OR service_id = $2)
           AND ($3::text IS NULL OR effective_status = $3)
           AND ($4::timestamptz IS NULL OR generated_at >= $4)
           AND ($5::timestamptz IS NULL OR generated_at <= $5)
         ORDER BY generated_at DESC, id LIMIT $6 OFFSET $7"
    ))
    .bind(query.worker_id)
    .bind(query.service_id)
    .bind(status)
    .bind(from)
    .bind(to)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(row_to_contract)
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(Page::new(items, page, page_size, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Commission> {
    let row = sqlx::query_as::<_, CommissionRow>(&format!(
        "{BASE}
         SELECT id, payment_application_id, payment_id, payment_number, service_id, service_code,
                worker_id, worker_name, commission_rule_id, calculation_base_usd,
                workers_percentage_snapshot, participant_count_snapshot, amount_usd,
                adjusted_usd, settled_usd, pending_usd, effective_status, generated_at
         FROM computed WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Comisión no encontrada"))?;
    row_to_contract(row)
}

pub async fn balances(pool: &PgPool, worker_id: Option<Uuid>) -> ApiResult<Vec<CommissionBalance>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        worker_id: Uuid,
        worker_name: String,
        generated_usd: Decimal,
        adjusted_usd: Decimal,
        settled_usd: Decimal,
    }
    let rows = sqlx::query_as::<_, Row>(
        "SELECT w.id AS worker_id, w.name AS worker_name,
                COALESCE(sum(x.amount_usd), 0) AS generated_usd,
                COALESCE(sum(x.adjusted_usd), 0) AS adjusted_usd,
                COALESCE(sum(x.settled_usd), 0) AS settled_usd
         FROM workers w
         LEFT JOIN (
             SELECT c.worker_id, c.amount_usd,
                    COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca WHERE ca.commission_id = c.id), 0) AS adjusted_usd,
                    COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                              JOIN settlements st ON st.id = sd.settlement_id
                              WHERE sd.commission_id = c.id AND sd.is_active
                                AND st.status = 'paid'), 0) AS settled_usd
             FROM commissions c
         ) x ON x.worker_id = w.id
         WHERE ($1::uuid IS NULL OR w.id = $1)
         GROUP BY w.id, w.name
         ORDER BY w.name",
    )
    .bind(worker_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let pending = row.generated_usd + row.adjusted_usd - row.settled_usd;
            CommissionBalance {
                worker_id: row.worker_id,
                worker_name: row.worker_name,
                generated_usd: row.generated_usd,
                adjusted_usd: row.adjusted_usd,
                settled_usd: row.settled_usd,
                pending_usd: pending,
            }
        })
        .collect())
}

pub async fn pending_for_worker(pool: &PgPool, worker_id: Uuid) -> ApiResult<Vec<Commission>> {
    let query = ListCommissionsQuery {
        worker_id: Some(worker_id),
        status: Some(CommissionStatus::Generated),
        page_size: Some(200),
        ..Default::default()
    };
    let page = list(pool, &query).await?;
    Ok(page.items)
}

pub fn date_start(value: NaiveDate) -> DateTime<Utc> {
    value.and_hms_opt(0, 0, 0).unwrap().and_utc()
}
