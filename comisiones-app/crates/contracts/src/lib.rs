//! Contratos de la API de ServiTec.
//!
//! Estos tipos son compartidos por el servidor y el cliente. No contienen
//! secretos ni lógica financiera: el servidor es la autoridad de todas las
//! reglas de negocio.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, page: i64, page_size: i64, total: i64) -> Self {
        Self {
            items,
            page,
            page_size,
            total,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

// ---------------------------------------------------------------------------
// Autenticación y usuarios
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Operator,
    Finance,
    Viewer,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Operator => "operator",
            Role::Finance => "finance",
            Role::Viewer => "viewer",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "admin" => Some(Role::Admin),
            "operator" => Some(Role::Operator),
            "finance" => Some(Role::Finance),
            "viewer" => Some(Role::Viewer),
            _ => None,
        }
    }

    pub fn can_write(&self) -> bool {
        matches!(self, Role::Admin | Role::Operator | Role::Finance)
    }

    pub fn can_finance(&self) -> bool {
        matches!(self, Role::Admin | Role::Finance)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub user: User,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub full_name: String,
    pub role: Role,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateUserRequest {
    pub full_name: Option<String>,
    pub role: Option<Role>,
    pub is_active: Option<bool>,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListUsersQuery {
    pub q: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------------------------------------------------------------------------
// Clientes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomerType {
    Person,
    Company,
}

impl CustomerType {
    pub fn as_str(&self) -> &'static str {
        match self {
            CustomerType::Person => "person",
            CustomerType::Company => "company",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "person" => Some(CustomerType::Person),
            "company" => Some(CustomerType::Company),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Customer {
    pub id: Uuid,
    pub name: String,
    pub customer_type: CustomerType,
    pub identification_number: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCustomerRequest {
    pub name: String,
    #[serde(default = "default_customer_type")]
    pub customer_type: CustomerType,
    pub identification_number: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
}

fn default_customer_type() -> CustomerType {
    CustomerType::Person
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateCustomerRequest {
    pub name: Option<String>,
    pub customer_type: Option<CustomerType>,
    pub identification_number: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListCustomersQuery {
    pub q: Option<String>,
    pub is_active: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------------------------------------------------------------------------
// Trabajadores
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Worker {
    pub id: Uuid,
    pub name: String,
    /// Cédula de identidad. Obligatoria para trabajadores nuevos; los
    /// existentes pueden completarla después de la migración.
    pub identification_number: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateWorkerRequest {
    pub name: String,
    pub identification_number: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateWorkerRequest {
    pub name: Option<String>,
    pub identification_number: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListWorkersQuery {
    pub q: Option<String>,
    pub is_active: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------------------------------------------------------------------------
// Catálogo de servicios
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceType {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateServiceTypeRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateServiceTypeRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListServiceTypesQuery {
    pub q: Option<String>,
    pub is_active: Option<bool>,
}

// ---------------------------------------------------------------------------
// Monedas, tasas y métodos de pago
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Currency {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub symbol: String,
    pub minor_unit_digits: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExchangeRate {
    pub id: Uuid,
    pub source_currency_id: Uuid,
    pub source_currency_code: String,
    pub target_currency_id: Uuid,
    pub target_currency_code: String,
    pub rate: Decimal,
    pub effective_at: DateTime<Utc>,
    pub source: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateExchangeRateRequest {
    pub source_currency_id: Uuid,
    pub target_currency_id: Uuid,
    pub rate: Decimal,
    pub effective_at: Option<DateTime<Utc>>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentMethod {
    pub id: Uuid,
    pub name: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreatePaymentMethodRequest {
    pub name: String,
}

// ---------------------------------------------------------------------------
// Servicios
// ---------------------------------------------------------------------------

/// Estado del documento comercial. Los presupuestos se convierten en facturas
/// (`in_process`) y luego se marcan como pagadas. `cancelled` solo aplica a
/// documentos anulados manualmente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStatus {
    Quote,
    InProcess,
    Paid,
    Cancelled,
}

impl ServiceStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ServiceStatus::Quote => "quote",
            ServiceStatus::InProcess => "in_process",
            ServiceStatus::Paid => "paid",
            ServiceStatus::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "quote" => Some(ServiceStatus::Quote),
            "in_process" => Some(ServiceStatus::InProcess),
            "paid" => Some(ServiceStatus::Paid),
            "cancelled" => Some(ServiceStatus::Cancelled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceWorker {
    pub worker_id: Uuid,
    pub worker_name: String,
    pub assigned_at: DateTime<Utc>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceItem {
    pub id: Uuid,
    pub service_type_id: Uuid,
    pub service_type_name: String,
    pub description: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub amount: Decimal,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateServiceItemRequest {
    pub service_type_id: Uuid,
    pub description: String,
    #[serde(default = "default_quantity")]
    pub quantity: Decimal,
    pub unit_price: Decimal,
}

fn default_quantity() -> Decimal {
    Decimal::ONE
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Service {
    pub id: Uuid,
    pub code: String,
    /// Número de factura asignado al emitir el documento.
    pub invoice_number: Option<String>,
    pub invoice_date: Option<NaiveDate>,
    pub paid_date: Option<NaiveDate>,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub service_type_id: Uuid,
    pub service_type_name: String,
    pub service_date: NaiveDate,
    pub note_number: Option<String>,
    pub order_number: Option<String>,
    pub description: String,
    pub agreed_amount: Option<Decimal>,
    pub agreed_currency_id: Option<Uuid>,
    pub agreed_currency_code: Option<String>,
    pub agreed_exchange_rate: Option<Decimal>,
    pub agreed_usd: Option<Decimal>,
    pub status: ServiceStatus,
    pub notes: Option<String>,
    pub workers: Vec<ServiceWorker>,
    pub items: Vec<ServiceItem>,
    pub paid_usd: Decimal,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateServiceRequest {
    pub customer_id: Uuid,
    pub service_type_id: Uuid,
    pub service_date: NaiveDate,
    pub note_number: Option<String>,
    pub order_number: Option<String>,
    pub description: Option<String>,
    /// Importe total del documento en `agreed_currency_id`. Cuando se envían
    /// `items`, el servidor calcula el total a partir de ellos.
    pub agreed_amount: Option<Decimal>,
    pub agreed_currency_id: Option<Uuid>,
    pub agreed_exchange_rate: Option<Decimal>,
    #[serde(default = "default_service_status")]
    pub status: ServiceStatus,
    pub notes: Option<String>,
    #[serde(default)]
    pub worker_ids: Vec<Uuid>,
    #[serde(default)]
    pub items: Vec<CreateServiceItemRequest>,
}

fn default_service_status() -> ServiceStatus {
    ServiceStatus::Quote
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateServiceRequest {
    pub customer_id: Option<Uuid>,
    pub service_type_id: Option<Uuid>,
    pub service_date: Option<NaiveDate>,
    pub note_number: Option<String>,
    pub order_number: Option<String>,
    pub description: Option<String>,
    pub agreed_amount: Option<Decimal>,
    pub agreed_currency_id: Option<Uuid>,
    pub agreed_exchange_rate: Option<Decimal>,
    pub status: Option<ServiceStatus>,
    pub notes: Option<String>,
    /// Si se envía, reemplaza todos los conceptos del presupuesto.
    pub items: Option<Vec<CreateServiceItemRequest>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListServicesQuery {
    pub q: Option<String>,
    pub customer_id: Option<Uuid>,
    pub worker_id: Option<Uuid>,
    pub status: Option<ServiceStatus>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssignWorkerRequest {
    pub worker_id: Uuid,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IssueInvoiceRequest {
    pub invoice_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MarkServicePaidRequest {
    pub paid_date: Option<NaiveDate>,
    pub payment_method_id: Option<Uuid>,
    pub reference: Option<String>,
}

// ---------------------------------------------------------------------------
// Pagos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    Pending,
    Confirmed,
    Voided,
}

impl PaymentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            PaymentStatus::Pending => "pending",
            PaymentStatus::Confirmed => "confirmed",
            PaymentStatus::Voided => "voided",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(PaymentStatus::Pending),
            "confirmed" => Some(PaymentStatus::Confirmed),
            "voided" => Some(PaymentStatus::Voided),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentApplication {
    pub id: Uuid,
    pub service_id: Uuid,
    pub service_code: String,
    pub applied_original_amount: Decimal,
    pub applied_usd_amount: Decimal,
    pub company_share_usd: Decimal,
    pub workers_pool_usd: Decimal,
    pub commission_rule_id: Uuid,
    pub participant_count: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payment {
    pub id: Uuid,
    pub payment_number: String,
    pub payment_date: NaiveDate,
    pub payment_method_id: Uuid,
    pub payment_method_name: String,
    pub currency_id: Uuid,
    pub currency_code: String,
    pub original_amount: Decimal,
    pub applied_exchange_rate: Option<Decimal>,
    pub usd_equivalent: Option<Decimal>,
    pub reference: Option<String>,
    pub status: PaymentStatus,
    pub notes: Option<String>,
    pub is_historical: bool,
    pub applications: Vec<PaymentApplication>,
    pub created_at: DateTime<Utc>,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub voided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreatePaymentApplicationRequest {
    pub service_id: Uuid,
    pub applied_original_amount: Decimal,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreatePaymentRequest {
    pub payment_date: NaiveDate,
    pub payment_method_id: Uuid,
    pub currency_id: Uuid,
    pub original_amount: Decimal,
    /// Tasa "unidades de la moneda del pago por 1 USD". Obligatoria si la
    /// moneda no es USD; para USD se asume 1.
    pub exchange_rate: Option<Decimal>,
    pub reference: Option<String>,
    pub notes: Option<String>,
    #[serde(default)]
    pub applications: Vec<CreatePaymentApplicationRequest>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListPaymentsQuery {
    pub q: Option<String>,
    pub status: Option<PaymentStatus>,
    pub service_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VoidRequest {
    pub reason: String,
}

// ---------------------------------------------------------------------------
// Comisiones
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommissionStatus {
    Generated,
    PartiallySettled,
    Settled,
    Reversed,
}

impl CommissionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            CommissionStatus::Generated => "generated",
            CommissionStatus::PartiallySettled => "partially_settled",
            CommissionStatus::Settled => "settled",
            CommissionStatus::Reversed => "reversed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "generated" => Some(CommissionStatus::Generated),
            "partially_settled" => Some(CommissionStatus::PartiallySettled),
            "settled" => Some(CommissionStatus::Settled),
            "reversed" => Some(CommissionStatus::Reversed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commission {
    pub id: Uuid,
    pub payment_application_id: Uuid,
    pub payment_id: Uuid,
    pub payment_number: String,
    pub service_id: Uuid,
    pub service_code: String,
    pub worker_id: Uuid,
    pub worker_name: String,
    pub commission_rule_id: Uuid,
    pub calculation_base_usd: Decimal,
    pub workers_percentage_snapshot: Decimal,
    pub participant_count_snapshot: i32,
    pub amount_usd: Decimal,
    pub adjusted_usd: Decimal,
    pub settled_usd: Decimal,
    pub pending_usd: Decimal,
    pub status: CommissionStatus,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListCommissionsQuery {
    pub worker_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub status: Option<CommissionStatus>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommissionBalance {
    pub worker_id: Uuid,
    pub worker_name: String,
    pub generated_usd: Decimal,
    pub adjusted_usd: Decimal,
    pub settled_usd: Decimal,
    pub pending_usd: Decimal,
}

// ---------------------------------------------------------------------------
// Liquidaciones
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettlementStatus {
    /// La quincena está armada con todo lo pendiente al corte, pero aún no se
    /// ha pagado a los técnicos.
    Quoted,
    Paid,
    Voided,
}

impl SettlementStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            SettlementStatus::Quoted => "quoted",
            SettlementStatus::Paid => "paid",
            SettlementStatus::Voided => "voided",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "quoted" => Some(SettlementStatus::Quoted),
            "paid" => Some(SettlementStatus::Paid),
            "voided" => Some(SettlementStatus::Voided),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementDetail {
    pub id: Uuid,
    pub commission_id: Uuid,
    pub worker_id: Uuid,
    pub worker_name: String,
    pub service_code: String,
    pub payment_number: String,
    pub amount_usd: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settlement {
    pub id: Uuid,
    pub settlement_number: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub settlement_date: NaiveDate,
    pub currency_id: Uuid,
    pub currency_code: String,
    pub total_amount: Decimal,
    pub exchange_rate: Option<Decimal>,
    pub total_amount_usd: Decimal,
    pub payment_method_id: Option<Uuid>,
    pub payment_method_name: Option<String>,
    pub reference: Option<String>,
    pub status: SettlementStatus,
    pub notes: Option<String>,
    pub details: Vec<SettlementDetail>,
    pub created_at: DateTime<Utc>,
    pub paid_date: Option<NaiveDate>,
    pub paid_at: Option<DateTime<Utc>>,
    pub voided_at: Option<DateTime<Utc>>,
}

/// Petición para armar la liquidación global de una quincena. El servidor
/// incluye automáticamente todas las comisiones pendientes al corte.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateSettlementRequest {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementPreviewWorker {
    pub worker_id: Uuid,
    pub worker_name: String,
    pub commission_count: i64,
    pub amount_usd: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementPreview {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub total_usd: Decimal,
    pub commission_count: i64,
    pub workers: Vec<SettlementPreviewWorker>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PaySettlementRequest {
    pub paid_date: Option<NaiveDate>,
    pub payment_method_id: Option<Uuid>,
    pub reference: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListSettlementsQuery {
    pub worker_id: Option<Uuid>,
    pub status: Option<SettlementStatus>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------------------------------------------------------------------------
// Reportes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusCount {
    pub status: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrencyTotal {
    pub currency_code: String,
    pub original_amount: Decimal,
    pub usd_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardReport {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub services_by_status: Vec<StatusCount>,
    pub total_services: i64,
    pub total_agreed_usd: Decimal,
    pub total_collected_usd: Decimal,
    pub receivable_usd: Decimal,
    pub company_share_usd: Decimal,
    pub commissions_generated_usd: Decimal,
    pub commissions_pending_usd: Decimal,
    pub settlements_paid_usd: Decimal,
    pub totals_by_currency: Vec<CurrencyTotal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueRow {
    pub currency_code: String,
    pub payment_count: i64,
    pub original_amount: Decimal,
    pub usd_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueReport {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub rows: Vec<RevenueRow>,
    pub by_method: Vec<MethodRevenueRow>,
    pub total_usd: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MethodRevenueRow {
    pub method_name: String,
    pub payment_count: i64,
    pub usd_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceReportRow {
    pub label: String,
    pub count: i64,
    pub agreed_usd: Decimal,
    pub collected_usd: Decimal,
    pub pending_usd: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceReport {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub by_customer: Vec<ServiceReportRow>,
    pub by_type: Vec<ServiceReportRow>,
    pub by_status: Vec<ServiceReportRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommissionReportRow {
    pub worker_id: Uuid,
    pub worker_name: String,
    pub generated_usd: Decimal,
    pub settled_usd: Decimal,
    pub pending_usd: Decimal,
    pub commission_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommissionReport {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub rows: Vec<CommissionReportRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementReportRow {
    pub settlement_number: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub settlement_date: NaiveDate,
    pub currency_code: String,
    pub total_amount: Decimal,
    pub total_amount_usd: Decimal,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementReport {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub rows: Vec<SettlementReportRow>,
    pub total_usd: Decimal,
}

// ---------------------------------------------------------------------------
// Importación de Excel
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportRowStatus {
    Valid,
    Warning,
    Error,
    Imported,
    Skipped,
}

impl ImportRowStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ImportRowStatus::Valid => "valid",
            ImportRowStatus::Warning => "warning",
            ImportRowStatus::Error => "error",
            ImportRowStatus::Imported => "imported",
            ImportRowStatus::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportRowPreview {
    pub source_row_number: i64,
    pub customer_name: Option<String>,
    pub service_date: Option<NaiveDate>,
    pub note_number: Option<String>,
    pub order_number: Option<String>,
    pub description: Option<String>,
    pub payment_method: Option<String>,
    pub reference: Option<String>,
    pub amount_bs: Option<Decimal>,
    pub amount_usd: Option<Decimal>,
    pub status: ImportRowStatus,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub import_id: Uuid,
    pub file_name: String,
    pub total_rows: i64,
    pub valid_rows: i64,
    pub warning_rows: i64,
    pub error_rows: i64,
    pub headers: Vec<String>,
    pub rows: Vec<ImportRowPreview>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportConfirmRequest {
    /// Previsualización creada por `/imports/excel/preview`.
    pub import_id: Uuid,
    /// Filas a importar. Si se omite, se importan todas las filas válidas o con advertencias.
    pub row_numbers: Option<Vec<i64>>,
    #[serde(default)]
    pub create_missing_customers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub import_id: Uuid,
    pub imported_rows: i64,
    pub skipped_rows: i64,
    pub error_rows: i64,
    pub customers_created: i64,
    pub services_created: i64,
    pub payments_created: i64,
    pub rows: Vec<ImportRowPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSummary {
    pub id: Uuid,
    pub file_name: String,
    pub status: String,
    pub total_rows: i64,
    pub successful_rows: i64,
    pub warning_rows: i64,
    pub error_rows: i64,
    pub imported_by: Option<Uuid>,
    pub imported_at: DateTime<Utc>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListImportsQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------------------------------------------------------------------------
// Auditoría
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLog {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub username: Option<String>,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub action: String,
    pub before_data: Option<serde_json::Value>,
    pub after_data: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListAuditQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<Uuid>,
    pub action: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

/// Parámetros de fecha usados por los reportes.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DateRangeQuery {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}
