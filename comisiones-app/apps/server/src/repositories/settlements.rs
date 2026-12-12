use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    CreateSettlementRequest, ListSettlementsQuery, Page, PaySettlementRequest, Settlement,
    SettlementDetail, SettlementPreview, SettlementPreviewWorker, SettlementStatus,
};
use servitec_money::round_money;
use sqlx::{PgPool, Postgres, Transaction};
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct SettlementRow {
    id: Uuid,
    settlement_number: String,
    period_start: Option<NaiveDate>,
    period_end: Option<NaiveDate>,
    settlement_date: NaiveDate,
    currency_id: Uuid,
    currency_code: String,
    total_amount: Decimal,
    exchange_rate: Option<Decimal>,
    total_amount_usd: Decimal,
    payment_method_id: Option<Uuid>,
    payment_method_name: Option<String>,
    reference: Option<String>,
    status: String,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    paid_date: Option<NaiveDate>,
    paid_at: Option<DateTime<Utc>>,
    voided_at: Option<DateTime<Utc>>,
}

const SELECT: &str = "SELECT st.id, st.settlement_number, st.period_start, st.period_end,
        st.settlement_date, st.currency_id, c.code AS currency_code, st.total_amount,
        st.exchange_rate, st.total_amount_usd, st.payment_method_id,
        pm.name AS payment_method_name, st.reference, st.status, st.notes, st.created_at,
        st.paid_date, st.confirmed_at AS paid_at, st.voided_at
 FROM settlements st
 JOIN currencies c ON c.id = st.currency_id
 LEFT JOIN payment_methods pm ON pm.id = st.payment_method_id";

#[derive(sqlx::FromRow)]
struct DetailRow {
    id: Uuid,
    commission_id: Uuid,
    worker_id: Uuid,
    worker_name: String,
    service_code: String,
    payment_number: String,
    amount_usd: Decimal,
}

async fn load_details(
    pool: &PgPool,
    settlement_id: Uuid,
) -> Result<Vec<SettlementDetail>, sqlx::Error> {
    let rows = sqlx::query_as::<_, DetailRow>(
        "SELECT sd.id, sd.commission_id, c.worker_id, w.name AS worker_name,
                COALESCE(s.invoice_number, s.code) AS service_code,
                p.payment_number, sd.amount_usd
         FROM settlement_details sd
         JOIN commissions c ON c.id = sd.commission_id
         JOIN workers w ON w.id = c.worker_id
         JOIN services s ON s.id = c.service_id
         JOIN payment_applications pa ON pa.id = c.payment_application_id
         JOIN payments p ON p.id = pa.payment_id
         WHERE sd.settlement_id = $1 AND sd.is_active
         ORDER BY w.name, service_code",
    )
    .bind(settlement_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| SettlementDetail {
            id: row.id,
            commission_id: row.commission_id,
            worker_id: row.worker_id,
            worker_name: row.worker_name,
            service_code: row.service_code,
            payment_number: row.payment_number,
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
        period_start: row.period_start.unwrap_or(row.settlement_date),
        period_end: row.period_end.unwrap_or(row.settlement_date),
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
        paid_date: row.paid_date,
        paid_at: row.paid_at,
        voided_at: row.voided_at,
    })
}

pub async fn list(pool: &PgPool, query: &ListSettlementsQuery) -> ApiResult<Page<Settlement>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let status = query.status.map(|value| value.as_str());
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM settlements st
         WHERE ($1::uuid IS NULL OR EXISTS (
                 SELECT 1 FROM settlement_details sd
                 JOIN commissions c ON c.id = sd.commission_id
                 WHERE sd.settlement_id = st.id AND sd.is_active AND c.worker_id = $1))
           AND ($2::text IS NULL OR st.status = $2)
           AND ($3::date IS NULL OR st.settlement_date >= $3)
           AND ($4::date IS NULL OR st.settlement_date <= $4)",
    )
    .bind(query.worker_id)
    .bind(status)
    .bind(query.from)
    .bind(query.to)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, SettlementRow>(&format!(
        "{SELECT}
         WHERE ($1::uuid IS NULL OR EXISTS (
                 SELECT 1 FROM settlement_details sd
                 JOIN commissions c ON c.id = sd.commission_id
                 WHERE sd.settlement_id = st.id AND sd.is_active AND c.worker_id = $1))
           AND ($2::text IS NULL OR st.status = $2)
           AND ($3::date IS NULL OR st.settlement_date >= $3)
           AND ($4::date IS NULL OR st.settlement_date <= $4)
         ORDER BY st.period_start DESC NULLS LAST, st.settlement_date DESC, st.created_at DESC
         LIMIT $5 OFFSET $6"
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

const PENDING_SQL: &str = "SELECT c.id AS commission_id, c.worker_id, w.name AS worker_name,
        c.amount_usd
        + COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca
                    WHERE ca.commission_id = c.id), 0)
        - COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                    JOIN settlements st ON st.id = sd.settlement_id
                    WHERE sd.commission_id = c.id AND sd.is_active
                      AND st.status = 'paid'), 0) AS pending_usd
 FROM commissions c
 JOIN workers w ON w.id = c.worker_id
 WHERE c.status <> 'reversed'
   AND c.generated_at < ($1::date + INTERVAL '1 day')
   AND NOT EXISTS (
       SELECT 1 FROM settlement_details sd
       JOIN settlements st ON st.id = sd.settlement_id
       WHERE sd.commission_id = c.id AND sd.is_active AND st.status <> 'voided'
   )
 ORDER BY c.worker_id, c.generated_at, c.id";

