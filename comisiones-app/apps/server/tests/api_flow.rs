//! Pruebas de integración de la API contra PostgreSQL.
//!
//! Cada prueba crea un esquema aislado dentro de la base indicada por
//! `DATABASE_URL`, ejecuta las migraciones y lo elimina al finalizar.
//! Requiere el PostgreSQL de desarrollo en el puerto 5433.

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header::CONTENT_TYPE},
};
use chrono::{Datelike, NaiveDate, Utc};
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use servitec_server::{AppState, MIGRATOR, build_router, config::Config};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::str::FromStr;
use tower::ServiceExt;
use uuid::Uuid;

struct TestApp {
    router: Router,
    state: AppState,
    cleanup_pool: PgPool,
    schema: String,
}

fn load_dotenv() {
    static LOAD_DOTENV: std::sync::Once = std::sync::Once::new();
    LOAD_DOTENV.call_once(|| {
        dotenvy::dotenv().ok();
    });
}

impl TestApp {
    async fn boot() -> Self {
        load_dotenv();
        let base_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://postgres@127.0.0.1:5433/servitec".to_string());
        let schema = format!("servitec_test_{}", Uuid::new_v4().simple());
        let cleanup_pool = PgPoolOptions::new()
            .max_connections(1)
            .connect(&base_url)
            .await
            .expect("no se pudo conectar a PostgreSQL para preparar el esquema de prueba");
        sqlx::query(&format!("CREATE SCHEMA \"{schema}\""))
            .execute(&cleanup_pool)
            .await
            .expect("no se pudo crear el esquema de prueba");

        let schema_for_connections = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |connection, _| {
                let schema = schema_for_connections.clone();
                Box::pin(async move {
                    sqlx::query(&format!("SET search_path TO \"{schema}\""))
                        .execute(&mut *connection)
                        .await?;
                    Ok(())
                })
            })
            .connect(&base_url)
            .await
            .expect("no se pudo conectar al esquema de prueba");

        MIGRATOR
            .run(&pool)
            .await
            .expect("no se pudieron ejecutar las migraciones de prueba");
        let config = Config {
            bind: "127.0.0.1:0".to_string(),
            database_url: base_url,
            jwt_secret: "test-secret-servitec-de-integracion-0123456789".to_string(),
            access_ttl_minutes: 30,
            refresh_ttl_days: 30,
            cors_allowed_origins: Vec::new(),
            seed_admin_username: "admin".to_string(),
            seed_admin_password: "admin123".to_string(),
            seed_admin_name: "Administrador".to_string(),
            ui_dir: None,
        };
        servitec_server::repositories::users::ensure_admin(&pool, &config)
            .await
            .expect("no se pudo crear el administrador de prueba");
        let state = AppState {
            pool,
            config: std::sync::Arc::new(config),
        };
        let router = build_router(state.clone());
        Self {
            router,
            state,
            cleanup_pool,
            schema,
        }
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let request = match body {
            Some(value) => builder
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(value.to_string()))
                .expect("solicitud inválida"),
            None => builder.body(Body::empty()).expect("solicitud inválida"),
        };
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("la API no respondió");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("no se pudo leer la respuesta")
            .to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()))
        };
        (status, value)
    }

    async fn login(&self, username: &str, password: &str) -> String {
        let (status, body) = self
            .send(
                Method::POST,
                "/api/v1/auth/login",
                None,
                Some(json!({ "username": username, "password": password })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "login falló: {body}");
        body["access_token"]
            .as_str()
            .expect("respuesta de login sin access_token")
            .to_string()
    }

    async fn cleanup(self) {
        self.state.pool.close().await;
        sqlx::query(&format!("DROP SCHEMA \"{}\" CASCADE", self.schema))
            .execute(&self.cleanup_pool)
            .await
            .expect("no se pudo eliminar el esquema de prueba");
        self.cleanup_pool.close().await;
    }
}

fn today() -> String {
    Utc::now().date_naive().to_string()
}

/// Quincena actual (día 1–15 o 16–último día del mes).
fn current_fortnight() -> (String, String) {
    let current = Utc::now().date_naive();
    let (start, end) = if current.day() <= 15 {
        (
            NaiveDate::from_ymd_opt(current.year(), current.month(), 1).unwrap(),
            NaiveDate::from_ymd_opt(current.year(), current.month(), 15).unwrap(),
        )
    } else {
        let (next_year, next_month) = if current.month() == 12 {
            (current.year() + 1, 1)
        } else {
            (current.year(), current.month() + 1)
        };
        (
            NaiveDate::from_ymd_opt(current.year(), current.month(), 16).unwrap(),
            NaiveDate::from_ymd_opt(next_year, next_month, 1)
                .unwrap()
                .pred_opt()
                .unwrap(),
        )
    };
    (start.to_string(), end.to_string())
}

