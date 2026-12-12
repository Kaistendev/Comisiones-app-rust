use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    CreatePaymentApplicationRequest, CreatePaymentRequest, ListPaymentsQuery, Page, Payment,
    PaymentApplication, PaymentStatus,
};
use servitec_money::{split_amount, to_usd};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    payment_number: String,
    payment_date: NaiveDate,
    payment_method_id: Uuid,
    payment_method_name: String,
    currency_id: Uuid,
    currency_code: String,
    original_amount: Decimal,
    applied_exchange_rate: Option<Decimal>,
    usd_equivalent: Option<Decimal>,
    reference: Option<String>,
    status: String,
    notes: Option<String>,
    is_historical: bool,
    created_at: DateTime<Utc>,
    confirmed_at: Option<DateTime<Utc>>,
    voided_at: Option<DateTime<Utc>>,
}

const SELECT: &str = "SELECT p.id, p.payment_number, p.payment_date, p.payment_method_id,
        pm.name AS payment_method_name, p.currency_id, c.code AS currency_code,
        p.original_amount, p.applied_exchange_rate, p.usd_equivalent, p.reference,
        p.status, p.notes, p.is_historical, p.created_at, p.confirmed_at, p.voided_at
 FROM payments p
 JOIN payment_methods pm ON pm.id = p.payment_method_id
 JOIN currencies c ON c.id = p.currency_id";

#[derive(sqlx::FromRow)]
struct ApplicationRow {
    id: Uuid,
    service_id: Uuid,
    service_code: String,
    applied_original_amount: Decimal,
    applied_usd_amount: Decimal,
    company_share_usd: Decimal,
    workers_pool_usd: Decimal,
    commission_rule_id: Uuid,
    participant_count: i32,
    created_at: DateTime<Utc>,
}

impl From<ApplicationRow> for PaymentApplication {
    fn from(row: ApplicationRow) -> Self {
        PaymentApplication {
            id: row.id,
            service_id: row.service_id,
            service_code: row.service_code,
            applied_original_amount: row.applied_original_amount,
            applied_usd_amount: row.applied_usd_amount,
            company_share_usd: row.company_share_usd,
            workers_pool_usd: row.workers_pool_usd,
            commission_rule_id: row.commission_rule_id,
            participant_count: row.participant_count,
            created_at: row.created_at,
        }
    }
}

async fn load_applications(
    pool: &PgPool,
    payment_id: Uuid,
) -> Result<Vec<PaymentApplication>, sqlx::Error> {
    let rows = sqlx::query_as::<_, ApplicationRow>(
        "SELECT pa.id, pa.service_id, s.code AS service_code, pa.applied_original_amount,
                pa.applied_usd_amount, pa.company_share_usd, pa.workers_pool_usd,
                pa.commission_rule_id, pa.participant_count, pa.created_at
         FROM payment_applications pa JOIN services s ON s.id = pa.service_id
         WHERE pa.payment_id = $1 ORDER BY pa.created_at",
    )
    .bind(payment_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(PaymentApplication::from).collect())
}

async fn row_to_contract(pool: &PgPool, row: PaymentRow) -> ApiResult<Payment> {
    let status = PaymentStatus::parse(&row.status)
        .ok_or_else(|| ApiError::internal("Estado de pago inválido en base de datos"))?;
    let applications = load_applications(pool, row.id).await?;
    Ok(Payment {
        id: row.id,
        payment_number: row.payment_number,
        payment_date: row.payment_date,
        payment_method_id: row.payment_method_id,
        payment_method_name: row.payment_method_name,
        currency_id: row.currency_id,
        currency_code: row.currency_code,
        original_amount: row.original_amount,
        applied_exchange_rate: row.applied_exchange_rate,
        usd_equivalent: row.usd_equivalent,
        reference: row.reference,
        status,
        notes: row.notes,
        is_historical: row.is_historical,
        applications,
        created_at: row.created_at,
        confirmed_at: row.confirmed_at,
        voided_at: row.voided_at,
    })
}

