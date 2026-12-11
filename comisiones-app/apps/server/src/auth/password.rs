use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use servitec_contracts::Role;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

pub fn hash_password(password: &str) -> ApiResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| ApiError::internal(format!("No se pudo proteger la contraseña: {error}")))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub username: String,
    pub full_name: String,
    pub role: Role,
}

impl AuthUser {
    pub fn require_write(&self) -> ApiResult<()> {
        if self.role.can_write() {
            Ok(())
        } else {
            Err(ApiError::forbidden(
                "Su rol es de solo lectura y no permite esta operación",
            ))
        }
    }

    pub fn require_finance(&self) -> ApiResult<()> {
        if self.role.can_finance() {
            Ok(())
        } else {
            Err(ApiError::forbidden(
                "Esta operación financiera requiere rol de finanzas o administrador",
            ))
        }
    }

    pub fn require_admin(&self) -> ApiResult<()> {
        if self.role == Role::Admin {
            Ok(())
        } else {
            Err(ApiError::forbidden(
                "Esta operación requiere rol de administrador",
            ))
        }
    }
}

pub async fn load_auth_user(pool: &PgPool, id: Uuid) -> ApiResult<AuthUser> {
    let row: Option<(String, String, String, bool)> = sqlx::query_as(
        "SELECT username, full_name, role, is_active FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let (username, full_name, role, is_active) =
        row.ok_or_else(|| ApiError::unauthorized("El usuario de la sesión no existe"))?;
    if !is_active {
        return Err(ApiError::forbidden("El usuario está desactivado"));
    }
    let role = Role::parse(&role)
        .ok_or_else(|| ApiError::internal("Rol de usuario desconocido en la base de datos"))?;
    Ok(AuthUser {
        id,
        username,
        full_name,
        role,
    })
}
