use std::time::Duration;

use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use sqlx::{
    ConnectOptions, Connection, PgConnection,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use zeroize::Zeroize;

const POSTGRES_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSetup {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvisionResult {
    pub database_created: bool,
}

pub fn generate_jwt_secret() -> String {
    use rand::RngCore;

    let mut secret = [0_u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut secret);
    hex::encode(secret)
}

impl DatabaseSetup {
    pub fn clear_password(&mut self) {
        self.password.zeroize();
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.host.trim().is_empty() {
            return Err(anyhow!("Indique el servidor PostgreSQL"));
        }
        if self.port == 0 {
            return Err(anyhow!("El puerto PostgreSQL debe ser válido"));
        }
        validate_database_name(&self.database)?;
        if self.username.trim().is_empty() {
            return Err(anyhow!("Indique el usuario de PostgreSQL"));
        }
        Ok(())
    }

    fn connect_options(&self, database: &str) -> PgConnectOptions {
        PgConnectOptions::new()
            .host(self.host.trim())
            .port(self.port)
            .username(self.username.trim())
            .password(&self.password)
            .database(database)
            .application_name("ServiTec")
    }

    pub fn database_url(&self) -> anyhow::Result<String> {
        self.validate()?;
        Ok(self
            .connect_options(&self.database)
            .to_url_lossy()
            .to_string())
    }
}

pub async fn test_postgres_connection(setup: &DatabaseSetup) -> anyhow::Result<()> {
    setup.validate()?;
    let mut connection = connect_maintenance_database(setup).await?;
    sqlx::query("SELECT 1")
        .execute(&mut connection)
        .await
        .map_err(|_| anyhow!("PostgreSQL rechazó la prueba de conexión"))?;
    Ok(())
}

pub async fn prepare_database(setup: &DatabaseSetup) -> anyhow::Result<ProvisionResult> {
    setup.validate()?;
    let mut connection = connect_maintenance_database(setup).await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
            .bind(&setup.database)
            .fetch_one(&mut connection)
            .await
            .map_err(|_| anyhow!("No se pudo comprobar si la base de datos ya existe"))?;

    let database_created = if exists {
        false
    } else {
        let statement = format!("CREATE DATABASE {}", quote_identifier(&setup.database));
        match sqlx::query(&statement).execute(&mut connection).await {
            Ok(_) => true,
            Err(error) if database_already_exists(&error) => false,
            Err(error) if permission_denied(&error) => {
                return Err(anyhow!(
                    "El usuario de PostgreSQL no tiene permiso CREATEDB; solicite ese permiso o pida a un administrador que cree la base"
                ));
            }
            Err(_) => {
                return Err(anyhow!(
                    "No se pudo crear la base de datos; verifique la conexión y los permisos de PostgreSQL"
                ));
            }
        }
    };
    connection
        .close()
        .await
        .context("No se pudo cerrar la conexión administrativa de PostgreSQL")?;

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(POSTGRES_CONNECT_TIMEOUT)
        .connect_with(setup.connect_options(&setup.database))
        .await
        .map_err(|_| anyhow!("No se pudo conectar a la base de datos ServiTec"))?;
    if let Err(error) = crate::MIGRATOR.run(&pool).await {
        pool.close().await;
        return Err(anyhow!(
            "No se pudieron aplicar las migraciones de ServiTec: {error}"
        ));
    }
    pool.close().await;

    Ok(ProvisionResult { database_created })
}

async fn connect_maintenance_database(setup: &DatabaseSetup) -> anyhow::Result<PgConnection> {
    tokio::time::timeout(
        POSTGRES_CONNECT_TIMEOUT,
        PgConnection::connect_with(&setup.connect_options("postgres")),
    )
    .await
    .map_err(|_| anyhow!("Se agotó el tiempo de conexión a PostgreSQL"))?
    .map_err(|_| {
        anyhow!(
            "No se pudo conectar a PostgreSQL; verifique el servidor, el puerto y las credenciales"
        )
    })
}

fn validate_database_name(database: &str) -> anyhow::Result<()> {
    if database.is_empty() || database.len() > 63 || database.contains('\0') {
        return Err(anyhow!(
            "El nombre de la base debe tener entre 1 y 63 bytes y no contener caracteres nulos"
        ));
    }
    if matches!(
        database.to_ascii_lowercase().as_str(),
        "postgres" | "template0" | "template1"
    ) {
        return Err(anyhow!(
            "Seleccione una base de datos de ServiTec; no se pueden usar las bases internas de PostgreSQL"
        ));
    }
    Ok(())
}

fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn database_already_exists(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42P04")
}

fn permission_denied(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42501")
}

pub fn config_from_database_setup(
    setup: &DatabaseSetup,
    bind: String,
    jwt_secret: String,
    cors_allowed_origins: Vec<String>,
    seed_admin_username: String,
    seed_admin_password: String,
    seed_admin_name: String,
) -> anyhow::Result<crate::config::Config> {
    Ok(crate::config::Config {
        bind,
        database_url: setup.database_url()?,
        jwt_secret,
        access_ttl_minutes: 30,
        refresh_ttl_days: 30,
        cors_allowed_origins,
        seed_admin_username,
        seed_admin_password,
        seed_admin_name,
        ui_dir: None,
    })
}

#[cfg(test)]
fn setup_from_test_env(prefix: &str, database: String) -> DatabaseSetup {
    let port = std::env::var(format!("{prefix}_PORT"))
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5433);
    DatabaseSetup {
        host: std::env::var(format!("{prefix}_HOST")).unwrap_or_else(|_| "127.0.0.1".to_string()),
        port,
        database,
        username: std::env::var(format!("{prefix}_USER"))
            .unwrap_or_else(|_| "postgres".to_string()),
        password: std::env::var(format!("{prefix}_PASSWORD")).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::PgPool;

    #[test]
    fn database_identifiers_are_quoted_without_changing_the_name() {
        assert_eq!(quote_identifier("servitec"), "\"servitec\"");
        assert_eq!(quote_identifier("ventas\"2025"), "\"ventas\"\"2025\"");
    }

    #[test]
    fn database_names_reject_empty_oversized_and_nul_values() {
        assert!(validate_database_name("").is_err());
        assert!(validate_database_name(&"a".repeat(64)).is_err());
        assert!(validate_database_name("servi\0tec").is_err());
        assert!(validate_database_name(&"a".repeat(63)).is_ok());
        assert!(validate_database_name("postgres").is_err());
        assert!(validate_database_name("Template1").is_err());
    }

    #[test]
    fn database_url_encodes_credentials_and_database_path() {
        let setup = DatabaseSetup {
            host: "localhost".to_string(),
            port: 5432,
            database: "servi tec".to_string(),
            username: "admin".to_string(),
            password: "pass@word".to_string(),
        };
        let url = setup.database_url().expect("la configuración es válida");
        assert!(url.contains("pass%40word"));
        assert!(url.contains("servi%20tec"));
    }

    #[tokio::test]
    async fn unreachable_postgres_returns_a_safe_error() {
        let setup = DatabaseSetup {
            host: "127.0.0.1".to_string(),
            port: 1,
            database: "servitec".to_string(),
            username: "servitec".to_string(),
            password: "never-show-this-password".to_string(),
        };
        let error = test_postgres_connection(&setup)
            .await
            .expect_err("un puerto local no disponible debe producir un error");
        assert!(
            error
                .to_string()
                .contains("No se pudo conectar a PostgreSQL")
        );
        assert!(!error.to_string().contains(&setup.password));
    }

    #[tokio::test]
    #[ignore = "requiere PostgreSQL de prueba con permiso CREATEDB"]
    async fn database_creation_is_idempotent_and_preserves_existing_data() {
        let name = format!("servitec_provision_{}", uuid::Uuid::new_v4().simple());
        let setup = setup_from_test_env("SERVITEC_PROVISIONING_TEST", name);
        let first = prepare_database(&setup).await.expect("debe crear la base");
        assert!(first.database_created);

        let pool = PgPool::connect(&setup.database_url().expect("URL válida"))
            .await
            .expect("la base creada debe aceptar conexiones");
        sqlx::query("CREATE TABLE provisioning_marker (value TEXT NOT NULL)")
            .execute(&pool)
            .await
            .expect("debe poder marcar datos existentes");
        sqlx::query("INSERT INTO provisioning_marker (value) VALUES ('preserve')")
            .execute(&pool)
            .await
            .expect("debe guardar el marcador");
        pool.close().await;

        let second = prepare_database(&setup)
            .await
            .expect("la segunda preparación no debe recrear la base");
        assert!(!second.database_created);
        let pool = PgPool::connect(&setup.database_url().expect("URL válida"))
            .await
            .expect("la base existente debe seguir disponible");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM provisioning_marker")
            .fetch_one(&pool)
            .await
            .expect("los datos anteriores deben conservarse");
        assert_eq!(count, 1);
        pool.close().await;

        let mut connection = connect_maintenance_database(&setup)
            .await
            .expect("se debe poder conectar para limpiar la base temporal");
        sqlx::query(&format!(
            "DROP DATABASE {}",
            quote_identifier(&setup.database)
        ))
        .execute(&mut connection)
        .await
        .expect("se debe poder eliminar la base temporal creada por esta prueba");
        connection
            .close()
            .await
            .expect("se debe cerrar la conexión");
    }

    #[tokio::test]
    #[ignore = "requiere PostgreSQL de prueba"]
    async fn invalid_credentials_fail_without_exposing_the_password() {
        let mut setup = setup_from_test_env("SERVITEC_PROVISIONING_TEST", "postgres".to_string());
        assert!(
            !setup.password.is_empty(),
            "configure SERVITEC_PROVISIONING_TEST_PASSWORD para esta prueba"
        );
        setup.password.push_str("-incorrecta");
        let error = test_postgres_connection(&setup)
            .await
            .expect_err("credenciales inválidas deben fallar");
        assert!(!error.to_string().contains(&setup.password));
    }

    #[tokio::test]
    #[ignore = "requiere una cuenta PostgreSQL de prueba sin permiso CREATEDB"]
    async fn database_creation_reports_missing_createdb_permission() {
        let setup = setup_from_test_env(
            "SERVITEC_PROVISIONING_RESTRICTED",
            format!("servitec_permission_{}", uuid::Uuid::new_v4().simple()),
        );
        let error = prepare_database(&setup)
            .await
            .expect_err("la cuenta restringida no debe crear bases");
        assert!(error.to_string().contains("CREATEDB"));
    }
}
