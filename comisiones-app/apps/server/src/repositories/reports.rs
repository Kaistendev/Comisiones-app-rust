use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use servitec_contracts::{
    CommissionReport, CommissionReportRow, CurrencyTotal, DashboardReport, DateRangeQuery,
    MethodRevenueRow, RevenueReport, RevenueRow, ServiceReport, ServiceReportRow, SettlementReport,
    SettlementReportRow, StatusCount,
};
use sqlx::PgPool;

use crate::error::ApiResult;

fn resolve_range(query: &DateRangeQuery) -> (NaiveDate, NaiveDate) {
    let today = chrono::Local::now().date_naive();
    let from = query.from.unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today)
    });
    let to = query.to.unwrap_or(today);
    if from > to {
        return (to, from);
    }
    (from, to)
}

pub async fn dashboard(pool: &PgPool, query: &DateRangeQuery) -> ApiResult<DashboardReport> {
    let (from, to) = resolve_range(query);
    let status_rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT status, count(*) FROM services
         WHERE service_date BETWEEN $1 AND $2 GROUP BY status ORDER BY status",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    let services_by_status = status_rows
        .into_iter()
        .map(|(status, count)| StatusCount { status, count })
        .collect::<Vec<_>>();

    let (total_services, total_agreed_usd): (i64, Decimal) = sqlx::query_as(
        "SELECT count(*), COALESCE(sum(agreed_usd), 0) FROM services
         WHERE service_date BETWEEN $1 AND $2",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;

    let currency_rows = sqlx::query_as::<_, (String, Decimal, Decimal)>(
        "SELECT c.code, COALESCE(sum(p.original_amount), 0), COALESCE(sum(p.usd_equivalent), 0)
         FROM payments p JOIN currencies c ON c.id = p.currency_id
         WHERE p.status = 'confirmed' AND p.payment_date BETWEEN $1 AND $2
         GROUP BY c.code ORDER BY c.code",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    let totals_by_currency = currency_rows
        .into_iter()
        .map(|(code, original_amount, usd_amount)| CurrencyTotal {
            currency_code: code,
            original_amount,
            usd_amount,
        })
        .collect::<Vec<_>>();
    let total_collected_usd: Decimal = totals_by_currency.iter().map(|row| row.usd_amount).sum();

    let receivable_usd: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(GREATEST(s.agreed_usd - paid.paid_usd, 0)), 0)
         FROM services s
         LEFT JOIN LATERAL (
             SELECT COALESCE(sum(pa.applied_usd_amount), 0) AS paid_usd
             FROM payment_applications pa JOIN payments p ON p.id = pa.payment_id
             WHERE pa.service_id = s.id AND p.status = 'confirmed'
         ) paid ON TRUE
         WHERE s.service_date BETWEEN $1 AND $2 AND s.agreed_usd IS NOT NULL",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;

    let company_share_usd: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(pa.company_share_usd), 0)
         FROM payment_applications pa JOIN payments p ON p.id = pa.payment_id
         WHERE p.status = 'confirmed' AND p.payment_date BETWEEN $1 AND $2",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;

    let commissions_generated_usd: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_usd), 0) FROM commissions
         WHERE status <> 'reversed' AND generated_at::date BETWEEN $1 AND $2",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;

    let commissions_pending_usd: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount_usd + adjusted - settled), 0) FROM (
             SELECT c.amount_usd,
                    COALESCE((SELECT sum(ca.amount_usd) FROM commission_adjustments ca WHERE ca.commission_id = c.id), 0) AS adjusted,
                    COALESCE((SELECT sum(sd.amount_usd) FROM settlement_details sd
                              JOIN settlements st ON st.id = sd.settlement_id
                              WHERE sd.commission_id = c.id AND sd.is_active
                                AND st.status = 'paid'), 0) AS settled
             FROM commissions c
             WHERE c.status <> 'reversed' AND c.generated_at::date BETWEEN $1 AND $2
         ) x",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;

    let settlements_paid_usd: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(total_amount_usd), 0) FROM settlements
         WHERE status = 'paid' AND COALESCE(paid_date, settlement_date) BETWEEN $1 AND $2",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;

    Ok(DashboardReport {
        from,
        to,
        services_by_status,
        total_services,
        total_agreed_usd,
        total_collected_usd,
        receivable_usd,
        company_share_usd,
        commissions_generated_usd,
        commissions_pending_usd,
        settlements_paid_usd,
        totals_by_currency,
    })
}

pub async fn revenue(pool: &PgPool, query: &DateRangeQuery) -> ApiResult<RevenueReport> {
    let (from, to) = resolve_range(query);
    let rows = sqlx::query_as::<_, (String, i64, Decimal, Decimal)>(
        "SELECT c.code, count(*), COALESCE(sum(p.original_amount), 0), COALESCE(sum(p.usd_equivalent), 0)
         FROM payments p JOIN currencies c ON c.id = p.currency_id
         WHERE p.status = 'confirmed' AND p.payment_date BETWEEN $1 AND $2
         GROUP BY c.code ORDER BY c.code",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(code, count, original, usd)| RevenueRow {
        currency_code: code,
        payment_count: count,
        original_amount: original,
        usd_amount: usd,
    })
    .collect::<Vec<_>>();
    let total_usd = rows.iter().map(|row| row.usd_amount).sum();
    let by_method = sqlx::query_as::<_, (String, i64, Decimal)>(
        "SELECT pm.name, count(*), COALESCE(sum(p.usd_equivalent), 0)
         FROM payments p
         JOIN payment_methods pm ON pm.id = p.payment_method_id
         WHERE p.status = 'confirmed' AND p.payment_date BETWEEN $1 AND $2
         GROUP BY pm.name ORDER BY sum(p.usd_equivalent) DESC",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(
        |(method_name, payment_count, usd_amount)| MethodRevenueRow {
            method_name,
            payment_count,
            usd_amount,
        },
    )
    .collect();
    Ok(RevenueReport {
        from,
        to,
        rows,
        by_method,
        total_usd,
    })
}

