# Despliegue y recuperación de ServiTec

## Componentes

El servidor Rust es el único componente que se conecta a PostgreSQL. El cliente de escritorio Tauri carga la UI existente de `apps/desktop/ui` y se conecta a la dirección de API configurada en la pantalla de inicio de sesión. Varias instalaciones pueden utilizar el mismo servidor central.

## Servidor

Requisitos: Rust estable compatible con la edición 2024, PostgreSQL y las herramientas cliente `pg_dump`, `pg_restore` y `psql` disponibles en `PATH`.

1. Cree una base de datos vacía y configure las variables de `.env.example` en el entorno del servicio; no use las credenciales de ejemplo en producción.
2. Para permitir conexiones de otros equipos, configure `SERVITEC_BIND` en una interfaz accesible de la red privada y ajuste el firewall. Publique la API detrás de TLS antes de exponerla fuera de una red de confianza.
3. Inicie el servidor desde la raíz del repositorio con `cargo run -p servitec-server`. La migración se ejecuta al iniciar. Compruebe `GET /api/v1/health`.
4. Configure un secreto JWT aleatorio y una contraseña inicial única. El usuario semilla solo se crea cuando todavía no hay usuarios.

La primera vez, conecte el cliente a `https://<servidor>/api/v1` (o a la URL interna protegida correspondiente) desde **Conexión al servidor** en el inicio de sesión.

## Pruebas de integración

Complete `DATABASE_URL` en el archivo `.env` local de la raíz del repositorio; si no existe, créelo copiando `.env.example`. El archivo `.env` local está excluido de Git. Ejecute las pruebas desde la raíz:

```powershell
if (-not (Test-Path .env)) { Copy-Item .env.example .env }
# Edite .env y reemplace USUARIO, CONTRASENA y los datos del servidor/base.
cargo test -p servitec-server --test api_flow
```

Las pruebas crean un esquema temporal aleatorio en la base indicada y lo eliminan al terminar; no ejecutan sus migraciones en `public`. La cuenta necesita permisos para crear y eliminar esquemas. Use una base de pruebas y no una base de producción.

## Cliente de escritorio Windows

El shell Tauri reutiliza la UI web, sin conexión directa del cliente a PostgreSQL. Para iniciar la ventana durante el desarrollo:

```powershell
cargo run -p servitec-desktop
```

Para generar instaladores MSI y NSIS, instale el CLI de Tauri 2 y ejecute la compilación desde la carpeta del shell:

```powershell
cargo install tauri-cli --version "^2.0" --locked
Push-Location apps\desktop\src-tauri
cargo tauri build
Pop-Location
```

Los instaladores se generan bajo `target/release/bundle`. En equipos de destino se requiere el WebView2 Runtime de Windows.

## Respaldo

El script `scripts/backup-postgres.ps1` crea un archivo PostgreSQL de formato custom, lo valida con `pg_restore --list` y solo publica el archivo final tras completar correctamente ambas operaciones. Requiere `DATABASE_URL` y deja los respaldos en `backups` por defecto; esa carpeta está excluida de Git.

```powershell
$env:DATABASE_URL = "postgres://usuario:clave@servidor:5432/servitec"
.\scripts\backup-postgres.ps1
```

Para automatizarlo en Windows, programe el script en el Programador de tareas bajo una cuenta restringida que tenga acceso a PostgreSQL y defina `DATABASE_URL` de forma segura para esa cuenta. Aplique una política de retención y almacene copias fuera del servidor; el script no elimina respaldos anteriores.

## Restauración

Restaure primero en una base de datos vacía, preferiblemente en un entorno de recuperación aislado. La herramienta verifica el archivo y rechaza destinos que ya tengan tablas de usuario. No restaura ni modifica una base existente.

```powershell
$restoreUrl = "postgres://usuario:clave@servidor:5432/servitec_recuperacion"
.\scripts\restore-postgres.ps1 `
  -BackupPath ".\backups\servitec-20261211-090000.dump" `
  -TargetDatabaseUrl $restoreUrl `
  -IUnderstandTargetDatabaseMustBeEmpty
```

Después de una restauración de ensayo, inicie ServiTec contra la base recuperada y compruebe el estado de salud, el inicio de sesión y los datos de operaciones/reportes antes de considerar válido el respaldo. Mantenga la base original intacta hasta completar estas verificaciones.