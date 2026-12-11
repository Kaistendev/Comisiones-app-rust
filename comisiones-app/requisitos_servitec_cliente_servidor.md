# Especificación de requisitos de software (SRS)
## Sistema de gestión de servicios técnicos, pagos y comisiones

**Nombre provisional:** ServiTec  
**Versión del documento:** 1.0  
**Estado:** Borrador funcional y técnico para iniciar el desarrollo  
**Tipo de solución:** Aplicación cliente-servidor  
**Cliente de escritorio:** Tauri  
**Lenguaje principal:** Rust  
**Base de datos:** PostgreSQL  

---

## 1. Propósito del documento

Este documento define los requisitos funcionales, no funcionales, reglas de negocio, arquitectura propuesta, modelo de datos y criterios de aceptación de una aplicación de escritorio para administrar una empresa que ofrece servicios técnicos.

La aplicación sustituirá el registro operativo y de comisiones que actualmente se lleva en una hoja de cálculo de Excel. Debe conservar e importar los registros históricos disponibles, separar los servicios de los pagos y de las liquidaciones, y permitir que varios equipos puedan trabajar contra una base de datos centralizada.

Este documento sirve como base para:
- Diseñar la solución y sus componentes.
- Crear el esquema de PostgreSQL.
- Implementar el servidor y el cliente de escritorio.
- Preparar las pruebas funcionales y financieras.
- Estimar y dividir el trabajo de desarrollo.

## 2. Objetivo del producto

Construir un sistema que permita:

1. Registrar clientes y sus datos de contacto.
2. Registrar servicios técnicos y su información comercial.
3. Asignar uno o varios trabajadores a cada servicio.
4. Registrar pagos recibidos en bolívares o dólares.
5. Conservar el importe original y la tasa de cambio aplicada.
6. Calcular la participación de la empresa y las comisiones de los trabajadores.
7. Registrar liquidaciones parciales o completas a los trabajadores, según la política que se defina.
8. Consultar reportes operativos y financieros.
9. Importar y conservar los datos de Excel.
10. Permitir el acceso desde varias instalaciones de escritorio conectadas a un servidor central.

## 3. Decisiones de negocio confirmadas

Las siguientes decisiones fueron indicadas por el usuario y se consideran requisitos confirmados:

| Tema | Decisión |
|---|---|
| Distribución del fondo de trabajadores | Equitativa entre los trabajadores asignados al servicio |
| Base para generar comisiones | Dinero efectivamente cobrado |
| Trabajadores por servicio | Uno o varios |
| Participación de la empresa | 50% |
| Participación de los trabajadores | 50% |
| Monedas de operación | Bolívares y dólares |
| Despliegue | Cliente-servidor con PostgreSQL central |
| Cliente | Aplicación de escritorio con Tauri |
| Lenguaje principal | Rust |
| Migración inicial | Importar y conservar los registros del Excel |

### 3.1 Decisiones todavía pendientes

No se deben asumir como decisiones confirmadas los siguientes puntos. La implementación debe permitir configurarlos o mantenerlos pendientes hasta que el responsable del negocio los defina:

- Moneda predeterminada de los precios de los servicios.
- Fuente de la tasa de cambio: manual, automática o ambas.
- Política de devoluciones y reversión de comisiones.
- Si las liquidaciones pueden ser parciales o únicamente completas.
- Si las liquidaciones se hacen libremente o mediante períodos semanales/mensuales.

**Supuestos técnicos provisionales para el diseño:**
- USD será la moneda de consolidación de reportes, sin impedir registrar importes originales en VES o USD.
- La tasa de cambio podrá registrarse manualmente en la primera versión.
- Las devoluciones se representarán mediante movimientos de reversión o ajustes, sin borrar operaciones confirmadas.
- El modelo de liquidaciones permitirá pagos parciales; si el negocio decide liquidar únicamente saldos completos, se restringirá desde la lógica de negocio.
- Las tasas, reglas de comisión y datos históricos aplicados a una operación se conservarán como instantáneas inmutables.

Estos supuestos deben validarse antes de cerrar las reglas financieras definitivas.

## 4. Alcance

### 4.1 Incluido en la primera versión

- Autenticación de usuarios.
- Gestión de clientes.
- Gestión de trabajadores.
- Catálogo de tipos de servicio.
- Gestión de servicios técnicos.
- Asignación de trabajadores.
- Gestión de monedas y tasas de cambio.
- Registro de métodos de pago.
- Registro de pagos y su aplicación a servicios.
- Generación de comisiones.
- Gestión de liquidaciones.
- Dashboard y reportes.
- Importación del Excel.
- Auditoría de operaciones sensibles.
- Copias de seguridad y restauración de PostgreSQL.
- Instalador del cliente Tauri para los equipos autorizados.

### 4.2 Fuera del alcance inicial

Salvo que se apruebe posteriormente, no forman parte de la primera versión:

- Contabilidad general de partida doble.
- Inventario de repuestos.
- Gestión de compras y proveedores.
- Facturación fiscal electrónica.
- Portal web para clientes.
- Aplicación móvil.
- Nómina laboral completa.
- Sincronización offline con resolución de conflictos.
- Integración automática con bancos.

## 5. Usuarios y roles

Aunque inicialmente pueda existir un único operador, al pasar a cliente-servidor el sistema debe identificar a cada usuario y registrar quién ejecuta las operaciones.

Roles iniciales propuestos:

| Rol | Permisos generales |
|---|---|
| Administrador | Acceso total, configuración, usuarios, operaciones y reportes |
| Operador | Clientes, servicios, pagos y consulta operativa |
| Finanzas | Pagos, comisiones, liquidaciones y reportes financieros |
| Consulta | Solo lectura |

Los permisos deben verificarse en el servidor. Ocultar botones en el cliente no constituye un control de seguridad suficiente.

## 6. Arquitectura de la solución

### 6.1 Arquitectura lógica

La solución tendrá tres componentes principales:

1. **Cliente de escritorio Tauri:** instalado en cada ordenador. Presenta la interfaz y se comunica con la API.
2. **Servidor de aplicación Rust:** expone la API, autentica usuarios, aplica reglas de negocio y controla las transacciones.
3. **Servidor PostgreSQL:** almacena de forma centralizada los datos del negocio.

```mermaid
flowchart TD
    A[Cliente de escritorio 1 - Tauri] -->|HTTPS / JSON| D[API REST Rust]
    B[Cliente de escritorio 2 - Tauri] -->|HTTPS / JSON| D
    C[Cliente de escritorio N - Tauri] -->|HTTPS / JSON| D
    D --> E[Servicios de aplicación y reglas de negocio]
    E --> F[Repositorios / SQLx]
    F --> G[(PostgreSQL)]
    D --> H[Registro de auditoría]
    D --> I[Almacenamiento de archivos y respaldos]
```

Los clientes no se conectarán directamente a PostgreSQL. Todas las operaciones se realizarán a través del servidor de aplicación.

### 6.2 Tecnologías recomendadas

| Componente | Tecnología propuesta | Responsabilidad |
|---|---|---|
| Escritorio | Tauri 2 | Empaquetado y capacidades nativas |
| Lenguaje cliente | Rust | Comandos Tauri, validaciones de integración y servicios locales |
| Interfaz | Leptos + Rust/WASM | Interfaz de usuario escrita principalmente en Rust |
| Servidor HTTP | Axum | API REST |
| Runtime asíncrono | Tokio | Concurrencia y operaciones asíncronas |
| Acceso a datos | SQLx | Consultas y transacciones PostgreSQL |
| Base de datos | PostgreSQL | Persistencia central |
| Serialización | Serde | JSON y estructuras de datos |
| Validación | Validaciones explícitas en servidor | Integridad de solicitudes |
| Migraciones | SQLx migrations | Versionado del esquema |
| Documentación API | OpenAPI | Contrato de endpoints |
| Pruebas | cargo test + pruebas de integración | Verificación de reglas y API |

**Nota sobre Tauri:** Tauri utiliza una vista web para representar la interfaz. Para mantener el desarrollo principalmente en Rust se propone Leptos compilado a WebAssembly. Si se decide usar React u otra tecnología web, la arquitectura cliente-servidor y el contrato de API no cambian.

### 6.3 Despliegue

El servidor Rust y PostgreSQL se instalarán en un equipo o servidor central accesible por la red de la empresa.

Los clientes Tauri se instalarán en los ordenadores autorizados.

Requisitos de conectividad:
- El cliente debe conocer la URL del servidor.
- La comunicación entre cliente y API debe utilizar HTTPS en producción.
- PostgreSQL no debe exponerse directamente a la red pública.
- El puerto de PostgreSQL solo debe ser accesible desde el servidor de aplicación y herramientas administrativas autorizadas.
- El servidor debe disponer de copias de seguridad automatizadas.

## 7. Módulos funcionales

### 7.1 Dashboard

Debe mostrar información resumida del negocio:

- Cantidad de servicios por estado.
- Total acordado de servicios.
- Total cobrado.
- Saldo pendiente por cobrar.
- Participación acumulada de la empresa.
- Comisiones generadas.
- Comisiones pendientes de liquidación.
- Total liquidado a trabajadores.

Filtros:
- Hoy.
- Esta semana.
- Este mes.
- Este año.
- Rango de fechas.

Los indicadores financieros deben distinguir entre importes originales por moneda y valores consolidados en USD.

### 7.2 Clientes

Operaciones:
- Crear, consultar y editar clientes.
- Activar o desactivar clientes.
- Buscar por nombre, teléfono o correo.
- Consultar el historial de servicios.
- Consultar importes acordados y pagos asociados.

Campos:
- Identificador.
- Nombre o razón social.
- Tipo de cliente: persona o empresa.
- Teléfono.
- Correo.
- Dirección.
- Observaciones.
- Fechas de creación y actualización.

### 7.3 Trabajadores

Operaciones:
- Crear, consultar y editar trabajadores.
- Activar o desactivar trabajadores.
- Consultar servicios asignados.
- Consultar comisiones generadas.
- Consultar liquidaciones.
- Consultar saldo pendiente.

Un trabajador desactivado no debe desaparecer de los registros históricos.

### 7.4 Catálogo de servicios

Debe permitir administrar los tipos de trabajo, por ejemplo:
- Mantenimiento.
- Servicios varios.
- Instalación de programas.
- Revisión.
- Instalación de sistema operativo.

Cada tipo tendrá nombre, descripción y estado activo/inactivo. El catálogo no debe eliminar tipos que ya estén referenciados por servicios históricos.

### 7.5 Servicios técnicos

