use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use calamine::{Data, Reader, open_workbook_auto_from_rs};
use chrono::{Duration, NaiveDate};
use rust_decimal::Decimal;
use servitec_contracts::{
    ImportConfirmRequest, ImportPreview, ImportResult, ImportRowPreview, ImportRowStatus,
    ImportSummary, ListImportsQuery, Page,
};
use servitec_money::{round_money, to_usd};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

use super::super::repositories::{audit, pagination};

const HEADER_ALIASES: &[(&str, &[&str])] = &[
    (
        "customer",
        &[
            "nombredelcliente",
            "cliente",
            "nombrecliente",
            "nombredelcliente",
        ],
    ),
    ("date", &["fecha", "fechaservicio", "fechadel servicio"]),
    ("note", &["numerodenota", "numeronota", "nota", "nodenota"]),
    (
        "order",
        &["numeropedido", "numerodepedido", "pedido", "nopedido"],
    ),
    (
        "description",
        &[
            "descripciondelservicio",
            "descripcionservicio",
            "descripcion",
            "servicio",
            "detalle",
        ],
    ),
    (
        "method",
        &["metododepago", "metodopago", "forma de pago", "formadepago"],
    ),
    ("reference", &["referencia", "ref"]),
    (
        "amount_bs",
        &[
            "montobs",
            "montoenbs",
            "montoenbolivares",
            "bolivares",
            "montobolivares",
        ],
    ),
    (
        "amount_usd",
        &["montousd", "monto", "dolares", "montodolares", "montousd"],
    ),
];

struct ColumnMap {
    customer: Option<usize>,
    date: Option<usize>,
    note: Option<usize>,
    order: Option<usize>,
    description: Option<usize>,
    method: Option<usize>,
    reference: Option<usize>,
    amount_bs: Option<usize>,
    amount_usd: Option<usize>,
}

