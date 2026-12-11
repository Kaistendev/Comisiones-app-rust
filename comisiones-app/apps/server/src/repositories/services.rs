use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    CreateServiceRequest, ListServicesQuery, Page, Service, ServiceStatus, ServiceWorker,
    UpdateServiceRequest,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct ServiceRow {
    id: Uuid,
    code: String,
    customer_id: Uuid,
    customer_name: String,
    service_type_id: Uuid,
    service_type_name: String,
    service_date: NaiveDate,
    note_number: Option<String>,
    order_number: Option<String>,
    description: String,
    agreed_amount: Option<Decimal>,
    agreed_currency_id: Option<Uuid>,
    agreed_currency_code: Option<String>,
    agreed_exchange_rate: Option<Decimal>,
    agreed_usd: Option<Decimal>,
    status: String,
    notes: Option<String>,
    paid_usd: Decimal,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const SELECT: &str = "SELECT s.id, s.code, s.customer_id, c.name AS customer_name,
        s.service_type_id, st.name AS service_type_name, s.service_date,
        s.note_number, s.order_number, s.description, s.agreed_amount,
        s.agreed_currency_id, cur.code AS agreed_currency_code,
        s.agreed_exchange_rate, s.agreed_usd, s.status, s.notes,
        COALESCE((SELECT sum(pa.applied_usd_amount)
                  FROM payment_applications pa
                  JOIN payments p ON p.id = pa.payment_id
                  WHERE pa.service_id = s.id AND p.status = 'confirmed'), 0) AS paid_usd,
        s.created_at, s.updated_at
 FROM services s
 JOIN customers c ON c.id = s.customer_id
 JOIN service_types st ON st.id = s.service_type_id
 LEFT JOIN currencies cur ON cur.id = s.agreed_currency_id";

#[derive(sqlx::FromRow)]
struct ServiceWorkerRow {
    worker_id: Uuid,
    worker_name: String,
    assigned_at: DateTime<Utc>,
    is_active: bool,
}

async fn load_workers(pool: &PgPool, service_id: Uuid) -> Result<Vec<ServiceWorker>, sqlx::Error> {
    let rows = sqlx::query_as::<_, ServiceWorkerRow>(
        "SELECT sw.worker_id, w.name AS worker_name, sw.assigned_at, sw.is_active
         FROM service_workers sw JOIN workers w ON w.id = sw.worker_id
         WHERE sw.service_id = $1 ORDER BY w.name",
    )
    .bind(service_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ServiceWorker {
            worker_id: row.worker_id,
            worker_name: row.worker_name,
            assigned_at: row.assigned_at,
            is_active: row.is_active,
        })
        .collect())
}

async fn row_to_contract(pool: &PgPool, row: ServiceRow) -> ApiResult<Service> {
    let status = ServiceStatus::parse(&row.status)
        .ok_or_else(|| ApiError::internal("Estado de servicio inválido en base de datos"))?;
    let workers = load_workers(pool, row.id).await?;
    Ok(Service {
        id: row.id,
        code: row.code,
        customer_id: row.customer_id,
        customer_name: row.customer_name,
        service_type_id: row.service_type_id,
        service_type_name: row.service_type_name,
        service_date: row.service_date,
        note_number: row.note_number,
        order_number: row.order_number,
        description: row.description,
        agreed_amount: row.agreed_amount,
        agreed_currency_id: row.agreed_currency_id,
        agreed_currency_code: row.agreed_currency_code,
        agreed_exchange_rate: row.agreed_exchange_rate,
        agreed_usd: row.agreed_usd,
        status,
        notes: row.notes,
        workers,
        paid_usd: row.paid_usd,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

pub async fn list(pool: &PgPool, query: &ListServicesQuery) -> ApiResult<Page<Service>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let status = query.status.map(|value| value.as_str());
    let total: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT s.id) FROM services s
         LEFT JOIN service_workers sw ON sw.service_id = s.id AND sw.is_active = TRUE
         WHERE ($1::text IS NULL OR s.code ILIKE '%' || $1 || '%' OR s.description ILIKE '%' || $1 || '%'
                OR s.note_number ILIKE '%' || $1 || '%' OR s.order_number ILIKE '%' || $1 || '%')
           AND ($2::uuid IS NULL OR s.customer_id = $2)
           AND ($3::uuid IS NULL OR sw.worker_id = $3)
           AND ($4::text IS NULL OR s.status = $4)
           AND ($5::date IS NULL OR s.service_date >= $5)
           AND ($6::date IS NULL OR s.service_date <= $6)",
    )
    .bind(&query.q)
    .bind(query.customer_id)
    .bind(query.worker_id)
    .bind(status)
    .bind(query.from)
    .bind(query.to)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, ServiceRow>(&format!(
        "{SELECT}
         WHERE ($1::text IS NULL OR s.code ILIKE '%' || $1 || '%' OR s.description ILIKE '%' || $1 || '%'
                OR s.note_number ILIKE '%' || $1 || '%' OR s.order_number ILIKE '%' || $1 || '%')
           AND ($2::uuid IS NULL OR s.customer_id = $2)
           AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM service_workers sw WHERE sw.service_id = s.id AND sw.worker_id = $3 AND sw.is_active))
           AND ($4::text IS NULL OR s.status = $4)
           AND ($5::date IS NULL OR s.service_date >= $5)
           AND ($6::date IS NULL OR s.service_date <= $6)
         ORDER BY s.service_date DESC, s.created_at DESC LIMIT $7 OFFSET $8"
    ))
    .bind(&query.q)
    .bind(query.customer_id)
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

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Service> {
    let row = sqlx::query_as::<_, ServiceRow>(&format!("{SELECT} WHERE s.id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Servicio no encontrado"))?;
    row_to_contract(pool, row).await
}