#[derive(sqlx::FromRow)]
struct PendingRow {
    commission_id: Uuid,
    worker_id: Uuid,
    worker_name: String,
    pending_usd: Decimal,
}

pub async fn preview(
    pool: &PgPool,
    period_start: NaiveDate,
    period_end: NaiveDate,
) -> ApiResult<SettlementPreview> {
    validate_period(period_start, period_end)?;
    let rows = sqlx::query_as::<_, PendingRow>(PENDING_SQL)
        .bind(period_end)
        .fetch_all(pool)
        .await?;
    Ok(build_preview(period_start, period_end, &rows))
}

fn build_preview(
    period_start: NaiveDate,
    period_end: NaiveDate,
    rows: &[PendingRow],
) -> SettlementPreview {
    let mut workers: BTreeMap<Uuid, (String, i64, Decimal)> = BTreeMap::new();
    let mut total = Decimal::ZERO;
    let mut count = 0i64;
    for row in rows {
        let pending = round_money(row.pending_usd);
        if pending <= Decimal::ZERO {
            continue;
        }
        total += pending;
        count += 1;
        let entry =
            workers
                .entry(row.worker_id)
                .or_insert((row.worker_name.clone(), 0, Decimal::ZERO));
        entry.1 += 1;
        entry.2 += pending;
    }
    SettlementPreview {
        period_start,
        period_end,
        total_usd: round_money(total),
        commission_count: count,
        workers: workers
            .into_iter()
            .map(|(worker_id, (worker_name, commission_count, amount_usd))| {
                SettlementPreviewWorker {
                    worker_id,
                    worker_name,
                    commission_count,
                    amount_usd: round_money(amount_usd),
                }
            })
            .collect(),
    }
}

pub async fn create(
    pool: &PgPool,
    request: &CreateSettlementRequest,
    user_id: Uuid,
) -> ApiResult<Settlement> {
    validate_period(request.period_start, request.period_end)?;
    let usd_currency_id: Uuid = sqlx::query_scalar("SELECT id FROM currencies WHERE code = 'USD'")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::conflict("No existe la moneda USD en el catálogo"))?;

    let mut tx = pool.begin().await?;
    // Bloquea la quincena para que dos usuarios no creen la misma liquidación
    // global al mismo tiempo.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
        .bind(request.period_start.to_string())
        .bind(request.period_end.to_string())
        .execute(&mut *tx)
        .await?;
    let existing: Option<String> = sqlx::query_scalar(
        "SELECT settlement_number FROM settlements
         WHERE worker_id IS NULL AND status <> 'voided'
           AND period_start = $1 AND period_end = $2",
    )
    .bind(request.period_start)
    .bind(request.period_end)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(number) = existing {
        return Err(ApiError::conflict(format!(
            "La quincena ya tiene una liquidación vigente ({number})"
        )));
    }
    let rows = sqlx::query_as::<_, PendingRow>(PENDING_SQL)
        .bind(request.period_end)
        .fetch_all(&mut *tx)
        .await?;
    let preview = build_preview(request.period_start, request.period_end, &rows);
    if preview.commission_count == 0 {
        return Err(ApiError::validation(
            "No hay comisiones pendientes al corte de la quincena seleccionada",
        ));
    }

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO settlements
            (settlement_date, currency_id, total_amount, exchange_rate, total_amount_usd,
             status, notes, period_start, period_end, created_by)
         VALUES ($1, $2, $3, 1, $3, 'quoted', $4, $5, $6, $7) RETURNING id",
    )
    .bind(request.period_end)
    .bind(usd_currency_id)
    .bind(preview.total_usd)
    .bind(clean(&request.notes))
    .bind(request.period_start)
    .bind(request.period_end)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    for row in rows {
        let pending = round_money(row.pending_usd);
        if pending <= Decimal::ZERO {
            continue;
        }
        sqlx::query(
            "INSERT INTO settlement_details (settlement_id, commission_id, amount_usd, is_active)
             VALUES ($1, $2, $3, TRUE)",
        )
        .bind(id)
        .bind(row.commission_id)
        .bind(pending)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    get(pool, id).await
}