pub async fn list(pool: &PgPool, query: &ListPaymentsQuery) -> ApiResult<Page<Payment>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let status = query.status.map(|value| value.as_str());
    let total: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT p.id) FROM payments p
         LEFT JOIN payment_applications pa ON pa.payment_id = p.id
         WHERE ($1::text IS NULL OR p.payment_number ILIKE '%' || $1 || '%' OR p.reference ILIKE '%' || $1 || '%')
           AND ($2::text IS NULL OR p.status = $2)
           AND ($3::uuid IS NULL OR pa.service_id = $3)
           AND ($4::date IS NULL OR p.payment_date >= $4)
           AND ($5::date IS NULL OR p.payment_date <= $5)",
    )
    .bind(&query.q)
    .bind(status)
    .bind(query.service_id)
    .bind(query.from)
    .bind(query.to)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, PaymentRow>(&format!(
        "{SELECT}
         WHERE ($1::text IS NULL OR p.payment_number ILIKE '%' || $1 || '%' OR p.reference ILIKE '%' || $1 || '%')
           AND ($2::text IS NULL OR p.status = $2)
           AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM payment_applications pa WHERE pa.payment_id = p.id AND pa.service_id = $3))
           AND ($4::date IS NULL OR p.payment_date >= $4)
           AND ($5::date IS NULL OR p.payment_date <= $5)
         ORDER BY p.payment_date DESC, p.created_at DESC LIMIT $6 OFFSET $7"
    ))
    .bind(&query.q)
    .bind(status)
    .bind(query.service_id)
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

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Payment> {
    let row = sqlx::query_as::<_, PaymentRow>(&format!("{SELECT} WHERE p.id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Pago no encontrado"))?;
    row_to_contract(pool, row).await
}

