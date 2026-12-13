pub mod api;
pub mod auth;
pub mod config;
pub mod config_store;
pub mod error;
pub mod provisioning;
pub mod repositories;
pub mod service;
pub mod services;

use std::{env, net::SocketAddr, sync::Arc, time::Duration};

use axum::Router;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower_http::{
    cors::{AllowOrigin, Any, CorsLayer},
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use config::Config;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
}

impl AppState {
    pub async fn connect(config: Config) -> anyhow::Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(15))
            .connect(&config.database_url)
            .await?;
        MIGRATOR.run(&pool).await?;
        repositories::users::ensure_admin(&pool, &config).await?;
        Ok(Self {
            pool,
            config: Arc::new(config),
        })
    }
}

pub fn build_router(state: AppState) -> Router {
    let cors = build_cors(&state.config);
    let api = api::router();
    let mut router = api
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());
    if let Some(dir) = resolve_ui_dir(&state.config) {
        let index = format!("{dir}/index.html");
        let serve = ServeDir::new(&dir).not_found_service(ServeFile::new(index));
        router = router.fallback_service(serve);
    }
    router
}

fn resolve_ui_dir(config: &Config) -> Option<String> {
    if let Some(dir) = &config.ui_dir {
        if std::path::Path::new(dir).is_dir() {
            return Some(dir.clone());
        }
    }
    let candidates = [
        "apps/desktop/ui",
        "../desktop/ui",
        "ui",
        "../../apps/desktop/ui",
    ];
    let cwd = env::current_dir().ok()?;
    for candidate in candidates {
        let path = cwd.join(candidate);
        if path.is_dir() {
            return Some(path.to_string_lossy().to_string());
        }
    }
    None
}

fn build_cors(config: &Config) -> CorsLayer {
    let mut origins: Vec<axum::http::HeaderValue> = Vec::new();
    for origin in &config.cors_allowed_origins {
        if let Ok(value) = origin.parse() {
            origins.push(value);
        }
    }
    let layer = CorsLayer::new()
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers(Any);
    if origins.is_empty() {
        layer.allow_origin(Any)
    } else {
        layer.allow_origin(AllowOrigin::list(origins))
    }
}

pub async fn serve(state: AppState) -> anyhow::Result<()> {
    serve_with_shutdown(state, shutdown_signal()).await
}

pub async fn serve_with_shutdown<F>(state: AppState, shutdown: F) -> anyhow::Result<()>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let router = build_router(state.clone());
    let bind = state.config.bind.clone();
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    let addr: SocketAddr = listener.local_addr()?;
    tracing::info!("ServiTec escuchando en http://{addr}");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("No se pudo instalar el manejador de Ctrl+C");
    };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("No se pudo instalar el manejador de SIGTERM")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Cerrando servidor");
}
