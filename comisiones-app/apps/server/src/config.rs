use std::env;

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub bind: String,
    pub database_url: String,
    pub jwt_secret: String,
    pub access_ttl_minutes: i64,
    pub refresh_ttl_days: i64,
    pub cors_allowed_origins: Vec<String>,
    pub seed_admin_username: String,
    pub seed_admin_password: String,
    pub seed_admin_name: String,
    pub ui_dir: Option<String>,
}

impl Config {
    pub fn load_persisted() -> anyhow::Result<Self> {
        crate::config_store::load()
    }

    pub fn save_persisted(&self) -> anyhow::Result<()> {
        crate::config_store::save(self)
    }

    pub fn clear_seed_admin_password(&mut self) {
        self.seed_admin_password.zeroize();
    }

    pub fn from_env() -> anyhow::Result<Self> {
        dotenvy::dotenv().ok();
        let database_url = env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://postgres@127.0.0.1:5433/servitec".to_string());
        let jwt_secret = env::var("JWT_SECRET")
            .unwrap_or_else(|_| "dev-secret-servitec-cambiar-en-produccion-1234567890".to_string());
        let cors = env::var("CORS_ALLOWED_ORIGINS").unwrap_or_else(|_| {
            "tauri://localhost,http://tauri.localhost,http://localhost:8080,http://127.0.0.1:8080"
                .to_string()
        });
        Ok(Self {
            bind: env::var("SERVITEC_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_string()),
            database_url,
            jwt_secret,
            access_ttl_minutes: parse_env("JWT_ACCESS_TTL_MINUTES", 30),
            refresh_ttl_days: parse_env("JWT_REFRESH_TTL_DAYS", 30),
            cors_allowed_origins: cors
                .split(',')
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .collect(),
            seed_admin_username: env::var("SEED_ADMIN_USERNAME")
                .unwrap_or_else(|_| "admin".to_string()),
            seed_admin_password: env::var("SEED_ADMIN_PASSWORD")
                .unwrap_or_else(|_| "admin123".to_string()),
            seed_admin_name: env::var("SEED_ADMIN_NAME")
                .unwrap_or_else(|_| "Administrador".to_string()),
            ui_dir: env::var("SERVITEC_UI_DIR").ok(),
        })
    }
}

fn parse_env<T>(key: &str, default: T) -> T
where
    T: std::str::FromStr,
{
    env::var(key)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}