pub fn normalize(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .replace('á', "a")
        .replace('é', "e")
        .replace('í', "i")
        .replace('ó', "o")
        .replace('ú', "u")
        .replace('ñ', "n")
        .replace('ü', "u")
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

pub async fn preview(
    pool: &PgPool,
    user_id: Uuid,
    file_name: &str,
    bytes: Vec<u8>,
) -> ApiResult<ImportPreview> {
    let parsed = parse_workbook(&bytes)?;
    let file_hash = {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        hex::encode(hasher.finalize())
    };
    let mut tx = pool.begin().await?;
    let import_id: Uuid = sqlx::query_scalar(
        "INSERT INTO excel_imports (file_name, file_hash, imported_by, status)
         VALUES ($1, $2, $3, 'preview') RETURNING id",
    )
    .bind(file_name)
    .bind(file_hash)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    let mut valid = 0i64;
    let mut warnings = 0i64;
    let mut errors = 0i64;
    for row in &parsed.rows {
        if row.preview.status == ImportRowStatus::Error {
            errors += 1;
        } else if row.preview.status == ImportRowStatus::Warning {
            warnings += 1;
        } else {
            valid += 1;
        }
        let normalized = serde_json::to_value(&row.preview).unwrap_or_default();
        sqlx::query(
            "INSERT INTO excel_import_rows (import_id, source_row_number, raw_data, normalized_data, status, warnings, errors)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(import_id)
        .bind(row.preview.source_row_number)
        .bind(&row.raw)
        .bind(normalized)
        .bind(row.preview.status.as_str())
        .bind(serde_json::json!(row.preview.warnings))
        .bind(serde_json::json!(row.preview.errors))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE excel_imports SET total_rows = $2, successful_rows = $3, warning_rows = $4, error_rows = $5 WHERE id = $1",
    )
    .bind(import_id)
    .bind(parsed.rows.len() as i64)
    .bind(valid)
    .bind(warnings)
    .bind(errors)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    audit::log(
        pool,
        Some(user_id),
        "excel_import",
        Some(import_id),
        "preview",
        None,
        Some(serde_json::json!({ "file_name": file_name, "rows": parsed.rows.len() })),
    )
    .await?;
    let rows = parsed.rows.into_iter().map(|row| row.preview).collect();
    Ok(ImportPreview {
        import_id,
        file_name: file_name.to_string(),
        total_rows: parsed.total_rows,
        valid_rows: valid,
        warning_rows: warnings,
        error_rows: errors,
        headers: parsed.headers,
        rows,
    })
}

pub async fn confirm(
    pool: &PgPool,
    user_id: Uuid,
    request: &ImportConfirmRequest,
) -> ApiResult<ImportResult> {
    let request_id = request
        .row_numbers
        .clone()
        .map(|rows| rows.into_iter().collect::<HashSet<_>>());
    let mut tx = pool.begin().await?;
    #[derive(sqlx::FromRow)]
    struct ImportLock {
        status: String,
    }
    let lock = sqlx::query_as::<_, ImportLock>(
        "SELECT status FROM excel_imports WHERE id = $1 FOR UPDATE",
    )
    .bind(request.import_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Previsualización de importación no encontrada"))?;
    if lock.status != "preview" {
        return Err(ApiError::conflict("La importación ya fue procesada"));
    }
    let import_id = request.import_id;
    #[derive(sqlx::FromRow)]
    struct Row {
        source_row_number: i32,
        normalized_data: serde_json::Value,
    }
    let stored = sqlx::query_as::<_, Row>(
        "SELECT source_row_number, normalized_data FROM excel_import_rows
         WHERE import_id = $1 ORDER BY source_row_number",
    )
    .bind(import_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut imported = 0i64;
    let mut skipped = 0i64;
    let mut errors = 0i64;
    let customers_created = 0i64;
    let mut services_created = 0i64;
    let mut payments_created = 0i64;
    let mut result_rows = Vec::new();
    let methods = payment_method_lookup(pool).await?;
    let service_type_id = default_service_type(pool).await?;
    let rule_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM commission_rules WHERE is_active ORDER BY valid_from DESC LIMIT 1",
    )
    .fetch_one(pool)
    .await?;
    for stored_row in stored {
        let mut preview: ImportRowPreview = serde_json::from_value(stored_row.normalized_data)
            .map_err(|error| {
                ApiError::internal(format!("Fila de importación inválida: {error}"))
            })?;
        if let Some(filter) = &request_id {
            if !filter.contains(&(stored_row.source_row_number as i64)) {
                skipped += 1;
                preview
                    .warnings
                    .push("Fila no seleccionada para importar".to_string());
                result_rows.push(preview);
                continue;
            }
        }
        if preview.status == ImportRowStatus::Error {
            errors += 1;
            result_rows.push(preview);
            continue;
        }
        let customer_name = match preview.customer_name.as_deref() {
            Some(name) if !name.trim().is_empty() => name.trim().to_string(),
            _ => {
                preview.status = ImportRowStatus::Error;
                preview.errors.push("Nombre de cliente vacío".to_string());
                errors += 1;
                result_rows.push(preview);
                continue;
            }
        };
        let service_date = match preview.service_date {
            Some(date) => date,
            None => {
                preview.status = ImportRowStatus::Error;
                preview
                    .errors
                    .push("Fecha de servicio inválida o ausente".to_string());
                errors += 1;
                result_rows.push(preview);
                continue;
            }
        };
        let description = match preview.description.as_deref() {
            Some(value) if !value.trim().is_empty() => value.trim().to_string(),
            _ => {
                preview.status = ImportRowStatus::Error;
                preview
                    .errors
                    .push("Descripción del servicio vacía".to_string());
                errors += 1;
                result_rows.push(preview);
                continue;
            }
        };
        let customer_id = match find_or_create_customer(
            &mut tx,
            &customer_name,
            request.create_missing_customers,
        )
        .await?
        {
            Ok(id) => id,
            Err(message) => {
                preview.status = ImportRowStatus::Error;
                preview.errors.push(message);
                errors += 1;
                sqlx::query("UPDATE excel_import_rows SET status = 'error', errors = $3 WHERE import_id = $1 AND source_row_number = $2")
                    .bind(import_id)
                    .bind(stored_row.source_row_number)
                    .bind(serde_json::json!(preview.errors))
                    .execute(&mut *tx)
                    .await?;
                result_rows.push(preview);
                continue;
            }
        };
        let already_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM services
             WHERE customer_id = $1 AND service_date = $2 AND description = $3
               AND coalesce(note_number, '') = coalesce($4, '')
               AND coalesce(order_number, '') = coalesce($5, ''))",
        )
        .bind(customer_id)
        .bind(service_date)
        .bind(&description)
        .bind(&preview.note_number)
        .bind(&preview.order_number)
        .fetch_one(&mut *tx)
        .await?;
        if already_exists {
            preview.warnings.push(
                "Ya existe un servicio con el mismo cliente, fecha y descripción; se importa de todos modos"
                    .to_string(),
            );
        }
        let (payment_currency, payment_amount, payment_usd, payment_rate) = resolve_import_payment(
            pool,
            &mut tx,
            service_date,
            preview.amount_bs,
            preview.amount_usd,
        )
        .await?;
        let (agreed_currency, agreed_amount, agreed_rate, agreed_usd) = match payment_currency {
            Some(currency) => (
                Some(currency),
                Some(payment_amount),
                payment_rate,
                payment_usd,
            ),
            None => (None, None, None, None),
        };
        let service_status = if payment_currency.is_some() {
            "paid"
        } else {
            "quote"
        };
        let invoice_number: Option<String> = if payment_currency.is_some() {
            Some(
                sqlx::query_scalar(
                    "SELECT 'FAC-' || lpad(nextval('invoice_number_seq')::text, 6, '0')",
                )
                .fetch_one(&mut *tx)
                .await?,
            )
        } else {
            None
        };
        let service_id: Uuid = sqlx::query_scalar(
            "INSERT INTO services (customer_id, service_type_id, service_date, note_number, order_number,
                                   description, agreed_amount, agreed_currency_id, agreed_exchange_rate,
                                   agreed_usd, status, invoice_number, invoice_date, paid_date, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $14) RETURNING id",
        )
        .bind(customer_id)
        .bind(service_type_id)
        .bind(service_date)
        .bind(&preview.note_number)
        .bind(&preview.order_number)
        .bind(&description)
        .bind(agreed_amount)
        .bind(agreed_currency)
        .bind(agreed_rate)
        .bind(agreed_usd)
        .bind(service_status)
        .bind(&invoice_number)
        .bind(if payment_currency.is_some() {
            Some(service_date)
        } else {
            None
        })
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO service_items
                (service_id, service_type_id, description, quantity, unit_price, amount, position)
             VALUES ($1, $2, $3, 1, $4, $4, 0)",
        )
        .bind(service_id)
        .bind(service_type_id)
        .bind(&description)
        .bind(agreed_amount.unwrap_or(Decimal::ZERO))
        .execute(&mut *tx)
        .await?;
        services_created += 1;
        let mut payment_id = None;
        if let Some(currency_id) = payment_currency {
            let method_id = match preview
                .payment_method
                .as_deref()
                .and_then(|name| methods.get(&normalize(name)).copied())
            {
                Some(id) => id,
                None => {
                    preview
                        .warnings
                        .push("Método de pago no reconocido; se usó 'Otros'".to_string());
                    methods
                        .get("otros")
                        .copied()
                        .or_else(|| methods.values().next().copied())
                        .ok_or_else(|| ApiError::conflict("No hay métodos de pago configurados"))?
                }
            };
            let usd_for_payment = payment_usd.unwrap_or(Decimal::ZERO);
            let id: Uuid = sqlx::query_scalar(
                "INSERT INTO payments (payment_date, payment_method_id, currency_id, original_amount,
                                       applied_exchange_rate, usd_equivalent, reference, status,
                                       is_historical, service_id, created_by, confirmed_by, confirmed_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 'confirmed', TRUE, $8, $9, $9, now()) RETURNING id",
            )
            .bind(service_date)
            .bind(method_id)
            .bind(currency_id)
            .bind(payment_amount)
            .bind(payment_rate)
            .bind(if payment_usd.is_some() {
                Some(usd_for_payment)
            } else {
                None
            })
            .bind(&preview.reference)
            .bind(service_id)
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO payment_applications
                    (payment_id, service_id, applied_original_amount, applied_usd_amount,
                     company_share_usd, workers_pool_usd, company_percentage, workers_percentage,
                     participant_count, commission_rule_id)
                 VALUES ($1, $2, $3, $4, 0, 0, 0, 0, 0, $5)",
            )
            .bind(id)
            .bind(service_id)
            .bind(payment_amount)
            .bind(usd_for_payment)
            .bind(rule_id)
            .execute(&mut *tx)
            .await?;
            payment_id = Some(id);
            payments_created += 1;
        }
        preview.status = ImportRowStatus::Imported;
        sqlx::query(
            "UPDATE excel_import_rows SET status = 'imported', created_service_id = $3,
                    created_payment_id = $4, warnings = $5, errors = $6
             WHERE import_id = $1 AND source_row_number = $2",
        )
        .bind(import_id)
        .bind(stored_row.source_row_number)
        .bind(service_id)
        .bind(payment_id)
        .bind(serde_json::json!(preview.warnings))
        .bind(serde_json::json!(preview.errors))
        .execute(&mut *tx)
        .await?;
        imported += 1;
        result_rows.push(preview);
    }
    sqlx::query(
        "UPDATE excel_imports SET status = 'completed', successful_rows = $2,
                warning_rows = $3, error_rows = $4,
                notes = $5
         WHERE id = $1",
    )
    .bind(import_id)
    .bind(imported)
    .bind(
        result_rows
            .iter()
            .filter(|row| row.status == ImportRowStatus::Warning || !row.warnings.is_empty())
            .count() as i64,
    )
    .bind(errors)
    .bind(format!(
        "Importadas {imported} filas; {skipped} omitidas; {errors} con error"
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    audit::log(
        pool,
        Some(user_id),
        "excel_import",
        Some(import_id),
        "confirm",
        None,
        Some(serde_json::json!({
            "imported": imported, "skipped": skipped, "errors": errors,
            "customers_created": customers_created, "services_created": services_created,
            "payments_created": payments_created
        })),
    )
    .await?;
    Ok(ImportResult {
        import_id,
        imported_rows: imported,
        skipped_rows: skipped,
        error_rows: errors,
        customers_created,
        services_created,
        payments_created,
        rows: result_rows,
    })
}

pub async fn list_imports(
    pool: &PgPool,
    query: &ListImportsQuery,
) -> ApiResult<Page<ImportSummary>> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM excel_imports")
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            String,
            i32,
            i32,
            i32,
            i32,
            Option<Uuid>,
            chrono::DateTime<chrono::Utc>,
            Option<String>,
        ),
    >(
        "SELECT id, file_name, status, total_rows, successful_rows, warning_rows, error_rows,
                imported_by, imported_at, notes
         FROM excel_imports ORDER BY imported_at DESC LIMIT $1 OFFSET $2",
    )
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(
            |(
                id,
                file_name,
                status,
                total_rows,
                successful_rows,
                warning_rows,
                error_rows,
                imported_by,
                imported_at,
                notes,
            )| ImportSummary {
                id,
                file_name,
                status,
                total_rows: total_rows as i64,
                successful_rows: successful_rows as i64,
                warning_rows: warning_rows as i64,
                error_rows: error_rows as i64,
                imported_by,
                imported_at,
                notes,
            },
        )
        .collect();
    Ok(Page::new(items, page, page_size, total))
}

