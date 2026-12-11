use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    CreateSettlementRequest, ListSettlementsQuery, Page, Settlement, SettlementDetail,
    SettlementStatus,
};
use servitec_money::to_usd;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct SettlementRow {
    id: Uuid,
    settlement_number: String,
    worker_id: Uuid,
    worker_name: String,
    settlement_date: NaiveDate,
    currency_id: Uuid,
    currency_code: String,
    total_amount: Decimal,
    exchange_rate: Option<Decimal>,
    total_amount_usd: Decimal,
    payment_method_id: Uuid,
    payment_method_name: String,
    reference: Option<String>,
    status: String,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    confirmed_at: Option<DateTime<Utc>>,
    voided_at: Option<DateTime<Utc>>,
}

const SELECT: &str = "SELECT st.id, st.settlement_number, st.worker_id, w.name AS worker_name,
        st.settlement_date, st.currency_id, c.code AS currency_code, st.total_amount,
        st.exchange_rate, st.total_amount_usd, st.payment_method_id, pm.name AS payment_method_name,
        st.reference, st.status, st.notes, st.created_at, st.confirmed_at, st.voided_at
 FROM settlements st
 JOIN workers w ON w.id = st.worker_id
 JOIN currencies c ON c.id = st.currency_id
 JOIN payment_methods pm ON pm.id = st.payment_method_id";

#[derive(sqlx::FromRow)]
struct DetailRow {
    id: Uuid,
    commission_id: Uuid,
    service_code: String,
    amount_usd: Decimal,
}

async fn load_details(
    pool: &PgPool,
    settlement_id: Uuid,
) -> Result<Vec<SettlementDetail>, sqlx::Error> {
    let rows = sqlx::query_as::<_, DetailRow>(
        "SELECT sd.id, sd.commission_id, s.code AS service_code, sd.amount_usd
         FROM settlement_details sd
         JOIN commissions c ON c.id = sd.commission_id
         JOIN services s ON s.id = c.service_id
         WHERE sd.settlement_id = $1 ORDER BY s.code",
    )
    .bind(settlement_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| SettlementDetail {
            id: row.id,
            commission_id: row.commission_id,
            service_code: row.service_code,
            amount_usd: row.amount_usd,
        })
        .collect())
}

async fn row_to_contract(pool: &PgPool, row: SettlementRow) -> ApiResult<Settlement> {
    let status = SettlementStatus::parse(&row.status)
        .ok_or_else(|| ApiError::internal("Estado de liquidación inválido"))?;
    let details = load_details(pool, row.id).await?;
    Ok(Settlement {
        id: row.id,
        settlement_number: row.settlement_number,
        worker_id: row.worker_id,
        worker_name: row.worker_name,
        settlement_date: row.settlement_date,
        currency_id: row.currency_id,
        currency_code: row.currency_code,
        total_amount: row.total_amount,
        exchange_rate: row.exchange_rate,
        total_amount_usd: row.total_amount_usd,
        payment_method_id: row.payment_method_id,
        payment_method_name: row.payment_method_name,
        reference: row.reference,
        status,
        notes: row.notes,
        details,
        created_at: row.created_at,
        confirmed_at: row.confirmed_at,
        voided_at: row.voided_at,
    })
}

