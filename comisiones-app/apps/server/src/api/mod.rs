use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header::CONTENT_TYPE},
    response::IntoResponse,
    routing::{delete, get, patch, post},
};
use serde_json::json;
use servitec_contracts::*;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{self, AuthUser},
    error::{ApiError, ApiResult},
    repositories::{
        audit, catalog, commissions, customers, payments, reports, services, settlements, users,
        workers,
    },
    services::excel,
};

pub fn router() -> Router<AppState> {
    let v1 = Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/users", get(list_users).post(create_user))
        .route("/users/{id}", get(get_user).patch(update_user))
        .route("/customers", get(list_customers).post(create_customer))
        .route("/customers/{id}", get(get_customer).patch(update_customer))
        .route("/workers", get(list_workers).post(create_worker))
        .route("/workers/{id}", get(get_worker).patch(update_worker))
        .route("/workers/{id}/commissions", get(worker_commissions))
        .route(
            "/workers/{id}/commission-balance",
            get(worker_commission_balance),
        )
        .route(
            "/service-types",
            get(list_service_types).post(create_service_type),
        )
        .route("/service-types/{id}", patch(update_service_type))
        .route("/currencies", get(list_currencies))
        .route(
            "/exchange-rates",
            get(list_exchange_rates).post(create_exchange_rate),
        )
        .route(
            "/payment-methods",
            get(list_payment_methods).post(create_payment_method),
        )
        .route("/services", get(list_services).post(create_service))
        .route("/services/{id}", get(get_service).patch(update_service))
        .route("/services/{id}/workers", post(assign_worker))
        .route(
            "/services/{id}/workers/{worker_id}",
            delete(unassign_worker),
        )
        .route("/services/{id}/issue-invoice", post(issue_invoice))
        .route("/services/{id}/mark-paid", post(mark_service_paid))
        .route("/services/{id}/reopen", post(reopen_service))
        .route("/payments", get(list_payments).post(create_payment))
        .route("/payments/{id}", get(get_payment))
        .route("/payments/{id}/applications", post(add_payment_application))
        .route("/payments/{id}/confirm", post(confirm_payment))
        .route("/payments/{id}/void", post(void_payment))
        .route("/commissions", get(list_commissions))
        .route("/commissions/balances", get(list_commission_balances))
        .route("/commissions/{id}", get(get_commission))
        .route(
            "/settlements",
            get(list_settlements).post(create_settlement),
        )
        .route("/settlements/preview", get(preview_settlement))
        .route("/settlements/{id}", get(get_settlement))
        .route("/settlements/{id}/pay", post(pay_settlement))
        .route("/settlements/{id}/void", post(void_settlement))
        .route("/reports/dashboard", get(dashboard))
        .route("/reports/revenue", get(revenue_report))
        .route("/reports/services", get(services_report))
        .route("/reports/commissions", get(commissions_report))
        .route("/reports/settlements", get(settlements_report))
        .route("/imports", get(list_imports))
        .route("/imports/excel/preview", post(import_preview))
        .route("/imports/excel/confirm", post(import_confirm))
        .route("/audit-logs", get(list_audit))
        .route("/health", get(health));
    Router::new().nest("/api/v1", v1)
}

async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok", "service": "servitec", "version": env!("CARGO_PKG_VERSION") }))
}

// ---------------------------------------------------------------------------
// Autenticación y usuarios
// ---------------------------------------------------------------------------