struct ParsedRow {
    preview: ImportRowPreview,
    raw: serde_json::Value,
}

struct ParsedWorkbook {
    headers: Vec<String>,
    rows: Vec<ParsedRow>,
    total_rows: i64,
}

fn parse_workbook(bytes: &[u8]) -> ApiResult<ParsedWorkbook> {
    let cursor = Cursor::new(bytes.to_vec());
    let mut workbook = open_workbook_auto_from_rs(cursor).map_err(|error| {
        ApiError::bad_request(format!("No se pudo leer el archivo Excel: {error}"))
    })?;
    let sheet_names = workbook.sheet_names().to_owned();
    let sheet_name = sheet_names
        .first()
        .ok_or_else(|| ApiError::bad_request("El archivo no contiene hojas"))?
        .clone();
    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|error| ApiError::bad_request(format!("No se pudo leer la hoja: {error}")))?;
    let rows: Vec<&[Data]> = range.rows().collect();
    let header_index = rows
        .iter()
        .take(15)
        .position(|row| header_score(row) >= 2)
        .unwrap_or(0);
    let header_row = rows
        .get(header_index)
        .ok_or_else(|| ApiError::bad_request("El archivo está vacío"))?;
    let headers: Vec<String> = header_row
        .iter()
        .map(|cell| cell_as_string(cell).unwrap_or_default())
        .collect();
    let map = map_columns(&headers);
    if map.customer.is_none() && map.description.is_none() {
        return Err(ApiError::bad_request(
            "No se reconocieron las columnas de cliente/descripción del Excel",
        ));
    }
    let mut parsed = Vec::new();
    let mut seen_signatures = HashSet::new();
    for (offset, row) in rows.iter().enumerate().skip(header_index + 1) {
        let source_row = (offset + 1) as i64;
        if row.iter().all(|cell| cell_is_empty(cell)) {
            continue;
        }
        let raw: HashMap<String, String> = headers
            .iter()
            .enumerate()
            .filter_map(|(index, header)| {
                if header.is_empty() {
                    return None;
                }
                row.get(index)
                    .and_then(cell_as_string)
                    .map(|value| (header.clone(), value))
            })
            .collect();
        let customer_name = map
            .customer
            .and_then(|index| row.get(index))
            .and_then(cell_as_string)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let mut warnings = Vec::new();
        let mut errors = Vec::new();
        let date = map
            .date
            .and_then(|index| row.get(index))
            .and_then(cell_as_date);
        let description = map
            .description
            .and_then(|index| row.get(index))
            .and_then(cell_as_string)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let amount_bs = map
            .amount_bs
            .and_then(|index| row.get(index))
            .and_then(cell_as_decimal)
            .filter(|value| *value > Decimal::ZERO);
        let amount_usd = map
            .amount_usd
            .and_then(|index| row.get(index))
            .and_then(cell_as_decimal)
            .filter(|value| *value > Decimal::ZERO);
        if customer_name.is_none() {
            errors.push("Falta el nombre del cliente".to_string());
        } else if let Some(name) = &customer_name {
            let normalized_name = normalize(name);
            if normalized_name.contains("total") || normalized_name.contains("resumen") {
                errors.push(
                    "La fila parece ser un total o resumen, no un servicio individual".to_string(),
                );
            }
        }
        if date.is_none() {
            errors.push("Fecha ausente o no reconocida".to_string());
        }
        if description.is_none() {
            errors.push("Descripción del servicio ausente".to_string());
        }
        if amount_bs.is_none() && amount_usd.is_none() {
            warnings.push("La fila no tiene importe registrado".to_string());
        }
        if amount_bs.is_some() && amount_usd.is_some() {
            warnings.push(
                "La fila tiene montos en Bs y USD: se interpretan como el mismo cobro, no se suman"
                    .to_string(),
            );
        }
        if let (Some(name), Some(date), Some(desc)) = (&customer_name, date, &description) {
            let signature = format!(
                "{}|{}|{}|{}|{}|{:?}|{:?}",
                normalize(name),
                date,
                map.note
                    .and_then(|index| row.get(index))
                    .and_then(cell_as_string)
                    .unwrap_or_default()
                    .trim(),
                map.order
                    .and_then(|index| row.get(index))
                    .and_then(cell_as_string)
                    .unwrap_or_default()
                    .trim(),
                desc.trim().to_lowercase(),
                amount_bs,
                amount_usd
            );
            if !seen_signatures.insert(signature) {
                warnings.push("Posible fila duplicada dentro del mismo archivo".to_string());
            }
        }
        let status = if !errors.is_empty() {
            ImportRowStatus::Error
        } else if !warnings.is_empty() {
            ImportRowStatus::Warning
        } else {
            ImportRowStatus::Valid
        };
        let preview = ImportRowPreview {
            source_row_number: source_row,
            customer_name,
            service_date: date,
            note_number: map
                .note
                .and_then(|index| row.get(index))
                .and_then(cell_as_string)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            order_number: map
                .order
                .and_then(|index| row.get(index))
                .and_then(cell_as_string)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            description,
            payment_method: map
                .method
                .and_then(|index| row.get(index))
                .and_then(cell_as_string)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            reference: map
                .reference
                .and_then(|index| row.get(index))
                .and_then(cell_as_string)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            amount_bs,
            amount_usd,
            status,
            warnings,
            errors,
        };
        parsed.push(ParsedRow {
            preview,
            raw: serde_json::to_value(raw).unwrap_or_default(),
        });
    }
    Ok(ParsedWorkbook {
        headers,
        total_rows: parsed.len() as i64,
        rows: parsed,
    })
}