Cada servicio debe contener:
- Código interno único.
- Cliente.
- Tipo de servicio.
- Fecha.
- Número de nota, opcional.
- Número de pedido, opcional.
- Descripción.
- Importe acordado, cuando se conozca.
- Moneda del importe acordado.
- Estado.
- Observaciones.
- Uno o varios trabajadores asignados.

Estados iniciales:
- Pendiente.
- En proceso.
- Finalizado.
- Cancelado.

El estado del servicio y el estado de cobro son conceptos independientes. Un servicio finalizado puede estar pendiente de pago o parcialmente pagado.

### 7.6 Pagos

Un pago representa una recepción de dinero.

Campos:
- Fecha y hora del pago.
- Método de pago.
- Referencia, si existe.
- Moneda original.
- Importe original.
- Tasa aplicada, cuando corresponda.
- Importe equivalente en USD.
- Estado.
- Observaciones.

Métodos iniciales:
- Pago móvil.
- Transferencia.
- Efectivo.
- Otros.

Estados:
- Pendiente de confirmación.
- Confirmado.
- Anulado.

Un pago confirmado puede aplicarse a uno o varios servicios. La suma de sus aplicaciones no puede exceder el importe disponible del pago.

Un servicio puede recibir varios pagos parciales.

### 7.7 Monedas y tasas de cambio

Monedas iniciales:
- USD: dólar estadounidense.
- VES: bolívar venezolano.

La tasa debe indicar claramente cuántas unidades de la moneda destino equivalen a una unidad de la moneda origen.

Ejemplo:
- Moneda origen: USD.
- Moneda destino: VES.
- Tasa: 2.990 VES por USD.

Para un pago de 59.800 VES:
- Importe original: 59.800 VES.
- Tasa aplicada: 2.990 VES/USD.
- Equivalente: 20 USD.

La tasa aplicada debe copiarse en el registro financiero para que una actualización futura de tasas no modifique operaciones anteriores.

### 7.8 Comisiones

Regla confirmada:
- 50% del importe elegible para la empresa.
- 50% del importe elegible para el fondo de trabajadores.
- El fondo de trabajadores se divide equitativamente entre los trabajadores asignados al servicio.

Las comisiones se generan únicamente a partir de pagos confirmados y aplicados a servicios.

Fórmulas:

```text
importe_elegible_usd = importe_aplicado_usd

participacion_empresa = importe_elegible_usd * 0.50

fondo_trabajadores = importe_elegible_usd * 0.50

comision_por_trabajador = fondo_trabajadores / cantidad_trabajadores
```

La implementación debe usar aritmética decimal exacta, nunca `float` o `double` para importes monetarios.

Los importes deben redondearse según la precisión de la moneda. Cualquier residuo de redondeo debe asignarse mediante una regla determinista y documentada para que la suma de las comisiones coincida exactamente con el fondo de trabajadores.

Cada comisión debe conservar una instantánea de:
- Pago aplicado que la originó.
- Servicio.
- Trabajador.
- Base de cálculo.
- Porcentaje aplicado.
- Cantidad de participantes.
- Importe generado.
- Regla utilizada.
- Fecha de generación.

Las comisiones confirmadas no deben recalcularse silenciosamente cuando cambie la configuración futura.

### 7.9 Liquidaciones

Una liquidación registra dinero entregado a un trabajador por comisiones generadas.

Debe contener:
- Trabajador.
- Fecha.
- Importe.
- Moneda.
- Método de pago.
- Referencia.
- Estado.
- Detalle de las comisiones incluidas.

El sistema debe calcular:
- Comisiones generadas.
- Importe ya liquidado.
- Saldo pendiente.

El diseño admitirá liquidaciones parciales. La política final (parcial, completa o por período) queda pendiente de confirmación.

Una liquidación anulada debe revertir sus aplicaciones sin borrar el historial.

### 7.10 Reportes

Reportes requeridos:
- Servicios por período.
- Servicios por cliente.
- Servicios por tipo.
- Ingresos por moneda.
- Ingresos consolidados en USD.
- Ingresos por método de pago.
- Saldos pendientes de clientes.
- Participación de la empresa.
- Comisiones por trabajador.
- Comisiones pendientes.
- Liquidaciones realizadas.
- Historial de pagos y ajustes.

Debe ser posible exportar reportes a CSV, XLSX o PDF, según la prioridad definida durante la implementación.

### 7.11 Importación de Excel

La aplicación debe importar los registros históricos del archivo de Excel utilizado actualmente.

Columnas de origen:
- Nombre del Cliente.
- Fecha.
- Número de nota.
- Número Pedido.
- Descripción del Servicio.
- Método de Pago.
- Referencia.
- Monto (Bs).
- Monto ($).

Correspondencia propuesta:

| Columna Excel | Destino |
|---|---|
| Nombre del Cliente | clientes.nombre |
| Fecha | servicios.fecha |
| Número de nota | servicios.numero_nota |
| Número Pedido | servicios.numero_pedido |
| Descripción del Servicio | tipos_servicio / servicios.descripcion |
| Método de Pago | pagos.metodo_pago_id |
| Referencia | pagos.referencia |
| Monto (Bs) | pago.importe_original si la moneda original es VES |
| Monto ($) | equivalente USD o importe original si la moneda original es USD |

La hoja presenta importes en Bs y USD en la misma fila. Antes de importar debe confirmarse que son dos representaciones del mismo cobro y no dos cobros independientes. No deben sumarse ambos valores.

