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
use chrono::Utc;
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use servitec_server::{AppState, MIGRATOR, build_router, config::Config};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::io::{Cursor, Write};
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
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                Value::String(String::from_utf8_lossy(&bytes).to_string())
            })
        };
        (status, value)
    }

    async fn send_raw(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        content_type: &str,
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(CONTENT_TYPE, content_type);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let request = builder.body(Body::from(body)).expect("solicitud inválida");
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
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                Value::String(String::from_utf8_lossy(&bytes).to_string())
            })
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
    let (status, currencies) = app
        .get("/api/v1/currencies", token)
        .await;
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
}

#[tokio::test]
async fn full_billing_flow_is_consistent_and_traceable() {
    let app = TestApp::boot().await;
    let token = app.login("admin", "admin123").await;
    let (usd_id, method_id, type_id) = catalog_ids(&app, &token).await;
    let date = today();

    let (status, customer) = app
        .post(
            "/api/v1/customers",
            &token,
            json!({ "name": "Cliente Integración", "customer_type": "person", "identification_number": "V-12345678" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "cliente: {customer}");
    let customer_id = customer["id"].as_str().unwrap();

    let mut workers = Vec::new();
    for name in ["Técnico Uno", "Técnico Dos"] {
        let (status, worker) = app
            .post("/api/v1/workers", &token, json!({ "name": name }))
            .await;
        assert_eq!(status, StatusCode::CREATED, "trabajador: {worker}");
        workers.push(worker["id"].as_str().unwrap().to_string());
    }

    let (status, service) = app
        .post(
            "/api/v1/services",
            &token,
            json!({
                "customer_id": customer_id,
                "service_type_id": type_id,
                "service_date": date,
                "description": "Servicio de integración",
                "agreed_amount": "100.00",
                "agreed_currency_id": usd_id,
                "status": "finished",
                "worker_ids": workers,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "servicio: {service}");
    let service_id = service["id"].as_str().unwrap().to_string();
    assert_eq!(service["workers"].as_array().unwrap().len(), 2);

    let (status, payment) = app
        .post(
            "/api/v1/payments",
            &token,
            json!({
                "payment_date": date,
                "payment_method_id": method_id,
                "currency_id": usd_id,
                "original_amount": "100.00",
                "reference": "INT-001",
                "applications": [{
                    "service_id": service_id,
                    "applied_original_amount": "100.00",
                }],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "pago: {payment}");
    let payment_id = payment["id"].as_str().unwrap().to_string();
    assert_eq!(payment["status"], "pending");

    let (status, confirmed) = app
        .post(&format!("/api/v1/payments/{payment_id}/confirm"), &token, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "confirmación: {confirmed}");
    assert_eq!(confirmed["status"], "confirmed");
    assert_amount(&confirmed["usd_equivalent"], "100");

    // Volver a confirmar el mismo pago no duplica comisiones ni movimientos.
    let (status, again) = app
        .post(&format!("/api/v1/payments/{payment_id}/confirm"), &token, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["id"], confirmed["id"]);

    let (status, commissions) = app
        .get(
            &format!("/api/v1/commissions?service_id={service_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let items = commissions["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "deben existir dos comisiones: {commissions}");
    let mut commission_ids = Vec::new();
    for item in items {
        assert_amount(&item["amount_usd"], "25");
        assert_amount(&item["pending_usd"], "25");
        assert_eq!(item["status"], "generated");
        commission_ids.push(item["id"].as_str().unwrap().to_string());
    }

    // Liquidación total de uno de los trabajadores.
    let first_worker_id = workers[0].clone();
    let first_commission_id = items
        .iter()
        .find(|item| item["worker_id"] == first_worker_id.as_str())
        .and_then(|item| item["id"].as_str())
        .unwrap()
        .to_string();
    let (status, settlement) = app
        .post(
            "/api/v1/settlements",
            &token,
            json!({
                "worker_id": first_worker_id,
                "settlement_date": date,
                "currency_id": usd_id,
                "total_amount": "25.00",
                "payment_method_id": method_id,
                "details": [{
                    "commission_id": first_commission_id,
                    "amount_usd": "25.00",
                }],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "liquidación: {settlement}");
    let settlement_id = settlement["id"].as_str().unwrap().to_string();
    assert_eq!(settlement["status"], "pending");
    assert_amount(&settlement["total_amount_usd"], "25");

    let (status, confirmed_settlement) = app
        .post(
            &format!("/api/v1/settlements/{settlement_id}/confirm"),
            &token,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "confirmar liquidación: {confirmed_settlement}");
    assert_eq!(confirmed_settlement["status"], "confirmed");

    // El pago no puede anularse mientras exista una liquidación confirmada.
    let (status, blocked) = app
        .post(
            &format!("/api/v1/payments/{payment_id}/void"),
            &token,
            json!({ "reason": "Prueba de bloqueo" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "se esperaba bloqueo: {blocked}");

    // Anular la liquidación devuelve el saldo y luego permite anular el pago.
    let (status, voided_settlement) = app
        .post(
            &format!("/api/v1/settlements/{settlement_id}/void"),
            &token,
            json!({ "reason": "Corrección de prueba" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(voided_settlement["status"], "voided");

    let (status, _balance) = app
        .get(&format!("/api/v1/workers/{first_worker_id}/commission-balance"), &token)
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, voided_payment) = app
        .post(
            &format!("/api/v1/payments/{payment_id}/void"),
            &token,
            json!({ "reason": "Reversión de prueba" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "anulación de pago: {voided_payment}");
    assert_eq!(voided_payment["status"], "voided");

    let (status, reversed) = app
        .get(
            &format!("/api/v1/commissions?service_id={service_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for item in reversed["items"].as_array().unwrap() {
        assert_eq!(item["status"], "reversed");
        assert_amount(&item["pending_usd"], "0");
    }

    let (status, dashboard) = app
        .get(
            &format!("/api/v1/reports/dashboard?from={date}&to={date}"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_amount(&dashboard["total_collected_usd"], "0");
    assert_amount(&dashboard["commissions_generated_usd"], "0");

    let (status, audit) = app
        .get("/api/v1/audit-logs?page_size=100", &token)
        .await;
    assert_eq!(status, StatusCode::OK);
    let actions: Vec<&str> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["action"].as_str())
        .collect();
    assert!(actions.contains(&"confirm") || actions.contains(&"void"));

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
        let (status, error) = app
            .post("/api/v1/customers", &token, body)
            .await;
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
async fn concurrent_confirmations_do_not_duplicate_commissions() {
    let app = TestApp::boot().await;
    let token = app.login("admin", "admin123").await;
    let (usd_id, method_id, type_id) = catalog_ids(&app, &token).await;
    let date = today();

    let (_, customer) = app
        .post(
            "/api/v1/customers",
            &token,
            json!({ "name": "Cliente Concurrencia", "identification_number": "V-33333333" }),
        )
        .await;
    let (_, worker) = app
        .post("/api/v1/workers", &token, json!({ "name": "Técnico Concurrencia" }))
        .await;
    let (_, service) = app
        .post(
            "/api/v1/services",
            &token,
            json!({
                "customer_id": customer["id"],
                "service_type_id": type_id,
                "service_date": date,
                "description": "Servicio concurrente",
                "agreed_amount": "40.00",
                "agreed_currency_id": usd_id,
                "worker_ids": [worker["id"]],
            }),
        )
        .await;
    let service_id = service["id"].as_str().unwrap().to_string();
    let (_, payment) = app
        .post(
            "/api/v1/payments",
            &token,
            json!({
                "payment_date": date,
                "payment_method_id": method_id,
                "currency_id": usd_id,
                "original_amount": "40.00",
                "applications": [{
                    "service_id": service_id,
                    "applied_original_amount": "40.00",
                }],
            }),
        )
        .await;
    let payment_id = payment["id"].as_str().unwrap().to_string();

    let path = format!("/api/v1/payments/{payment_id}/confirm");
    let (first, second) = tokio::join!(
        app.post(&path, &token, json!({})),
        app.post(&path, &token, json!({})),
    );
    assert_eq!(first.0, StatusCode::OK, "primera confirmación: {}", first.1);
    assert_eq!(second.0, StatusCode::OK, "segunda confirmación: {}", second.1);

    let (status, commissions) = app
        .get(
            &format!("/api/v1/commissions?service_id={service_id}&page_size=50"),
            &token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let items = commissions["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "no deben duplicarse comisiones: {commissions}");
    assert_amount(&items[0]["amount_usd"], "20");
    assert_amount(&items[0]["pending_usd"], "20");

    app.cleanup().await;
}