fn header_score(row: &[Data]) -> usize {
    row.iter()
        .filter_map(cell_as_string)
        .map(|value| normalize(&value))
        .filter(|value| {
            HEADER_ALIASES.iter().any(|(_, aliases)| {
                aliases
                    .iter()
                    .any(|alias| value.contains(&normalize(alias)))
            })
        })
        .count()
}

fn map_columns(headers: &[String]) -> ColumnMap {
    let normalized: Vec<String> = headers.iter().map(|value| normalize(value)).collect();
    let find_from = |key: &str, skip: Option<usize>| -> Option<usize> {
        let aliases = HEADER_ALIASES
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, aliases)| *aliases)
            .unwrap_or(&[]);
        normalized.iter().enumerate().find_map(|(index, header)| {
            if Some(index) == skip {
                return None;
            }
            let matched = aliases
                .iter()
                .any(|alias| header == &normalize(alias) || header.contains(&normalize(alias)));
            matched.then_some(index)
        })
    };
    let find = |key: &str| find_from(key, None);
    let amount_bs = find("amount_bs");
    ColumnMap {
        customer: find("customer"),
        date: find("date"),
        note: find("note"),
        order: find("order"),
        description: find("description"),
        method: find("method"),
        reference: find("reference"),
        amount_bs,
        amount_usd: find_from("amount_usd", amount_bs),
    }
}