fn assert_amount(value: &Value, expected: &str) {
    let actual = value
        .as_str()
        .expect("importe serializado como texto")
        .parse::<Decimal>()
        .expect("importe decimal válido");
    let expected = Decimal::from_str(expected).expect("importe esperado válido");
    assert_eq!(actual, expected, "importe inesperado: {value}");
}

async fn catalog_ids(app: &TestApp, token: &str) -> (Uuid, Uuid, Uuid) {
    let (status, currencies) = app.get("/api/v1/currencies", token).await;
    assert_eq!(status, StatusCode::OK);
    let usd_id = currencies
        .as_array()
        .unwrap()
        .iter()
        .find(|currency| currency["code"] == "USD")
        .and_then(|currency| currency["id"].as_str())
        .expect("USD no encontrado")
        .to_string();
    let usd_id = Uuid::parse_str(&usd_id).unwrap();

    let (status, methods) = app.get("/api/v1/payment-methods", token).await;
    assert_eq!(status, StatusCode::OK);
    let method_id = methods
        .as_array()
        .unwrap()
        .iter()
        .find(|method| method["is_active"] == true)
        .and_then(|method| method["id"].as_str())
        .expect("método de pago no encontrado")
        .to_string();
    let method_id = Uuid::parse_str(&method_id).unwrap();

    let (status, service_types) = app.get("/api/v1/service-types", token).await;
    assert_eq!(status, StatusCode::OK);
    let type_id = service_types
        .as_array()
        .unwrap()
        .first()
        .and_then(|item| item["id"].as_str())
        .expect("tipo de servicio no encontrado")
        .to_string();
    let type_id = Uuid::parse_str(&type_id).unwrap();

    (usd_id, method_id, type_id)
}

impl TestApp {
    async fn get(&self, path: &str, token: &str) -> (StatusCode, Value) {
        self.send(Method::GET, path, Some(token), None).await
    }

    async fn post(&self, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(token), Some(body)).await
    }

    async fn create_worker(&self, token: &str, name: &str, identification: &str) -> String {
        let (status, worker) = self
            .post(
                "/api/v1/workers",
                token,
                json!({ "name": name, "identification_number": identification }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "trabajador: {worker}");
        worker["id"].as_str().unwrap().to_string()
    }
}

