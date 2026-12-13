use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatusInfo {
    pub installed: bool,
    pub state: String,
    pub last_error: Option<String>,
    pub station_url: Option<String>,
}

pub fn station_api_url(bind_address: &str) -> String {
    use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

    let bind = bind_address
        .parse::<SocketAddr>()
        .unwrap_or_else(|_| SocketAddr::from((Ipv4Addr::UNSPECIFIED, 8080)));
    let host = if bind.ip().is_unspecified() {
        let local_ip = if bind.is_ipv4() {
            UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
                .ok()
                .and_then(|socket| {
                    socket.connect("192.0.2.1:80").ok()?;
                    socket.local_addr().ok().map(|address| address.ip())
                })
                .filter(|address| !address.is_unspecified() && !address.is_loopback())
        } else {
            None
        };
        local_ip
            .map(|address| address.to_string())
            .or_else(|| std::env::var("COMPUTERNAME").ok())
            .unwrap_or_else(|| "IP-DEL-ANFITRION".to_string())
    } else {
        bind.ip().to_string()
    };
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    format!("http://{host}:{}/api/v1", bind.port())
}

#[cfg(windows)]
mod windows_impl {
    use std::{
        ffi::{OsStr, OsString},
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex, mpsc},
        thread,
        time::{Duration, Instant},
    };

    use anyhow::{Context, anyhow};
    use windows_service::{
        Error as WindowsServiceError, Result as WindowsServiceResult, define_windows_service,
        service::{
            ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl,
            ServiceExitCode, ServiceInfo, ServiceStartType, ServiceState, ServiceStatus,
            ServiceType,
        },
        service_control_handler::{self, ServiceControlHandlerResult},
        service_dispatcher,
        service_manager::{ServiceManager, ServiceManagerAccess},
    };

    use super::ServiceStatusInfo;

    const SERVICE_NAME: &str = "ServiTecServer";
    const SERVICE_DISPLAY_NAME: &str = "ServiTec Server";
    const SERVICE_TYPE: ServiceType = ServiceType::OWN_PROCESS;
    const SERVICE_MANAGER_ACCESS: ServiceManagerAccess = ServiceManagerAccess::CONNECT;
    const SERVICE_TIMEOUT: Duration = Duration::from_secs(45);

    fn service_access() -> ServiceAccess {
        ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::STOP
    }

    pub fn run_as_service() -> WindowsServiceResult<()> {
        service_dispatcher::start(SERVICE_NAME, ffi_service_main)
    }

    define_windows_service!(ffi_service_main, service_main);

    fn service_main(_arguments: Vec<OsString>) {
        if run_service().is_err() {
            write_service_error(
                "El servicio no pudo iniciar. Revise la configuración de PostgreSQL y vuelva a intentarlo.",
            );
        }
    }

    fn run_service() -> anyhow::Result<()> {
        let (shutdown_tx, shutdown_rx) = mpsc::channel();
        let callback_status = Arc::new(Mutex::new(
            None::<windows_service::service_control_handler::ServiceStatusHandle>,
        ));
        let status_for_handler = Arc::clone(&callback_status);
        let event_handler = move |control| match control {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            ServiceControl::Stop | ServiceControl::Shutdown => {
                if let Ok(status) = status_for_handler.lock()
                    && let Some(status_handle) = status.as_ref()
                {
                    let _ = status_handle.set_service_status(service_status(
                        ServiceState::StopPending,
                        ServiceControlAccept::empty(),
                        1,
                        45,
                        0,
                    ));
                }
                let _ = shutdown_tx.send(());
                ServiceControlHandlerResult::NoError
            }
            _ => ServiceControlHandlerResult::NotImplemented,
        };
        let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)
            .context("No se pudo registrar el servicio con Windows")?;
        *callback_status
            .lock()
            .map_err(|_| anyhow!("No se pudo preparar el control del servicio"))? =
            Some(status_handle.clone());
        status_handle
            .set_service_status(service_status(
                ServiceState::StartPending,
                ServiceControlAccept::empty(),
                1,
                30,
                0,
            ))
            .context("No se pudo informar el inicio del servicio a Windows")?;

        let result = run_service_worker(&status_handle, shutdown_rx);
        if result.is_err() {
            write_service_error(
                "El servicio no pudo inicializar la base de datos o escuchar en la dirección configurada. Revise PostgreSQL y la configuración, y luego inicie el servicio de nuevo.",
            );
        }
        status_handle
            .set_service_status(service_status(
                ServiceState::Stopped,
                ServiceControlAccept::empty(),
                0,
                0,
                u32::from(result.is_err()),
            ))
            .context("No se pudo informar la detención del servicio a Windows")?;
        result
    }

    fn run_service_worker(
        status_handle: &windows_service::service_control_handler::ServiceStatusHandle,
        shutdown_rx: mpsc::Receiver<()>,
    ) -> anyhow::Result<()> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .context("No se pudo iniciar el entorno del servidor")?;
        let state = runtime.block_on(async {
            let config = crate::config::Config::load_persisted()
                .map_err(|_| anyhow!("No se encontró una configuración protegida válida"))?;
            crate::AppState::connect(config)
                .await
                .map_err(|_| anyhow!("No se pudo conectar o preparar la base de datos"))
        })?;
        clear_service_error();
        status_handle
            .set_service_status(service_status(
                ServiceState::Running,
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
                0,
                0,
                0,
            ))
            .context("No se pudo informar que el servicio está activo")?;

        runtime.block_on(crate::serve_with_shutdown(state, async move {
            let _ = shutdown_rx.recv();
        }))
    }

    fn service_status(
        current_state: ServiceState,
        controls_accepted: ServiceControlAccept,
        checkpoint: u32,
        wait_hint_seconds: u64,
        exit_code: u32,
    ) -> ServiceStatus {
        ServiceStatus {
            service_type: SERVICE_TYPE,
            current_state,
            controls_accepted,
            exit_code: ServiceExitCode::Win32(exit_code),
            checkpoint,
            wait_hint: Duration::from_secs(wait_hint_seconds),
            process_id: None,
        }
    }

    pub fn install_and_start(executable_path: &Path) -> anyhow::Result<ServiceStatusInfo> {
        crate::config::Config::load_persisted()
            .map_err(|_| anyhow!("Complete primero la configuración protegida de PostgreSQL"))?;
        let executable_path = executable_path
            .canonicalize()
            .context("No se encontró el ejecutable del servidor")?;
        if !executable_path.is_file() {
            return Err(anyhow!("No se encontró el ejecutable del servidor"));
        }

        let manager = ServiceManager::local_computer(
            None::<&str>,
            SERVICE_MANAGER_ACCESS | ServiceManagerAccess::CREATE_SERVICE,
        )
        .map_err(service_manager_error)?;
        let info = ServiceInfo {
            name: OsString::from(SERVICE_NAME),
            display_name: OsString::from(SERVICE_DISPLAY_NAME),
            service_type: SERVICE_TYPE,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path,
            launch_arguments: vec![OsString::from("--service")],
            dependencies: Vec::new(),
            account_name: None,
            account_password: None,
        };
        let service = match manager.create_service(&info, service_access()) {
            Ok(service) => service,
            Err(error) if is_windows_error(&error, 1073) => manager
                .open_service(SERVICE_NAME, service_access())
                .map_err(service_manager_error)?,
            Err(error) => return Err(service_manager_error(error)),
        };
        start_service(&service)?;
        wait_for_state(&service, ServiceState::Running)?;
        Ok(service_status_info(true, Some(ServiceState::Running)))
    }

    pub fn start() -> anyhow::Result<ServiceStatusInfo> {
        let service = open_service()?;
        start_service(&service)?;
        wait_for_state(&service, ServiceState::Running)?;
        Ok(service_status_info(true, Some(ServiceState::Running)))
    }

    pub fn stop() -> anyhow::Result<ServiceStatusInfo> {
        let service = open_service()?;
        if service
            .query_status()
            .map_err(service_manager_error)?
            .current_state
            != ServiceState::Stopped
        {
            service.stop().map_err(service_manager_error)?;
            wait_for_state(&service, ServiceState::Stopped)?;
        }
        Ok(service_status_info(true, Some(ServiceState::Stopped)))
    }

    pub fn restart() -> anyhow::Result<ServiceStatusInfo> {
        let service = open_service()?;
        if service
            .query_status()
            .map_err(service_manager_error)?
            .current_state
            != ServiceState::Stopped
        {
            service.stop().map_err(service_manager_error)?;
            wait_for_state(&service, ServiceState::Stopped)?;
        }
        start_service(&service)?;
        wait_for_state(&service, ServiceState::Running)?;
        Ok(service_status_info(true, Some(ServiceState::Running)))
    }

    pub fn status() -> anyhow::Result<ServiceStatusInfo> {
        let manager = ServiceManager::local_computer(None::<&str>, SERVICE_MANAGER_ACCESS)
            .map_err(service_manager_error)?;
        match manager.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS) {
            Ok(service) => {
                let state = service
                    .query_status()
                    .map_err(service_manager_error)?
                    .current_state;
                Ok(service_status_info(true, Some(state)))
            }
            Err(error) if is_windows_error(&error, 1060) => Ok(service_status_info(false, None)),
            Err(error) => Err(service_manager_error(error)),
        }
    }

    pub fn uninstall() -> anyhow::Result<ServiceStatusInfo> {
        let manager = ServiceManager::local_computer(None::<&str>, SERVICE_MANAGER_ACCESS)
            .map_err(service_manager_error)?;
        let service =
            match manager.open_service(SERVICE_NAME, service_access() | ServiceAccess::DELETE) {
                Ok(service) => service,
                Err(error) if is_windows_error(&error, 1060) => {
                    return Ok(service_status_info(false, None));
                }
                Err(error) => return Err(service_manager_error(error)),
            };
        if service
            .query_status()
            .map_err(service_manager_error)?
            .current_state
            != ServiceState::Stopped
        {
            service.stop().map_err(service_manager_error)?;
            wait_for_state(&service, ServiceState::Stopped)?;
        }
        service.delete().map_err(service_manager_error)?;
        drop(service);
        Ok(service_status_info(false, None))
    }

    fn open_service() -> anyhow::Result<windows_service::service::Service> {
        let manager = ServiceManager::local_computer(None::<&str>, SERVICE_MANAGER_ACCESS)
            .map_err(service_manager_error)?;
        manager
            .open_service(SERVICE_NAME, service_access())
            .map_err(service_manager_error)
    }

    fn start_service(service: &windows_service::service::Service) -> anyhow::Result<()> {
        match service.start::<&OsStr>(&[]) {
            Ok(()) => Ok(()),
            Err(error) if is_windows_error(&error, 1056) => Ok(()),
            Err(error) => Err(service_manager_error(error)),
        }
    }

    fn wait_for_state(
        service: &windows_service::service::Service,
        expected: ServiceState,
    ) -> anyhow::Result<()> {
        let started_at = Instant::now();
        loop {
            let state = service
                .query_status()
                .map_err(service_manager_error)?
                .current_state;
            if state == expected {
                return Ok(());
            }
            if expected == ServiceState::Running && state == ServiceState::Stopped {
                let last_error = read_service_error()
                    .unwrap_or_else(|| "Windows detuvo el servicio durante el inicio".to_string());
                return Err(anyhow!(last_error));
            }
            if started_at.elapsed() >= SERVICE_TIMEOUT {
                return Err(anyhow!(
                    "Se agotó el tiempo de espera del servicio de ServiTec"
                ));
            }
            thread::sleep(Duration::from_millis(500));
        }
    }

    fn service_status_info(installed: bool, state: Option<ServiceState>) -> ServiceStatusInfo {
        ServiceStatusInfo {
            installed,
            state: state.map_or_else(
                || "No instalado".to_string(),
                |state| match state {
                    ServiceState::Stopped => "Detenido".to_string(),
                    ServiceState::StartPending => "Iniciando".to_string(),
                    ServiceState::StopPending => "Deteniéndose".to_string(),
                    ServiceState::Running => "En ejecución".to_string(),
                    ServiceState::ContinuePending => "Reanudando".to_string(),
                    ServiceState::PausePending => "Pausando".to_string(),
                    ServiceState::Paused => "En pausa".to_string(),
                },
            ),
            last_error: read_service_error(),
            station_url: crate::config::Config::load_persisted()
                .ok()
                .map(|config| super::station_api_url(&config.bind)),
        }
    }

    fn is_windows_error(error: &WindowsServiceError, code: i32) -> bool {
        matches!(error, WindowsServiceError::Winapi(error) if error.raw_os_error() == Some(code))
    }

    fn service_manager_error(error: WindowsServiceError) -> anyhow::Error {
        if is_windows_error(&error, 5) {
            anyhow!(
                "Se requieren permisos de administrador para administrar el servicio de Windows"
            )
        } else {
            anyhow!("No se pudo administrar el servicio de ServiTec: {error}")
        }
    }

    fn service_error_path() -> PathBuf {
        std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
            .join("ServiTec")
            .join("service-error.txt")
    }

    fn read_service_error() -> Option<String> {
        fs::read_to_string(service_error_path())
            .ok()
            .map(|message| message.trim().to_string())
            .filter(|message| !message.is_empty())
    }

    fn write_service_error(message: &str) {
        let path = service_error_path();
        if let Some(directory) = path.parent() {
            let _ = fs::create_dir_all(directory);
        }
        let _ = fs::write(path, message);
    }

    fn clear_service_error() {
        let _ = fs::remove_file(service_error_path());
    }
}