Reglas de importación:
- Mostrar una previsualización antes de confirmar.
- Conservar cada fila original.
- Conservar el número de fila de Excel.
- No inventar fechas, referencias, números de nota ni pedidos.
- Importar campos vacíos como NULL cuando corresponda.
- Detectar posibles clientes repetidos.
- No fusionar clientes automáticamente solo por coincidencia aproximada de nombre.
- Detectar filas duplicadas y permitir revisión.
- Marcar filas incompletas o ambiguas.
- Registrar errores y advertencias.
- Permitir importar las filas válidas sin perder las que requieren revisión.
- Registrar quién ejecutó la importación y cuándo.

La importación no debe generar comisiones automáticamente para registros históricos hasta que se determine si los importes representan cobros ya liquidados y cómo se desea reconstruir su distribución. La migración histórica debe distinguir registros importados de operaciones nuevas.

## 8. Reglas de negocio

| Código | Regla |
|---|---|
| RN01 | Cada servicio pertenece a un cliente. |
| RN02 | Un servicio puede tener uno o varios trabajadores. |
| RN03 | Un trabajador no puede asignarse dos veces al mismo servicio. |
| RN04 | Un servicio puede recibir múltiples pagos. |
| RN05 | Un pago puede aplicarse a uno o varios servicios. |
| RN06 | La suma aplicada no puede superar el importe disponible del pago. |
| RN07 | Solo los pagos confirmados y aplicados generan comisiones. |
| RN08 | El 50% del importe elegible corresponde a la empresa. |
| RN09 | El 50% del importe elegible corresponde al fondo de trabajadores. |
| RN10 | El fondo de trabajadores se divide equitativamente entre los participantes del servicio. |
| RN11 | La conversión monetaria usa la tasa guardada en la operación. |
| RN12 | Una comisión generada no equivale a una comisión liquidada. |
| RN13 | No se puede liquidar más de lo pendiente. |
| RN14 | Las operaciones confirmadas no se eliminan físicamente; se anulan o ajustan con trazabilidad. |
| RN15 | Los cambios futuros de reglas no alteran las comisiones históricas. |
| RN16 | Los reportes deben distinguir importes originales y equivalentes en USD. |

## 9. Modelo de datos PostgreSQL

### 9.1 Convenciones

- Claves primarias: `BIGINT GENERATED ALWAYS AS IDENTITY` o UUID. Se recomienda UUID para entidades expuestas en la API y BIGINT interno si se prefiere simplicidad; la decisión debe unificarse antes de las migraciones.
- Fechas: `DATE` para fechas de negocio y `TIMESTAMPTZ` para eventos y auditoría.
- Importes: `NUMERIC`, nunca `REAL`, `FLOAT` o `DOUBLE PRECISION`.
- Tasas: `NUMERIC(24,10)` o precisión equivalente.
- Moneda: código ISO interno, por ejemplo `USD` y `VES`.
- Estados: `VARCHAR` con `CHECK` o tipos ENUM versionados cuidadosamente.
- Eliminación: evitar cascadas destructivas en entidades financieras.
- Las tablas financieras deben tener campos de creación y, cuando aplique, confirmación/anulación.

### 9.2 Entidades y atributos

#### `users`
- `id`
- `username` (único)
- `password_hash`
- `full_name`
- `role`
- `is_active`
- `created_at`
- `updated_at`
- `last_login_at`

#### `customers`
- `id`
- `name`
- `customer_type`
- `phone`
- `email`
- `address`
- `notes`
- `is_active`
- `created_at`
- `updated_at`

#### `workers`
- `id`
- `name`
- `phone`
- `email`
- `is_active`
- `created_at`
- `updated_at`

#### `service_types`
- `id`
- `name` (único)
- `description`
- `is_active`
- `created_at`
- `updated_at`

#### `currencies`
- `id`
- `code` (único: USD, VES)
- `name`
- `symbol`
- `minor_unit_digits`
- `is_active`

#### `exchange_rates`
- `id`
- `source_currency_id`
- `target_currency_id`
- `rate NUMERIC(24,10)`
- `effective_at`
- `source`
- `created_by`
- `created_at`

#### `payment_methods`
- `id`
- `name` (único)
- `is_active`

#### `services`
- `id`
- `code` (único)
- `customer_id`
- `service_type_id`
- `service_date`
- `note_number`
- `order_number`
- `description`
- `agreed_amount NUMERIC(20,6)` nullable
- `agreed_currency_id` nullable
- `status`
- `notes`
- `created_by`
- `created_at`
- `updated_at`

#### `service_workers`
- `id`
- `service_id`
- `worker_id`
- `assigned_at`
- `is_active`
- Restricción única: (`service_id`, `worker_id`)

#### `payments`
- `id`
- `payment_number` (único)
- `payment_date`
- `payment_method_id`
- `currency_id`
- `original_amount NUMERIC(20,6)`
- `exchange_rate_id` nullable
- `applied_exchange_rate NUMERIC(24,10)` nullable
- `usd_equivalent NUMERIC(20,6)`
- `reference`
- `status`
- `notes`
- `created_by`
- `confirmed_by` nullable
- `confirmed_at` nullable
- `voided_at` nullable
- `created_at`

#### `payment_applications`
- `id`
- `payment_id`
- `service_id`
- `applied_original_amount NUMERIC(20,6)`
- `applied_usd_amount NUMERIC(20,6)`
- `company_share_usd NUMERIC(20,6)`
- `workers_pool_usd NUMERIC(20,6)`
- `commission_rule_id`
- `created_at`