#[tokio::test]
async fn full_billing_flow_is_consistent_and_traceable() {
    let app = TestApp::boot().await;
    let token = app.login("admin", "admin123").await;
    let (usd_id, method_id, type_id) = catalog_ids(&app, &token).await;
    let date = today();
    let (period_start, period_end) = current_fortnight();

    let (status, customer) = app
        .post(
            "/api/v1/customers",
            &token,
            json!({ "name": "Cliente Integración", "customer_type": "person", "identification_number": "V-12345678" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "cliente: {customer}");
    let customer_id = customer["id"].as_str().unwrap();

    // Tres técnicos activos; solo uno se registra en el servicio. La comisión
    // del 50 % debe repartirse entre los tres por partes iguales.
    let worker_one = app.create_worker(&token, "Técnico Uno", "V-10000001").await;
    let worker_two = app.create_worker(&token, "Técnico Dos", "V-10000002").await;
    let worker_three = app
        .create_worker(&token, "Técnico Tres", "V-10000003")
        .await;
    let workers = vec![worker_one, worker_two, worker_three];

    let (status, service) = app
        .post(
            "/api/v1/services",
            &token,
            json!({
                "customer_id": customer_id,
                "service_type_id": type_id,
                "service_date": date,
                "description": null,
                "agreed_currency_id": usd_id,
                "worker_ids": [workers[0]],
                "items": [
                    {
                        "service_type_id": type_id,
                        "description": "Diagnóstico",
                        "quantity": "1",
                        "unit_price": "80.00"
                    },
                    {
                        "service_type_id": type_id,
                        "description": "Repuesto",
                        "quantity": "1",
                        "unit_price": "40.00"
                    }
                ],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "servicio: {service}");
    let service_id = service["id"].as_str().unwrap().to_string();
    assert_eq!(service["status"], "quote");
    assert_eq!(service["description"], "Diagnóstico");
    assert_eq!(service["items"].as_array().unwrap().len(), 2);
    assert_amount(&service["agreed_amount"], "120");
    assert_amount(&service["agreed_usd"], "120");
    assert!(service["invoice_number"].is_null());

    let (status, invoiced) = app
        .post(
            &format!("/api/v1/services/{service_id}/issue-invoice"),
            &token,
            json!({ "invoice_date": date }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "emitir factura: {invoiced}");
    assert_eq!(invoiced["status"], "in_process");
    assert!(
        invoiced["invoice_number"]
            .as_str()
            .unwrap_or_default()
            .starts_with("FAC-"),
        "número de factura inesperado: {invoiced}"
    );

    let (status, paid) = app
        .post(
            &format!("/api/v1/services/{service_id}/mark-paid"),
            &token,
            json!({
                "paid_date": date,
                "payment_method_id": method_id,
                "reference": "INT-001",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "marcar pagada: {paid}");
    assert_eq!(paid["status"], "paid");
    assert_eq!(paid["paid_date"], date);

    // Volver a marcar como pagada no duplica pagos ni comisiones.
    let (status, again) = app
        .post(
            &format!("/api/v1/services/{service_id}/mark-paid"),
            &token,
            json!({ "paid_date": date }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["status"], "paid");

    let (status, payments) = app
        .get(
            &format!("/api/v1/payments?service_id={service_id}&page_size=10"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let payment_items = payments["items"].as_array().unwrap();
    assert_eq!(payment_items.len(), 1, "pago interno: {payments}");
    assert_eq!(payment_items[0]["status"], "confirmed");
    assert_amount(&payment_items[0]["usd_equivalent"], "120");

    let (status, commissions) = app
        .get(
            &format!("/api/v1/commissions?service_id={service_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let items = commissions["items"].as_array().unwrap();
    assert_eq!(
        items.len(),
        3,
        "deben existir tres comisiones (todos los técnicos activos): {commissions}"
    );
    for item in items {
        assert_amount(&item["amount_usd"], "20");
        assert_amount(&item["pending_usd"], "20");
        assert_eq!(item["status"], "generated");
    }

    let (status, preview) = app
        .get(
            &format!(
                "/api/v1/settlements/preview?period_start={period_start}&period_end={period_end}"
            ),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "preview: {preview}");
    assert_amount(&preview["total_usd"], "60");
    assert_eq!(preview["commission_count"], 3);
    assert_eq!(preview["workers"].as_array().unwrap().len(), 3);

    let (status, settlement) = app
        .post(
            "/api/v1/settlements",
            &token,
            json!({ "period_start": period_start, "period_end": period_end }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "liquidación: {settlement}");
    let settlement_id = settlement["id"].as_str().unwrap().to_string();
    assert_eq!(settlement["status"], "quoted");
    assert_amount(&settlement["total_amount_usd"], "60");
    assert_eq!(settlement["details"].as_array().unwrap().len(), 3);

    // No puede existir más de una liquidación vigente por quincena.
    let (status, duplicate) = app
        .post(
            "/api/v1/settlements",
            &token,
            json!({ "period_start": period_start, "period_end": period_end }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "duplicado: {duplicate}");

    let (status, paid_settlement) = app
        .post(
            &format!("/api/v1/settlements/{settlement_id}/pay"),
            &token,
            json!({
                "paid_date": period_end,
                "payment_method_id": method_id,
                "reference": "LIQ-001",
            }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "pagar liquidación: {paid_settlement}"
    );
    assert_eq!(paid_settlement["status"], "paid");
    assert_eq!(paid_settlement["paid_date"], period_end);

    let (status, settled) = app
        .get(
            &format!("/api/v1/commissions?service_id={service_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for item in settled["items"].as_array().unwrap() {
        assert_eq!(item["status"], "settled");
        assert_amount(&item["pending_usd"], "0");
    }

    // Una factura cuyas comisiones ya fueron pagadas no puede revertirse.
    let (status, blocked) = app
        .post(
            &format!("/api/v1/services/{service_id}/reopen"),
            &token,
            json!({}),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "reversión bloqueada: {blocked}"
    );

    // Una liquidación pagada no puede anularse.
    let (status, void_blocked) = app
        .post(
            &format!("/api/v1/settlements/{settlement_id}/void"),
            &token,
            json!({ "reason": "Intento de anulación" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "anulación bloqueada: {void_blocked}"
    );

    let (status, dashboard) = app
        .get(
            &format!("/api/v1/reports/dashboard?from={period_start}&to={period_end}"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_amount(&dashboard["total_collected_usd"], "120");
    assert_amount(&dashboard["commissions_generated_usd"], "60");
    assert_amount(&dashboard["commissions_pending_usd"], "0");
    assert_amount(&dashboard["settlements_paid_usd"], "60");

    // Factura pagada cuyas comisiones aún no están liquidadas: la reversión
    // libera pagos y comisiones y devuelve el documento a "en proceso".
    let (status, second_service) = app
        .post(
            "/api/v1/services",
            &token,
            json!({
                "customer_id": customer_id,
                "service_type_id": type_id,
                "service_date": date,
                "description": "Servicio reversible",
                "agreed_currency_id": usd_id,
                "worker_ids": [workers[1]],
                "items": [{
                    "service_type_id": type_id,
                    "description": "Servicio reversible",
                    "quantity": "1",
                    "unit_price": "60.00"
                }],
            }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "segundo servicio: {second_service}"
    );
    let second_id = second_service["id"].as_str().unwrap().to_string();
    let (status, _) = app
        .post(
            &format!("/api/v1/services/{second_id}/issue-invoice"),
            &token,
            json!({ "invoice_date": date }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = app
        .post(
            &format!("/api/v1/services/{second_id}/mark-paid"),
            &token,
            json!({ "paid_date": date }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, reopened) = app
        .post(
            &format!("/api/v1/services/{second_id}/reopen"),
            &token,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "revertir factura: {reopened}");
    assert_eq!(reopened["status"], "in_process");
    assert!(reopened["paid_date"].is_null());

    let (status, reversed) = app
        .get(
            &format!("/api/v1/commissions?service_id={second_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let reversed_items = reversed["items"].as_array().unwrap();
    assert_eq!(reversed_items.len(), 3);
    for item in reversed_items {
        assert_eq!(item["status"], "reversed");
        assert_amount(&item["pending_usd"], "0");
    }

    let (status, second_payments) = app
        .get(
            &format!("/api/v1/payments?service_id={second_id}&page_size=10"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let second_payment_items = second_payments["items"].as_array().unwrap();
    assert_eq!(second_payment_items.len(), 1);
    assert_eq!(second_payment_items[0]["status"], "voided");

    let (status, audit) = app.get("/api/v1/audit-logs?page_size=100", &token).await;
    assert_eq!(status, StatusCode::OK);
    let actions: Vec<&str> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["action"].as_str())
        .collect();
    assert!(actions.contains(&"issue_invoice"));
    assert!(actions.contains(&"mark_paid"));
    assert!(actions.contains(&"reopen"));

    app.cleanup().await;
}

#[tokio::test]
async fn customer_requires_identification_number() {
    let app = TestApp::boot().await;
    let token = app.login("admin", "admin123").await;

    for identification_number in [None, Some("   ")] {
        let mut body = json!({ "name": "Cliente sin identificación" });
        if let Some(value) = identification_number {
            body["identification_number"] = json!(value);
        }
        let (status, error) = app.post("/api/v1/customers", &token, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"], "La cédula o RIF es obligatorio");
    }

    for (name, customer_type, identification_number) in [
        ("Persona", "person", "V-12345678"),
        ("Empresa", "company", "J-12345678-9"),
    ] {
        let (status, customer) = app
            .post(
                "/api/v1/customers",
                &token,
                json!({
                    "name": name,
                    "customer_type": customer_type,
                    "identification_number": identification_number,
                }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "cliente: {customer}");
        assert_eq!(customer["identification_number"], identification_number);

        let (status, error) = app
            .send(
                Method::PATCH,
                &format!("/api/v1/customers/{}", customer["id"].as_str().unwrap()),
                Some(&token),
                Some(json!({ "identification_number": " " })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"], "La cédula o RIF es obligatorio");
    }

    app.cleanup().await;
}

#[tokio::test]
async fn worker_requires_unique_identification_number() {
    let app = TestApp::boot().await;
    let token = app.login("admin", "admin123").await;

    for identification_number in [None, Some("   ")] {
        let mut body = json!({ "name": "Técnico sin cédula" });
        if let Some(value) = identification_number {
            body["identification_number"] = json!(value);
        }
        let (status, error) = app.post("/api/v1/workers", &token, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"], "La cédula del trabajador es obligatoria");
    }

    let (status, worker) = app
        .post(
            "/api/v1/workers",
            &token,
            json!({ "name": "Técnico con cédula", "identification_number": "V-55555555" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "trabajador: {worker}");
    assert_eq!(worker["identification_number"], "V-55555555");

    // La cédula es única sin distinguir mayúsculas ni espacios sobrantes.
    let (status, duplicate) = app
        .post(
            "/api/v1/workers",
            &token,
            json!({ "name": "Duplicado", "identification_number": " v-55555555 " }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "duplicado: {duplicate}");

    let (status, second) = app
        .post(
            "/api/v1/workers",
            &token,
            json!({ "name": "Segundo técnico", "identification_number": "V-66666666" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let second_id = second["id"].as_str().unwrap();

    let (status, update) = app
        .send(
            Method::PATCH,
            &format!("/api/v1/workers/{second_id}"),
            Some(&token),
            Some(json!({ "identification_number": "V-55555555" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "edición duplicada: {update}");

    app.cleanup().await;
}

#[tokio::test]
async fn roles_are_enforced_on_the_server() {
    let app = TestApp::boot().await;
    let admin = app.login("admin", "admin123").await;

    for (username, role) in [
        ("operador", "operator"),
        ("finanzas", "finance"),
        ("consulta", "viewer"),
    ] {
        let (status, user) = app
            .post(
                "/api/v1/users",
                &admin,
                json!({
                    "username": username,
                    "password": "clave123",
                    "full_name": username,
                    "role": role,
                }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "usuario {username}: {user}");
    }

    let operator = app.login("operador", "clave123").await;
    let finance = app.login("finanzas", "clave123").await;
    let viewer = app.login("consulta", "clave123").await;

    // Operador: puede crear clientes, pero no tasas ni usuarios.
    let (status, _) = app
        .post(
            "/api/v1/customers",
            &operator,
            json!({ "name": "Cliente Operador", "identification_number": "V-11111111" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = app
        .post(
            "/api/v1/exchange-rates",
            &operator,
            json!({
                "source_currency_id": Uuid::new_v4(),
                "target_currency_id": Uuid::new_v4(),
                "rate": "1",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = app.get("/api/v1/users", &operator).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Finanzas: puede consultar usuarios? No; solo administración.
    let (status, _) = app.get("/api/v1/users", &finance).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = app.get("/api/v1/audit-logs", &finance).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Consulta: solo lectura.
    let (status, _) = app
        .post(
            "/api/v1/customers",
            &viewer,
            json!({ "name": "Cliente Consulta", "identification_number": "V-22222222" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = app.get("/api/v1/customers", &viewer).await;
    assert_eq!(status, StatusCode::OK);

    app.cleanup().await;
}

#[tokio::test]
async fn concurrent_mark_paid_does_not_duplicate_commissions() {
    let app = TestApp::boot().await;
    let token = app.login("admin", "admin123").await;
    let (usd_id, _method_id, type_id) = catalog_ids(&app, &token).await;
    let date = today();

    let (status, customer) = app
        .post(
            "/api/v1/customers",
            &token,
            json!({ "name": "Cliente Concurrencia", "identification_number": "V-33333333" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "cliente: {customer}");
    let worker = app
        .create_worker(&token, "Técnico Concurrencia", "V-44444444")
        .await;
    let (status, service) = app
        .post(
            "/api/v1/services",
            &token,
            json!({
                "customer_id": customer["id"],
                "service_type_id": type_id,
                "service_date": date,
                "description": "Servicio concurrente",
                "agreed_currency_id": usd_id,
                "worker_ids": [worker],
                "items": [{
                    "service_type_id": type_id,
                    "description": "Servicio concurrente",
                    "quantity": "1",
                    "unit_price": "40.00"
                }],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "servicio: {service}");
    let service_id = service["id"].as_str().unwrap().to_string();
    let (status, _) = app
        .post(
            &format!("/api/v1/services/{service_id}/issue-invoice"),
            &token,
            json!({ "invoice_date": date }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let path = format!("/api/v1/services/{service_id}/mark-paid");
    let (first, second) = tokio::join!(
        app.post(&path, &token, json!({ "paid_date": date })),
        app.post(&path, &token, json!({ "paid_date": date })),
    );
    assert_eq!(first.0, StatusCode::OK, "primer pago: {}", first.1);
    assert_eq!(second.0, StatusCode::OK, "segundo pago: {}", second.1);

    let (status, commissions) = app
        .get(
            &format!("/api/v1/commissions?service_id={service_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let items = commissions["items"].as_array().unwrap();
    assert_eq!(
        items.len(),
        1,
        "no deben duplicarse comisiones: {commissions}"
    );
    assert_amount(&items[0]["amount_usd"], "20");
    assert_amount(&items[0]["pending_usd"], "20");

    let (status, payments) = app
        .get(
            &format!("/api/v1/payments?service_id={service_id}&page_size=10"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        payments["items"].as_array().unwrap().len(),
        1,
        "no deben duplicarse pagos internos: {payments}"
    );

    app.cleanup().await;
}
