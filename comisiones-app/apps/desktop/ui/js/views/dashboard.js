import { api } from "../api.js";
import {
  monthStart,
  today,
  escapeHtml,
  icon,
  money,
  number,
  qs,
  setActions,
  setTitle,
  toast,
  statusPill,
  loadingState,
  pagination,
} from "../ui.js";
import { state } from "../state.js";
import { serviceBalance } from "./common.js";

let range = { from: monthStart(), to: today() };

export async function render(container) {
  setTitle("Panel general", "Resumen de la operación del período.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    {
      label: "Nuevo presupuesto",
      icon: "plus",
      onClick: () => {
        location.hash = "#/services?new=1";
      },
    },
  ]);

  container.innerHTML = loadingState("Calculando indicadores…");

  const [dashboard, services, payments] = await Promise.all([
    api.get("/reports/dashboard", { from: range.from, to: range.to }),
    api.get("/services", { page_size: 6, from: range.from, to: range.to }),
    api.get("/payments", { page_size: 6, from: range.from, to: range.to }),
  ]);

  const statusTotals = (dashboard.services_by_status || []).reduce(
    (total, item) => total + Number(item.count || 0),
    0,
  );
  const totalServices = Number(dashboard.total_services || 0);
  const collectRatio =
    Number(dashboard.total_agreed_usd || 0) > 0
      ? Math.min(
          100,
          (Number(dashboard.total_collected_usd || 0) /
            Number(dashboard.total_agreed_usd || 1)) *
            100,
        )
      : 0;

  const currencyRows = dashboard.totals_by_currency?.length
    ? dashboard.totals_by_currency
    : [];

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-dashboard-range>
        <label class="field date">
          <span class="field-label">Desde</span>
          <input type="date" name="from" value="${escapeHtml(range.from)}" />
        </label>
        <label class="field date">
          <span class="field-label">Hasta</span>
          <input type="date" name="to" value="${escapeHtml(range.to)}" />
        </label>
        <div class="filter-actions">
          <button type="submit" class="btn btn-primary">${icon("calendar", 15)} Aplicar período</button>
          <button type="button" class="btn btn-ghost" data-month>Mes actual</button>
        </div>
      </form>

      <section class="dashboard-focus" aria-label="Control de cobros">
        <div class="dashboard-focus-main">
          <div class="dashboard-focus-kicker"><span></span> Control de cobros</div>
          <p class="dashboard-focus-label">Importe cobrado</p>
          <strong class="dashboard-focus-value">${money(dashboard.total_collected_usd, "USD")}</strong>
          <p class="dashboard-focus-caption">De ${money(dashboard.total_agreed_usd, "USD")} acordados</p>
          <div class="dashboard-focus-progress">
            <div class="dashboard-focus-progress-label">
              <span>Avance de cobro</span>
              <strong>${number(collectRatio, 1)}%</strong>
            </div>
            <div class="dashboard-focus-track" role="progressbar" aria-label="Avance de cobro" aria-valuenow="${Math.round(collectRatio)}" aria-valuemin="0" aria-valuemax="100">
              <span style="width:${collectRatio}%"></span>
            </div>
          </div>
        </div>
        <div class="dashboard-focus-side">
          <div class="dashboard-focus-balance">
            <span>Saldo por cobrar</span>
            <strong>${money(dashboard.receivable_usd, "USD")}</strong>
            <small>De los documentos del período</small>
          </div>
          <div class="dashboard-focus-balance">
            <span>Comisiones pendientes</span>
            <strong>${money(dashboard.commissions_pending_usd, "USD")}</strong>
            <small>Disponibles para liquidar</small>
          </div>
        </div>
      </section>

      <div class="stat-grid dashboard-metrics">
        ${statCard("Documentos del período", number(totalServices, 0), `${statusTotals} con estado registrado`, "services", "brand")}
        ${statCard("Participación empresa", money(dashboard.company_share_usd, "USD"), "50% de los pagos aplicados", "building", "blue")}
        ${statCard("Comisiones generadas", money(dashboard.commissions_generated_usd, "USD"), "Fondo de trabajadores", "commissions", "brand")}
        ${statCard("Liquidaciones pagadas", money(dashboard.settlements_paid_usd, "USD"), "Pagadas en el período", "settlements", "blue")}
      </div>

      <div class="grid-2-1">
        <section class="card">
          <header class="card-head">
            <div>
              <h2>Documentos por estado</h2>
              <p>Distribución de presupuestos y facturas en el período.</p>
            </div>
            <button type="button" class="btn btn-ghost btn-sm" data-go="services">Ver todos ${icon("chevron-right", 14)}</button>
          </header>
          <div class="card-body">
            ${renderStatusProgress(dashboard.services_by_status || [], totalServices)}
          </div>
        </section>

        <section class="card">
          <header class="card-head">
            <div>
              <h2>Cobros por moneda</h2>
              <p>Importes confirmados y su equivalente en USD.</p>
            </div>
          </header>
          <div class="card-body">
            ${
              currencyRows.length
                ? `<div class="currency-list">${currencyRows
                    .map(
                      (row) => `
                  <div class="currency-row">
                    <span class="currency-code">${escapeHtml(row.currency_code)}</span>
                    <div>
                      <div class="amount">${money(row.original_amount, row.currency_code)}</div>
                      <div class="small muted">${money(row.usd_amount, "USD")} equivalente</div>
                    </div>
                    <span class="tag">${row.currency_code === "USD" ? "Base" : "Convertido"}</span>
                  </div>`,
                    )
                    .join("")}</div>`
                : `<div class="empty-state compact"><span class="empty-icon">${icon("wallet", 24)}</span><h3>Sin cobros confirmados</h3><p>Confirme pagos para ver los totales por moneda.</p></div>`
            }
          </div>
        </section>
      </div>

      <div class="grid-2">
        <section class="card">
          <header class="card-head">
            <div>
              <h2>Documentos recientes</h2>
              <p>Últimos presupuestos y facturas del período.</p>
            </div>
            <button type="button" class="btn btn-ghost btn-sm" data-go="services">Abrir módulo</button>
          </header>
          <div class="card-body flush">
            <div class="table-wrap">
              <table class="table">
                <thead><tr><th>Documento</th><th>Cliente</th><th class="num">Saldo</th><th>Estado</th></tr></thead>
                <tbody>
                  ${
                    services.items.length
                      ? services.items
                          .map(
                            (service) => `
                    <tr class="row-click" data-service="${service.id}">
                      <td>
                        <span class="cell-main">${escapeHtml(service.invoice_number || service.code)}</span>
                        <span class="cell-sub">${escapeHtml(service.description)}</span>
                      </td>
                      <td>${escapeHtml(service.customer_name)}</td>
                      <td class="num">${money(serviceBalance(service), "USD")}</td>
                      <td>${statusPill(service.status)}</td>
                    </tr>`,
                          )
                          .join("")
                      : `<tr><td colspan="4"><div class="empty-state compact"><h3>Sin documentos</h3></div></td></tr>`
                  }
                </tbody>
              </table>
            </div>
          </div>
        </section>

        <section class="card">
          <header class="card-head">
            <div>
              <h2>Cobros recientes</h2>
              <p>Pagos internos generados al marcar facturas como pagadas.</p>
            </div>
            <button type="button" class="btn btn-ghost btn-sm" data-go="services">Ver facturas</button>
          </header>
          <div class="card-body flush">
            <div class="table-wrap">
              <table class="table">
                <thead><tr><th>Cobro</th><th>Método</th><th class="num">Importe</th><th>Estado</th></tr></thead>
                <tbody>
                  ${
                    payments.items.length
                      ? payments.items
                          .map(
                            (payment) => `
                    <tr class="${
                      payment.applications?.[0]?.service_id ? "row-click" : ""
                    }" data-service="${payment.applications?.[0]?.service_id || ""}">
                      <td>
                        <span class="cell-main">${escapeHtml(payment.payment_number)}</span>
                        <span class="cell-sub">${escapeHtml(payment.payment_date)}</span>
                      </td>
                      <td>${escapeHtml(payment.payment_method_name)}</td>
                      <td class="num">${money(payment.original_amount, payment.currency_code)}</td>
                      <td>${statusPill(payment.status)}</td>
                    </tr>`,
                          )
                          .join("")
                      : `<tr><td colspan="4"><div class="empty-state compact"><h3>Sin cobros</h3></div></td></tr>`
                  }
                </tbody>
              </table>
            </div>
          </div>
        </section>
      </div>

      <section class="card">
        <header class="card-head">
          <div>
            <h2>Acciones rápidas</h2>
            <p>Atajos para las tareas más frecuentes.</p>
          </div>
        </header>
        <div class="card-body">
          <div class="quick-actions">
            ${quickAction("services", "Nuevo presupuesto", "Crear cliente y cotización", "services", "#/services?new=1")}
            ${quickAction("commissions", "Ver comisiones", "Saldos por trabajador", "commissions")}
            ${quickAction("settlements", "Liquidar comisiones", "Cerrar la quincena", "settlements")}
            ${quickAction("reports", "Ver reportes", "Analizar el período", "reports")}
          </div>
        </div>
      </section>
    </div>
  `;

  const rangeForm = qs("[data-dashboard-range]", container);
  rangeForm?.addEventListener("submit", (event) => {
    event.preventDefault();
    const data = new FormData(rangeForm);
    range = {
      from: data.get("from") || monthStart(),
      to: data.get("to") || today(),
    };
    render(container);
  });
  qs("[data-month]", container)?.addEventListener("click", () => {
    range = { from: monthStart(), to: today() };
    render(container);
  });
  container.querySelectorAll("[data-go]").forEach((button) => {
    button.addEventListener("click", () => {
      location.hash = button.dataset.hash || `#/${button.dataset.go}`;
    });
  });
  container.querySelectorAll("[data-service]").forEach((row) => {
    row.addEventListener("click", () => {
      if (!row.dataset.service) return;
      location.hash = `#/services?service=${row.dataset.service}`;
    });
  });
}