#[cfg(windows)]
pub use windows_impl::{
    install_and_start, restart, run_as_service, start, status, stop, uninstall,
};

#[cfg(not(windows))]
mod unsupported {
    use std::path::Path;

    use anyhow::anyhow;

    use super::ServiceStatusInfo;

    pub fn install_and_start(_executable_path: &Path) -> anyhow::Result<ServiceStatusInfo> {
        Err(anyhow!(
            "La administración del servicio solo está disponible en Windows"
        ))
    }

    pub fn start() -> anyhow::Result<ServiceStatusInfo> {
        Err(anyhow!(
            "La administración del servicio solo está disponible en Windows"
        ))
    }

    pub fn stop() -> anyhow::Result<ServiceStatusInfo> {
        Err(anyhow!(
            "La administración del servicio solo está disponible en Windows"
        ))
    }

    pub fn restart() -> anyhow::Result<ServiceStatusInfo> {
        Err(anyhow!(
            "La administración del servicio solo está disponible en Windows"
        ))
    }

    pub fn status() -> anyhow::Result<ServiceStatusInfo> {
        Err(anyhow!(
            "La administración del servicio solo está disponible en Windows"
        ))
    }

    pub fn uninstall() -> anyhow::Result<ServiceStatusInfo> {
        Err(anyhow!(
            "La administración del servicio solo está disponible en Windows"
        ))
    }
}

#[cfg(not(windows))]
pub use unsupported::{install_and_start, restart, start, status, stop, uninstall};

#[cfg(test)]
mod tests {
    use super::station_api_url;

    #[test]
    fn station_api_url_preserves_explicit_ipv4_and_ipv6_addresses() {
        assert_eq!(
            station_api_url("192.168.1.50:8080"),
            "http://192.168.1.50:8080/api/v1"
        );
        assert_eq!(
            station_api_url("[fd00::10]:8080"),
            "http://[fd00::10]:8080/api/v1"
        );
    }
}
