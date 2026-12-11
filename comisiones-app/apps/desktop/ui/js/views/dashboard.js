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
      label: "Nuevo servicio",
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

      <div class="stat-grid">
        ${statCard("Servicios del período", number(totalServices, 0), `${statusTotals} con estado registrado`, "services", "brand")}
        ${statCard("Importe acordado", money(dashboard.total_agreed_usd, "USD"), "Servicios valorados en USD", "file", "blue")}
        ${statCard("Cobrado", money(dashboard.total_collected_usd, "USD"), `${number(collectRatio, 1)}% del importe acordado`, "wallet", "amber")}
        ${statCard("Por cobrar", money(dashboard.receivable_usd, "USD"), "Saldo pendiente de cobro", "clock", "rose")}
      </div>

      <div class="stat-grid">
        ${statCard("Participación empresa", money(dashboard.company_share_usd, "USD"), "50% de los pagos aplicados", "building", "violet")}
        ${statCard("Comisiones generadas", money(dashboard.commissions_generated_usd, "USD"), "Fondo de trabajadores", "commissions", "brand")}
        ${statCard("Comisiones pendientes", money(dashboard.commissions_pending_usd, "USD"), "Aún no liquidadas", "percent", "amber")}
        ${statCard("Liquidaciones pagadas", money(dashboard.settlements_paid_usd, "USD"), "Confirmadas en el período", "settlements", "blue")}
      </div>

      <div class="grid-2-1">
        <section class="card">
          <header class="card-head">
            <div>
              <h2>Servicios por estado</h2>
              <p>Distribución de los servicios registrados en el período.</p>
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
              <h2>Servicios recientes</h2>
              <p>Últimos servicios registrados en el período.</p>
            </div>
            <button type="button" class="btn btn-ghost btn-sm" data-go="services">Abrir módulo</button>
          </header>
          <div class="card-body flush">
            <div class="table-wrap">
              <table class="table">
                <thead><tr><th>Servicio</th><th>Cliente</th><th class="num">Saldo</th><th>Estado</th></tr></thead>
                <tbody>
                  ${
                    services.items.length
                      ? services.items
                          .map(
                            (service) => `
                    <tr class="row-click" data-service="${service.id}">
                      <td>
                        <span class="cell-main">${escapeHtml(service.code)}</span>
                        <span class="cell-sub">${escapeHtml(service.description)}</span>
                      </td>
                      <td>${escapeHtml(service.customer_name)}</td>
                      <td class="num">${money(serviceBalance(service), "USD")}</td>
                      <td>${statusPill(service.status)}</td>
                    </tr>`,
                          )
                          .join("")
                      : `<tr><td colspan="4"><div class="empty-state compact"><h3>Sin servicios</h3></div></td></tr>`
                  }
                </tbody>
              </table>
            </div>
          </div>
        </section>

        <section class="card">
          <header class="card-head">
            <div>
              <h2>Pagos recientes</h2>
              <p>Últimos movimientos registrados.</p>
            </div>
            <button type="button" class="btn btn-ghost btn-sm" data-go="payments">Abrir módulo</button>
          </header>
          <div class="card-body flush">
            <div class="table-wrap">
              <table class="table">
                <thead><tr><th>Pago</th><th>Método</th><th class="num">Importe</th><th>Estado</th></tr></thead>
                <tbody>
                  ${
                    payments.items.length
                      ? payments.items
                          .map(
                            (payment) => `
                    <tr class="row-click" data-payment="${payment.id}">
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
                      : `<tr><td colspan="4"><div class="empty-state compact"><h3>Sin pagos</h3></div></td></tr>`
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
            ${quickAction("services", "Nuevo servicio", "Registrar un trabajo", "services")}
            ${quickAction("payments", "Registrar pago", "Aplicar un cobro", "payments")}
            ${quickAction("settlements", "Liquidar comisiones", "Pagar a trabajadores", "settlements")}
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
      location.hash = `#/${button.dataset.go}`;
    });
  });
  container.querySelectorAll("[data-service]").forEach((row) => {
    row.addEventListener("click", () => {
      location.hash = `#/services?service=${row.dataset.service}`;
    });
  });
  container.querySelectorAll("[data-payment]").forEach((row) => {
    row.addEventListener("click", () => {
      location.hash = `#/payments?payment=${row.dataset.payment}`;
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
    pending: "Pendientes",
    in_progress: "En proceso",
    finished: "Finalizados",
    cancelled: "Cancelados",
  };
  const tones = {
    pending: "amber",
    in_progress: "blue",
    finished: "",
    cancelled: "slate",
  };
  if (!items.length || total <= 0) {
    return `<div class="empty-state compact"><span class="empty-icon">${icon("services", 24)}</span><h3>Sin servicios en el período</h3><p>Registre un servicio para comenzar a medir la operación.</p></div>`;
  }
  return `<div class="progress-list">${items
    .map((item) => {
      const count = Number(item.count || 0);
      const share = total > 0 ? (count / total) * 100 : 0;
      return `
        <div class="progress-item">
          <div class="progress-top">
            <span>${escapeHtml(labels[item.status] || item.status)}</span>
            <span>${number(count, 0)} · ${number(share, 1)}%</span>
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

function quickAction(route, title, subtitle, iconName) {
  return `
    <button type="button" class="quick-action" data-go="${route}">
      <span class="qa-icon">${icon(iconName, 17)}</span>
      <span>
        <strong>${escapeHtml(title)}</strong>
        <span>${escapeHtml(subtitle)}</span>
      </span>
    </button>
  `;
}
