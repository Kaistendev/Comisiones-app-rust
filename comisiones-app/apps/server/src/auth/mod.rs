pub mod jwt;
pub mod password;

use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use chrono::{DateTime, Utc};
use servitec_contracts::{RefreshRequest, Role, TokenResponse, User};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    AppState,
    error::{ApiError, ApiResult},
};

pub use jwt::{decode_access_token, hash_token};
pub use password::{hash_password, verify_password, AuthUser};

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| ApiError::unauthorized("Falta el encabezado de autorización"))?;
        let token = header
            .strip_prefix("Bearer ")
            .or_else(|| header.strip_prefix("bearer "))
            .ok_or_else(|| ApiError::unauthorized("Formato de autorización inválido"))?;
        let claims = decode_access_token(&state.config, token)?;
        let user_id = Uuid::parse_str(&claims.sub)
            .map_err(|_| ApiError::unauthorized("Identificador de usuario inválido"))?;
        let role = Role::parse(&claims.role)
            .ok_or_else(|| ApiError::unauthorized("Rol inválido en la sesión"))?;
        Ok(AuthUser {
            id: user_id,
            username: claims.username,
            full_name: String::new(),
            role,
        })
    }
}

fn user_from_row(
    id: Uuid,
    username: String,
    full_name: String,
    role: String,
    is_active: bool,
    last_login_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
) -> ApiResult<User> {
    let role = Role::parse(&role)
        .ok_or_else(|| ApiError::internal("Rol desconocido almacenado en la base de datos"))?;
    Ok(User {
        id,
        username,
        full_name,
        role,
        is_active,
        last_login_at,
        created_at,
    })
}

pub async fn login(
    state: &AppState,
    username: &str,
    password: &str,
) -> ApiResult<TokenResponse> {
    let row: Option<(
        Uuid,
        String,
        String,
        String,
        String,
        bool,
        Option<DateTime<Utc>>,
        DateTime<Utc>,
    )> = sqlx::query_as(
        "SELECT id, username, password_hash, full_name, role, is_active, last_login_at, created_at
         FROM users WHERE lower(username) = lower($1)",
    )
    .bind(username)
    .fetch_optional(&state.pool)
    .await?;
    let (id, username, password_hash, full_name, role, is_active, last_login_at, created_at) =
        row.ok_or_else(|| ApiError::unauthorized("Usuario o contraseña incorrectos"))?;
    if !is_active {
        return Err(ApiError::forbidden("El usuario está desactivado"));
    }
    if !verify_password(password, &password_hash) {
        return Err(ApiError::unauthorized("Usuario o contraseña incorrectos"));
    }
    let user = user_from_row(
        id,
        username.clone(),
        full_name,
        role.clone(),
        is_active,
        last_login_at,
        created_at,
    )?;
    let (access_token, expires_in) =
        jwt::create_access_token(&state.config, id, &username, &role)?;
    let refresh_token = jwt::generate_refresh_token();
    sqlx::query(
        "INSERT INTO refresh_tokens (user_id, token_hash, expires_at) VALUES ($1, $2, $3)",
    )
    .bind(id)
    .bind(jwt::hash_token(&refresh_token))
    .bind(jwt::refresh_expiry(&state.config))
    .execute(&state.pool)
    .await?;
    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    crate::repositories::audit::log(
        &state.pool,
        Some(id),
        "user",
        Some(id),
        "login",
        None,
        None,
    )
    .await
    .ok();
    Ok(TokenResponse {
        access_token,
        refresh_token,
        expires_in,
        user,
    })
}

pub async fn refresh(state: &AppState, request: &RefreshRequest) -> ApiResult<TokenResponse> {
    let token_hash = jwt::hash_token(&request.refresh_token);
    let row: Option<(
        Uuid,
        Uuid,
        String,
        String,
        String,
        bool,
        Option<DateTime<Utc>>,
        DateTime<Utc>,
    )> = sqlx::query_as(
        "SELECT rt.id, u.id, u.username, u.full_name, u.role, u.is_active, u.last_login_at, u.created_at
         FROM refresh_tokens rt
         JOIN users u ON u.id = rt.user_id
         WHERE rt.token_hash = $1 AND rt.revoked_at IS NULL AND rt.expires_at > now()",
    )
    .bind(&token_hash)
    .fetch_optional(&state.pool)
    .await
    .map_err(|error| {
        tracing::error!(?error, "error consultando refresh token");
        ApiError::internal("No se pudo validar la sesión")
    })?;
    let (token_id, user_id, username, full_name, role, is_active, last_login_at, created_at) =
        row.ok_or_else(|| ApiError::unauthorized("Sesión expirada, inicie sesión nuevamente"))?;
    if !is_active {
        return Err(ApiError::forbidden("El usuario está desactivado"));
    }
    let user = user_from_row(
        user_id,
        username.clone(),
        full_name,
        role.clone(),
        is_active,
        last_login_at,
        created_at,
    )?;
    let new_refresh = jwt::generate_refresh_token();
    let new_hash = jwt::hash_token(&new_refresh);
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now(), replaced_by_hash = $1 WHERE id = $2")
        .bind(&new_hash)
        .bind(token_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO refresh_tokens (user_id, token_hash, expires_at) VALUES ($1, $2, $3)",
    )
    .bind(user_id)
    .bind(&new_hash)
    .bind(jwt::refresh_expiry(&state.config))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let (access_token, expires_in) =
        jwt::create_access_token(&state.config, user_id, &username, &role)?;
    Ok(TokenResponse {
        access_token,
        refresh_token: new_refresh,
        expires_in,
        user,
    })
}

pub async fn logout(pool: &PgPool, request: &RefreshRequest) -> ApiResult<()> {
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL")
        .bind(jwt::hash_token(&request.refresh_token))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn me(pool: &PgPool, auth: &AuthUser) -> ApiResult<User> {
    let row: Option<(Uuid, String, String, String, bool, Option<DateTime<Utc>>, DateTime<Utc>)> =
        sqlx::query_as(
            "SELECT id, username, full_name, role, is_active, last_login_at, created_at
             FROM users WHERE id = $1",
        )
        .bind(auth.id)
        .fetch_optional(pool)
        .await?;
    let (id, username, full_name, role, is_active, last_login_at, created_at) =
        row.ok_or_else(|| ApiError::unauthorized("El usuario no existe"))?;
    user_from_row(
        id,
        username,
        full_name,
        role,
        is_active,
        last_login_at,
        created_at,
    )
}