function statCard(label, value, meta, iconName, tone) {
  return `
    <article class="stat-card ${tone}">
      <div class="stat-top">
        <span class="stat-label">${escapeHtml(label)}</span>
        <span class="stat-icon">${icon(iconName, 18)}</span>
      </div>
      <div class="stat-value">${escapeHtml(value)}</div>
      <div class="stat-meta">${escapeHtml(meta)}</div>
    </article>
  `;
}

function renderStatusProgress(items, total) {
  const labels = {
    quote: "Presupuestos",
    in_process: "Facturas en proceso",
    paid: "Pagadas",
    cancelled: "Anuladas",
  };
  const tones = {
    quote: "amber",
    in_process: "blue",
    paid: "",
    cancelled: "slate",
  };
  if (!items.length || total <= 0) {
    return `<div class="empty-state compact"><span class="empty-icon">${icon("services", 24)}</span><h3>Sin documentos en el período</h3><p>Cree un presupuesto para comenzar a medir la operación.</p></div>`;
  }
  return `<div class="progress-list">${items
    .map((item) => {
      const count = Number(item.count || 0);
      const share = total > 0 ? (count / total) * 100 : 0;
      return `
        <div class="progress-item">
          <div class="progress-top">
            <span>${escapeHtml(labels[item.status] || item.status)}</span>
            <span>${number(count, 0)} (${number(share, 1)}%)</span>
          </div>
          <div class="progress-track">
            <div class="progress-fill ${tones[item.status] || ""}" style="width:${Math.max(
              2,
              share,
            )}%"></div>
          </div>
        </div>
      `;
    })
    .join("")}</div>`;
}

function quickAction(route, title, subtitle, iconName, hash) {
  return `
    <button type="button" class="quick-action" data-go="${route}" data-hash="${escapeHtml(
      hash || `#/${route}`,
    )}">
      <span class="qa-icon">${icon(iconName, 17)}</span>
      <span>
        <strong>${escapeHtml(title)}</strong>
        <span>${escapeHtml(subtitle)}</span>
      </span>
    </button>
  `;
}
