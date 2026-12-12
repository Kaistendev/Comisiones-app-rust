use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    CreateServiceItemRequest, CreateServiceRequest, IssueInvoiceRequest, ListServicesQuery,
    MarkServicePaidRequest, Page, Service, ServiceItem, ServiceStatus, ServiceWorker,
    UpdateServiceRequest,
};
use servitec_money::{round_money, split_amount, to_usd};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::{pagination, settlements};

#[derive(sqlx::FromRow)]
struct ServiceRow {
    id: Uuid,
    code: String,
    invoice_number: Option<String>,
    invoice_date: Option<NaiveDate>,
    paid_date: Option<NaiveDate>,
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

const SELECT: &str = "SELECT s.id, s.code, s.invoice_number, s.invoice_date, s.paid_date,
        s.customer_id, c.name AS customer_name,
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

#[derive(sqlx::FromRow)]
struct ServiceItemRow {
    id: Uuid,
    service_type_id: Uuid,
    service_type_name: String,
    description: String,
    quantity: Decimal,
    unit_price: Decimal,
    amount: Decimal,
}

impl From<ServiceItemRow> for ServiceItem {
    fn from(row: ServiceItemRow) -> Self {
        ServiceItem {
            id: row.id,
            service_type_id: row.service_type_id,
            service_type_name: row.service_type_name,
            description: row.description,
            quantity: row.quantity,
            unit_price: row.unit_price,
            amount: row.amount,
        }
    }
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

async fn load_items(pool: &PgPool, service_id: Uuid) -> Result<Vec<ServiceItem>, sqlx::Error> {
    let rows = sqlx::query_as::<_, ServiceItemRow>(
        "SELECT i.id, i.service_type_id, st.name AS service_type_name, i.description,
                i.quantity, i.unit_price, i.amount
         FROM service_items i JOIN service_types st ON st.id = i.service_type_id
         WHERE i.service_id = $1 ORDER BY i.position, i.created_at, i.id",
    )
    .bind(service_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(ServiceItem::from).collect())
}

async fn row_to_contract(pool: &PgPool, row: ServiceRow) -> ApiResult<Service> {
    let status = ServiceStatus::parse(&row.status)
        .ok_or_else(|| ApiError::internal("Estado de documento inválido en base de datos"))?;
    let workers = load_workers(pool, row.id).await?;
    let items = load_items(pool, row.id).await?;
    Ok(Service {
        id: row.id,
        code: row.code,
        invoice_number: row.invoice_number,
        invoice_date: row.invoice_date,
        paid_date: row.paid_date,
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
        items,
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
         WHERE ($1::text IS NULL OR s.code ILIKE '%' || $1 || '%'
                OR coalesce(s.invoice_number,'') ILIKE '%' || $1 || '%'
                OR s.description ILIKE '%' || $1 || '%'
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
         WHERE ($1::text IS NULL OR s.code ILIKE '%' || $1 || '%'
                OR coalesce(s.invoice_number,'') ILIKE '%' || $1 || '%'
                OR s.description ILIKE '%' || $1 || '%'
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
        .ok_or_else(|| ApiError::not_found("Documento no encontrado"))?;
    row_to_contract(pool, row).await
}

pub async fn create(
    pool: &PgPool,
    request: &CreateServiceRequest,
    user_id: Uuid,
) -> ApiResult<Service> {
    let document_description = request.description.as_deref().unwrap_or_default();
    if document_description.trim().is_empty()
        && request
            .items
            .iter()
            .all(|item| item.description.trim().is_empty())
    {
        return Err(ApiError::validation(
            "La descripción del documento es obligatoria",
        ));
    }
    let raw_items = normalized_items(request);
    let (items, total) = resolve_items(&raw_items)?;
    let first = items
        .first()
        .ok_or_else(|| ApiError::validation("El documento debe tener al menos un concepto"))?;
    let description = if document_description.trim().is_empty() {
        first.description.clone()
    } else {
        document_description.trim().to_string()
    };
    let service_type_id = first.service_type_id;
    let currency_id = request.agreed_currency_id;
    let (rate, usd) = resolve_document_amount(
        pool,
        total,
        currency_id,
        request.service_date,
        request.agreed_exchange_rate,
    )
    .await?;
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO services (customer_id, service_type_id, service_date, note_number, order_number,
                               description, agreed_amount, agreed_currency_id, agreed_exchange_rate,
                               agreed_usd, status, notes, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'quote', $11, $12) RETURNING id",
    )
    .bind(request.customer_id)
    .bind(service_type_id)
    .bind(request.service_date)
    .bind(clean(&request.note_number))
    .bind(clean(&request.order_number))
    .bind(&description)
    .bind(total)
    .bind(currency_id)
    .bind(rate)
    .bind(usd)
    .bind(clean(&request.notes))
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    insert_items(&mut tx, id, &items).await?;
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

pub async fn update(pool: &PgPool, id: Uuid, request: &UpdateServiceRequest) -> ApiResult<Service> {
    let current = get(pool, id).await?;
    let changes_financial_data = request.customer_id.is_some()
        || request.service_type_id.is_some()
        || request.service_date.is_some()
        || request.description.is_some()
        || request.agreed_amount.is_some()
        || request.agreed_currency_id.is_some()
        || request.agreed_exchange_rate.is_some()
        || request.items.is_some();

    if current.status != ServiceStatus::Quote && changes_financial_data {
        return Err(ApiError::conflict(
            "Solo se puede editar el contenido de un presupuesto mientras está cotizado",
        ));
    }

    if let Some(requested_status) = request.status {
        match requested_status {
            ServiceStatus::Quote => {
                if current.status != ServiceStatus::Quote {
                    return Err(ApiError::conflict(
                        "Solo un presupuesto puede volver al estado cotizado",
                    ));
                }
            }
            ServiceStatus::Cancelled => {
                if !matches!(
                    current.status,
                    ServiceStatus::Quote | ServiceStatus::InProcess
                ) {
                    return Err(ApiError::conflict(
                        "Solo un presupuesto o una factura en proceso puede anularse",
                    ));
                }
                if current.paid_usd > Decimal::ZERO {
                    return Err(ApiError::conflict(
                        "No se puede anular un documento con cobros registrados",
                    ));
                }
            }
            ServiceStatus::InProcess | ServiceStatus::Paid => {
                return Err(ApiError::conflict(
                    "Use las acciones Emitir factura o Marcar pagada para cambiar el estado del documento",
                ));
            }
        }
    }

    let customer_id = request.customer_id.unwrap_or(current.customer_id);
    let service_date = request.service_date.unwrap_or(current.service_date);
    let note_number = apply_optional_string(&request.note_number, &current.note_number);
    let order_number = apply_optional_string(&request.order_number, &current.order_number);
    let notes = apply_optional_string(&request.notes, &current.notes);

    let mut service_type_id = request.service_type_id.unwrap_or(current.service_type_id);
    let mut description = request
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or(current.description.clone());
    let mut agreed_amount = current.agreed_amount;
    let agreed_currency = request.agreed_currency_id.or(current.agreed_currency_id);
    let mut agreed_rate = current.agreed_exchange_rate;
    let mut agreed_usd = current.agreed_usd;

    if let Some(new_items) = &request.items {
        let (items, total) = resolve_items(new_items)?;
        let first = items
            .first()
            .ok_or_else(|| ApiError::validation("El documento debe tener al menos un concepto"))?;
        if request
            .description
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            description = first.description.clone();
        }
        service_type_id = first.service_type_id;
        agreed_amount = Some(total);
        let (rate, usd) = resolve_document_amount(
            pool,
            total,
            agreed_currency,
            service_date,
            request.agreed_exchange_rate,
        )
        .await?;
        agreed_rate = rate;
        agreed_usd = usd;
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM service_items WHERE service_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        insert_items(&mut tx, id, &items).await?;
        tx.commit().await?;
    } else if let Some(amount) = request.agreed_amount {
        if Some(amount) != agreed_amount {
            return Err(ApiError::validation(
                "Para modificar el importe envíe nuevamente los conceptos del presupuesto",
            ));
        }
    }

    if let Some(amount) = agreed_amount {
        if amount < Decimal::ZERO {
            return Err(ApiError::validation(
                "El importe acordado no puede ser negativo",
            ));
        }
        if agreed_currency.is_none() {
            return Err(ApiError::validation(
                "Debe indicar la moneda del importe acordado",
            ));
        }
    }
    if description.is_empty() {
        return Err(ApiError::validation("La descripción es obligatoria"));
    }

    let status = if request.status == Some(ServiceStatus::Cancelled) {
        ServiceStatus::Cancelled
    } else {
        current.status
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

pub async fn issue_invoice(
    pool: &PgPool,
    id: Uuid,
    request: &IssueInvoiceRequest,
) -> ApiResult<Service> {
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        status: String,
        invoice_number: Option<String>,
        agreed_amount: Option<Decimal>,
        agreed_usd: Option<Decimal>,
    }
    let document = sqlx::query_as::<_, Locked>(
        "SELECT status, invoice_number, agreed_amount, agreed_usd
         FROM services WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Documento no encontrado"))?;

    if document.status == "in_process" || document.status == "paid" {
        tx.commit().await?;
        return get(pool, id).await;
    }
    if document.status == "cancelled" {
        return Err(ApiError::conflict("El documento está anulado"));
    }
    if document.invoice_number.is_some() {
        tx.commit().await?;
        return get(pool, id).await;
    }
    if document.agreed_amount.unwrap_or_default() <= Decimal::ZERO
        || document.agreed_usd.unwrap_or_default() <= Decimal::ZERO
    {
        return Err(ApiError::validation(
            "El presupuesto debe tener un importe mayor que cero antes de emitir la factura",
        ));
    }
    let invoice_date = request
        .invoice_date
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    sqlx::query(
        "UPDATE services
         SET invoice_number = 'FAC-' || lpad(nextval('invoice_number_seq')::text, 6, '0'),
             invoice_date = $2,
             status = 'in_process'
         WHERE id = $1",
    )
    .bind(id)
    .bind(invoice_date)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, id).await
}

pub async fn mark_paid(
    pool: &PgPool,
    id: Uuid,
    request: &MarkServicePaidRequest,
    user_id: Uuid,
) -> ApiResult<Service> {
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        code: String,
        invoice_number: Option<String>,
        invoice_date: Option<NaiveDate>,
        status: String,
        agreed_amount: Option<Decimal>,
        agreed_currency_id: Option<Uuid>,
        agreed_exchange_rate: Option<Decimal>,
        agreed_usd: Option<Decimal>,
    }
    let document = sqlx::query_as::<_, Locked>(
        "SELECT code, invoice_number, invoice_date, status, agreed_amount,
                agreed_currency_id, agreed_exchange_rate, agreed_usd
         FROM services WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Documento no encontrado"))?;

    if document.status == "paid" {
        tx.commit().await?;
        return get(pool, id).await;
    }
    if document.status != "in_process" {
        return Err(ApiError::conflict(
            "Debe emitir la factura antes de marcarla como pagada",
        ));
    }
    let amount = document
        .agreed_amount
        .filter(|value| *value > Decimal::ZERO)
        .ok_or_else(|| ApiError::validation("La factura no tiene un importe válido"))?;
    let amount_usd = document
        .agreed_usd
        .filter(|value| *value > Decimal::ZERO)
        .ok_or_else(|| ApiError::validation("La factura no tiene un equivalente en USD válido"))?;
    let currency_id = document
        .agreed_currency_id
        .ok_or_else(|| ApiError::validation("La factura no tiene una moneda definida"))?;

    let paid_date = request
        .paid_date
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    if let Some(invoice_date) = document.invoice_date {
        if paid_date < invoice_date {
            return Err(ApiError::validation(
                "La fecha de pago no puede ser anterior a la fecha de la factura",
            ));
        }
    }

    // Cobros ya confirmados (por ejemplo, pagos parciales o datos importados):
    // solo se genera el pago interno por lo que falte para completar la factura.
    let (paid_original, paid_usd): (Decimal, Decimal) = sqlx::query_as(
        "SELECT COALESCE(sum(pa.applied_original_amount), 0),
                COALESCE(sum(pa.applied_usd_amount), 0)
         FROM payment_applications pa
         JOIN payments p ON p.id = pa.payment_id
         WHERE pa.service_id = $1 AND p.status = 'confirmed'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if paid_usd >= amount_usd {
        sqlx::query("UPDATE services SET status = 'paid', paid_date = $2 WHERE id = $1")
            .bind(id)
            .bind(paid_date)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return get(pool, id).await;
    }
    let remaining_usd = amount_usd - paid_usd;
    let remaining_original = (amount - paid_original).max(Decimal::ZERO);

    let workers: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM workers WHERE is_active ORDER BY id")
            .fetch_all(&mut *tx)
            .await?;
    if workers.is_empty() {
        return Err(ApiError::conflict(
            "Debe haber al menos un técnico activo para repartir las comisiones",
        ));
    }
    let rule = active_rule_details(&mut tx).await?;
    let split = split_amount(remaining_usd, rule.workers_percentage, workers.len())
        .map_err(|error| ApiError::validation(error.to_string()))?;

    let payment_method_id = resolve_payment_method(&mut tx, request.payment_method_id).await?;
    let reference = clean(&request.reference)
        .or_else(|| document.invoice_number.clone())
        .unwrap_or_else(|| document.code.clone());
    let payment_id: Uuid = sqlx::query_scalar(
        "INSERT INTO payments (payment_date, payment_method_id, currency_id, original_amount,
                               applied_exchange_rate, usd_equivalent, reference, status, notes,
                               service_id, created_by, confirmed_by, confirmed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'confirmed', $8, $9, $10, $10, now())
         RETURNING id",
    )
    .bind(paid_date)
    .bind(payment_method_id)
    .bind(currency_id)
    .bind(remaining_original)
    .bind(document.agreed_exchange_rate.unwrap_or(Decimal::ONE))
    .bind(remaining_usd)
    .bind(reference)
    .bind(format!(
        "Cobro automático de la factura {}",
        document
            .invoice_number
            .as_deref()
            .unwrap_or(document.code.as_str())
    ))
    .bind(id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    let application_id: Uuid = sqlx::query_scalar(
        "INSERT INTO payment_applications
            (payment_id, service_id, applied_original_amount, applied_usd_amount,
             company_share_usd, workers_pool_usd, company_percentage, workers_percentage,
             participant_count, commission_rule_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
    )
    .bind(payment_id)
    .bind(id)
    .bind(remaining_original)
    .bind(remaining_usd)
    .bind(split.company_share)
    .bind(split.workers_pool)
    .bind(rule.company_percentage)
    .bind(rule.workers_percentage)
    .bind(workers.len() as i32)
    .bind(rule.id)
    .fetch_one(&mut *tx)
    .await?;
    for (worker_id, worker_amount) in workers.iter().zip(split.worker_shares.iter()) {
        sqlx::query(
            "INSERT INTO commissions
                (payment_application_id, service_id, worker_id, commission_rule_id,
                 calculation_base_usd, workers_percentage_snapshot, participant_count_snapshot,
                 amount_usd, status)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'generated')
             ON CONFLICT (payment_application_id, worker_id) DO NOTHING",
        )
        .bind(application_id)
        .bind(id)
        .bind(worker_id)
        .bind(rule.id)
        .bind(remaining_usd)
        .bind(rule.workers_percentage)
        .bind(workers.len() as i32)
        .bind(worker_amount)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE services SET status = 'paid', paid_date = $2 WHERE id = $1")
        .bind(id)
        .bind(paid_date)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(pool, id).await
}

pub async fn reopen(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<Service> {
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Locked {
        code: String,
        status: String,
    }
    let document =
        sqlx::query_as::<_, Locked>("SELECT code, status FROM services WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| ApiError::not_found("Documento no encontrado"))?;

    if document.status == "in_process" {
        tx.commit().await?;
        return get(pool, id).await;
    }
    if document.status != "paid" {
        return Err(ApiError::conflict(
            "Solo una factura pagada puede revertirse",
        ));
    }

    settlements::release_for_service(&mut tx, id).await?;

    let payments: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM payments WHERE service_id = $1 AND status = 'confirmed'",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let reason = format!("Reversión de la factura {}", document.code);
    for payment_id in payments {
        let commissions = sqlx::query_as::<_, (Uuid, Decimal)>(
            "SELECT c.id, c.amount_usd
             FROM commissions c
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
            .bind(&reason)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE commissions SET status = 'reversed' WHERE id = $1")
                .bind(commission_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE payments
             SET status = 'voided', void_reason = $2, voided_by = $3, voided_at = now()
             WHERE id = $1",
        )
        .bind(payment_id)
        .bind(&reason)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE services SET status = 'in_process', paid_date = NULL WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(pool, id).await
}

pub async fn assign_worker(pool: &PgPool, service_id: Uuid, worker_id: Uuid) -> ApiResult<Service> {
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM services WHERE id = $1")
        .bind(service_id)
        .fetch_optional(pool)
        .await?;
    let status = status.ok_or_else(|| ApiError::not_found("Documento no encontrado"))?;
    if status == "paid" || status == "cancelled" {
        return Err(ApiError::conflict(
            "No se pueden cambiar los técnicos de un documento pagado o anulado",
        ));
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
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM services WHERE id = $1")
        .bind(service_id)
        .fetch_optional(pool)
        .await?;
    let status = status.ok_or_else(|| ApiError::not_found("Documento no encontrado"))?;
    if status == "paid" || status == "cancelled" {
        return Err(ApiError::conflict(
            "No se pueden cambiar los técnicos de un documento pagado o anulado",
        ));
    }
    let result = sqlx::query(
        "UPDATE service_workers SET is_active = FALSE
         WHERE service_id = $1 AND worker_id = $2 AND is_active",
    )
    .bind(service_id)
    .bind(worker_id)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found(
            "El trabajador no está asignado a este documento",
        ));
    }
    get(pool, service_id).await
}

struct ResolvedItem {
    service_type_id: Uuid,
    description: String,
    quantity: Decimal,
    unit_price: Decimal,
    amount: Decimal,
}

fn normalized_items(request: &CreateServiceRequest) -> Vec<CreateServiceItemRequest> {
    if request.items.is_empty() {
        vec![CreateServiceItemRequest {
            service_type_id: request.service_type_id,
            description: request.description.clone().unwrap_or_default(),
            quantity: Decimal::ONE,
            unit_price: request.agreed_amount.unwrap_or(Decimal::ZERO),
        }]
    } else {
        request.items.clone()
    }
}

fn resolve_items(items: &[CreateServiceItemRequest]) -> ApiResult<(Vec<ResolvedItem>, Decimal)> {
    let mut resolved = Vec::with_capacity(items.len());
    let mut total = Decimal::ZERO;
    for item in items {
        let description = item.description.trim();
        if description.is_empty() {
            return Err(ApiError::validation(
                "Cada concepto del presupuesto debe tener una descripción",
            ));
        }
        if item.quantity <= Decimal::ZERO {
            return Err(ApiError::validation(
                "La cantidad de cada concepto debe ser mayor que cero",
            ));
        }
        if item.unit_price < Decimal::ZERO {
            return Err(ApiError::validation(
                "El precio unitario no puede ser negativo",
            ));
        }
        let amount = round_money(item.quantity * item.unit_price);
        total += amount;
        resolved.push(ResolvedItem {
            service_type_id: item.service_type_id,
            description: description.to_string(),
            quantity: item.quantity,
            unit_price: item.unit_price,
            amount,
        });
    }
    Ok((resolved, round_money(total)))
}

async fn insert_items(
    tx: &mut Transaction<'_, Postgres>,
    service_id: Uuid,
    items: &[ResolvedItem],
) -> ApiResult<()> {
    for (position, item) in items.iter().enumerate() {
        sqlx::query(
            "INSERT INTO service_items
                (service_id, service_type_id, description, quantity, unit_price, amount, position)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(service_id)
        .bind(item.service_type_id)
        .bind(&item.description)
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(item.amount)
        .bind(position as i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn resolve_document_amount(
    pool: &PgPool,
    total: Decimal,
    currency_id: Option<Uuid>,
    date: NaiveDate,
    provided_rate: Option<Decimal>,
) -> ApiResult<(Option<Decimal>, Option<Decimal>)> {
    match currency_id {
        Some(currency_id) => {
            let rate = resolve_usd_rate(pool, currency_id, date, provided_rate).await?;
            let usd =
                to_usd(total, rate).map_err(|error| ApiError::validation(error.to_string()))?;
            Ok((Some(rate), Some(usd)))
        }
        None => {
            if total > Decimal::ZERO {
                return Err(ApiError::validation(
                    "Debe indicar la moneda del importe acordado",
                ));
            }
            Ok((None, None))
        }
    }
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

async fn resolve_payment_method(
    tx: &mut Transaction<'_, Postgres>,
    requested: Option<Uuid>,
) -> ApiResult<Uuid> {
    if let Some(id) = requested {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM payment_methods WHERE id = $1 AND is_active)",
        )
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;
        if !exists {
            return Err(ApiError::validation(
                "El método de pago indicado no existe o está inactivo",
            ));
        }
        return Ok(id);
    }
    sqlx::query_scalar("SELECT id FROM payment_methods WHERE is_active ORDER BY name LIMIT 1")
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| ApiError::conflict("No hay métodos de pago activos configurados"))
}

/// Obtiene la tasa "unidades de la moneda indicada por 1 USD" vigente en la
/// fecha del documento. Si el usuario suministra una tasa, se usa esa.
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
            "No hay una tasa de cambio registrada para la moneda y fecha del documento",
        )
    })
}
