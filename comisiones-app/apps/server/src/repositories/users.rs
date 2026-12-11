use chrono::{DateTime, Utc};
use servitec_contracts::{
    CreateUserRequest, ListUsersQuery, Page, Role, UpdateUserRequest, User,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{hash_password, AuthUser},
    error::{ApiError, ApiResult},
};

use super::pagination;

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    username: String,
    full_name: String,
    role: String,
    is_active: bool,
    last_login_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl UserRow {
    fn into_contract(self) -> ApiResult<User> {
        let role = Role::parse(&self.role)
            .ok_or_else(|| ApiError::internal("Rol desconocido en la base de datos"))?;
        Ok(User {
            id: self.id,
            username: self.username,
            full_name: self.full_name,
            role,
            is_active: self.is_active,
            last_login_at: self.last_login_at,
            created_at: self.created_at,
        })
    }
}

const SELECT: &str = "SELECT id, username, full_name, role, is_active, last_login_at, created_at FROM users";

pub async fn list(pool: &PgPool, query: &ListUsersQuery) -> ApiResult<Page<User>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM users
         WHERE ($1::text IS NULL OR username ILIKE '%' || $1 || '%' OR full_name ILIKE '%' || $1 || '%')",
    )
    .bind(&query.q)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, UserRow>(&format!(
        "{SELECT}
         WHERE ($1::text IS NULL OR username ILIKE '%' || $1 || '%' OR full_name ILIKE '%' || $1 || '%')
         ORDER BY username LIMIT $2 OFFSET $3"
    ))
    .bind(&query.q)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(UserRow::into_contract)
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(Page::new(items, page, page_size, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<User> {
    let row = sqlx::query_as::<_, UserRow>(&format!("{SELECT} WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Usuario no encontrado"))?;
    row.into_contract()
}

pub async fn create(pool: &PgPool, request: &CreateUserRequest) -> ApiResult<User> {
    validate_username(&request.username)?;
    validate_password(&request.password)?;
    let password_hash = hash_password(&request.password)?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, full_name, role)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(request.username.trim())
    .bind(password_hash)
    .bind(request.full_name.trim())
    .bind(request.role.as_str())
    .fetch_one(pool)
    .await?;
    get(pool, id).await
}

pub async fn update(pool: &PgPool, id: Uuid, request: &UpdateUserRequest) -> ApiResult<User> {
    let password_hash = match request.password.as_deref() {
        Some(password) => {
            validate_password(password)?;
            Some(hash_password(password)?)
        }
        None => None,
    };
    let result = sqlx::query(
        "UPDATE users SET
            full_name = COALESCE($2, full_name),
            role = COALESCE($3, role),
            is_active = COALESCE($4, is_active),
            password_hash = COALESCE($5, password_hash)
         WHERE id = $1",
    )
    .bind(id)
    .bind(request.full_name.as_deref().map(str::trim))
    .bind(request.role.map(|role| role.as_str()))
    .bind(request.is_active)
    .bind(password_hash)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("Usuario no encontrado"));
    }
    get(pool, id).await
}

pub async fn ensure_admin(pool: &PgPool, config: &crate::config::Config) -> anyhow::Result<()> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await?;
    if count == 0 {
        validate_password(&config.seed_admin_password)
            .map_err(|error| anyhow::anyhow!(error.message))?;
        let hash = hash_password(&config.seed_admin_password)
            .map_err(|error| anyhow::anyhow!(error.message))?;
        sqlx::query(
            "INSERT INTO users (username, password_hash, full_name, role)
             VALUES ($1, $2, $3, 'admin')",
        )
        .bind(&config.seed_admin_username)
        .bind(hash)
        .bind(&config.seed_admin_name)
        .execute(pool)
        .await?;
        tracing::warn!(
            username = %config.seed_admin_username,
            "No existían usuarios; se creó el administrador inicial. Cambie la contraseña."
        );
    }
    Ok(())
}

fn validate_username(username: &str) -> ApiResult<()> {
    let username = username.trim();
    if username.len() < 3 {
        return Err(ApiError::validation(
            "El nombre de usuario debe tener al menos 3 caracteres",
        ));
    }
    if username.contains(char::is_whitespace) {
        return Err(ApiError::validation(
            "El nombre de usuario no debe contener espacios",
        ));
    }
    Ok(())
}

fn validate_password(password: &str) -> ApiResult<()> {
    if password.chars().count() < 6 {
        return Err(ApiError::validation(
            "La contraseña debe tener al menos 6 caracteres",
        ));
    }
    Ok(())
}

pub async fn load_role(pool: &PgPool, id: Uuid) -> ApiResult<Role> {
    let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    role.and_then(|value| Role::parse(&value))
        .ok_or_else(|| ApiError::not_found("Usuario no encontrado"))
}

pub async fn log_user_update(
    pool: &PgPool,
    auth: &AuthUser,
    before: &User,
    after: &User,
) -> ApiResult<()> {
    crate::repositories::audit::log(
        pool,
        Some(auth.id),
        "user",
        Some(after.id),
        "update",
        Some(serde_json::to_value(before).unwrap_or_default()),
        Some(serde_json::to_value(after).unwrap_or_default()),
    )
    .await?;
    Ok(())
}