pub async fn create(
    pool: &PgPool,
    request: &CreatePaymentRequest,
    user_id: Uuid,
) -> ApiResult<Payment> {
    if request.original_amount <= Decimal::ZERO {
        return Err(ApiError::validation(
            "El importe del pago debe ser mayor que cero",
        ));
    }
    let currency_code = super::catalog::currency_code(pool, request.currency_id).await?;
    let rate = resolve_rate(&currency_code, request.exchange_rate)?;
    let usd_equivalent = to_usd(request.original_amount, rate)
        .map_err(|error| ApiError::validation(error.to_string()))?;
    let rule_id = active_rule(pool).await?;
    let mut tx = pool.begin().await?;
    let mut applied_original = Decimal::ZERO;
    let mut applied_usd = Decimal::ZERO;
    for application in &request.applications {
        if application.applied_original_amount <= Decimal::ZERO {
            return Err(ApiError::validation(
                "Cada aplicación del pago debe tener un importe mayor que cero",
            ));
        }
        applied_original += application.applied_original_amount;
        applied_usd += to_usd(application.applied_original_amount, rate)
            .map_err(|error| ApiError::validation(error.to_string()))?;
    }
    if applied_original > request.original_amount {
        return Err(ApiError::validation(
            "La suma de las aplicaciones no puede superar el importe del pago",
        ));
    }
    if applied_usd > usd_equivalent {
        return Err(ApiError::validation(
            "La suma de las aplicaciones no puede superar el equivalente en USD del pago",
        ));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payments (payment_date, payment_method_id, currency_id, original_amount,
                               applied_exchange_rate, usd_equivalent, reference, notes, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(request.payment_date)
    .bind(request.payment_method_id)
    .bind(request.currency_id)
    .bind(request.original_amount)
    .bind(rate)
    .bind(usd_equivalent)
    .bind(clean(&request.reference))
    .bind(clean(&request.notes))
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    for application in &request.applications {
        let usd = to_usd(application.applied_original_amount, rate)
            .map_err(|error| ApiError::validation(error.to_string()))?;
        sqlx::query(
            "INSERT INTO payment_applications
                (payment_id, service_id, applied_original_amount, applied_usd_amount, commission_rule_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(application.service_id)
        .bind(application.applied_original_amount)
        .bind(usd)
        .bind(rule_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    super::audit::log(
        pool,
        Some(user_id),
        "payment",
        Some(id),
        "create",
        None,
        Some(serde_json::json!({ "status": "pending", "original_amount": request.original_amount, "currency": currency_code })),
    )
    .await?;
    get(pool, id).await
}

pub async fn add_application(
    pool: &PgPool,
    payment_id: Uuid,
    request: &CreatePaymentApplicationRequest,
) -> ApiResult<Payment> {
    if request.applied_original_amount <= Decimal::ZERO {
        return Err(ApiError::validation(
            "El importe aplicado debe ser mayor que cero",
        ));
    }
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
        original_amount: Decimal,
        applied_exchange_rate: Option<Decimal>,
        currency_code: String,
    }
    let payment = sqlx::query_as::<_, Locked>(
        "SELECT p.status, p.original_amount, p.applied_exchange_rate, c.code AS currency_code
         FROM payments p JOIN currencies c ON c.id = p.currency_id
         WHERE p.id = $1 FOR UPDATE OF p",
    )
    .bind(payment_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Pago no encontrado"))?;
    if payment.status != "pending" {
        return Err(ApiError::conflict(
            "Solo se pueden aplicar importes a pagos pendientes de confirmación",
        ));
    }
    let rate = payment.applied_exchange_rate.unwrap_or_else(|| {
        if payment.currency_code == "USD" {
            Decimal::ONE
        } else {
            Decimal::ZERO
        }
    });
    if rate <= Decimal::ZERO {
        return Err(ApiError::validation("El pago no tiene una tasa válida"));
    }
    let applied_original: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(applied_original_amount), 0) FROM payment_applications WHERE payment_id = $1",
    )
    .bind(payment_id)
    .fetch_one(&mut *tx)
    .await?;
    if applied_original + request.applied_original_amount > payment.original_amount {
        return Err(ApiError::validation(
            "La suma de las aplicaciones no puede superar el importe del pago",
        ));
    }
    let usd = to_usd(request.applied_original_amount, rate)
        .map_err(|error| ApiError::validation(error.to_string()))?;
    let rule_id = active_rule(pool).await?;
    sqlx::query(
        "INSERT INTO payment_applications
            (payment_id, service_id, applied_original_amount, applied_usd_amount, commission_rule_id)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(payment_id)
    .bind(request.service_id)
    .bind(request.applied_original_amount)
    .bind(usd)
    .bind(rule_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, payment_id).await
}

pub async fn confirm(pool: &PgPool, payment_id: Uuid, user_id: Uuid) -> ApiResult<Payment> {
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
        original_amount: Decimal,
        usd_equivalent: Option<Decimal>,
    }
    let payment = sqlx::query_as::<_, Locked>(
        "SELECT status, original_amount, usd_equivalent
         FROM payments WHERE id = $1 FOR UPDATE",
    )
    .bind(payment_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Pago no encontrado"))?;
    if payment.status == "confirmed" {
        tx.commit().await?;
        return get(pool, payment_id).await;
    }
    if payment.status == "voided" {
        return Err(ApiError::conflict("El pago está anulado"));
    }
    let applications = sqlx::query_as::<_, (Uuid, Uuid, Decimal, Decimal)>(
        "SELECT id, service_id, applied_original_amount, applied_usd_amount
         FROM payment_applications WHERE payment_id = $1 ORDER BY id",
    )
    .bind(payment_id)
    .fetch_all(&mut *tx)
    .await?;
    if applications.is_empty() {
        return Err(ApiError::validation(
            "Debe aplicar el pago a al menos un servicio antes de confirmarlo",
        ));
    }
    let applied_original: Decimal = applications.iter().map(|row| row.2).sum();
    let applied_usd: Decimal = applications.iter().map(|row| row.3).sum();
    if applied_original > payment.original_amount
        || payment
            .usd_equivalent
            .map(|value| applied_usd > value)
            .unwrap_or(false)
    {
        return Err(ApiError::validation(
            "La suma de las aplicaciones supera el importe del pago",
        ));
    }
    let rule = active_rule_details(&mut tx).await?;
    for (application_id, service_id, _original, usd) in &applications {
        // Las comisiones se reparten entre todos los técnicos activos, hayan
        // trabajado o no en el servicio: el 50 % del cobro es un fondo común.
        let workers: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM workers WHERE is_active ORDER BY id")
                .fetch_all(&mut *tx)
                .await?;
        if workers.is_empty() {
            return Err(ApiError::validation(
                "Debe haber al menos un técnico activo para generar comisiones",
            ));
        }
        let split = split_amount(*usd, rule.workers_percentage, workers.len())
            .map_err(|error| ApiError::validation(error.to_string()))?;
        sqlx::query(
            "UPDATE payment_applications SET
                company_share_usd = $2, workers_pool_usd = $3,
                company_percentage = $4, workers_percentage = $5,
                participant_count = $6, commission_rule_id = $7
             WHERE id = $1",
        )
        .bind(application_id)
        .bind(split.company_share)
        .bind(split.workers_pool)
        .bind(rule.company_percentage)
        .bind(rule.workers_percentage)
        .bind(workers.len() as i32)
        .bind(rule.id)
        .execute(&mut *tx)
        .await?;
        for (worker_id, amount) in workers.iter().zip(split.worker_shares.iter()) {
            sqlx::query(
                "INSERT INTO commissions
                    (payment_application_id, service_id, worker_id, commission_rule_id,
                     calculation_base_usd, workers_percentage_snapshot, participant_count_snapshot,
                     amount_usd, status)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'generated')
                 ON CONFLICT (payment_application_id, worker_id) DO NOTHING",
            )
            .bind(application_id)
            .bind(service_id)
            .bind(worker_id)
            .bind(rule.id)
            .bind(usd)
            .bind(rule.workers_percentage)
            .bind(workers.len() as i32)
            .bind(amount)
            .execute(&mut *tx)
            .await?;
        }
    }
    sqlx::query(
        "UPDATE payments SET status = 'confirmed', confirmed_by = $2, confirmed_at = now()
         WHERE id = $1",
    )
    .bind(payment_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    super::audit::log(
        pool,
        Some(user_id),
        "payment",
        Some(payment_id),
        "confirm",
        None,
        Some(serde_json::json!({ "status": "confirmed", "applications": applications.len() })),
    )
    .await?;
    get(pool, payment_id).await
}

pub async fn void(
    pool: &PgPool,
    payment_id: Uuid,
    user_id: Uuid,
    reason: &str,
) -> ApiResult<Payment> {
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
    let payment =
        sqlx::query_as::<_, Locked>("SELECT status FROM payments WHERE id = $1 FOR UPDATE")
            .bind(payment_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| ApiError::not_found("Pago no encontrado"))?;
    if payment.status == "voided" {
        tx.commit().await?;
        return get(pool, payment_id).await;
    }
    let settled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM settlement_details sd
         JOIN commissions c ON c.id = sd.commission_id
         JOIN payment_applications pa ON pa.id = c.payment_application_id
         JOIN settlements s ON s.id = sd.settlement_id
         WHERE pa.payment_id = $1 AND sd.is_active AND s.status = 'paid'",
    )
    .bind(payment_id)
    .fetch_one(&mut *tx)
    .await?;
    if settled > 0 {
        return Err(ApiError::conflict(
            "El pago tiene comisiones ya liquidadas; anule primero las liquidaciones relacionadas",
        ));
    }
    let pending_settlements: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM settlement_details sd
         JOIN commissions c ON c.id = sd.commission_id
         JOIN payment_applications pa ON pa.id = c.payment_application_id
         JOIN settlements s ON s.id = sd.settlement_id
         WHERE pa.payment_id = $1 AND sd.is_active AND s.status = 'quoted'",
    )
    .bind(payment_id)
    .fetch_one(&mut *tx)
    .await?;
    if pending_settlements > 0 {
        return Err(ApiError::conflict(
            "El pago está incluido en una liquidación pendiente; anule esa liquidación primero",
        ));
    }
    if payment.status == "confirmed" {
        let commissions = sqlx::query_as::<_, (Uuid, Decimal)>(
            "SELECT c.id, c.amount_usd FROM commissions c
             JOIN payment_applications pa ON pa.id = c.payment_application_id
             WHERE pa.payment_id = $1 AND c.status <> 'reversed'",
        )
        .bind(payment_id)
        .fetch_all(&mut *tx)
        .await?;
        for (commission_id, amount) in commissions {
            sqlx::query(
                "INSERT INTO commission_adjustments (commission_id, amount_usd, reason, created_by)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(commission_id)
            .bind(-amount)
            .bind(reason.trim())
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE commissions SET status = 'reversed' WHERE id = $1")
                .bind(commission_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::query(
        "UPDATE payments SET status = 'voided', void_reason = $2, voided_by = $3, voided_at = now()
         WHERE id = $1",
    )
    .bind(payment_id)
    .bind(reason.trim())
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    super::audit::log(
        pool,
        Some(user_id),
        "payment",
        Some(payment_id),
        "void",
        Some(serde_json::json!({ "status": payment.status })),
        Some(serde_json::json!({ "status": "voided", "reason": reason.trim() })),
    )
    .await?;
    get(pool, payment_id).await
}

fn resolve_rate(currency_code: &str, exchange_rate: Option<Decimal>) -> ApiResult<Decimal> {
    if currency_code == "USD" {
        return match exchange_rate {
            Some(rate) if rate > Decimal::ZERO => Ok(rate),
            Some(_) => Err(ApiError::validation("La tasa debe ser mayor que cero")),
            None => Ok(Decimal::ONE),
        };
    }
    let rate = exchange_rate
        .ok_or_else(|| ApiError::validation("Debe indicar la tasa de cambio aplicada al pago"))?;
    if rate <= Decimal::ZERO {
        return Err(ApiError::validation("La tasa debe ser mayor que cero"));
    }
    Ok(round_rate(rate))
}

fn round_rate(rate: Decimal) -> Decimal {
    use rust_decimal::RoundingStrategy;
    rate.round_dp_with_strategy(10, RoundingStrategy::MidpointAwayFromZero)
}

async fn active_rule(pool: &PgPool) -> ApiResult<Uuid> {
    sqlx::query_scalar(
        "SELECT id FROM commission_rules
         WHERE is_active AND valid_from <= CURRENT_DATE
           AND (valid_until IS NULL OR valid_until >= CURRENT_DATE)
         ORDER BY valid_from DESC, created_at DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::conflict("No hay una regla de comisiones activa"))
}

struct RuleDetails {
    id: Uuid,
    company_percentage: Decimal,
    workers_percentage: Decimal,
}

async fn active_rule_details(tx: &mut Transaction<'_, Postgres>) -> ApiResult<RuleDetails> {
    let row: Option<(Uuid, Decimal, Decimal)> = sqlx::query_as(
        "SELECT id, company_percentage, workers_percentage FROM commission_rules
         WHERE is_active AND valid_from <= CURRENT_DATE
           AND (valid_until IS NULL OR valid_until >= CURRENT_DATE)
         ORDER BY valid_from DESC, created_at DESC LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    let (id, company_percentage, workers_percentage) =
        row.ok_or_else(|| ApiError::conflict("No hay una regla de comisiones activa"))?;
    Ok(RuleDetails {
        id,
        company_percentage,
        workers_percentage,
    })
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
