---
sessionId: session-261212-194024-tby2
---

# Requisitos

### Objetivo
Desglosar la mejora para distribuir ServiTec desde una aplicación de escritorio unificada: en el equipo anfitrión, la interfaz configura PostgreSQL y administra el servidor como servicio de Windows; en las demás computadoras, la aplicación funciona como estación conectada a la API.

### Alcance
- PostgreSQL continúa instalándose por separado.
- La configuración guiada prueba la conexión, crea la base solo si no existe, aplica migraciones y prepara el servidor.
- La aplicación anfitriona instala/administra el servicio Windows, que puede permanecer activo aunque se cierre la ventana.
- Las estaciones configuran la URL de API y no reciben credenciales de PostgreSQL.
- El instalador incluye el cliente y el servidor/servicio necesarios, pero no instala PostgreSQL.

### Criterios de aceptación
- Una configuración válida inicia el servicio y permite que el anfitrión y estaciones usen la misma base por API.
- Una configuración inválida informa el error sin sobrescribir datos ni registrar secretos.
- La creación de la base requiere permisos PostgreSQL apropiados y nunca reemplaza una base existente.
- La desinstalación o actualización de ServiTec no elimina la base de datos.

# Diseño técnico

### Implementación actual
- `apps/desktop/src-tauri/src/main.rs` solo inicia la ventana Tauri; `apps/desktop/src-tauri/Cargo.toml` no depende del servidor ni registra comandos nativos.
- `apps/server/src/main.rs` carga `Config::from_env`, conecta y ejecuta `serve`; `apps/server/src/lib.rs::AppState::connect` conecta a una base existente, aplica `MIGRATOR` y prepara el administrador inicial.
- `apps/server/src/config.rs` obtiene `DATABASE_URL` y `SERVITEC_BIND` del entorno. `docs/deployment.md` documenta el inicio del servidor con `cargo run -p servitec-server` y el empaquetado Tauri aparte.
- La URL de API ya se configura y prueba en `apps/desktop/ui/index.html`, `apps/desktop/ui/js/app.js`, `apps/desktop/ui/js/state.js` y `apps/desktop/ui/js/api.js::health`.
- El instalador actual se configura en `apps/desktop/src-tauri/tauri.conf.json` y genera MSI/NSIS.

### Decisiones y cambios propuestos
La aplicación Tauri será la consola de primer inicio y administración. Sus comandos Rust reutilizarán o extraerán lógica de inicialización de `apps/server`; guardarán la configuración con protección del sistema operativo, probarán PostgreSQL y crearán la base solo si no existe. Luego instalarán/controlarán el servidor como servicio Windows. El servicio leerá la configuración protegida al iniciar, ejecutará las migraciones existentes y expondrá la API; las estaciones usarán la URL remota existente. PostgreSQL no se expone a los clientes.

```mermaid
graph LR
  UI["Interfaz Tauri"] --> Commands["Comandos nativos"]
  Commands --> Setup["Validar y preparar BD"]
  Commands --> SCM["Control de servicio Windows"]
  Setup --> DB["PostgreSQL"]
  SCM --> Server["Servicio Rust"]
  Server --> DB
  Stations["Estaciones Tauri"] -->|"API"| Server
```

### Riesgos
- El alta/control de servicios Windows puede requerir privilegios administrativos; debe informarse y manejarse sin elevar permisos innecesarios.
- Las credenciales de aprovisionamiento y de ejecución deben protegerse, no almacenarse en `localStorage`, archivos de texto o registros, ni distribuirse a las estaciones.
- Una cuenta sin permiso para crear bases debe recibir una instrucción recuperable; las migraciones solo se ejecutan después de validar la conexión.

# Validación