La suma de las aplicaciones de un pago debe validarse en una transacción del servidor y, cuando sea viable, mediante restricciones o triggers de PostgreSQL. No basta con validación en el cliente.

#### `commission_rules`
- `id`
- `name`
- `company_percentage NUMERIC(7,4)`
- `workers_percentage NUMERIC(7,4)`
- `distribution_method`
- `valid_from`
- `valid_until` nullable
- `is_active`
- `created_by`
- `created_at`

La regla inicial debe ser 50% empresa y 50% trabajadores, con distribución equitativa.

#### `commissions`
- `id`
- `payment_application_id`
- `service_id`
- `worker_id`
- `commission_rule_id`
- `calculation_base_usd NUMERIC(20,6)`
- `workers_percentage_snapshot NUMERIC(7,4)`
- `participant_count_snapshot`
- `amount_usd NUMERIC(20,6)`
- `status`
- `generated_at`
- Restricción única apropiada para evitar generar dos veces la comisión de un trabajador para una misma aplicación.

#### `settlements`
- `id`
- `settlement_number` (único)
- `worker_id`
- `settlement_date`
- `currency_id`
- `total_amount NUMERIC(20,6)`
- `payment_method_id`
- `reference`
- `status`
- `notes`
- `created_by`
- `confirmed_at`
- `created_at`

#### `settlement_details`
- `id`
- `settlement_id`
- `commission_id`
- `amount_usd NUMERIC(20,6)`
- Restricción única o estrategia de detalle que impida duplicar una misma aplicación de liquidación.

Si se admiten pagos parciales, una comisión puede aparecer en varios detalles de liquidación, pero la suma liquidada nunca puede superar su importe.

#### `excel_imports`
- `id`
- `file_name`
- `file_hash`
- `imported_by`
- `imported_at`
- `total_rows`
- `successful_rows`
- `warning_rows`
- `error_rows`
- `status`
- `notes`

#### `excel_import_rows`
- `id`
- `import_id`
- `source_row_number`
- `raw_data JSONB`
- `normalized_data JSONB`
- `created_service_id` nullable
- `status`
- `warnings JSONB`
- `errors JSONB`
- Restricción única: (`import_id`, `source_row_number`)

#### `audit_logs`
- `id`
- `user_id`
- `entity_type`
- `entity_id`
- `action`
- `before_data JSONB`
- `after_data JSONB`
- `created_at`
- `ip_address` nullable

### 9.3 Relaciones principales

```mermaid
erDiagram
    USERS ||--o{ SERVICES : creates
    CUSTOMERS ||--o{ SERVICES : owns
    SERVICE_TYPES ||--o{ SERVICES : classifies
    SERVICES ||--o{ SERVICE_WORKERS : has
    WORKERS ||--o{ SERVICE_WORKERS : assigned

    SERVICES ||--o{ PAYMENT_APPLICATIONS : receives
    PAYMENTS ||--o{ PAYMENT_APPLICATIONS : allocates
    PAYMENT_METHODS ||--o{ PAYMENTS : uses
    CURRENCIES ||--o{ PAYMENTS : denominates
    EXCHANGE_RATES o|--o{ PAYMENTS : snapshots

    COMMISSION_RULES ||--o{ PAYMENT_APPLICATIONS : applies
    PAYMENT_APPLICATIONS ||--o{ COMMISSIONS : generates
    WORKERS ||--o{ COMMISSIONS : earns

    WORKERS ||--o{ SETTLEMENTS : receives
    SETTLEMENTS ||--o{ SETTLEMENT_DETAILS : contains
    COMMISSIONS ||--o{ SETTLEMENT_DETAILS : settled_by

    USERS ||--o{ EXCEL_IMPORTS : imports
    EXCEL_IMPORTS ||--o{ EXCEL_IMPORT_ROWS : contains
    USERS ||--o{ AUDIT_LOGS : performs
```

### 9.4 Índices recomendados

Crear índices para:
- `customers(name)`
- `customers(phone)`
- `services(customer_id, service_date)`
- `services(status, service_date)`
- `services(code)`
- `payments(payment_date, status)`
- `payments(reference)`
- `payment_applications(service_id)`
- `commissions(worker_id, status, generated_at)`
- `settlements(worker_id, settlement_date)`
- `audit_logs(entity_type, entity_id, created_at)`

Los índices únicos deben cubrir códigos internos, nombres de usuario, códigos de moneda y relaciones que no admitan duplicados.

## 10. API del servidor

Se recomienda una API REST versionada bajo `/api/v1`.

### 10.1 Autenticación
- `POST /api/v1/auth/login`
- `POST /api/v1/auth/refresh`
- `POST /api/v1/auth/logout`
- `GET /api/v1/auth/me`

La estrategia de tokens debe incluir expiración, renovación segura y revocación. Las contraseñas se almacenarán usando un algoritmo de hash de contraseñas adecuado, nunca en texto plano.

### 10.2 Clientes
- `GET /api/v1/customers`
- `POST /api/v1/customers`
- `GET /api/v1/customers/{id}`
- `PATCH /api/v1/customers/{id}`

### 10.3 Trabajadores
- `GET /api/v1/workers`
- `POST /api/v1/workers`
- `GET /api/v1/workers/{id}`
- `PATCH /api/v1/workers/{id}`