async fn login(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> ApiResult<Json<TokenResponse>> {
    Ok(Json(
        auth::login(&state, &request.username, &request.password).await?,
    ))
}

async fn refresh(
    State(state): State<AppState>,
    Json(request): Json<RefreshRequest>,
) -> ApiResult<Json<TokenResponse>> {
    Ok(Json(auth::refresh(&state, &request).await?))
}

async fn logout(
    State(state): State<AppState>,
    Json(request): Json<RefreshRequest>,
) -> ApiResult<StatusCode> {
    auth::logout(&state.pool, &request).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn me(State(state): State<AppState>, auth: AuthUser) -> ApiResult<Json<User>> {
    Ok(Json(auth::me(&state.pool, &auth).await?))
}

async fn list_users(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListUsersQuery>,
) -> ApiResult<Json<Page<User>>> {
    auth.require_admin()?;
    Ok(Json(users::list(&state.pool, &query).await?))
}

async fn get_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<User>> {
    auth.require_admin()?;
    Ok(Json(users::get(&state.pool, id).await?))
}

async fn create_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateUserRequest>,
) -> ApiResult<(StatusCode, Json<User>)> {
    auth.require_admin()?;
    let user = users::create(&state.pool, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "user",
        Some(user.id),
        "create",
        None,
        Some(serde_json::to_value(&user).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(user)))
}

async fn update_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateUserRequest>,
) -> ApiResult<Json<User>> {
    auth.require_admin()?;
    let before = users::get(&state.pool, id).await?;
    let after = users::update(&state.pool, id, &request).await?;
    users::log_user_update(&state.pool, &auth, &before, &after).await?;
    Ok(Json(after))
}

// ---------------------------------------------------------------------------
// Clientes y trabajadores
// ---------------------------------------------------------------------------

async fn list_customers(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListCustomersQuery>,
) -> ApiResult<Json<Page<Customer>>> {
    Ok(Json(customers::list(&state.pool, &query).await?))
}

