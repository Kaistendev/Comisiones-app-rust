---
sessionId: session-261210-211110-g1el
---

# Requisitos

### Objetivo
Implementar ServiTec como aplicación de escritorio cliente-servidor para administrar clientes, servicios, trabajadores, pagos, comisiones, liquidaciones, reportes e importación histórica desde Excel.

### Alcance
- El cliente Tauri se comunica exclusivamente con la API Rust; PostgreSQL permanece en el servidor.
- Se incluyen autenticación y permisos, operaciones, finanzas, auditoría, reportes, migración de Excel, respaldos y restauración.
- No se incluyen los módulos expresamente excluidos por el SRS, como inventario, contabilidad general o aplicación móvil.

### Condiciones de negocio previas al módulo financiero
Antes de fijar migraciones y reglas financieras se deben aprobar: moneda predeterminada de precios, fuente de tasas, política de devoluciones/reversiones, política de liquidaciones, interpretación de importes Bs/USD del Excel y tratamiento de comisiones históricas. También se debe definir el dimensionamiento inicial de usuarios y equipos. Las decisiones no deben inferirse ni codificarse como reglas confirmadas.

# Diseño técnico

### Estado actual
El repositorio contiene el documento `requisitos_servitec_cliente_servidor.md`, pero no código de aplicación. El plan usa la estructura objetivo y las tecnologías propuestas allí: Tauri 2 con Leptos, Rust/Axum/Tokio, SQLx y PostgreSQL. No presupone módulos ya implementados.

### Arquitectura acordada
Monolito modular organizado por capas: rutas API, servicios de aplicación/reglas de negocio, dominio y repositorios SQLx. El servidor es la autoridad para permisos, validaciones y operaciones financieras; el cliente no se conecta directamente a PostgreSQL.

```mermaid
graph LR
  Tauri --> API
  API --> Services
  Services --> Domain
  Services --> Repositories
  Repositories --> PostgreSQL
```

### Cambios y estructura objetivo
- `apps/server/src/api`, `auth`, `domain`, `services`, `repositories`, `infrastructure`, `config`: API versionada, autenticación/autorización, reglas y acceso a datos.
- `apps/desktop/src-tauri` y `apps/desktop/ui`: cliente Tauri, navegación, sesión y pantallas conectadas a la API.
- `crates/contracts` y `crates/money`: contratos API y aritmética decimal exacta reutilizable sin trasladar autoridad financiera al cliente.
- `migrations`: esquema PostgreSQL versionado; preservar instantáneas de tasa, regla de comisión, participantes y movimientos confirmados.
- `tests`: pruebas unitarias, integración con PostgreSQL y concurrencia.

Las confirmaciones de pagos y liquidaciones serán transaccionales e idempotentes. Se conservará el historial mediante anulaciones y ajustes trazables, sin eliminación física de operaciones financieras.

# Validación

### Enfoque
Validar cada fase con pruebas automatizadas de las reglas y recorridos correspondientes, y finalizar con pruebas integradas de dos clientes contra el mismo servidor y base de datos.

### Escenarios clave
- Autenticación y autorización por rol comprobadas en servidor.
- Alta y consulta de clientes, servicios y asignaciones sin duplicados.
- Pago completo/parcial, conversión VES/USD, reparto 50/50 y distribución equitativa con precisión decimal.
- Reintentos idempotentes, límites de aplicación y liquidación, anulaciones y operaciones concurrentes sin duplicar movimientos.
- Importación con previsualización, advertencias, filas originales conservadas y sin comisiones históricas automáticas.
- Coherencia entre reportes y movimientos, y restauración comprobable desde un respaldo.

# Delivery Steps

### * Step 1: Fase 1: Preparar la base del sistema y cerrar decisiones de negocio
La aplicación dispone de una base ejecutable de cliente-servidor, persistencia versionada y acceso autenticado.
- Antes de cerrar el esquema financiero, documentar las decisiones pendientes del SRS sobre moneda, tasas, devoluciones, liquidaciones, datos Excel históricos y dimensionamiento.
- Crear la estructura Rust del monorepo y configurar Axum/Tokio, SQLx y PostgreSQL en `apps/server` y `migrations`.
- Crear la aplicación Tauri/Leptos en `apps/desktop`, conectar el cliente HTTP a la API y establecer manejo inicial de sesión.
- Implementar login, sesiones y autorización por rol en el servidor; incorporar auditoría para operaciones sensibles iniciales.
- Añadir pruebas de conexión, autenticación, permisos y ejecución de migraciones.

###   Step 2: Fase 2: Implementar clientes, trabajadores y servicios
Los operadores pueden administrar el núcleo operativo y asignar varios trabajadores a cada servicio.
- Implementar clientes, trabajadores y catálogo de tipos de servicio en dominio, servicios, repositorios y rutas API.
- Implementar creación, consulta y edición de servicios, estados, búsqueda y asignaciones sin duplicados.
- Añadir en `apps/desktop/ui` pantallas de clientes, trabajadores, catálogo y servicios, integradas con los contratos API.
- Conservar referencias históricas al desactivar entidades en lugar de eliminarlas destructivamente.
- Probar validaciones, permisos, relaciones y flujo de asignación de uno o varios trabajadores.

###   Step 3: Fase 3: Implementar pagos, conversiones y generación de comisiones
Los pagos confirmados generan movimientos financieros y comisiones exactas, trazables y sin duplicados.
- Implementar monedas, tasas y métodos de pago conforme a las decisiones aprobadas; conservar tasa e importes originales como instantáneas.
- Implementar pagos, aplicaciones a uno o varios servicios, confirmación/anulación e idempotencia en transacciones PostgreSQL.
- Crear el motor de comisiones con aritmética decimal, reparto empresa/trabajadores, participantes y regla histórica almacenados por aplicación.
- Añadir pantallas de pagos y consulta de comisiones en el cliente, junto con contratos y validaciones del servidor.
- Verificar pagos completos/parciales, conversiones VES/USD, redondeo, cambios de asignación, reintentos y solicitudes concurrentes.

###   Step 4: Fase 4: Añadir liquidaciones, reportes y auditoría financiera
Finanzas puede liquidar comisiones dentro de los límites y consultar saldos y reportes consistentes.
- Implementar liquidaciones parciales o completas según la política aprobada, con detalle por comisión, confirmación y reversión trazable.
- Impedir liquidaciones superiores al saldo pendiente mediante transacciones y controles de concurrencia.
- Implementar dashboard y reportes de servicios, ingresos, saldos, comisiones y liquidaciones con filtros y paginación.
- Completar auditoría de operaciones financieras y presentar historial de pagos y ajustes en el cliente.
- Probar que los totales reportados coincidan con movimientos y que anulaciones no borren el historial.

###   Step 5: Fase 5: Incorporar Excel, recuperación y entrega desplegable
La aplicación puede migrar datos históricos de forma revisable y entregarse con procedimientos de recuperación y despliegue.
- Implementar importación Excel con previsualización, normalización, detección de duplicados/ambigüedades y conservación de fila y datos originales.
- Evitar sumar importes Bs/USD como cobros distintos y no generar comisiones históricas automáticamente sin aprobación explícita.
- Añadir resumen de diferencias de migración, exportaciones priorizadas y pruebas de importación parcial con filas válidas y rechazadas.
- Configurar respaldos automatizados y documentar/probar restauración de PostgreSQL.
- Ejecutar pruebas de integración entre dos clientes, pruebas concurrentes y empaquetado del cliente Tauri y despliegue del servidor.