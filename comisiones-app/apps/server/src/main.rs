use servitec_server::{AppState, config::Config, serve};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();
    let config = Config::from_env()?;
    if config.jwt_secret.contains("dev-secret") || config.jwt_secret.contains("cambia") {
        tracing::warn!(
            "JWT_SECRET es el valor de desarrollo. Configure un secreto fuerte antes de usar en producción."
        );
    }
    let state = AppState::connect(config).await?;
    serve(state).await
}