async fn get_customer(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Customer>> {
    Ok(Json(customers::get(&state.pool, id).await?))
}

async fn create_customer(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateCustomerRequest>,
) -> ApiResult<(StatusCode, Json<Customer>)> {
    auth.require_write()?;
    let customer = customers::create(&state.pool, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "customer",
        Some(customer.id),
        "create",
        None,
        Some(serde_json::to_value(&customer).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(customer)))
}

async fn update_customer(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateCustomerRequest>,
) -> ApiResult<Json<Customer>> {
    auth.require_write()?;
    let before = customers::get(&state.pool, id).await?;
    let after = customers::update(&state.pool, id, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "customer",
        Some(id),
        "update",
        Some(serde_json::to_value(&before).unwrap_or_default()),
        Some(serde_json::to_value(&after).unwrap_or_default()),
    )
    .await?;
    Ok(Json(after))
}

async fn list_workers(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListWorkersQuery>,
) -> ApiResult<Json<Page<Worker>>> {
    Ok(Json(workers::list(&state.pool, &query).await?))
}

async fn get_worker(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Worker>> {
    Ok(Json(workers::get(&state.pool, id).await?))
}

async fn create_worker(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateWorkerRequest>,
) -> ApiResult<(StatusCode, Json<Worker>)> {
    auth.require_write()?;
    let worker = workers::create(&state.pool, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "worker",
        Some(worker.id),
        "create",
        None,
        Some(serde_json::to_value(&worker).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(worker)))
}

async fn update_worker(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateWorkerRequest>,
) -> ApiResult<Json<Worker>> {
    auth.require_write()?;
    let before = workers::get(&state.pool, id).await?;
    let after = workers::update(&state.pool, id, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "worker",
        Some(id),
        "update",
        Some(serde_json::to_value(&before).unwrap_or_default()),
        Some(serde_json::to_value(&after).unwrap_or_default()),
    )
    .await?;
    Ok(Json(after))
}

async fn worker_commissions(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(mut query): Query<ListCommissionsQuery>,
) -> ApiResult<Json<Page<Commission>>> {
    query.worker_id = Some(id);
    Ok(Json(commissions::list(&state.pool, &query).await?))
}

async fn worker_commission_balance(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CommissionBalance>> {
    let balances = commissions::balances(&state.pool, Some(id)).await?;
    balances
        .into_iter()
        .next()
        .map(Json)
        .ok_or_else(|| ApiError::not_found("Trabajador no encontrado"))
}

// ---------------------------------------------------------------------------
// Catálogo, monedas, tasas y métodos de pago
// ---------------------------------------------------------------------------

async fn list_service_types(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListServiceTypesQuery>,
) -> ApiResult<Json<Vec<ServiceType>>> {
    Ok(Json(
        catalog::list_service_types(&state.pool, &query).await?,
    ))
}

async fn create_service_type(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateServiceTypeRequest>,
) -> ApiResult<(StatusCode, Json<ServiceType>)> {
    auth.require_write()?;
    let service_type = catalog::create_service_type(&state.pool, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "service_type",
        Some(service_type.id),
        "create",
        None,
        Some(serde_json::to_value(&service_type).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(service_type)))
}

async fn update_service_type(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateServiceTypeRequest>,
) -> ApiResult<Json<ServiceType>> {
    auth.require_write()?;
    let before = catalog::get_service_type(&state.pool, id).await?;
    let after = catalog::update_service_type(&state.pool, id, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "service_type",
        Some(id),
        "update",
        Some(serde_json::to_value(&before).unwrap_or_default()),
        Some(serde_json::to_value(&after).unwrap_or_default()),
    )
    .await?;
    Ok(Json(after))
}

async fn list_currencies(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> ApiResult<Json<Vec<Currency>>> {
    Ok(Json(catalog::list_currencies(&state.pool).await?))
}

async fn list_exchange_rates(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> ApiResult<Json<Vec<ExchangeRate>>> {
    Ok(Json(catalog::list_exchange_rates(&state.pool, 100).await?))
}

async fn create_exchange_rate(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateExchangeRateRequest>,
) -> ApiResult<(StatusCode, Json<ExchangeRate>)> {
    auth.require_finance()?;
    let rate = catalog::create_exchange_rate(&state.pool, &request, auth.id).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "exchange_rate",
        Some(rate.id),
        "create",
        None,
        Some(serde_json::to_value(&rate).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(rate)))
}

async fn list_payment_methods(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> ApiResult<Json<Vec<PaymentMethod>>> {
    Ok(Json(catalog::list_payment_methods(&state.pool).await?))
}

async fn create_payment_method(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreatePaymentMethodRequest>,
) -> ApiResult<(StatusCode, Json<PaymentMethod>)> {
    auth.require_write()?;
    let method = catalog::create_payment_method(&state.pool, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "payment_method",
        Some(method.id),
        "create",
        None,
        Some(serde_json::to_value(&method).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(method)))
}

// ---------------------------------------------------------------------------
// Servicios
// ---------------------------------------------------------------------------

async fn list_services(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListServicesQuery>,
) -> ApiResult<Json<Page<Service>>> {
    Ok(Json(services::list(&state.pool, &query).await?))
}

async fn get_service(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Service>> {
    Ok(Json(services::get(&state.pool, id).await?))
}

async fn create_service(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateServiceRequest>,
) -> ApiResult<(StatusCode, Json<Service>)> {
    auth.require_write()?;
    let service = services::create(&state.pool, &request, auth.id).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "service",
        Some(service.id),
        "create",
        None,
        Some(serde_json::to_value(&service).unwrap_or_default()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(service)))
}

async fn update_service(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateServiceRequest>,
) -> ApiResult<Json<Service>> {
    auth.require_write()?;
    let before = services::get(&state.pool, id).await?;
    let after = services::update(&state.pool, id, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "service",
        Some(id),
        "update",
        Some(serde_json::to_value(&before).unwrap_or_default()),
        Some(serde_json::to_value(&after).unwrap_or_default()),
    )
    .await?;
    Ok(Json(after))
}

async fn assign_worker(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<AssignWorkerRequest>,
) -> ApiResult<Json<Service>> {
    auth.require_write()?;
    let service = services::assign_worker(&state.pool, id, request.worker_id).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "service_worker",
        Some(id),
        "assign",
        None,
        Some(json!({ "worker_id": request.worker_id })),
    )
    .await?;
    Ok(Json(service))
}

async fn unassign_worker(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, worker_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Service>> {
    auth.require_write()?;
    let service = services::unassign_worker(&state.pool, id, worker_id).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "service_worker",
        Some(id),
        "unassign",
        Some(json!({ "worker_id": worker_id })),
        None,
    )
    .await?;
    Ok(Json(service))
}

async fn issue_invoice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<IssueInvoiceRequest>,
) -> ApiResult<Json<Service>> {
    auth.require_write()?;
    let before = services::get(&state.pool, id).await?;
    let service = services::issue_invoice(&state.pool, id, &request).await?;
    if before.status != service.status {
        audit::log(
            &state.pool,
            Some(auth.id),
            "service",
            Some(id),
            "issue_invoice",
            Some(serde_json::to_value(&before).unwrap_or_default()),
            Some(serde_json::to_value(&service).unwrap_or_default()),
        )
        .await?;
    }
    Ok(Json(service))
}

async fn mark_service_paid(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(request): Json<MarkServicePaidRequest>,
) -> ApiResult<Json<Service>> {
    auth.require_finance()?;
    let scope = "services.mark_paid";
    let idempotency_key = header_value(&headers, "Idempotency-Key");
    if let Some(key) = &idempotency_key {
        if let Some(response) = load_idempotent(&state, scope, key).await? {
            return Ok(Json(response));
        }
    }
    let before = services::get(&state.pool, id).await?;
    let service = services::mark_paid(&state.pool, id, &request, auth.id).await?;
    if before.status != service.status {
        audit::log(
            &state.pool,
            Some(auth.id),
            "service",
            Some(id),
            "mark_paid",
            Some(serde_json::to_value(&before).unwrap_or_default()),
            Some(serde_json::to_value(&service).unwrap_or_default()),
        )
        .await?;
    }
    if let Some(key) = &idempotency_key {
        store_idempotent(&state, scope, key, auth.id, &service).await?;
    }
    Ok(Json(service))
}

async fn reopen_service(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Service>> {
    auth.require_finance()?;
    let before = services::get(&state.pool, id).await?;
    let service = services::reopen(&state.pool, id, auth.id).await?;
    if before.status != service.status {
        audit::log(
            &state.pool,
            Some(auth.id),
            "service",
            Some(id),
            "reopen",
            Some(serde_json::to_value(&before).unwrap_or_default()),
            Some(serde_json::to_value(&service).unwrap_or_default()),
        )
        .await?;
    }
    Ok(Json(service))
}

// ---------------------------------------------------------------------------
// Pagos
// ---------------------------------------------------------------------------

async fn list_payments(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListPaymentsQuery>,
) -> ApiResult<Json<Page<Payment>>> {
    Ok(Json(payments::list(&state.pool, &query).await?))
}

async fn get_payment(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Payment>> {
    Ok(Json(payments::get(&state.pool, id).await?))
}

async fn create_payment(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreatePaymentRequest>,
) -> ApiResult<(StatusCode, Json<Payment>)> {
    auth.require_write()?;
    let payment = payments::create(&state.pool, &request, auth.id).await?;
    Ok((StatusCode::CREATED, Json(payment)))
}

async fn add_payment_application(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<CreatePaymentApplicationRequest>,
) -> ApiResult<Json<Payment>> {
    auth.require_write()?;
    let payment = payments::add_application(&state.pool, id, &request).await?;
    audit::log(
        &state.pool,
        Some(auth.id),
        "payment",
        Some(id),
        "add_application",
        None,
        Some(
            json!({ "service_id": request.service_id, "amount": request.applied_original_amount }),
        ),
    )
    .await?;
    Ok(Json(payment))
}

async fn confirm_payment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Json<Payment>> {
    auth.require_finance()?;
    let scope = "payments.confirm";
    let idempotency_key = header_value(&headers, "Idempotency-Key");
    if let Some(key) = &idempotency_key {
        if let Some(response) = load_idempotent(&state, scope, key).await? {
            return Ok(Json(response));
        }
    }
    let payment = payments::confirm(&state.pool, id, auth.id).await?;
    if let Some(key) = &idempotency_key {
        store_idempotent(&state, scope, key, auth.id, &payment).await?;
    }
    Ok(Json(payment))
}

async fn void_payment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<VoidRequest>,
) -> ApiResult<Json<Payment>> {
    auth.require_finance()?;
    Ok(Json(
        payments::void(&state.pool, id, auth.id, &request.reason).await?,
    ))
}

// ---------------------------------------------------------------------------
// Comisiones
// ---------------------------------------------------------------------------

async fn list_commissions(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListCommissionsQuery>,
) -> ApiResult<Json<Page<Commission>>> {
    Ok(Json(commissions::list(&state.pool, &query).await?))
}

async fn get_commission(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Commission>> {
    Ok(Json(commissions::get(&state.pool, id).await?))
}

async fn list_commission_balances(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> ApiResult<Json<Vec<CommissionBalance>>> {
    Ok(Json(commissions::balances(&state.pool, None).await?))
}

// ---------------------------------------------------------------------------
// Liquidaciones
// ---------------------------------------------------------------------------

async fn list_settlements(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<ListSettlementsQuery>,
) -> ApiResult<Json<Page<Settlement>>> {
    Ok(Json(settlements::list(&state.pool, &query).await?))
}

async fn get_settlement(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Settlement>> {
    Ok(Json(settlements::get(&state.pool, id).await?))
}

async fn create_settlement(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<CreateSettlementRequest>,
) -> ApiResult<(StatusCode, Json<Settlement>)> {
    auth.require_finance()?;
    let settlement = settlements::create(&state.pool, &request, auth.id).await?;
    Ok((StatusCode::CREATED, Json(settlement)))
}

async fn preview_settlement(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<SettlementPreviewQuery>,
) -> ApiResult<Json<SettlementPreview>> {
    Ok(Json(
        settlements::preview(&state.pool, query.period_start, query.period_end).await?,
    ))
}

#[derive(Debug, Clone, serde::Deserialize)]
struct SettlementPreviewQuery {
    period_start: chrono::NaiveDate,
    period_end: chrono::NaiveDate,
}

async fn pay_settlement(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(request): Json<PaySettlementRequest>,
) -> ApiResult<Json<Settlement>> {
    auth.require_finance()?;
    let scope = "settlements.pay";
    let idempotency_key = header_value(&headers, "Idempotency-Key");
    if let Some(key) = &idempotency_key {
        if let Some(response) = load_idempotent(&state, scope, key).await? {
            return Ok(Json(response));
        }
    }
    let settlement = settlements::pay(&state.pool, id, &request, auth.id).await?;
    if let Some(key) = &idempotency_key {
        store_idempotent(&state, scope, key, auth.id, &settlement).await?;
    }
    Ok(Json(settlement))
}

async fn void_settlement(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(request): Json<VoidRequest>,
) -> ApiResult<Json<Settlement>> {
    auth.require_finance()?;
    Ok(Json(
        settlements::void(&state.pool, id, auth.id, &request.reason).await?,
    ))
}

// ---------------------------------------------------------------------------
// Reportes
// ---------------------------------------------------------------------------

async fn dashboard(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<DateRangeQuery>,
) -> ApiResult<Json<DashboardReport>> {
    Ok(Json(reports::dashboard(&state.pool, &query).await?))
}

async fn revenue_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<DateRangeQuery>,
) -> ApiResult<Json<RevenueReport>> {
    Ok(Json(reports::revenue(&state.pool, &query).await?))
}

async fn services_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<DateRangeQuery>,
) -> ApiResult<Json<ServiceReport>> {
    Ok(Json(reports::services(&state.pool, &query).await?))
}

async fn commissions_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<DateRangeQuery>,
) -> ApiResult<Json<CommissionReport>> {
    Ok(Json(reports::commissions(&state.pool, &query).await?))
}

async fn settlements_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<DateRangeQuery>,
) -> ApiResult<Json<SettlementReport>> {
    Ok(Json(reports::settlements(&state.pool, &query).await?))
}

// ---------------------------------------------------------------------------
// Importación Excel
// ---------------------------------------------------------------------------

async fn import_preview(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: axum::extract::Multipart,
) -> ApiResult<Json<ImportPreview>> {
    auth.require_write()?;
    let mut file_name = String::from("import.xlsx");
    let mut bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| ApiError::bad_request(format!("Archivo inválido: {error}")))?
    {
        if let Some(name) = field.file_name() {
            file_name = name.to_string();
        }
        let content_type = field.content_type().map(str::to_string);
        if content_type
            .as_deref()
            .map(|value| value.contains("multipart"))
            .unwrap_or(false)
        {
            continue;
        }
        let data = field.bytes().await.map_err(|error| {
            ApiError::bad_request(format!("No se pudo leer el archivo: {error}"))
        })?;
        if !data.is_empty() {
            bytes = Some(data.to_vec());
        }
    }
    let bytes = bytes.ok_or_else(|| {
        ApiError::bad_request("Debe adjuntar un archivo Excel en el campo 'file'")
    })?;
    Ok(Json(
        excel::preview(&state.pool, auth.id, &file_name, bytes).await?,
    ))
}

async fn import_confirm(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(request): Json<ImportConfirmRequest>,
) -> ApiResult<Json<ImportResult>> {
    auth.require_write()?;
    Ok(Json(excel::confirm(&state.pool, auth.id, &request).await?))
}

async fn list_imports(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListImportsQuery>,
) -> ApiResult<Json<Page<ImportSummary>>> {
    auth.require_finance()?;
    Ok(Json(excel::list_imports(&state.pool, &query).await?))
}

// ---------------------------------------------------------------------------
// Auditoría
// ---------------------------------------------------------------------------

async fn list_audit(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListAuditQuery>,
) -> ApiResult<Json<Page<AuditLog>>> {
    auth.require_admin()?;
    Ok(Json(audit::list(&state.pool, &query).await?))
}

// ---------------------------------------------------------------------------
// Idempotencia
// ---------------------------------------------------------------------------

fn header_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

async fn load_idempotent<T: serde::de::DeserializeOwned>(
    state: &AppState,
    scope: &str,
    key: &str,
) -> ApiResult<Option<T>> {
    let stored: Option<serde_json::Value> =
        sqlx::query_scalar("SELECT response FROM idempotency_keys WHERE scope = $1 AND key = $2")
            .bind(scope)
            .bind(key)
            .fetch_optional(&state.pool)
            .await?;
    match stored {
        Some(value) => serde_json::from_value(value).map(Some).map_err(|error| {
            ApiError::internal(format!("Respuesta idempotente inválida: {error}"))
        }),
        None => Ok(None),
    }
}

async fn store_idempotent<T: serde::Serialize>(
    state: &AppState,
    scope: &str,
    key: &str,
    user_id: Uuid,
    payload: &T,
) -> ApiResult<()> {
    let value = serde_json::to_value(payload)
        .map_err(|error| ApiError::internal(format!("No se pudo guardar la respuesta: {error}")))?;
    sqlx::query(
        "INSERT INTO idempotency_keys (scope, key, user_id, response) VALUES ($1, $2, $3, $4)
         ON CONFLICT (scope, key) DO NOTHING",
    )
    .bind(scope)
    .bind(key)
    .bind(user_id)
    .bind(value)
    .execute(&state.pool)
    .await?;
    Ok(())
}

#[allow(dead_code)]
fn _unused(_: &HeaderMap, _: StatusCode, _: &str) {
    let _ = CONTENT_TYPE;
}