fn cell_is_empty(cell: &Data) -> bool {
    matches!(cell, Data::Empty)
        || cell_as_string(cell)
            .map(|value| value.trim().is_empty())
            .unwrap_or(false)
}

fn cell_as_string(cell: &Data) -> Option<String> {
    match cell {
        Data::Empty => None,
        Data::String(value) => Some(value.clone()),
        Data::Float(value) => Some(format_decimal(value)),
        Data::Int(value) => Some(value.to_string()),
        Data::Bool(value) => Some(value.to_string()),
        Data::DateTime(value) => Some(value.as_f64().to_string()),
        Data::DateTimeIso(value) => Some(value.clone()),
        Data::DurationIso(value) => Some(value.clone()),
        Data::Error(value) => Some(format!("{value:?}")),
    }
}

fn format_decimal(value: &f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{}", *value as i64)
    } else {
        format!("{value}")
    }
}

fn cell_as_decimal(cell: &Data) -> Option<Decimal> {
    match cell {
        Data::Float(value) => Decimal::try_from(*value).ok().map(round_money),
        Data::Int(value) => Some(Decimal::from(*value)),
        Data::String(value) => parse_amount(value),
        _ => None,
    }
}

fn parse_amount(value: &str) -> Option<Decimal> {
    let cleaned: String = value
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == ',' || *ch == '.' || *ch == '-')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let last_comma = cleaned.rfind(',');
    let last_dot = cleaned.rfind('.');
    let normalized = match (last_comma, last_dot) {
        (Some(comma), Some(dot)) if comma > dot => cleaned.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => cleaned.replace(',', ""),
        (Some(comma), None) => {
            let decimals = cleaned.len() - comma - 1;
            if decimals <= 2 {
                cleaned.replace(',', ".")
            } else {
                cleaned.replace(',', "")
            }
        }
        (None, Some(dot)) => {
            let decimals = cleaned.len() - dot - 1;
            if decimals == 3 && dot > 0 {
                cleaned.replace('.', "")
            } else {
                cleaned
            }
        }
        _ => cleaned,
    };
    Decimal::from_str_exact(&normalized)
        .ok()
        .map(round_money)
        .filter(|value| *value >= Decimal::ZERO)
}