pub async fn create(
    pool: &PgPool,
    request: &CreateServiceRequest,
    user_id: Uuid,
) -> ApiResult<Service> {
    validate_create(request)?;
    let (agreed_rate, agreed_usd) = match request.agreed_amount {
        Some(amount) => {
            let currency_id = request.agreed_currency_id.expect("validado arriba");
            let rate = resolve_usd_rate(
                pool,
                currency_id,
                request.service_date,
                request.agreed_exchange_rate,
            )
            .await?;
            let usd = servitec_money::to_usd(amount, rate)
                .map_err(|error| ApiError::validation(error.to_string()))?;
            (Some(rate), Some(usd))
        }
        None => (None, None),
    };
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO services (customer_id, service_type_id, service_date, note_number, order_number,
                               description, agreed_amount, agreed_currency_id, agreed_exchange_rate,
                               agreed_usd, status, notes, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING id",
    )
    .bind(request.customer_id)
    .bind(request.service_type_id)
    .bind(request.service_date)
    .bind(clean(&request.note_number))
    .bind(clean(&request.order_number))
    .bind(request.description.trim())
    .bind(request.agreed_amount)
    .bind(request.agreed_currency_id)
    .bind(agreed_rate)
    .bind(agreed_usd)
    .bind(request.status.as_str())
    .bind(clean(&request.notes))
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    for worker_id in dedupe(request.worker_ids.clone()) {
        sqlx::query(
            "INSERT INTO service_workers (service_id, worker_id) VALUES ($1, $2)
             ON CONFLICT (service_id, worker_id) DO UPDATE SET is_active = TRUE",
        )
        .bind(id)
        .bind(worker_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    get(pool, id).await
}

pub async fn update(
    pool: &PgPool,
    id: Uuid,
    request: &UpdateServiceRequest,
) -> ApiResult<Service> {
    let current = get(pool, id).await?;
    let customer_id = request.customer_id.unwrap_or(current.customer_id);
    let service_type_id = request.service_type_id.unwrap_or(current.service_type_id);
    let service_date = request.service_date.unwrap_or(current.service_date);
    let note_number = apply_optional_string(&request.note_number, &current.note_number);
    let order_number = apply_optional_string(&request.order_number, &current.order_number);
    let description = request
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or(current.description.clone());
    let agreed_amount = request.agreed_amount.or(current.agreed_amount);
    let agreed_currency = request
        .agreed_currency_id
        .or(current.agreed_currency_id);
    let status = request.status.unwrap_or(current.status);
    let notes = apply_optional_string(&request.notes, &current.notes);
    if agreed_amount.is_some() && agreed_currency.is_none() {
        return Err(ApiError::validation(
            "Debe indicar la moneda del importe acordado",
        ));
    }
    if let Some(amount) = agreed_amount {
        if amount < Decimal::ZERO {
            return Err(ApiError::validation("El importe acordado no puede ser negativo"));
        }
    }
    if description.is_empty() {
        return Err(ApiError::validation("La descripción es obligatoria"));
    }
    let (agreed_rate, agreed_usd) = match (agreed_amount, agreed_currency) {
        (Some(amount), Some(currency_id)) => {
            let unchanged = Some(amount) == current.agreed_amount
                && Some(currency_id) == current.agreed_currency_id
                && request.agreed_exchange_rate.is_none();
            if unchanged {
                (current.agreed_exchange_rate, current.agreed_usd)
            } else {
                let rate = resolve_usd_rate(
                    pool,
                    currency_id,
                    service_date,
                    request.agreed_exchange_rate,
                )
                .await?;
                let usd = servitec_money::to_usd(amount, rate)
                    .map_err(|error| ApiError::validation(error.to_string()))?;
                (Some(rate), Some(usd))
            }
        }
        _ => (None, None),
    };
    sqlx::query(
        "UPDATE services SET customer_id = $2, service_type_id = $3, service_date = $4,
            note_number = $5, order_number = $6, description = $7, agreed_amount = $8,
            agreed_currency_id = $9, agreed_exchange_rate = $10, agreed_usd = $11,
            status = $12, notes = $13
         WHERE id = $1",
    )
    .bind(id)
    .bind(customer_id)
    .bind(service_type_id)
    .bind(service_date)
    .bind(note_number)
    .bind(order_number)
    .bind(description)
    .bind(agreed_amount)
    .bind(agreed_currency)
    .bind(agreed_rate)
    .bind(agreed_usd)
    .bind(status.as_str())
    .bind(notes)
    .execute(pool)
    .await?;
    get(pool, id).await
}

pub async fn assign_worker(pool: &PgPool, service_id: Uuid, worker_id: Uuid) -> ApiResult<Service> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM services WHERE id = $1)")
        .bind(service_id)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(ApiError::not_found("Servicio no encontrado"));
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM workers WHERE id = $1)")
        .bind(worker_id)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(ApiError::validation("El trabajador indicado no existe"));
    }
    sqlx::query(
        "INSERT INTO service_workers (service_id, worker_id) VALUES ($1, $2)
         ON CONFLICT (service_id, worker_id) DO UPDATE SET is_active = TRUE",
    )
    .bind(service_id)
    .bind(worker_id)
    .execute(pool)
    .await?;
    get(pool, service_id).await
}

