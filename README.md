# ServiTec

> Sistema de gestión de servicios técnicos, pagos y comisiones para talleres y equipos de soporte.

ServiTec centraliza el ciclo completo de un trabajo técnico: desde el presupuesto y la asignación de técnicos hasta el cobro, el cálculo de comisiones y su liquidación quincenal. Está diseñado como una aplicación **cliente-servidor** para Windows: un equipo **anfitrión** ejecuta la API y la base de datos, y las **estaciones** se conectan a ella desde la red local.

![Rust](https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8D8?logo=tauri&logoColor=white)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-4169E1?logo=postgresql&logoColor=white)
![Axum](https://img.shields.io/badge/Axum-0.8-6E4AFF)
![License](https://img.shields.io/badge/licencia-propietaria-lightgrey)

---

## Índice

- [¿Qué resuelve?](#qué-resuelve)
- [Características principales](#características-principales)
- [Arquitectura](#arquitectura)
- [Tecnologías](#tecnologías)
- [Estructura del repositorio](#estructura-del-repositorio)
- [Requisitos](#requisitos)
- [Puesta en marcha (desarrollo)](#puesta-en-marcha-desarrollo)
- [Configuración: anfitrión y estaciones](#configuración-anfitrión-y-estaciones)
- [Compilar los instaladores](#compilar-los-instaladores)
- [API del servidor](#api-del-servidor)
- [Reglas de negocio y dinero](#reglas-de-negocio-y-dinero)
- [Estados de las operaciones](#estados-de-las-operaciones)
- [Pruebas](#pruebas)
- [Respaldos y restauración](#respaldos-y-restauración)
- [Documentación](#documentación)
- [Estado del proyecto](#estado-del-proyecto)
- [Licencia](#licencia)

---

## ¿Qué resuelve?

En un taller técnico es habitual trabajar con un Excel donde cada fila mezcla cliente, servicio, cobro en bolívares y dólares, y el reparto de comisiones. Ese modelo se vuelve frágil: los importes se desincronizan, no queda rastro de quién cobró o pagó, y calcular cuánto le corresponde a cada técnico es manual y propenso a errores.

ServiTec reemplaza ese flujo con:

- Una **base de datos central** en PostgreSQL, accesible desde varias estaciones.
- **Registro trazable** de cada operación financiera (quién, cuándo y con qué importes).
- **Cálculo automático y exacto** de la comisión de cada técnico al confirmar un pago.
- **Liquidaciones quincenales** con vista previa, pago y anulación.
- **Importación del Excel histórico** sin perder las filas originales.

---

## Características principales

| Módulo | Qué permite |
|---|---|
| **Panel general** | Servicios por estado, total acordado, cobrado, pendiente, participación de la empresa, comisiones y liquidaciones. |
| **Clientes** | Alta y edición de personas o empresas, con identificación, contacto e historial de servicios. |
| **Trabajadores** | Técnicos con cédula única, servicios asignados, comisiones y saldo pendiente. |
| **Catálogo y tasas** | Tipos de servicio, monedas (USD/VES), tasas de cambio y métodos de pago. |
| **Servicios y facturas** | Presupuestos con ítems, asignación de uno o varios técnicos, facturación y cobro. |
| **Pagos** | Cobros en bolívares o dólares, con tasa aplicada y equivalente en USD; aplicables a uno o varios servicios. |
| **Comisiones** | Generadas solo desde pagos confirmados; regla 50 % empresa / 50 % trabajadores con reparto equitativo. |
| **Liquidaciones** | Quincenas con vista previa por técnico, pago total o parcial y anulación con reversión. |
| **Reportes** | Dashboard, ingresos, servicios, comisiones y liquidaciones por rango de fechas. |
| **Importación de Excel** | Previsualización, validación, detección de duplicados y conservación de filas históricas. |
| **Usuarios y roles** | Administrador, operador, finanzas y consulta, con permisos verificados en el servidor. |
| **Auditoría** | Registro de las operaciones sensibles del sistema. |

---

## Arquitectura

```text
┌──────────────────────────────┐
│  servitec-desktop (Tauri 2)  │
│  ┌────────────────────────┐  │
│  │ UI HTML/CSS/JS         │  │
│  │ apps/desktop/ui        │  │
│  └───────────┬────────────┘  │
│              │ HTTP + JWT    │
└──────────────┼───────────────┘
               │  http://<anfitrión>:8080/api/v1
┌──────────────▼───────────────┐
│  servitec-server (Axum)      │
│  - API REST /api/v1          │
│  - Reglas de negocio         │
│  - Migraciones SQLx          │
│  - Servicio de Windows       │
└──────────────┬───────────────┘
               │ SQLx (pool)
┌──────────────▼───────────────┐
│  PostgreSQL (externo)        │
└──────────────────────────────┘
```

- El **escritorio nunca accede a PostgreSQL**. Solo consume la API.
- El **servidor** concentra la lógica financiera, la autenticación y las migraciones.
- En el **anfitrión**, el servidor se registra como **servicio de Windows**: arranca con el sistema y sigue activo al cerrar la ventana.
- Las **estaciones** guardan únicamente la URL de la API (en el almacenamiento local del WebView); nunca reciben credenciales de base de datos.

### Modelo de despliegue

| Equipo | Rol | Configuración |
|---|---|---|
| **Anfitrión** | Ejecuta PostgreSQL + `servitec-server.exe` | Asistente de configuración, credenciales PostgreSQL protegidas con DPAPI |
| **Estación** | Solo cliente de escritorio | URL de la API del anfitrión (guardada localmente) |
| **Anfitrión como estación** | Puede usar la app localmente | `http://127.0.0.1:8080/api/v1` |

La configuración del anfitrión se guarda cifrada con **DPAPI** en:

```text
%ProgramData%\ServiTec\server-config.dpapi
```

La contraseña del administrador inicial se usa para crear el usuario y se elimina antes de persistir la configuración.

---

## Tecnologías

| Capa | Tecnología |
|---|---|
| Lenguaje | Rust (edición 2024) |
| Servidor HTTP | Axum 0.8 + Tokio |
| Base de datos | PostgreSQL + SQLx 0.8 (pool, migraciones y consultas) |
| Autenticación | JWT + refresh tokens rotables, contraseñas con Argon2 |
| Aritmética monetaria | `rust_decimal` (sin coma flotante) |
| Escritorio | Tauri 2 + WebView2 |
| Interfaz | HTML, CSS y JavaScript vanilla (sin framework) |
| Importación Excel | `calamine` |
| Empaquetado | WiX (MSI) y NSIS, con hooks de servicio |
| Configuración segura | DPAPI de Windows |

---

## Estructura del repositorio

```text
comisiones-app/
├── apps/
│   ├── server/                 # API REST, lógica de negocio y servicio Windows
│   │   ├── src/
│   │   │   ├── api/            # Rutas y handlers HTTP
│   │   │   ├── auth/           # JWT, Argon2 y extractor de usuario
│   │   │   ├── repositories/   # Acceso a datos por dominio
│   │   │   ├── services/       # Importación de Excel
│   │   │   ├── config.rs       # Configuración por entorno
│   │   │   ├── config_store.rs # Persistencia cifrada con DPAPI
│   │   │   ├── provisioning.rs # Creación de base de datos
│   │   │   └── service.rs      # Install/start/stop/restart/uninstall
│   │   └── tests/              # Pruebas de integración de la API
│   └── desktop/
│       ├── ui/                 # Interfaz web (vistas por módulo)
│       └── src-tauri/          # Comandos nativos y configuración Tauri
├── crates/
│   ├── contracts/              # DTOs y enums compartidos
│   └── money/                  # Redondeo y reparto monetario exacto
├── migrations/                 # Esquema PostgreSQL versionado
├── scripts/                    # Build, firewall, ejecución local, backup y restore
├── docs/                       # Documentación de despliegue
└── requisitos_servitec_cliente_servidor.md  # SRS (fuente de verdad funcional)
```

---

## Requisitos

### Para compilar

- **Rust estable** compatible con la edición 2024.
- **Tauri CLI 2**:
  ```powershell
  cargo install tauri-cli --version "^2.0" --locked
  ```
- Dependencias de compilación de **MSI/NSIS** en Windows.
- **PostgreSQL** con herramientas cliente (`pg_dump`, `pg_restore`) para respaldos.

### Para ejecutar

- **Windows 10/11** con **WebView2 Runtime**.
- **PostgreSQL** instalado y en ejecución en el anfitrión (no se incluye en el instalador).
- Permisos de administrador para registrar el servicio de Windows.

---

## Puesta en marcha (desarrollo)

> Los comandos de esta sección se ejecutan desde la carpeta `comisiones-app` del repositorio.

### 1. Preparar PostgreSQL y el entorno

Crea la base de datos y copia el archivo de ejemplo:

```powershell
Copy-Item .env.example .env
```

Edita `.env` con tus credenciales:

```dotenv
SERVITEC_BIND=127.0.0.1:8080
DATABASE_URL=postgres://usuario:clave@127.0.0.1:5432/servitec
JWT_SECRET=un-secreto-aleatorio-y-largo
SEED_ADMIN_USERNAME=admin
SEED_ADMIN_PASSWORD=una-clave-inicial-segura
```

> `.env` es solo para desarrollo o para ejecutar el servidor manualmente. No distribuyas credenciales dentro del cliente.

### 2. Arrancar servidor y escritorio

En dos terminales separadas:

```powershell
# Terminal 1 - API
cargo run -p servitec-server
```

```powershell
# Terminal 2 - Escritorio
cargo run -p servitec-desktop
```

También puedes lanzar ambos con:

```powershell
.\scripts\run-local.ps1
```

Al iniciar, el servidor:

1. Conecta el pool de PostgreSQL.
2. Aplica las migraciones pendientes.
3. Crea el administrador inicial si no existe.

Comprueba que está vivo:

```powershell
Invoke-RestMethod http://127.0.0.1:8080/api/v1/health
# { "status": "ok", "service": "servitec", "version": "0.1.0" }
```

---

## Configuración: anfitrión y estaciones

### Configurar el anfitrión

1. Instala PostgreSQL por separado e inicia el servicio.
2. Abre ServiTec y elige **Configurar como anfitrión**.
3. Indica host, puerto, base de datos y credenciales de PostgreSQL.
4. Define la dirección de escucha de la API (por ejemplo, `0.0.0.0:8080` en una LAN privada).
5. Permite el puerto en el Firewall de Windows ejecutando `.\scripts\configurar-firewall.ps1` desde `comisiones-app` (solicita permisos de administrador y crea la regla de entrada TCP 8080 para el perfil Privado).
6. Crea la contraseña del administrador inicial (mínimo 12 caracteres).

El asistente prueba la conexión, **crea la base solo si no existe**, aplica migraciones, crea el administrador y registra e inicia el servicio de Windows.

> La cuenta de PostgreSQL necesita `CREATEDB` si la base aún no existe. Una base existente nunca se elimina ni se recrea.

Desde la pantalla de acceso del anfitrión puedes consultar el estado del servicio e **instalarlo, iniciarlo, detenerlo, reiniciarlo o quitarlo**. Quitar el servicio no borra la configuración cifrada ni la base de datos.

### Configurar una estación

1. Instala el mismo MSI o NSIS.
2. Elige **Conectar como estación**.
3. Introduce la URL indicada por el anfitrión, por ejemplo:
   ```text
   http://192.168.1.50:8080/api/v1
   ```
4. Prueba la conexión y guarda.

> `127.0.0.1` solo apunta al mismo equipo. En una estación usa la IP o el nombre del anfitrión.

### Seguridad de red

- Ejecuta `.\scripts\configurar-firewall.ps1` en el anfitrión para crear la regla de entrada de la API (por defecto TCP 8080, perfil Privado). Acepta `-Port`, `-RemoteAddress 192.168.0.0/24`, `-PrivateInterface "Wi-Fi"` y `-Remove`.
- Abre el puerto de la API **solo en el perfil de red privada** y para los equipos necesarios.
- **No abras el puerto de PostgreSQL** a las estaciones.
- No expongas HTTP directamente a Internet: usa TLS y un proxy inverso si necesitas acceso remoto.

### Si la estación no conecta

- El mensaje **«El servidor no respondió en 15 segundos»** es el tiempo de espera del cliente: la API no es alcanzable.
- En el anfitrión comprueba que el servicio está escuchando (`netstat -ano | findstr :8080`) y que la regla existe (`netsh advfirewall firewall show rule name="ServiTec API (TCP 8080)"`).
- Desde la estación ejecuta `Test-NetConnection <IP-del-anfitrión> -Port 8080`. Si el `ping` funciona pero el puerto no responde, el bloqueo es del Firewall de Windows o de un antivirus con firewall propio (por ejemplo, Bitdefender: permite `servitec-server.exe` en la red privada). Si el `ping` también falla, ambos equipos no están en la misma red o la red aísla clientes.
- En la estación la URL debe usar la IP del anfitrión; `127.0.0.1` solo apunta al propio equipo. Guía completa en [`docs/deployment.md`](comisiones-app/docs/deployment.md#firewall-y-acceso-desde-las-estaciones).

---

## Compilar los instaladores

El script compila primero el servidor en release y luego empaqueta la aplicación con el recurso del servidor:

```powershell
.\scripts\build-windows-installer.ps1
```

Artefactos generados en:

```text
target\release\bundle\msi\ServiTec_0.1.0_x64_en-US.msi
target\release\bundle\nsis\ServiTec_0.1.0_x64-setup.exe
```

Los instaladores incluyen:

- `servitec-desktop.exe` y `servitec-server.exe` en el directorio de instalación.
- Registro del servicio en la instalación.
- Detención y baja del servicio al desinstalar.
- Re-registro y arranque al actualizar si ya existe configuración.

> El recurso del servidor se añade solo mediante `tauri.bundle.conf.json`, que el script aplica al empaquetar. Un `cargo tauri build` directo **no** incluye el servidor.

---

## API del servidor

- **URL base:** `http://127.0.0.1:8080/api/v1`
- **Formato:** JSON
- **Autorización:** `Authorization: Bearer <access_token>`

### Autenticación

| Método | Ruta | Descripción |
|---|---|---|
| `POST` | `/auth/login` | Inicia sesión y devuelve access + refresh token |
| `POST` | `/auth/refresh` | Renueva el access token |
| `POST` | `/auth/logout` | Revoca el refresh token |
| `GET` | `/auth/me` | Usuario autenticado |

### Recursos

| Grupo | Rutas principales |
|---|---|
| **Usuarios** | `GET/POST /users`, `GET/PATCH /users/{id}` |
| **Clientes** | `GET/POST /customers`, `GET/PATCH /customers/{id}` |
| **Trabajadores** | `GET/POST /workers`, `GET/PATCH /workers/{id}`, `GET /workers/{id}/commissions`, `GET /workers/{id}/commission-balance` |
| **Catálogo** | `GET/POST /service-types`, `PATCH /service-types/{id}`, `GET /currencies`, `GET/POST /exchange-rates`, `GET/POST /payment-methods` |
| **Servicios** | `GET/POST /services`, `GET/PATCH /services/{id}`, `POST/DELETE /services/{id}/workers`, `POST /services/{id}/issue-invoice`, `POST /services/{id}/mark-paid`, `POST /services/{id}/reopen` |
| **Pagos** | `GET/POST /payments`, `GET /payments/{id}`, `POST /payments/{id}/applications`, `POST /payments/{id}/confirm`, `POST /payments/{id}/void` |
| **Comisiones** | `GET /commissions`, `GET /commissions/balances`, `GET /commissions/{id}` |
| **Liquidaciones** | `GET/POST /settlements`, `GET /settlements/preview`, `GET /settlements/{id}`, `POST /settlements/{id}/pay`, `POST /settlements/{id}/void` |
| **Reportes** | `GET /reports/dashboard`, `/reports/revenue`, `/reports/services`, `/reports/commissions`, `/reports/settlements` |
| **Importación** | `GET /imports`, `POST /imports/excel/preview`, `POST /imports/excel/confirm` |
| **Auditoría** | `GET /audit-logs` |
| **Salud** | `GET /health` |

### Ejemplo de login

```powershell
$body = @{ username = "admin"; password = "tu-clave" } | ConvertTo-Json

$tokens = Invoke-RestMethod `
  -Method Post `
  -Uri "http://127.0.0.1:8080/api/v1/auth/login" `
  -ContentType "application/json" `
  -Body $body

$tokens.access_token
```

---

## Reglas de negocio y dinero

### Reparto de comisiones

Al confirmar un pago aplicado a un servicio se genera la comisión:

```text
importe_elegible_usd   = importe_aplicado_usd
participación_empresa  = importe_elegible_usd × 50 %
fondo_trabajadores     = importe_elegible_usd × 50 %
comisión_por_técnico   = fondo_trabajadores / número de técnicos
```

- La comisión se genera **solo con dinero efectivamente cobrado**.
- La parte de la empresa se calcula primero; el fondo de trabajadores sale por diferencia para que ambas sumen exactamente el importe elegible.
- Cada comisión conserva una **instantánea inmutable**: pago, servicio, técnico, base de cálculo, porcentaje, número de participantes y regla aplicada.
- Cambiar la configuración futura **no recalcula** comisiones ya generadas.

### Precisión monetaria (`crates/money`)

- Todos los importes son `Decimal`; **nunca** `float` o `double`.
- Redondeo a 2 decimales con regla **mitad hacia arriba**.
- El residuo del reparto equitativo se asigna de forma **determinista** (por id de técnico, de 0,01 en 0,01) para que la suma de comisiones coincida exactamente con el fondo.
- La tasa de cambio aplicada se copia en el registro financiero, de modo que actualizar tasas no altera operaciones pasadas.

### Multimoneda

- Monedas de operación: **USD** y **VES**.
- Se conserva el importe original, la tasa aplicada y el equivalente en USD.
- Los reportes consolidan en USD y distinguen los importes originales por moneda.

### Integridad

- Un pago no se confirma sin aplicaciones.
- La suma de aplicaciones no puede superar el importe del pago.
- Un servicio puede recibir varios pagos parciales.
- Anular un pago o una liquidación revierte sus efectos **sin borrar el historial**.
- Las operaciones históricas importadas se marcan como tales y no generan comisiones automáticamente.

---

## Estados de las operaciones

| Entidad | Estados |
|---|---|
| **Servicio** | `quote` (presupuesto) → `in_process` → `paid`; `cancelled` |
| **Pago** | `pending` → `confirmed`; `voided` |
| **Comisión** | `generated` → `partially_settled` → `settled`; `reversed` |
| **Liquidación** | `quoted` → `paid`; `voided` |

El estado del servicio (avance del trabajo) y el estado de cobro son independientes: un servicio facturado puede estar total o parcialmente pagado.

---

## Pruebas

### API e integración

Requiere un PostgreSQL de pruebas y `DATABASE_URL` en `.env`:

```powershell
cargo test -p servitec-server --test api_flow
```

Las pruebas crean un esquema temporal aleatorio y lo eliminan al terminar. Cubren, entre otros casos:

- Flujo completo de facturación con consistencia y trazabilidad.
- Cédula obligatoria en clientes y unicidad en trabajadores.
- Permisos por rol verificados en el servidor.
- Cobro concurrente sin duplicar comisiones.

### Pruebas unitarias y de UI

```powershell
cargo test --workspace
node --test apps/desktop/ui/js/ui.test.mjs
```

### Pruebas de aprovisionamiento (opcionales)

Requieren un servidor PostgreSQL de pruebas. Define `SERVITEC_PROVISIONING_TEST_HOST`, `_PORT`, `_USER` y `_PASSWORD`, y ejecuta los tests ignorados explícitamente. Para el caso de permisos restringidos, define además `SERVITEC_PROVISIONING_RESTRICTED_*` con una cuenta sin `CREATEDB`.

---

## Respaldos y restauración

### Respaldo

```powershell
$env:DATABASE_URL = "postgres://usuario:clave@servidor:5432/servitec"
.\scripts\backup-postgres.ps1
```

El script crea un dump en formato custom, lo valida con `pg_restore --list` y solo publica el archivo final si ambas operaciones terminan bien. Los respaldos quedan en `backups/` (excluido de Git).

### Restauración

```powershell
$restoreUrl = "postgres://usuario:clave@servidor:5432/servitec_recuperacion"

.\scripts\restore-postgres.ps1 `
  -BackupPath ".\backups\servitec-20261211-090000.dump" `
  -TargetDatabaseUrl $restoreUrl `
  -IUnderstandTargetDatabaseMustBeEmpty
```

La restauración exige una base **vacía** y rechaza destinos con tablas de usuario. Tras restaurar, verifica `/api/v1/health`, el inicio de sesión y los datos antes de dar el respaldo por válido.

---

## Documentación

| Documento | Contenido |
|---|---|
| [`docs/deployment.md`](comisiones-app/docs/deployment.md) | Arquitectura, configuración del anfitrión, estaciones, firewall, actualización, recuperación y respaldos. |
| [`requisitos_servitec_cliente_servidor.md`](comisiones-app/requisitos_servitec_cliente_servidor.md) | Especificación de requisitos (SRS): alcance, módulos, reglas de negocio y modelo de datos. |

---

## Estado del proyecto

Versión **0.1.0**. La aplicación cubre el flujo operativo y financiero completo (clientes, servicios, pagos, comisiones, liquidaciones, reportes, importación y auditoría) y genera instaladores MSI y NSIS con integración del servicio de Windows.

Pendiente / a tener en cuenta:

- Los instaladores se generaron y se verificó su contenido, pero **aún no se ha probado una instalación real con permisos de administrador** en una máquina limpia.
- La plantilla WiX `windows/main.wxs` está basada en Tauri 2.13; debe revisarse al actualizar Tauri.
- Decisiones de negocio aún abiertas según el SRS: moneda predeterminada de precios, origen de las tasas de cambio, política de devoluciones y alcance de las liquidaciones.

---

## Licencia

Software **propietario**. Todos los derechos reservados. Su uso, copia o distribución requiere autorización expresa.
