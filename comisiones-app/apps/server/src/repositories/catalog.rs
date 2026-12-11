use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use servitec_contracts::{
    CreateExchangeRateRequest, CreatePaymentMethodRequest, CreateServiceTypeRequest, Currency,
    ExchangeRate, ListServiceTypesQuery, PaymentMethod, ServiceType,
    UpdateServiceTypeRequest,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

#[derive(sqlx::FromRow)]
struct ServiceTypeRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    is_active: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<ServiceTypeRow> for ServiceType {
    fn from(row: ServiceTypeRow) -> Self {
        ServiceType {
            id: row.id,
            name: row.name,
            description: row.description,
            is_active: row.is_active,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

pub async fn list_service_types(
    pool: &PgPool,
    query: &ListServiceTypesQuery,
) -> ApiResult<Vec<ServiceType>> {
    let rows = sqlx::query_as::<_, ServiceTypeRow>(
        "SELECT id, name, description, is_active, created_at, updated_at FROM service_types
         WHERE ($1::text IS NULL OR name ILIKE '%' || $1 || '%')
           AND ($2::bool IS NULL OR is_active = $2)
         ORDER BY name",
    )
    .bind(&query.q)
    .bind(query.is_active)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(ServiceType::from).collect())
}

pub async fn get_service_type(pool: &PgPool, id: Uuid) -> ApiResult<ServiceType> {
    let row = sqlx::query_as::<_, ServiceTypeRow>(
        "SELECT id, name, description, is_active, created_at, updated_at FROM service_types WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Tipo de servicio no encontrado"))?;
    Ok(row.into())
}

pub async fn create_service_type(
    pool: &PgPool,
    request: &CreateServiceTypeRequest,
) -> ApiResult<ServiceType> {
    let name = request.name.trim();
    if name.is_empty() {
        return Err(ApiError::validation("El nombre del tipo de servicio es obligatorio"));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO service_types (name, description) VALUES ($1, $2) RETURNING id",
    )
    .bind(name)
    .bind(clean(&request.description))
    .fetch_one(pool)
    .await?;
    get_service_type(pool, id).await
}

pub async fn update_service_type(
    pool: &PgPool,
    id: Uuid,
    request: &UpdateServiceTypeRequest,
) -> ApiResult<ServiceType> {
    let result = sqlx::query(
        "UPDATE service_types SET
            name = COALESCE($2, name),
            description = CASE WHEN $3 THEN $4 ELSE description END,
            is_active = COALESCE($5, is_active)
         WHERE id = $1",
    )
    .bind(id)
    .bind(request.name.as_deref().map(str::trim))
    .bind(request.description.is_some())
    .bind(clean(&request.description))
    .bind(request.is_active)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("Tipo de servicio no encontrado"));
    }
    get_service_type(pool, id).await
}

pub async fn list_currencies(pool: &PgPool) -> ApiResult<Vec<Currency>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        code: String,
        name: String,
        symbol: String,
        minor_unit_digits: i32,
        is_active: bool,
    }
    let rows = sqlx::query_as::<_, Row>(
        "SELECT id, code, name, symbol, minor_unit_digits, is_active FROM currencies ORDER BY code",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Currency {
            id: row.id,
            code: row.code,
            name: row.name,
            symbol: row.symbol,
            minor_unit_digits: row.minor_unit_digits,
            is_active: row.is_active,
        })
        .collect())
}

pub async fn currency_code(pool: &PgPool, id: Uuid) -> ApiResult<String> {
    sqlx::query_scalar("SELECT code FROM currencies WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::validation("La moneda indicada no existe"))
}

#[derive(sqlx::FromRow)]
struct ExchangeRateRow {
    id: Uuid,
    source_currency_id: Uuid,
    source_currency_code: String,
    target_currency_id: Uuid,
    target_currency_code: String,
    rate: Decimal,
    effective_at: DateTime<Utc>,
    source: Option<String>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl From<ExchangeRateRow> for ExchangeRate {
    fn from(row: ExchangeRateRow) -> Self {
        ExchangeRate {
            id: row.id,
            source_currency_id: row.source_currency_id,
            source_currency_code: row.source_currency_code,
            target_currency_id: row.target_currency_id,
            target_currency_code: row.target_currency_code,
            rate: row.rate,
            effective_at: row.effective_at,
            source: row.source,
            created_by: row.created_by,
            created_at: row.created_at,
        }
    }
}

const EXCHANGE_SELECT: &str =
    "SELECT er.id, er.source_currency_id, sc.code AS source_currency_code,
            er.target_currency_id, tc.code AS target_currency_code, er.rate,
            er.effective_at, er.source, er.created_by, er.created_at
     FROM exchange_rates er
     JOIN currencies sc ON sc.id = er.source_currency_id
     JOIN currencies tc ON tc.id = er.target_currency_id";

pub async fn list_exchange_rates(pool: &PgPool, limit: i64) -> ApiResult<Vec<ExchangeRate>> {
    let rows = sqlx::query_as::<_, ExchangeRateRow>(&format!(
        "{EXCHANGE_SELECT} ORDER BY er.effective_at DESC LIMIT $1"
    ))
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(ExchangeRate::from).collect())
}

pub async fn create_exchange_rate(
    pool: &PgPool,
    request: &CreateExchangeRateRequest,
    user_id: Uuid,
) -> ApiResult<ExchangeRate> {
    if request.rate <= Decimal::ZERO {
        return Err(ApiError::validation("La tasa debe ser mayor que cero"));
    }
    if request.source_currency_id == request.target_currency_id {
        return Err(ApiError::validation(
            "La moneda origen y destino deben ser distintas",
        ));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO exchange_rates (source_currency_id, target_currency_id, rate, effective_at, source, created_by)
         VALUES ($1, $2, $3, COALESCE($4, now()), $5, $6) RETURNING id",
    )
    .bind(request.source_currency_id)
    .bind(request.target_currency_id)
    .bind(request.rate)
    .bind(request.effective_at)
    .bind(clean(&request.source))
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    let row = sqlx::query_as::<_, ExchangeRateRow>(&format!("{EXCHANGE_SELECT} WHERE er.id = $1"))
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(row.into())
}

pub async fn list_payment_methods(pool: &PgPool) -> ApiResult<Vec<PaymentMethod>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        is_active: bool,
    }
    let rows = sqlx::query_as::<_, Row>(
        "SELECT id, name, is_active FROM payment_methods ORDER BY name",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| PaymentMethod {
            id: row.id,
            name: row.name,
            is_active: row.is_active,
        })
        .collect())
}

pub async fn create_payment_method(
    pool: &PgPool,
    request: &CreatePaymentMethodRequest,
) -> ApiResult<PaymentMethod> {
    let name = request.name.trim();
    if name.is_empty() {
        return Err(ApiError::validation("El nombre del método de pago es obligatorio"));
    }
    let id: Uuid =
        sqlx::query_scalar("INSERT INTO payment_methods (name) VALUES ($1) RETURNING id")
            .bind(name)
            .fetch_one(pool)
            .await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        is_active: bool,
    }
    let row = sqlx::query_as::<_, Row>(
        "SELECT id, name, is_active FROM payment_methods WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(PaymentMethod {
        id: row.id,
        name: row.name,
        is_active: row.is_active,
    })
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