pub async fn pay(
    pool: &PgPool,
    settlement_id: Uuid,
    request: &PaySettlementRequest,
    user_id: Uuid,
) -> ApiResult<Settlement> {
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
        total_amount_usd: Decimal,
        payment_method_id: Option<Uuid>,
        reference: Option<String>,
        notes: Option<String>,
        settlement_date: NaiveDate,
    }
    let settlement = sqlx::query_as::<_, Locked>(
        "SELECT status, total_amount_usd, payment_method_id, reference, notes, settlement_date
         FROM settlements WHERE id = $1 FOR UPDATE",
    )
    .bind(settlement_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Liquidación no encontrada"))?;
    if settlement.status == "paid" {
        tx.commit().await?;
        return get(pool, settlement_id).await;
    }
    if settlement.status == "voided" {
        return Err(ApiError::conflict("La liquidación está anulada"));
    }
    let details = sqlx::query_as::<_, (Uuid, Decimal)>(
        "SELECT commission_id, amount_usd FROM settlement_details
         WHERE settlement_id = $1 AND is_active ORDER BY commission_id",
    )
    .bind(settlement_id)
    .fetch_all(&mut *tx)
    .await?;
    if details.is_empty() {
        return Err(ApiError::validation(
            "La liquidación no tiene comisiones activas",
        ));
    }
    let detail_sum: Decimal = details.iter().map(|row| row.1).sum();
    if round_money(detail_sum) != settlement.total_amount_usd {
        return Err(ApiError::validation(
            "El detalle de la liquidación no coincide con el total",
        ));
    }
    for (commission_id, amount) in &details {
        let pending = commission_pending_in_tx(&mut tx, *commission_id).await?;
        if *amount > pending {
            return Err(ApiError::conflict(format!(
                "La comisión {commission_id} solo tiene {pending} USD pendientes y se intentó liquidar {amount}"
            )));
        }
    }
    let payment_method_id = match request.payment_method_id.or(settlement.payment_method_id) {
        Some(id) => {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM payment_methods WHERE id = $1 AND is_active)",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if !exists {
                return Err(ApiError::validation(
                    "El método de pago indicado no existe o está inactivo",
                ));
            }
            Some(id)
        }
        None => {
            sqlx::query_scalar(
                "SELECT id FROM payment_methods WHERE is_active ORDER BY name LIMIT 1",
            )
            .fetch_optional(&mut *tx)
            .await?
        }
    };
    let paid_date = request
        .paid_date
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    if paid_date < settlement.settlement_date {
        return Err(ApiError::validation(
            "La fecha de pago no puede ser anterior al cierre de la quincena",
        ));
    }
    let reference = clean(&request.reference).or(settlement.reference);
    let notes = clean(&request.notes).or(settlement.notes);
    sqlx::query(
        "UPDATE settlements
         SET status = 'paid', paid_date = $2, payment_method_id = $3, reference = $4,
             notes = $5, confirmed_by = $6, confirmed_at = now()
         WHERE id = $1",
    )
    .bind(settlement_id)
    .bind(paid_date)
    .bind(payment_method_id)
    .bind(reference)
    .bind(notes)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    refresh_commission_statuses(
        &mut tx,
        &details.iter().map(|row| row.0).collect::<Vec<_>>(),
    )
    .await?;
    tx.commit().await?;
    get(pool, settlement_id).await
}

pub async fn void(
    pool: &PgPool,
    settlement_id: Uuid,
    user_id: Uuid,
    reason: &str,
) -> ApiResult<Settlement> {
    if reason.trim().is_empty() {
        return Err(ApiError::validation(
            "Debe indicar el motivo de la anulación",
        ));
    }
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
    }
    let settlement =
        sqlx::query_as::<_, Locked>("SELECT status FROM settlements WHERE id = $1 FOR UPDATE")
            .bind(settlement_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| ApiError::not_found("Liquidación no encontrada"))?;
    if settlement.status == "voided" {
        tx.commit().await?;
        return get(pool, settlement_id).await;
    }
    if settlement.status == "paid" {
        return Err(ApiError::conflict(
            "Una liquidación pagada no se puede anular; use una nueva quincena para los ajustes",
        ));
    }
    sqlx::query("UPDATE settlement_details SET is_active = FALSE WHERE settlement_id = $1")
        .bind(settlement_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE settlements
         SET status = 'voided', void_reason = $2, voided_by = $3, voided_at = now()
         WHERE id = $1",
    )
    .bind(settlement_id)
    .bind(reason.trim())
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, settlement_id).await
}