pub async fn services(pool: &PgPool, query: &DateRangeQuery) -> ApiResult<ServiceReport> {
    let (from, to) = resolve_range(query);
    let by_customer = service_group(pool, from, to, "c.name", "c.name").await?;
    let by_type = service_group(pool, from, to, "st.name", "st.name").await?;
    let by_status = service_group(pool, from, to, "s.status", "s.status").await?;
    Ok(ServiceReport {
        from,
        to,
        by_customer,
        by_type,
        by_status,
    })
}

async fn service_group(
    pool: &PgPool,
    from: NaiveDate,
    to: NaiveDate,
    label_expr: &str,
    group_expr: &str,
) -> ApiResult<Vec<ServiceReportRow>> {
    let sql = format!(
        "SELECT {label_expr} AS label, count(*) AS count,
                COALESCE(sum(s.agreed_usd), 0) AS agreed_usd,
                COALESCE(sum(paid.paid_usd), 0) AS collected_usd
         FROM services s
         JOIN customers c ON c.id = s.customer_id
         JOIN service_types st ON st.id = s.service_type_id
         LEFT JOIN LATERAL (
             SELECT COALESCE(sum(pa.applied_usd_amount), 0) AS paid_usd
             FROM payment_applications pa JOIN payments p ON p.id = pa.payment_id
             WHERE pa.service_id = s.id AND p.status = 'confirmed'
         ) paid ON TRUE
         WHERE s.service_date BETWEEN $1 AND $2
         GROUP BY {group_expr}
         ORDER BY agreed_usd DESC, label"
    );
    let rows = sqlx::query_as::<_, (String, i64, Decimal, Decimal)>(&sql)
        .bind(from)
        .bind(to)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(
            |(label, count, agreed_usd, collected_usd)| ServiceReportRow {
                label,
                count,
                agreed_usd,
                collected_usd,
                pending_usd: (agreed_usd - collected_usd).max(Decimal::ZERO),
            },
        )
        .collect())
}

pub async fn commissions(pool: &PgPool, query: &DateRangeQuery) -> ApiResult<CommissionReport> {
    let (from, to) = resolve_range(query);
    let rows = sqlx::query_as::<_, (uuid::Uuid, String, Decimal, Decimal, i64)>(
        "SELECT w.id, w.name,
                COALESCE(sum(c.amount_usd), 0) AS generated_usd,
                COALESCE(sum(settled.settled_usd), 0) AS settled_usd,
                count(c.id)
         FROM workers w
         LEFT JOIN commissions c ON c.worker_id = w.id
              AND c.status <> 'reversed' AND c.generated_at::date BETWEEN $1 AND $2
         LEFT JOIN LATERAL (
             SELECT COALESCE(sum(sd.amount_usd), 0) AS settled_usd
             FROM settlement_details sd JOIN settlements st ON st.id = sd.settlement_id
             WHERE sd.commission_id = c.id AND sd.is_active AND st.status = 'paid'
         ) settled ON TRUE
         GROUP BY w.id, w.name
         HAVING count(c.id) > 0
         ORDER BY generated_usd DESC, w.name",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    let rows = rows
        .into_iter()
        .map(
            |(worker_id, worker_name, generated_usd, settled_usd, commission_count)| {
                CommissionReportRow {
                    worker_id,
                    worker_name,
                    generated_usd,
                    settled_usd,
                    pending_usd: (generated_usd - settled_usd).max(Decimal::ZERO),
                    commission_count,
                }
            },
        )
        .collect();
    Ok(CommissionReport { from, to, rows })
}

pub async fn settlements(pool: &PgPool, query: &DateRangeQuery) -> ApiResult<SettlementReport> {
    let (from, to) = resolve_range(query);
    let rows = sqlx::query_as::<
        _,
        (
            String,
            NaiveDate,
            NaiveDate,
            NaiveDate,
            String,
            Decimal,
            Decimal,
            String,
        ),
    >(
        "SELECT st.settlement_number,
                COALESCE(st.period_start, st.settlement_date) AS period_start,
                COALESCE(st.period_end, st.settlement_date) AS period_end,
                st.settlement_date, c.code,
                st.total_amount, st.total_amount_usd, st.status
         FROM settlements st
         JOIN currencies c ON c.id = st.currency_id
         WHERE st.settlement_date BETWEEN $1 AND $2
         ORDER BY st.settlement_date DESC, st.created_at DESC",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    let total_usd = sqlx::query_scalar::<_, Decimal>(
        "SELECT COALESCE(sum(total_amount_usd), 0) FROM settlements
         WHERE status = 'paid' AND COALESCE(paid_date, settlement_date) BETWEEN $1 AND $2",
    )
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?;
    Ok(SettlementReport {
        from,
        to,
        rows: rows
            .into_iter()
            .map(
                |(
                    settlement_number,
                    period_start,
                    period_end,
                    settlement_date,
                    currency_code,
                    total_amount,
                    total_amount_usd,
                    status,
                )| SettlementReportRow {
                    settlement_number,
                    period_start,
                    period_end,
                    settlement_date,
                    currency_code,
                    total_amount,
                    total_amount_usd,
                    status,
                },
            )
            .collect(),
        total_usd,
    })
}
