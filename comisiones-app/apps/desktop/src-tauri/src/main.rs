#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use tauri::Manager;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct HostSetupResult {
    database_created: bool,
    service_state: String,
    station_url: String,
}

#[tauri::command]
fn has_host_configuration() -> bool {
    servitec_server::config::Config::load_persisted().is_ok()
}

#[tauri::command]
async fn test_postgres_connection(
    setup: servitec_server::provisioning::DatabaseSetup,
) -> Result<(), String> {
    servitec_server::provisioning::test_postgres_connection(&setup)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn configure_host(
    app: tauri::AppHandle,
    mut setup: servitec_server::provisioning::DatabaseSetup,
    bind_address: String,
    admin_username: String,
    admin_password: String,
    admin_name: String,
) -> Result<HostSetupResult, String> {
    use std::net::SocketAddr;

    let bind_address = bind_address.trim().to_string();
    if bind_address.parse::<SocketAddr>().is_err() {
        return Err(
            "Indique una dirección de escucha válida, por ejemplo 0.0.0.0:8080".to_string(),
        );
    }
    if admin_username.trim().is_empty() || admin_name.trim().is_empty() {
        return Err("Indique el usuario y el nombre del administrador inicial".to_string());
    }
    if admin_password.chars().count() < 12 {
        return Err(
            "La contraseña del administrador debe tener al menos 12 caracteres".to_string(),
        );
    }

    let provision = servitec_server::provisioning::prepare_database(&setup)
        .await
        .map_err(|error| error.to_string())?;
    let mut config = servitec_server::provisioning::config_from_database_setup(
        &setup,
        bind_address.clone(),
        servitec_server::provisioning::generate_jwt_secret(),
        vec![
            "tauri://localhost".to_string(),
            "http://tauri.localhost".to_string(),
            "http://localhost:8080".to_string(),
            "http://127.0.0.1:8080".to_string(),
        ],
        admin_username.trim().to_string(),
        admin_password,
        admin_name.trim().to_string(),
    )
    .map_err(|error| error.to_string())?;
    setup.clear_password();
    let initial_state = servitec_server::AppState::connect(config.clone())
        .await
        .map_err(|_| {
            "La base se preparó, pero no se pudo crear el administrador inicial. Revise permisos y migraciones de PostgreSQL.".to_string()
        })?;
    initial_state.pool.close().await;
    drop(initial_state);
    config.clear_seed_admin_password();
    config.save_persisted().map_err(|_| {
        "La base se preparó, pero Windows no permitió guardar la configuración protegida. Ejecute ServiTec como administrador y vuelva a intentarlo.".to_string()
    })?;

    let executable = server_executable_path(&app)?;
    let service = servitec_server::service::install_and_start(&executable).map_err(|error| {
        format!("La base y la configuración se guardaron, pero no se pudo instalar o iniciar el servicio: {error}")
    })?;
    Ok(HostSetupResult {
        database_created: provision.database_created,
        station_url: service
            .station_url
            .unwrap_or_else(|| servitec_server::service::station_api_url(&bind_address)),
        service_state: service.state,
    })
}

#[tauri::command]
fn install_server_service(
    app: tauri::AppHandle,
) -> Result<servitec_server::service::ServiceStatusInfo, String> {
    let executable = server_executable_path(&app)?;
    servitec_server::service::install_and_start(&executable).map_err(|error| error.to_string())
}

#[tauri::command]
fn start_server_service() -> Result<servitec_server::service::ServiceStatusInfo, String> {
    servitec_server::service::start().map_err(|error| error.to_string())
}

#[tauri::command]
fn stop_server_service() -> Result<servitec_server::service::ServiceStatusInfo, String> {
    servitec_server::service::stop().map_err(|error| error.to_string())
}

#[tauri::command]
fn restart_server_service() -> Result<servitec_server::service::ServiceStatusInfo, String> {
    servitec_server::service::restart().map_err(|error| error.to_string())
}

#[tauri::command]
fn uninstall_server_service() -> Result<servitec_server::service::ServiceStatusInfo, String> {
    servitec_server::service::uninstall().map_err(|error| error.to_string())
}

#[tauri::command]
fn get_server_service_status() -> Result<servitec_server::service::ServiceStatusInfo, String> {
    servitec_server::service::status().map_err(|error| error.to_string())
}

fn server_executable_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        candidates.push(directory.join("servitec-server.exe"));
    }
    if let Ok(resources) = app.path().resource_dir() {
        candidates.push(resources.join("servitec-server.exe"));
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| "No se encontró el ejecutable del servidor de ServiTec".to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            has_host_configuration,
            test_postgres_connection,
            configure_host,
            install_server_service,
            start_server_service,
            stop_server_service,
            restart_server_service,
            uninstall_server_service,
            get_server_service_status
        ])
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar ServiTec");
}
