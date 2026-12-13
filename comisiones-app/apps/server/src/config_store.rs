use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::config::Config;

const FILE_HEADER: &[u8] = b"SERVITEC-DPAPI-1\n";
const FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct StoredConfig {
    version: u32,
    config: Config,
}

pub fn save(config: &Config) -> anyhow::Result<()> {
    let mut plaintext = serde_json::to_vec(&StoredConfig {
        version: FORMAT_VERSION,
        config: config.clone(),
    })?;
    let protected_result = protect(&plaintext);
    plaintext.zeroize();
    let protected = protected_result?;

    let folder = config_directory()?;
    fs::create_dir_all(&folder).context("No se pudo crear el directorio de configuración")?;
    secure_directory_permissions(&folder)?;

    let destination = folder.join("server-config.dpapi");
    let temporary = folder.join(format!("server-config-{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .context("No se pudo crear el archivo temporal de configuración protegida")?;
    let write_result = (|| -> std::io::Result<()> {
        file.write_all(FILE_HEADER)?;
        file.write_all(&protected)?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        drop(file);
        let _ = fs::remove_file(&temporary);
        return Err(error).context("No se pudo escribir la configuración protegida");
    }
    drop(file);

    if let Err(error) = fs::rename(&temporary, &destination) {
        let _ = fs::remove_file(&temporary);
        return Err(error).context("No se pudo guardar la configuración protegida");
    }
    Ok(())
}

pub fn load() -> anyhow::Result<Config> {
    let path = config_directory()?.join("server-config.dpapi");
    let mut protected = fs::read(&path).context("No hay una configuración protegida disponible")?;
    if !protected.starts_with(FILE_HEADER) {
        return Err(anyhow!(
            "El archivo de configuración protegida no tiene un formato válido"
        ));
    }
    protected.drain(..FILE_HEADER.len());
    let mut plaintext = unprotect(&protected)?;
    protected.zeroize();
    let stored = serde_json::from_slice::<StoredConfig>(&plaintext);
    plaintext.zeroize();
    let stored = stored.context("No se pudo leer la configuración protegida")?;
    if stored.version != FORMAT_VERSION {
        return Err(anyhow!(
            "La versión de configuración protegida no es compatible"
        ));
    }
    Ok(stored.config)
}

#[cfg(windows)]
fn config_directory() -> anyhow::Result<PathBuf> {
    let program_data = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    Ok(program_data.join("ServiTec"))
}

#[cfg(not(windows))]
fn config_directory() -> anyhow::Result<PathBuf> {
    Err(anyhow!(
        "El almacenamiento protegido de ServiTec solo está disponible en Windows"
    ))
}

#[cfg(windows)]
fn secure_directory_permissions(path: &Path) -> anyhow::Result<()> {
    use std::process::Command;

    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("No se encontró el directorio de Windows"))?;
    let system32 = system_root.join("System32");
    let whoami = Command::new(system32.join("whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .context("No se pudo identificar la cuenta que guarda la configuración")?;
    if !whoami.status.success() {
        return Err(anyhow!(
            "No se pudo identificar la cuenta que guarda la configuración"
        ));
    }
    let stdout = String::from_utf8_lossy(&whoami.stdout);
    let user_sid = stdout
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '-')
        .find(|value| value.starts_with("S-1-"))
        .ok_or_else(|| anyhow!("No se pudo identificar la cuenta que guarda la configuración"))?;

    let icacls = system32.join("icacls.exe");
    let reset = Command::new(&icacls)
        .arg(path)
        .args(["/reset"])
        .output()
        .context("No se pudieron limitar los permisos de la configuración")?;
    if !reset.status.success() {
        return Err(anyhow!(
            "No se pudieron limitar los permisos de la configuración"
        ));
    }
    let inheritance = Command::new(&icacls)
        .arg(path)
        .args(["/inheritance:r"])
        .output()
        .context("No se pudieron limitar los permisos de la configuración")?;
    if !inheritance.status.success() {
        return Err(anyhow!(
            "No se pudieron limitar los permisos de la configuración"
        ));
    }

    let current_user = format!("*{user_sid}:(OI)(CI)F");
    let system = "*S-1-5-18:(OI)(CI)F";
    let administrators = "*S-1-5-32-544:(OI)(CI)F";
    let permissions = Command::new(icacls)
        .arg(path)
        .arg("/grant:r")
        .args([current_user.as_str(), system, administrators])
        .output()
        .context("No se pudieron limitar los permisos de la configuración")?;
    if !permissions.status.success() {
        return Err(anyhow!(
            "No se pudieron limitar los permisos de la configuración"
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn secure_directory_permissions(_path: &Path) -> anyhow::Result<()> {
    Err(anyhow!(
        "El almacenamiento protegido de ServiTec solo está disponible en Windows"
    ))
}

#[cfg(windows)]
fn protect(plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
    use std::{ptr, slice};
    use windows_sys::Win32::{
        Foundation::{GetLastError, HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN,
            CryptProtectData,
        },
    };

    let size = u32::try_from(plaintext.len())
        .context("La configuración excede el tamaño permitido por Windows")?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: size,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let success = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if success == 0 {
        return Err(anyhow!(
            "Windows no pudo proteger la configuración (código {})",
            unsafe { GetLastError() }
        ));
    }
    let protected =
        unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        let _ = LocalFree(output.pbData as HLOCAL);
    }
    Ok(protected)
}

#[cfg(windows)]
fn unprotect(protected: &[u8]) -> anyhow::Result<Vec<u8>> {
    use std::{ptr, slice};
    use windows_sys::Win32::{
        Foundation::{GetLastError, HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
        },
    };

    let size = u32::try_from(protected.len())
        .context("La configuración protegida excede el tamaño permitido por Windows")?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: size,
        pbData: protected.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let success = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if success == 0 {
        return Err(anyhow!(
            "Windows no pudo descifrar la configuración (código {})",
            unsafe { GetLastError() }
        ));
    }
    let plaintext =
        unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        std::ptr::write_bytes(output.pbData, 0, output.cbData as usize);
        let _ = LocalFree(output.pbData as HLOCAL);
    }
    Ok(plaintext)
}

#[cfg(not(windows))]
fn protect(_plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
    Err(anyhow!(
        "El almacenamiento protegido de ServiTec solo está disponible en Windows"
    ))
}

#[cfg(not(windows))]
fn unprotect(_protected: &[u8]) -> anyhow::Result<Vec<u8>> {
    Err(anyhow!(
        "El almacenamiento protegido de ServiTec solo está disponible en Windows"
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_keeps_configuration_private() {
        let secret = b"password-for-dpapi-test";
        let protected = protect(secret).expect("DPAPI debe cifrar los datos");
        assert!(
            !protected
                .windows(secret.len())
                .any(|window| window == secret)
        );
        assert_eq!(
            unprotect(&protected).expect("DPAPI debe descifrar los datos"),
            secret
        );
    }
}