/// Libera las comisiones de un documento que se está revirtiendo. Una
/// liquidación cotizada puede ajustarse; si una liquidación pagada contiene
/// alguna de las comisiones, la reversión se bloquea.
pub async fn release_for_service(
    tx: &mut Transaction<'_, Postgres>,
    service_id: Uuid,
) -> ApiResult<()> {
    let rows = sqlx::query_as::<_, (Uuid, Uuid, String)>(
        "SELECT sd.id, sd.settlement_id, st.status
         FROM settlement_details sd
         JOIN commissions c ON c.id = sd.commission_id
         JOIN settlements st ON st.id = sd.settlement_id
         WHERE c.service_id = $1 AND sd.is_active",
    )
    .bind(service_id)
    .fetch_all(&mut **tx)
    .await?;
    if rows.iter().any(|row| row.2 == "paid") {
        return Err(ApiError::conflict(
            "Las comisiones de esta factura ya fueron pagadas en una liquidación; no se puede revertir",
        ));
    }
    let mut affected = std::collections::BTreeSet::new();
    for (detail_id, settlement_id, status) in &rows {
        sqlx::query("UPDATE settlement_details SET is_active = FALSE WHERE id = $1")
            .bind(detail_id)
            .execute(&mut **tx)
            .await?;
        if status == "quoted" {
            affected.insert(*settlement_id);
        }
    }
    for settlement_id in affected {
        let total: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(sum(amount_usd), 0) FROM settlement_details
             WHERE settlement_id = $1 AND is_active",
        )
        .bind(settlement_id)
        .fetch_one(&mut **tx)
        .await?;
        if total <= Decimal::ZERO {
            sqlx::query("DELETE FROM settlement_details WHERE settlement_id = $1")
                .bind(settlement_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM settlements WHERE id = $1")
                .bind(settlement_id)
                .execute(&mut **tx)
                .await?;
        } else {
            let total = round_money(total);
            sqlx::query(
                "UPDATE settlements SET total_amount = $2, total_amount_usd = $2 WHERE id = $1",
            )
            .bind(settlement_id)
            .bind(total)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

async fn commission_pending_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    commission_id: Uuid,
) -> ApiResult<Decimal> {
    let row: Option<(Decimal, Decimal, Decimal)> = sqlx::query_as(
        "SELECT c.amount_usd,
                COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca
                          WHERE ca.commission_id = c.id), 0),
                COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                          JOIN settlements st ON st.id = sd.settlement_id
                          WHERE sd.commission_id = c.id AND sd.is_active
                            AND st.status = 'paid'), 0)
         FROM commissions c WHERE c.id = $1 FOR UPDATE OF c",
    )
    .bind(commission_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (amount, adjusted, settled) =
        row.ok_or_else(|| ApiError::not_found("Comisión no encontrada"))?;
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
                     + COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca
                                 WHERE ca.commission_id = c.id), 0)
                     - COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                                 JOIN settlements st ON st.id = sd.settlement_id
                                 WHERE sd.commission_id = c.id AND sd.is_active
                                   AND st.status = 'paid'), 0) <= 0 THEN 'settled'
                WHEN COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                               JOIN settlements st ON st.id = sd.settlement_id
                               WHERE sd.commission_id = c.id AND sd.is_active
                                 AND st.status = 'paid'), 0) > 0 THEN 'partially_settled'
                ELSE 'generated' END
             WHERE c.id = $1",
        )
        .bind(commission_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn validate_period(period_start: NaiveDate, period_end: NaiveDate) -> ApiResult<()> {
    if period_start > period_end {
        return Err(ApiError::validation(
            "El inicio de la quincena no puede ser posterior al cierre",
        ));
    }
    if period_start.year() != period_end.year() || period_start.month() != period_end.month() {
        return Err(ApiError::validation(
            "La quincena debe comenzar y terminar dentro del mismo mes",
        ));
    }
    if !matches!(period_start.day(), 1 | 16) {
        return Err(ApiError::validation(
            "La quincena debe comenzar el día 1 o el día 16 del mes",
        ));
    }
    let expected_end = if period_start.day() == 1 {
        NaiveDate::from_ymd_opt(period_start.year(), period_start.month(), 15)
    } else {
        next_month(period_start).pred_opt()
    };
    if Some(period_end) != expected_end {
        return Err(ApiError::validation(
            "La fecha de cierre no corresponde con la quincena seleccionada",
        ));
    }
    Ok(())
}

fn next_month(date: NaiveDate) -> NaiveDate {
    let (year, month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(date)
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