### 10.4 Servicios
- `GET /api/v1/services`
- `POST /api/v1/services`
- `GET /api/v1/services/{id}`
- `PATCH /api/v1/services/{id}`
- `POST /api/v1/services/{id}/workers`
- `DELETE /api/v1/services/{id}/workers/{worker_id}`

La eliminación de una asignación solo debe permitirse si no invalida comisiones ya generadas. Para operaciones históricas se preferirá desactivar o registrar una modificación auditada.

### 10.5 Pagos
- `GET /api/v1/payments`
- `POST /api/v1/payments`
- `GET /api/v1/payments/{id}`
- `POST /api/v1/payments/{id}/applications`
- `POST /api/v1/payments/{id}/confirm`
- `POST /api/v1/payments/{id}/void`

La confirmación debe ejecutar una transacción atómica que valide las aplicaciones y genere las comisiones correspondientes.

### 10.6 Comisiones
- `GET /api/v1/commissions`
- `GET /api/v1/workers/{id}/commissions`
- `GET /api/v1/workers/{id}/commission-balance`

No se debe ofrecer un endpoint genérico que permita modificar libremente el importe de una comisión confirmada.

### 10.7 Liquidaciones
- `GET /api/v1/settlements`
- `POST /api/v1/settlements`
- `GET /api/v1/settlements/{id}`
- `POST /api/v1/settlements/{id}/confirm`
- `POST /api/v1/settlements/{id}/void`

### 10.8 Reportes
- `GET /api/v1/reports/dashboard`
- `GET /api/v1/reports/revenue`
- `GET /api/v1/reports/services`
- `GET /api/v1/reports/commissions`
- `GET /api/v1/reports/settlements`

Los endpoints de listados deben soportar paginación, filtros y ordenamiento controlado.

## 11. Requisitos funcionales

| Código | Requisito |
|---|---|
| RF-001 | El sistema permitirá autenticar usuarios. |
| RF-002 | El sistema aplicará permisos según el rol del usuario. |
| RF-003 | Permitirá crear, consultar y editar clientes. |
| RF-004 | Permitirá crear, consultar y desactivar trabajadores. |
| RF-005 | Permitirá administrar tipos de servicio. |
| RF-006 | Permitirá registrar servicios técnicos. |
| RF-007 | Permitirá asignar uno o varios trabajadores a un servicio. |
| RF-008 | Permitirá registrar pagos en VES y USD. |
| RF-009 | Permitirá registrar tasas de cambio y conservar la tasa aplicada. |
| RF-010 | Permitirá aplicar un pago a uno o varios servicios. |
| RF-011 | Permitirá recibir varios pagos por un mismo servicio. |
| RF-012 | Validará que las aplicaciones no excedan el importe del pago. |
| RF-013 | Generará comisiones solo a partir de pagos confirmados. |
| RF-014 | Distribuirá el 50% a la empresa y el 50% al fondo de trabajadores. |
| RF-015 | Dividirá equitativamente el fondo entre los trabajadores asignados. |
| RF-016 | Permitirá consultar comisiones por trabajador. |
| RF-017 | Permitirá registrar liquidaciones. |
| RF-018 | Impedirá liquidar más de lo pendiente. |
| RF-019 | Permitirá consultar reportes financieros y operativos. |
| RF-020 | Permitirá importar registros desde Excel. |
| RF-021 | Conservará los datos originales de cada fila importada. |
| RF-022 | Registrará auditoría de operaciones sensibles. |
| RF-023 | Permitirá realizar copias de seguridad y restauración. |
| RF-024 | Permitirá que varias instalaciones Tauri accedan al mismo servidor. |
| RF-025 | Mantendrá consistencia ante solicitudes simultáneas. |

## 12. Requisitos no funcionales

### 12.1 Seguridad
- Toda comunicación cliente-servidor en producción debe usar HTTPS.
- Las contraseñas deben almacenarse con hash seguro.
- Los permisos se validarán en el servidor.
- Los secretos no deben incluirse en el ejecutable del cliente.
- PostgreSQL no debe estar expuesto directamente a clientes de escritorio.
- Se deben registrar intentos de autenticación y operaciones sensibles.
- Las sesiones y tokens deben tener vencimiento.
- Debe existir una política de actualización de dependencias.

### 12.2 Integridad y concurrencia
- Las operaciones financieras deben ejecutarse dentro de transacciones PostgreSQL.
- La confirmación de un pago y la generación de sus comisiones deben ser atómicas.
- La confirmación de una liquidación y la aplicación a comisiones deben ser atómicas.
- Se deben prevenir duplicados mediante restricciones únicas e idempotencia.
- Deben controlarse conflictos cuando dos operadores modifiquen el mismo registro.

### 12.3 Rendimiento
Objetivos iniciales, sujetos a validación en el entorno real:
- Consultas habituales: respuesta inferior a 2 segundos con una carga normal.
- Listados paginados.
- No cargar todos los registros de una tabla en el cliente.
- Índices para búsquedas y filtros frecuentes.
- Procesos de importación ejecutados en lotes.

### 12.4 Disponibilidad y recuperación
- Copias de seguridad automáticas de PostgreSQL.
- Procedimiento documentado de restauración.
- Registro de errores del servidor.
- Comprobación de conectividad desde el cliente.
- Mensajes claros cuando el servidor no esté disponible.
- Política de retención de respaldos definida por el administrador.