pub async fn list(pool: &PgPool, query: &ListSettlementsQuery) -> ApiResult<Page<Settlement>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let status = query.status.map(|value| value.as_str());
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM settlements
         WHERE ($1::uuid IS NULL OR worker_id = $1)
           AND ($2::text IS NULL OR status = $2)
           AND ($3::date IS NULL OR settlement_date >= $3)
           AND ($4::date IS NULL OR settlement_date <= $4)",
    )
    .bind(query.worker_id)
    .bind(status)
    .bind(query.from)
    .bind(query.to)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, SettlementRow>(&format!(
        "{SELECT}
         WHERE ($1::uuid IS NULL OR st.worker_id = $1)
           AND ($2::text IS NULL OR st.status = $2)
           AND ($3::date IS NULL OR st.settlement_date >= $3)
           AND ($4::date IS NULL OR st.settlement_date <= $4)
         ORDER BY st.settlement_date DESC, st.created_at DESC LIMIT $5 OFFSET $6"
    ))
    .bind(query.worker_id)
    .bind(status)
    .bind(query.from)
    .bind(query.to)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(row_to_contract(pool, row).await?);
    }
    Ok(Page::new(items, page, page_size, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Settlement> {
    let row = sqlx::query_as::<_, SettlementRow>(&format!("{SELECT} WHERE st.id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Liquidación no encontrada"))?;
    row_to_contract(pool, row).await
}

pub async fn create(
    pool: &PgPool,
    request: &CreateSettlementRequest,
    user_id: Uuid,
) -> ApiResult<Settlement> {
    if request.total_amount <= Decimal::ZERO {
        return Err(ApiError::validation(
            "El importe de la liquidación debe ser mayor que cero",
        ));
    }
    if request.details.is_empty() {
        return Err(ApiError::validation(
            "La liquidación debe incluir al menos una comisión",
        ));
    }
    let currency_code = super::catalog::currency_code(pool, request.currency_id).await?;
    let rate = if currency_code == "USD" {
        request.exchange_rate.unwrap_or(Decimal::ONE)
    } else {
        request
            .exchange_rate
            .ok_or_else(|| ApiError::validation("Debe indicar la tasa de cambio de la liquidación"))?
    };
    if rate <= Decimal::ZERO {
        return Err(ApiError::validation("La tasa debe ser mayor que cero"));
    }
    let total_usd = to_usd(request.total_amount, rate)
        .map_err(|error| ApiError::validation(error.to_string()))?;
    let detail_sum: Decimal = request.details.iter().map(|detail| detail.amount_usd).sum();
    if detail_sum != total_usd {
        return Err(ApiError::validation(format!(
            "El detalle suma {detail_sum} USD y no coincide con el total convertido {total_usd} USD"
        )));
    }
    let mut seen = std::collections::HashSet::new();
    for detail in &request.details {
        if detail.amount_usd <= Decimal::ZERO {
            return Err(ApiError::validation(
                "Cada detalle de liquidación debe ser mayor que cero",
            ));
        }
        if !seen.insert(detail.commission_id) {
            return Err(ApiError::validation(
                "Una comisión no puede repetirse en la misma liquidación",
            ));
        }
        validate_commission_pending(pool, request.worker_id, detail.commission_id, detail.amount_usd)
            .await?;
    }
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO settlements (worker_id, settlement_date, currency_id, total_amount,
                                  exchange_rate, total_amount_usd, payment_method_id, reference, notes, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
    )
    .bind(request.worker_id)
    .bind(request.settlement_date)
    .bind(request.currency_id)
    .bind(request.total_amount)
    .bind(rate)
    .bind(total_usd)
    .bind(request.payment_method_id)
    .bind(clean(&request.reference))
    .bind(clean(&request.notes))
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    for detail in &request.details {
        sqlx::query(
            "INSERT INTO settlement_details (settlement_id, commission_id, amount_usd)
             VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(detail.commission_id)
        .bind(detail.amount_usd)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    super::audit::log(
        pool,
        Some(user_id),
        "settlement",
        Some(id),
        "create",
        None,
        Some(serde_json::json!({ "status": "pending", "worker_id": request.worker_id, "total_usd": total_usd })),
    )
    .await?;
    get(pool, id).await
}

pub async fn confirm(pool: &PgPool, settlement_id: Uuid, user_id: Uuid) -> ApiResult<Settlement> {
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
        worker_id: Uuid,
        total_amount_usd: Decimal,
    }
    let settlement = sqlx::query_as::<_, Locked>(
        "SELECT status, worker_id, total_amount_usd FROM settlements WHERE id = $1 FOR UPDATE",
    )
    .bind(settlement_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Liquidación no encontrada"))?;
    if settlement.status == "confirmed" {
        tx.commit().await?;
        return get(pool, settlement_id).await;
    }
    if settlement.status == "voided" {
        return Err(ApiError::conflict("La liquidación está anulada"));
    }
    let details = sqlx::query_as::<_, (Uuid, Decimal)>(
        "SELECT commission_id, amount_usd FROM settlement_details WHERE settlement_id = $1 ORDER BY commission_id",
    )
    .bind(settlement_id)
    .fetch_all(&mut *tx)
    .await?;
    if details.is_empty() {
        return Err(ApiError::validation("La liquidación no tiene detalle"));
    }
    let detail_sum: Decimal = details.iter().map(|row| row.1).sum();
    if detail_sum != settlement.total_amount_usd {
        return Err(ApiError::validation(
            "El detalle de la liquidación no coincide con el total",
        ));
    }
    for (commission_id, amount) in &details {
        let pending = commission_pending_in_tx(&mut tx, settlement.worker_id, *commission_id).await?;
        if *amount > pending {
            return Err(ApiError::conflict(format!(
                "La comisión {commission_id} solo tiene {pending} USD pendientes y se intentó liquidar {amount}"
            )));
        }
    }
    sqlx::query(
        "UPDATE settlements SET status = 'confirmed', confirmed_by = $2, confirmed_at = now()
         WHERE id = $1",
    )
    .bind(settlement_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    refresh_commission_statuses(&mut tx, &details.iter().map(|row| row.0).collect::<Vec<_>>())
        .await?;
    tx.commit().await?;
    super::audit::log(
        pool,
        Some(user_id),
        "settlement",
        Some(settlement_id),
        "confirm",
        None,
        Some(serde_json::json!({ "status": "confirmed", "total_usd": settlement.total_amount_usd })),
    )
    .await?;
    get(pool, settlement_id).await
}

pub async fn void(
    pool: &PgPool,
    settlement_id: Uuid,
    user_id: Uuid,
    reason: &str,
) -> ApiResult<Settlement> {
    if reason.trim().is_empty() {
        return Err(ApiError::validation("Debe indicar el motivo de la anulación"));
    }
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
    }
    let settlement = sqlx::query_as::<_, Locked>(
        "SELECT status FROM settlements WHERE id = $1 FOR UPDATE",
    )
    .bind(settlement_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Liquidación no encontrada"))?;
    if settlement.status == "voided" {
        tx.commit().await?;
        return get(pool, settlement_id).await;
    }
    let commission_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT commission_id FROM settlement_details WHERE settlement_id = $1",
    )
    .bind(settlement_id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE settlements SET status = 'voided', void_reason = $2, voided_by = $3, voided_at = now()
         WHERE id = $1",
    )
    .bind(settlement_id)
    .bind(reason.trim())
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    refresh_commission_statuses(&mut tx, &commission_ids).await?;
    tx.commit().await?;
    super::audit::log(
        pool,
        Some(user_id),
        "settlement",
        Some(settlement_id),
        "void",
        Some(serde_json::json!({ "status": settlement.status })),
        Some(serde_json::json!({ "status": "voided", "reason": reason.trim() })),
    )
    .await?;
    get(pool, settlement_id).await
}

async fn validate_commission_pending(
    pool: &PgPool,
    worker_id: Uuid,
    commission_id: Uuid,
    amount: Decimal,
) -> ApiResult<()> {
    let mut tx = pool.begin().await?;
    let pending = commission_pending_in_tx(&mut tx, worker_id, commission_id).await?;
    tx.rollback().await.ok();
    if amount > pending {
        return Err(ApiError::conflict(format!(
            "La comisión seleccionada solo tiene {pending} USD pendientes"
        )));
    }
    Ok(())
}

async fn commission_pending_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    worker_id: Uuid,
    commission_id: Uuid,
) -> ApiResult<Decimal> {
    let row: Option<(Uuid, Decimal, Decimal, Decimal)> = sqlx::query_as(
        "SELECT c.worker_id, c.amount_usd,
                COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca WHERE ca.commission_id = c.id), 0),
                COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                          JOIN settlements st ON st.id = sd.settlement_id
                          WHERE sd.commission_id = c.id AND st.status = 'confirmed'), 0)
         FROM commissions c WHERE c.id = $1 FOR UPDATE OF c",
    )
    .bind(commission_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (owner, amount, adjusted, settled) =
        row.ok_or_else(|| ApiError::not_found("Comisión no encontrada"))?;
    if owner != worker_id {
        return Err(ApiError::validation(
            "La comisión no pertenece al trabajador seleccionado",
        ));
    }
    Ok(amount + adjusted - settled)
}

async fn refresh_commission_statuses(
    tx: &mut Transaction<'_, Postgres>,
    commission_ids: &[Uuid],
) -> ApiResult<()> {
    for commission_id in commission_ids {
        sqlx::query(
            "UPDATE commissions c SET status = CASE
                WHEN c.status = 'reversed' THEN 'reversed'
                WHEN c.amount_usd
                     + COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca WHERE ca.commission_id = c.id), 0)
                     - COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                                 JOIN settlements st ON st.id = sd.settlement_id
                                 WHERE sd.commission_id = c.id AND st.status = 'confirmed'), 0) <= 0 THEN 'settled'
                WHEN COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                               JOIN settlements st ON st.id = sd.settlement_id
                               WHERE sd.commission_id = c.id AND st.status = 'confirmed'), 0) > 0 THEN 'partially_settled'
                ELSE 'generated' END
             WHERE c.id = $1",
        )
        .bind(commission_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