fn cell_as_date(cell: &Data) -> Option<NaiveDate> {
    match cell {
        Data::DateTime(value) => excel_serial_to_date(value.as_f64()),
        Data::Float(value) => excel_serial_to_date(*value),
        Data::Int(value) => excel_serial_to_date(*value as f64),
        Data::String(value) => parse_date(value),
        Data::DateTimeIso(value) => parse_date(value),
        _ => None,
    }
}

fn excel_serial_to_date(serial: f64) -> Option<NaiveDate> {
    if serial <= 0.0 {
        return None;
    }
    let base = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    base.checked_add_signed(Duration::days(serial.floor() as i64))
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let value = value
        .split([' ', 'T'])
        .next()
        .unwrap_or(value)
        .replace('.', "/")
        .replace('-', "/");
    for format in ["%d/%m/%Y", "%Y/%m/%d", "%d/%m/%y"] {
        if let Ok(date) = NaiveDate::parse_from_str(&value, format) {
            return Some(date);
        }
    }
    value.parse::<f64>().ok().and_then(excel_serial_to_date)
}

async fn find_or_create_customer(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    name: &str,
    create_missing: bool,
) -> ApiResult<Result<Uuid, String>> {
    let rows = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, name FROM customers WHERE lower(trim(name)) = lower(trim($1))",
    )
    .bind(name)
    .fetch_all(&mut **tx)
    .await?;
    match rows.len() {
        1 => Ok(Ok(rows[0].0)),
        0 => {
            if !create_missing {
                return Ok(Err(format!(
                    "El cliente '{name}' no existe. Regístrelo en Clientes indicando su cédula o RIF antes de importar"
                )));
            }
            Ok(Err(format!(
                "El cliente '{name}' no existe. No se puede crear sin cédula o RIF; regístrelo en Clientes antes de importar"
            )))
        }
        _ => Ok(Err(format!(
            "Hay varios clientes con el nombre '{name}'; resuelva el duplicado antes de importar"
        ))),
    }
}