### 12.5 Mantenibilidad
- Código separado por dominios y responsabilidades.
- Migraciones versionadas.
- Pruebas unitarias de reglas financieras.
- Pruebas de integración contra PostgreSQL.
- Documentación de API.
- Configuración por variables de entorno en el servidor.

### 12.6 Consistencia monetaria
- No usar coma flotante binaria para dinero.
- Usar `NUMERIC` en PostgreSQL y tipos decimales adecuados en Rust.
- Definir precisión y redondeo por moneda.
- Conservar importes originales y conversiones históricas.
- No recalcular operaciones históricas con tasas actuales.

## 13. Seguridad, auditoría y operaciones financieras

Las operaciones financieras confirmadas deben ser inmutables en términos de historial.

En lugar de borrar:
- Un pago se anula con motivo y usuario responsable.
- Una comisión se revierte mediante un ajuste relacionado con la operación original.
- Una liquidación se anula mediante una operación compensatoria.
- Toda modificación relevante genera un evento de auditoría.

La implementación debe definir cómo se tratan devoluciones posteriores a una liquidación ya pagada. No debe generarse un saldo negativo silencioso ni modificarse retroactivamente el historial.

## 14. Importación y migración de datos

### 14.1 Flujo de migración

1. Seleccionar el archivo Excel.
2. Leer encabezados y filas.
3. Mostrar previsualización.
4. Normalizar formatos de fecha y números.
5. Identificar clientes existentes y posibles duplicados.
6. Crear o asociar clientes.
7. Crear servicios históricos.
8. Crear pagos solamente cuando la información permita identificar una recepción real.
9. Conservar el registro original en `excel_import_rows`.
10. Mostrar resumen de filas importadas, advertidas y rechazadas.

### 14.2 Consideraciones sobre el Excel actual

La hoja incluye:
- Nombre del cliente.
- Fecha.
- Número de nota.
- Número de pedido.
- Descripción del servicio.
- Método de pago.
- Referencia.
- Monto en bolívares.
- Monto en dólares.
- Resumen de distribución de comisiones.

La hoja contiene campos vacíos. Estos deben conservarse como datos ausentes, no completarse mediante inferencias.

Los importes en bolívares y dólares parecen ser dos expresiones del mismo cobro. Se debe validar esta interpretación durante la importación para evitar duplicar ingresos.

La fila de totales y el resumen de empresa/trabajadores no deben importarse como servicios individuales. Deben tratarse como datos de resumen y utilizarse para comparar el resultado de la migración.

### 14.3 Validación posterior

Después de importar:
- Comparar cantidad de filas de servicio.
- Comparar totales en USD con el resumen de origen.
- Comparar totales en VES cuando estén disponibles.
- Revisar referencias y métodos de pago.
- Revisar clientes repetidos.
- Identificar filas sin fecha o sin información de pago.
- Generar un informe de diferencias.

Los registros históricos no deben generar automáticamente comisiones nuevas sin una decisión explícita sobre cómo reconstruir su distribución y su estado de liquidación.

## 15. Pruebas y criterios de aceptación

### 15.1 Casos financieros mínimos

**Caso A: pago completo**
- Servicio cobrado: 100 USD.
- Dos trabajadores.
- Resultado empresa: 50 USD.
- Fondo trabajadores: 50 USD.
- Comisión por trabajador: 25 USD.

**Caso B: pago parcial**
- Servicio acordado: 100 USD.
- Primer pago confirmado: 40 USD.
- Resultado empresa: 20 USD.
- Fondo trabajadores: 20 USD.
- Con dos trabajadores: 10 USD por trabajador.
- Segundo pago de 60 USD genera el reparto restante.

**Caso C: tres trabajadores**
- Pago elegible: 120 USD.
- Empresa: 60 USD.
- Fondo trabajadores: 60 USD.
- Cada trabajador: 20 USD.

**Caso D: pago en bolívares**
- Pago original: 59.800 VES.
- Tasa aplicada: 2.990 VES/USD.
- Equivalente: 20 USD.
- Empresa: 10 USD.
- Fondo trabajadores: 10 USD.

**Caso E: liquidación parcial**
- Comisión generada: 50 USD.
- Liquidación: 30 USD.
- Saldo pendiente: 20 USD.
- Una segunda liquidación no puede superar 20 USD.

**Caso F: pago duplicado**
- El cliente o el operador reintenta confirmar la misma operación.
- El servidor debe detectar la solicitud repetida mediante una clave de idempotencia o una restricción de negocio.
- No debe duplicar pagos ni comisiones.

### 15.2 Criterios generales de aceptación

La versión inicial será aceptable cuando:
- Se pueda instalar y abrir el cliente Tauri.
- El cliente se autentique contra el servidor Rust.
- El servidor persista los datos en PostgreSQL.
- Dos clientes puedan consultar los mismos datos centrales.
- Se puedan crear clientes y servicios.
- Se puedan asignar múltiples trabajadores.
- Se puedan registrar pagos en ambas monedas.
- Las comisiones se generen correctamente al confirmar pagos.
- Se puedan registrar y consultar liquidaciones.
- Los reportes coincidan con los movimientos registrados.
- Se pueda importar el Excel sin perder datos originales.
- Se pueda realizar y restaurar una copia de seguridad.
- Las operaciones críticas tengan auditoría.

## 16. Organización del repositorio

Estructura sugerida para un monorepo:

```text
servitec/
├── apps/
│   ├── desktop/
│   │   ├── src-tauri/
│   │   │   ├── src/
│   │   │   │   ├── commands/
│   │   │   │   ├── api/
│   │   │   │   └── main.rs
│   │   │   └── tauri.conf.json
│   │   └── ui/
│   │       └── src/
│   │
│   └── server/
│       └── src/
│           ├── api/
│           ├── auth/
│           ├── domain/
│           ├── services/
│           ├── repositories/
│           ├── infrastructure/
│           ├── config/
│           └── main.rs
│
├── crates/
│   ├── shared/
│   ├── contracts/
│   └── money/
│
├── migrations/
├── docs/
├── tests/
├── Cargo.toml
└── README.md
```

Responsabilidades:
- `apps/desktop`: cliente Tauri.
- `apps/server`: API y reglas de negocio del servidor.
- `crates/shared`: tipos y utilidades compartidas que no contengan secretos.
- `crates/contracts`: estructuras de solicitudes y respuestas.
- `crates/money`: tipos y funciones monetarias con precisión exacta.
- `migrations`: migraciones PostgreSQL.
- `tests`: pruebas de integración y escenarios financieros.
- `docs`: documentación funcional y técnica.

No se debe compartir directamente lógica privilegiada entre cliente y servidor de forma que el cliente pueda omitir validaciones. El servidor es la autoridad para todas las operaciones financieras.

## 17. Fases de desarrollo

### Fase 1 — Cierre del análisis
- Confirmar las decisiones pendientes.
- Revisar el modelo ER.
- Definir precisión y redondeo de VES y USD.
- Aprobar estados y transiciones.
- Aprobar política de devoluciones y liquidaciones.

### Fase 2 — Infraestructura
- Crear el monorepo Rust.
- Configurar PostgreSQL.
- Crear el servidor Axum.
- Configurar SQLx.
- Configurar migraciones.
- Configurar autenticación y autorización.

### Fase 3 — Cliente Tauri
- Crear el proyecto Tauri.
- Integrar Leptos/WASM.
- Crear navegación y layouts.
- Crear pantalla de inicio de sesión.
- Configurar cliente HTTP y manejo de sesiones.

### Fase 4 — Operaciones principales
- Clientes.
- Trabajadores.
- Catálogo de servicios.
- Servicios.
- Asignaciones de trabajadores.

### Fase 5 — Finanzas
- Monedas.
- Tasas.
- Métodos de pago.
- Pagos.
- Aplicaciones de pagos.
- Motor de comisiones.
- Liquidaciones.

### Fase 6 — Migración y reportes
- Importador Excel.
- Previsualización y validación.
- Dashboard.
- Reportes.
- Exportaciones.

### Fase 7 — Calidad y despliegue
- Pruebas unitarias.
- Pruebas de integración.
- Pruebas concurrentes.
- Auditoría.
- Backups y restauración.
- Instaladores de escritorio.
- Despliegue del servidor.

## 18. Riesgos técnicos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Duplicación de pagos por reintentos de red | Idempotencia y restricciones únicas |
| Dos operadores modifican simultáneamente | Transacciones y control de concurrencia |
| Diferencias de redondeo | Tipos decimales exactos y regla determinista |
| Cambio de tasa histórica | Guardar instantánea de la tasa |
| Alteración de comisiones históricas | Guardar instantánea de regla y cálculo |
| Pérdida de datos del Excel | Conservar datos originales y reporte de importación |
| Servidor no disponible | Mensajes de error y política de respaldo |
| Acceso no autorizado | Autenticación, roles y TLS |
| Corrupción o pérdida de base de datos | Backups automáticos y pruebas de restauración |

## 19. Glosario

| Término | Definición |
|---|---|
| Servicio | Trabajo técnico contratado por un cliente |
| Pago | Recepción de dinero de un cliente |
| Aplicación de pago | Parte de un pago asignada a un servicio |
| Importe original | Importe en la moneda en la que se recibió el dinero |
| Moneda de referencia | Moneda usada para consolidar reportes, provisionalmente USD |
| Tasa de cambio | Relación entre dos monedas usada para convertir un importe |
| Fondo de trabajadores | 50% del importe elegible destinado al personal |
| Comisión generada | Importe que corresponde a un trabajador |
| Liquidación | Pago realizado a un trabajador por comisiones |
| Saldo pendiente | Comisión generada que todavía no ha sido liquidada |
| Reversión | Movimiento que compensa una operación anterior sin borrar su historial |
| Idempotencia | Propiedad que evita ejecutar dos veces una misma operación por reintentos |

## 20. Decisiones que requieren aprobación antes de programar

1. Moneda predeterminada para establecer el precio de los servicios.
2. Fuente y procedimiento de actualización de tasas de cambio.
3. Política exacta de devoluciones y ajustes de comisiones.
4. Política de liquidaciones: parciales, completas o por períodos.
5. Confirmar que los importes Bs y USD del Excel son dos representaciones del mismo cobro.
6. Definir si los registros históricos del Excel deben generar saldos de comisiones pendientes o si solo se conservarán como historial.
7. Definir la cantidad de usuarios y equipos esperados, para dimensionar el servidor.

---

## Fin del documento

Este documento define la base funcional y técnica de ServiTec. Los detalles marcados como pendientes deben resolverse antes de cerrar las migraciones de base de datos y las reglas financieras de producción.