pub async fn unassign_worker(
    pool: &PgPool,
    service_id: Uuid,
    worker_id: Uuid,
) -> ApiResult<Service> {
    let commissions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM commissions WHERE service_id = $1 AND worker_id = $2",
    )
    .bind(service_id)
    .bind(worker_id)
    .fetch_one(pool)
    .await?;
    if commissions > 0 {
        return Err(ApiError::conflict(
            "El trabajador ya tiene comisiones generadas por este servicio; no se puede retirar",
        ));
    }
    let result = sqlx::query(
        "UPDATE service_workers SET is_active = FALSE WHERE service_id = $1 AND worker_id = $2 AND is_active",
    )
    .bind(service_id)
    .bind(worker_id)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("El trabajador no está asignado a este servicio"));
    }
    get(pool, service_id).await
}

fn validate_create(request: &CreateServiceRequest) -> ApiResult<()> {
    if request.description.trim().is_empty() {
        return Err(ApiError::validation("La descripción del servicio es obligatoria"));
    }
    if let Some(amount) = request.agreed_amount {
        if amount < Decimal::ZERO {
            return Err(ApiError::validation("El importe acordado no puede ser negativo"));
        }
        if request.agreed_currency_id.is_none() {
            return Err(ApiError::validation(
                "Debe indicar la moneda del importe acordado",
            ));
        }
    }
    Ok(())
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn apply_optional_string(incoming: &Option<String>, current: &Option<String>) -> Option<String> {
    match incoming {
        Some(value) => {
            let value = value.trim();
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        }
        None => current.clone(),
    }
}

fn dedupe(values: Vec<Uuid>) -> Vec<Uuid> {
    let mut seen = std::collections::HashSet::new();
    values
        .into_iter()
        .filter(|value| seen.insert(*value))
        .collect()
}

/// Obtiene la tasa "unidades de la moneda indicada por 1 USD" vigente en la
/// fecha del servicio. Si el usuario suministra una tasa, se usa esa.
async fn resolve_usd_rate(
    pool: &PgPool,
    currency_id: Uuid,
    date: NaiveDate,
    provided: Option<Decimal>,
) -> ApiResult<Decimal> {
    let code = super::catalog::currency_code(pool, currency_id).await?;
    if code == "USD" {
        return Ok(Decimal::ONE);
    }
    if let Some(rate) = provided {
        if rate <= Decimal::ZERO {
            return Err(ApiError::validation("La tasa debe ser mayor que cero"));
        }
        return Ok(rate);
    }
    let rate: Option<Decimal> = sqlx::query_scalar(
        "SELECT CASE WHEN er.source_currency_id = usd.id THEN er.rate ELSE 1 / er.rate END
         FROM exchange_rates er
         JOIN currencies usd ON usd.code = 'USD'
         WHERE ((er.source_currency_id = $1 AND er.target_currency_id = usd.id)
             OR (er.source_currency_id = usd.id AND er.target_currency_id = $1))
           AND er.effective_at < ($2::date + INTERVAL '1 day')
         ORDER BY er.effective_at DESC LIMIT 1",
    )
    .bind(currency_id)
    .bind(date)
    .fetch_optional(pool)
    .await?;
    rate.ok_or_else(|| {
        ApiError::validation(
            "No hay una tasa de cambio registrada para la moneda y fecha del servicio",
        )
    })
}