async fn resolve_import_payment(
    pool: &PgPool,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    date: NaiveDate,
    amount_bs: Option<Decimal>,
    amount_usd: Option<Decimal>,
) -> ApiResult<(Option<Uuid>, Decimal, Option<Decimal>, Option<Decimal>)> {
    let ves_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM currencies WHERE code = 'VES'")
        .fetch_optional(pool)
        .await?;
    let usd_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM currencies WHERE code = 'USD'")
        .fetch_optional(pool)
        .await?;
    let ves_id = ves_id.ok_or_else(|| ApiError::internal("Falta la moneda VES"))?;
    let usd_id = usd_id.ok_or_else(|| ApiError::internal("Falta la moneda USD"))?;
    match (amount_bs, amount_usd) {
        (Some(bs), Some(usd)) if bs > Decimal::ZERO && usd > Decimal::ZERO => {
            let rate = round_rate(bs / usd);
            Ok((Some(ves_id), bs, Some(usd), Some(rate)))
        }
        (Some(bs), _) => {
            let rate = latest_rate(pool, tx, ves_id, date).await?;
            let usd = rate.and_then(|rate| to_usd(bs, rate).ok());
            Ok((Some(ves_id), bs, usd, rate))
        }
        (None, Some(usd)) => Ok((Some(usd_id), usd, Some(usd), Some(Decimal::ONE))),
        _ => Ok((None, Decimal::ZERO, None, None)),
    }
}

async fn latest_rate(
    pool: &PgPool,
    _tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    currency_id: Uuid,
    date: NaiveDate,
) -> ApiResult<Option<Decimal>> {
    let rate: Option<Decimal> = sqlx::query_scalar(
        "SELECT CASE WHEN er.source_currency_id = usd.id THEN er.rate ELSE 1 / er.rate END
         FROM exchange_rates er JOIN currencies usd ON usd.code = 'USD'
         WHERE ((er.source_currency_id = $1 AND er.target_currency_id = usd.id)
             OR (er.source_currency_id = usd.id AND er.target_currency_id = $1))
           AND er.effective_at < ($2::date + INTERVAL '1 day')
         ORDER BY er.effective_at DESC LIMIT 1",
    )
    .bind(currency_id)
    .bind(date)
    .fetch_optional(pool)
    .await?;
    Ok(rate)
}

async fn payment_method_lookup(pool: &PgPool) -> ApiResult<HashMap<String, Uuid>> {
    let rows = sqlx::query_as::<_, (Uuid, String)>("SELECT id, name FROM payment_methods")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| (normalize(&name), id))
        .collect())
}

async fn default_service_type(pool: &PgPool) -> ApiResult<Uuid> {
    let preferred: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM service_types WHERE name = 'Servicios varios' AND is_active LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    if let Some(id) = preferred {
        return Ok(id);
    }
    sqlx::query_scalar("SELECT id FROM service_types WHERE is_active ORDER BY name LIMIT 1")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::conflict("No hay tipos de servicio activos para importar"))
}

fn round_rate(rate: Decimal) -> Decimal {
    use rust_decimal::RoundingStrategy;
    rate.round_dp_with_strategy(10, RoundingStrategy::MidpointAwayFromZero)
}
