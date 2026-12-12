use chrono::{DateTime, Utc};
use servitec_contracts::{
    CreateCustomerRequest, Customer, CustomerType, ListCustomersQuery, Page, UpdateCustomerRequest,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::pagination;

#[derive(sqlx::FromRow)]
struct CustomerRow {
    id: Uuid,
    name: String,
    customer_type: String,
    identification_number: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    notes: Option<String>,
    is_active: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl CustomerRow {
    fn into_contract(self) -> ApiResult<Customer> {
        let customer_type = CustomerType::parse(&self.customer_type)
            .ok_or_else(|| ApiError::internal("Tipo de cliente inválido en base de datos"))?;
        Ok(Customer {
            id: self.id,
            name: self.name,
            customer_type,
            identification_number: self.identification_number,
            phone: self.phone,
            email: self.email,
            address: self.address,
            notes: self.notes,
            is_active: self.is_active,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

const SELECT: &str = "SELECT id, name, customer_type, identification_number, phone, email, address, notes, is_active, created_at, updated_at FROM customers";

pub async fn list(pool: &PgPool, query: &ListCustomersQuery) -> ApiResult<Page<Customer>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers
         WHERE ($1::text IS NULL OR name ILIKE '%' || $1 || '%' OR coalesce(identification_number,'') ILIKE '%' || $1 || '%'
                OR coalesce(phone,'') ILIKE '%' || $1 || '%' OR coalesce(email,'') ILIKE '%' || $1 || '%')
           AND ($2::bool IS NULL OR is_active = $2)",
    )
    .bind(&query.q)
    .bind(query.is_active)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, CustomerRow>(&format!(
        "{SELECT}
         WHERE ($1::text IS NULL OR name ILIKE '%' || $1 || '%' OR coalesce(identification_number,'') ILIKE '%' || $1 || '%'
                OR coalesce(phone,'') ILIKE '%' || $1 || '%' OR coalesce(email,'') ILIKE '%' || $1 || '%')
           AND ($2::bool IS NULL OR is_active = $2)
         ORDER BY name LIMIT $3 OFFSET $4"
    ))
    .bind(&query.q)
    .bind(query.is_active)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(CustomerRow::into_contract)
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(Page::new(items, page, page_size, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Customer> {
    let row = sqlx::query_as::<_, CustomerRow>(&format!("{SELECT} WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Cliente no encontrado"))?;
    row.into_contract()
}

pub async fn create(
    pool: &PgPool,
    request: &CreateCustomerRequest,
) -> ApiResult<Customer> {
    let name = request.name.trim();
    if name.is_empty() {
        return Err(ApiError::validation("El nombre del cliente es obligatorio"));
    }
    let identification_number = clean(&request.identification_number)
        .ok_or_else(|| ApiError::validation("La cédula o RIF es obligatorio"))?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO customers (name, customer_type, identification_number, phone, email, address, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(name)
    .bind(request.customer_type.as_str())
    .bind(identification_number)
    .bind(clean(&request.phone))
    .bind(clean(&request.email))
    .bind(clean(&request.address))
    .bind(clean(&request.notes))
    .fetch_one(pool)
    .await?;
    get(pool, id).await
}

pub async fn update(
    pool: &PgPool,
    id: Uuid,
    request: &UpdateCustomerRequest,
) -> ApiResult<Customer> {
    if let Some(name) = &request.name {
        if name.trim().is_empty() {
            return Err(ApiError::validation("El nombre del cliente es obligatorio"));
        }
    }
    if request
        .identification_number
        .as_ref()
        .is_some_and(|value| value.trim().is_empty())
    {
        return Err(ApiError::validation("La cédula o RIF es obligatorio"));
    }
    let result = sqlx::query(
        "UPDATE customers SET
            name = COALESCE($2, name),
            customer_type = COALESCE($3, customer_type),
            identification_number = CASE WHEN $4 THEN $5 ELSE identification_number END,
            phone = CASE WHEN $6 THEN $7 ELSE phone END,
            email = CASE WHEN $6 THEN $8 ELSE email END,
            address = CASE WHEN $6 THEN $9 ELSE address END,
            notes = CASE WHEN $6 THEN $10 ELSE notes END,
            is_active = COALESCE($11, is_active)
         WHERE id = $1",
    )
    .bind(id)
    .bind(request.name.as_deref().map(str::trim))
    .bind(request.customer_type.map(|value| value.as_str()))
    .bind(request.identification_number.is_some())
    .bind(clean(&request.identification_number))
    .bind(
        request.phone.is_some()
            || request.email.is_some()
            || request.address.is_some()
            || request.notes.is_some(),
    )
    .bind(clean(&request.phone))
    .bind(clean(&request.email))
    .bind(clean(&request.address))
    .bind(clean(&request.notes))
    .bind(request.is_active)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("Cliente no encontrado"));
    }
    get(pool, id).await
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