### Escenarios
- Base inexistente: creación con permisos suficientes, migraciones y arranque del servicio; verificar que una segunda ejecución no vuelva a crear ni reemplace la base.
- Base existente: conexión y migraciones sin borrar tablas ni datos.
- PostgreSQL inaccesible, credenciales incorrectas o privilegios insuficientes: error comprensible, sin servicio mal configurado ni secretos expuestos.
- Servicio instalado: comprobar estado, inicio/parada, arranque automático y acceso a `/api/v1/health` desde el anfitrión y otra estación.
- MSI/NSIS y actualización: comprobar que incluyen el servidor y conservan la configuración y la base de datos.
- Ejecutar pruebas existentes del servidor y añadir pruebas de configuración/provisión y del flujo host/estación donde el entorno Windows lo permita.

# Delivery Steps

### ✓ Step 1: Preparar configuración persistente y aprovisionamiento seguro de PostgreSQL
La aplicación puede validar una conexión PostgreSQL y preparar la base sin reemplazar una existente.
- En `apps/server/src/config.rs` y la biblioteca de `apps/server/src/lib.rs`, separar la configuración persistente de los valores actuales de `.env` y reutilizar las migraciones SQLx.
- Añadir una operación de prueba de conexión y creación condicional de la base; requerir permisos explícitos y no eliminar ni recrear bases existentes.
- Guardar configuración y secretos mediante almacenamiento protegido de Windows; mantener fuera del cliente y de los logs las credenciales de PostgreSQL.
- Añadir pruebas para base ausente/existente, credenciales inválidas, permisos insuficientes y errores de conexión.

### ✓ Step 2: Instalar y administrar el servidor como servicio de Windows
El servidor Rust queda instalado como servicio Windows y puede ejecutarse sin mantener abierta la interfaz.
- Extender `apps/server` para iniciar bajo el Service Control Manager y cargar la configuración protegida al arrancar.
- Añadir operaciones seguras de instalar, iniciar, detener, consultar estado y reiniciar el servicio desde la capa nativa de Tauri (`apps/desktop/src-tauri/src/main.rs`).
- Configurar el servicio para aplicar migraciones al iniciar y enlazarse a la interfaz de red elegida por el anfitrión, sin abrir el puerto PostgreSQL.
- Validar el ciclo de vida del servicio y el acceso al endpoint de salud; comprobar que una falla de configuración deja un error recuperable.

### ✓ Step 3: Añadir el asistente de anfitrión y el flujo de estación
La interfaz permite configurar el equipo anfitrión o conectar una estación sin exponer credenciales de base de datos.
- En `apps/desktop/ui/index.html` y `apps/desktop/ui/js/app.js`, crear el flujo de primer inicio para configurar PostgreSQL, probar credenciales y mostrar progreso/errores de creación y migraciones.
- Conectar la interfaz con comandos nativos Tauri para guardar configuración protegida y administrar el servicio.
- Reutilizar `Conexión al servidor`, `state.js` y `api.js::health` para que estaciones configuren y prueben la URL de API; mostrar al anfitrión la dirección que deben usar.
- Validar los estados de configuración incompleta, conexión fallida, servicio detenido y cambio entre anfitrión y estación.

### ✓ Step 4: Empaquetar la aplicación unificada y documentar su operación
Los instaladores Windows incluyen la interfaz y el servicio, y la guía explica la instalación y recuperación.
- Actualizar `apps/desktop/src-tauri/tauri.conf.json` y la configuración de empaquetado para incluir el ejecutable/recursos del servidor y registrar el servicio en el equipo anfitrión.
- Conservar los destinos MSI/NSIS existentes y definir el comportamiento de actualización/desinstalación para no borrar la base ni los datos de configuración sin confirmación explícita.
- Actualizar `docs/deployment.md` y `.env.example` para distinguir anfitrión y estaciones, requisitos de PostgreSQL, permisos, firewall, TLS, respaldos y recuperación.
- Validar builds MSI/NSIS, instalación limpia y actualización; ejecutar pruebas de dos clientes conectados al mismo servidor y verificar que PostgreSQL no sea accesible directamente desde las estaciones.