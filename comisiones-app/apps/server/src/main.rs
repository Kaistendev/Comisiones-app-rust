#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
use std::ffi::OsStr;

use servitec_server::{AppState, config::Config, serve};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    #[cfg(windows)]
    {
        let arguments = std::env::args_os().collect::<Vec<_>>();
        if arguments
            .iter()
            .any(|argument| argument == OsStr::new("--uninstall-service"))
        {
            servitec_server::service::uninstall()
                .map_err(|error| anyhow::anyhow!("No se pudo desinstalar el servicio: {error}"))?;
            return Ok(());
        }
        if arguments
            .iter()
            .any(|argument| argument == OsStr::new("--upgrade-service"))
        {
            if Config::load_persisted().is_err() {
                return Ok(());
            }
            let executable = std::env::current_exe()?;
            servitec_server::service::install_and_start(&executable).map_err(|error| {
                anyhow::anyhow!("No se pudo actualizar o iniciar el servicio: {error}")
            })?;
            return Ok(());
        }
        if arguments
            .iter()
            .any(|argument| argument == OsStr::new("--service"))
        {
            return servitec_server::service::run_as_service().map_err(|error| {
                anyhow::anyhow!("No se pudo iniciar el servicio de Windows: {error}")
            });
        }
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(run_console())
}

async fn run_console() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    if config.jwt_secret.contains("dev-secret") || config.jwt_secret.contains("cambia") {
        tracing::warn!(
            "JWT_SECRET es el valor de desarrollo. Configure un secreto fuerte antes de usar en producción."
        );
    }
    let state = AppState::connect(config).await?;
    serve(state).await
}
