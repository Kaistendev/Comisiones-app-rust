import { api } from "../api.js";
import {
  date,
  downloadCsv,
  escapeHtml,
  icon,
  loadingState,
  money,
  monthStart,
  number,
  qs,
  setActions,
  setTitle,
  statusLabel,
  statusPill,
  toast,
  today,
} from "../ui.js";
import { errorMessage, tableEmpty } from "./common.js";

const TABS = [
  ["summary", "Resumen"],
  ["revenue", "Ingresos"],
  ["services", "Servicios"],
  ["commissions", "Comisiones"],
  ["settlements", "Liquidaciones"],
];

let activeTab = "summary";
let range = { from: monthStart(), to: today() };
let lastData = null;

export async function render(container) {
  setTitle("Reportes", "Indicadores financieros y operativos del período seleccionado.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    {
      label: "Exportar",
      icon: "download",
      variant: "ghost",
      onClick: () => exportCurrent(),
    },
  ]);

  container.innerHTML = loadingState("Calculando reportes.");

  const endpoint = {
    summary: "/reports/dashboard",
    revenue: "/reports/revenue",
    services: "/reports/services",
    commissions: "/reports/commissions",
    settlements: "/reports/settlements",
  }[activeTab];

  let data;
  try {
    data = await api.get(endpoint, range);
  } catch (error) {
    container.innerHTML = `
      <div class="card"><div class="card-body">
        <div class="empty-state">
          <span class="empty-icon">${icon("alert-triangle", 28)}</span>
          <h3>No se pudo generar el reporte</h3>
          <p>${escapeHtml(errorMessage(error))}</p>
        </div>
      </div></div>`;
    return;
  }
  lastData = data;

  container.innerHTML = `
    <div class="stack">
      <div class="tab-row">
        <div class="tabs">
          ${TABS.map(
            ([id, label]) =>
              `<button type="button" class="tab ${
                activeTab === id ? "is-active" : ""
              }" data-tab="${id}">${escapeHtml(label)}</button>`,
          ).join("")}
        </div>
        <form class="filters" data-range style="margin:0">
          <label class="field date">
            <span class="field-label">Desde</span>
            <input type="date" name="from" value="${escapeHtml(range.from)}" />
          </label>
          <label class="field date">
            <span class="field-label">Hasta</span>
            <input type="date" name="to" value="${escapeHtml(range.to)}" />
          </label>
          <div class="filter-actions">
            <button type="submit" class="btn btn-primary btn-sm">${icon(
              "calendar",
              14,
            )} Aplicar</button>
            <button type="button" class="btn btn-ghost btn-sm" data-month>Mes actual</button>
          </div>
        </form>
      </div>
      <div data-report>${renderReport(data)}</div>
    </div>
  `;

  container.querySelectorAll("[data-tab]").forEach((button) => {
    button.addEventListener("click", () => {
      activeTab = button.dataset.tab;
      render(container);
    });
  });
  const form = qs("[data-range]", container);
  form?.addEventListener("submit", (event) => {
    event.preventDefault();
    const data = new FormData(form);
    range = {
      from: String(data.get("from") || range.from),
      to: String(data.get("to") || range.to),
    };
    render(container);
  });
  qs("[data-month]", container)?.addEventListener("click", () => {
    range = { from: monthStart(), to: today() };
    render(container);
  });
}

function renderReport(data) {
  if (activeTab === "summary") return renderSummary(data);
  if (activeTab === "revenue") return renderRevenue(data);
  if (activeTab === "services") return renderServices(data);
  if (activeTab === "commissions") return renderCommissions(data);
  return renderSettlements(data);
}

function statCard(label, value, meta, iconName, tone = "brand") {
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

function renderSummary(data) {
  const totalServices = Number(data.total_services || 0);
  const agreed = Number(data.total_agreed_usd || 0);
  const collected = Number(data.total_collected_usd || 0);
  const ratio = agreed > 0 ? Math.min(100, (collected / agreed) * 100) : 0;
  const statusRows = data.services_by_status || [];
  const statusTotal = statusRows.reduce((sum, row) => sum + Number(row.count || 0), 0) || 1;

  return `
    <div class="stack">
      <div class="stat-grid">
        ${statCard("Servicios", number(totalServices, 0), `${formatRange(data)}`, "services", "brand")}
        ${statCard("Importe acordado", money(agreed, "USD"), "Valor de los servicios del período", "file", "blue")}
        ${statCard("Cobrado", money(collected, "USD"), `${number(ratio, 1)}% del acordado`, "wallet", "amber")}
        ${statCard("Por cobrar", money(data.receivable_usd, "USD"), "Saldo pendiente", "clock", "rose")}
      </div>
      <div class="stat-grid">
        ${statCard("Participación empresa", money(data.company_share_usd, "USD"), "Sobre pagos aplicados", "building", "violet")}
        ${statCard("Comisiones generadas", money(data.commissions_generated_usd, "USD"), "Fondo de trabajadores", "commissions", "brand")}
        ${statCard("Comisiones pendientes", money(data.commissions_pending_usd, "USD"), "Aún no liquidadas", "percent", "amber")}
        ${statCard("Liquidaciones pagadas", money(data.settlements_paid_usd, "USD"), "Confirmadas en el período", "settlements", "blue")}
      </div>

      <div class="grid-2">
        <section class="card">
          <header class="card-head">
            <div>
              <h2>Servicios por estado</h2>
              <p>Distribución de los servicios registrados.</p>
            </div>
          </header>
          <div class="card-body">
            ${
              statusRows.length
                ? `<div class="stack">${statusRows
                    .map((row) => {
                      const width = Math.max(2, Math.round((Number(row.count) / statusTotal) * 100));
                      return `
                        <div>
                          <div class="row-split" style="margin-bottom:5px">
                            <span>${statusPill(row.status)}</span>
                            <strong>${number(row.count, 0)}</strong>
                          </div>
                          <div style="height:8px;border-radius:999px;background:var(--surface-3);overflow:hidden">
                            <div style="height:100%;width:${width}%;background:var(--brand)"></div>
                          </div>
                        </div>`;
                    })
                    .join("")}</div>`
                : `<div class="empty-state compact"><h3>Sin servicios</h3><p>No hay servicios en el período.</p></div>`
            }
          </div>
        </section>

        <section class="card">
          <header class="card-head">
            <div>
              <h2>Cobros por moneda</h2>
              <p>Importes confirmados y equivalente en USD.</p>
            </div>
          </header>
          <div class="card-body">
            ${
              data.totals_by_currency?.length
                ? `<div class="stack">${data.totals_by_currency
                    .map(
                      (row) => `
                    <div class="row-split">
                      <div>
                        <span class="cell-main">${money(row.original_amount, row.currency_code)}</span>
                        <span class="cell-sub">${escapeHtml(row.currency_code)}</span>
                      </div>
                      <strong>${money(row.usd_amount, "USD")}</strong>
                    </div>`,
                    )
                    .join("")}</div>`
                : `<div class="empty-state compact"><h3>Sin cobros</h3><p>No hay pagos confirmados en el período.</p></div>`
            }
          </div>
        </section>
      </div>
    </div>
  `;
}

function renderRevenue(data) {
  const rows = data.rows || [];
  return `
    <div class="stack">
      <div class="stat-grid">
        ${statCard("Total cobrado", money(data.total_usd, "USD"), formatRange(data), "wallet", "brand")}
        ${statCard("Monedas usadas", number(rows.length, 0), "Con pagos confirmados", "catalog", "blue")}
        ${statCard("Métodos usados", number((data.by_method || []).length, 0), "Canales de cobro", "payments", "violet")}
      </div>
      <div class="grid-2">
        <section class="card">
          <header class="card-head"><div><h2>Por moneda</h2><p>Importe original y equivalente USD.</p></div></header>
          <div class="table-wrap">
            <table class="table">
              <thead><tr><th>Moneda</th><th class="num">Pagos</th><th class="num">Importe original</th><th class="num">USD</th></tr></thead>
              <tbody>
                ${
                  rows.length
                    ? rows
                        .map(
                          (row) => `
                    <tr>
                      <td><span class="cell-main">${escapeHtml(row.currency_code)}</span></td>
                      <td class="num">${number(row.payment_count, 0)}</td>
                      <td class="num">${money(row.original_amount, row.currency_code)}</td>
                      <td class="num"><strong>${money(row.usd_amount, "USD")}</strong></td>
                    </tr>`,
                        )
                        .join("")
                    : tableEmpty(4, "Sin ingresos", "No hay pagos confirmados en el período.", "payments")
                }
              </tbody>
            </table>
          </div>
        </section>

        <section class="card">
          <header class="card-head"><div><h2>Por método de pago</h2><p>Distribución del cobro en USD.</p></div></header>
          <div class="table-wrap">
            <table class="table">
              <thead><tr><th>Método</th><th class="num">Pagos</th><th class="num">USD</th></tr></thead>
              <tbody>
                ${
                  data.by_method?.length
                    ? data.by_method
                        .map(
                          (row) => `
                    <tr>
                      <td>${escapeHtml(row.method_name)}</td>
                      <td class="num">${number(row.payment_count, 0)}</td>
                      <td class="num"><strong>${money(row.usd_amount, "USD")}</strong></td>
                    </tr>`,
                        )
                        .join("")
                    : tableEmpty(3, "Sin métodos", "No hay pagos en el período.", "payments")
                }
              </tbody>
            </table>
          </div>
        </section>
      </div>
    </div>
  `;
}

function renderServices(data) {
  return `
    <div class="stack">
      ${serviceTable("Por cliente", data.by_customer || [], "customers")}
      ${serviceTable("Por tipo de servicio", data.by_type || [], "catalog")}
      ${serviceTable("Por estado", data.by_status || [], "services", true)}
    </div>
  `;
}

function serviceTable(title, rows, iconName, statusLabels = false) {
  return `
    <section class="card">
      <header class="card-head"><div><h2>${escapeHtml(title)}</h2><p>Acordado, cobrado y pendiente en USD.</p></div></header>
      <div class="table-wrap">
        <table class="table">
          <thead>
            <tr>
              <th>${statusLabels ? "Estado" : "Grupo"}</th>
              <th class="num">Servicios</th>
              <th class="num">Acordado</th>
              <th class="num">Cobrado</th>
              <th class="num">Pendiente</th>
            </tr>
          </thead>
          <tbody>
            ${
              rows.length
                ? rows
                    .map(
                      (row) => `
                <tr>
                  <td>${
                    statusLabels
                      ? statusPill(row.label)
                      : `<span class="cell-main">${escapeHtml(row.label)}</span>`
                  }</td>
                  <td class="num">${number(row.count, 0)}</td>
                  <td class="num">${money(row.agreed_usd, "USD")}</td>
                  <td class="num">${money(row.collected_usd, "USD")}</td>
                  <td class="num"><strong>${money(row.pending_usd, "USD")}</strong></td>
                </tr>`,
                    )
                    .join("")
                : tableEmpty(5, "Sin datos", "No hay servicios en el período.", iconName)
            }
          </tbody>
        </table>
      </div>
    </section>
  `;
}

function renderCommissions(data) {
  const rows = data.rows || [];
  const totals = rows.reduce(
    (acc, row) => {
      acc.generated += Number(row.generated_usd || 0);
      acc.settled += Number(row.settled_usd || 0);
      acc.pending += Number(row.pending_usd || 0);
      return acc;
    },
    { generated: 0, settled: 0, pending: 0 },
  );

  return `
    <div class="stack">
      <div class="stat-grid">
        ${statCard("Comisiones generadas", money(totals.generated, "USD"), formatRange(data), "commissions", "brand")}
        ${statCard("Liquidado", money(totals.settled, "USD"), "Pagado a trabajadores", "settlements", "blue")}
        ${statCard("Pendiente", money(totals.pending, "USD"), "Por liquidar", "clock", "amber")}
      </div>
      <section class="card">
        <header class="card-head"><div><h2>Comisiones por trabajador</h2><p>Generadas, liquidadas y pendientes en el período.</p></div></header>
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr><th>Trabajador</th><th class="num">Comisiones</th><th class="num">Generado</th><th class="num">Liquidado</th><th class="num">Pendiente</th></tr>
            </thead>
            <tbody>
              ${
                rows.length
                  ? rows
                      .map(
                        (row) => `
                  <tr>
                    <td><span class="cell-main">${escapeHtml(row.worker_name)}</span></td>
                    <td class="num">${number(row.commission_count, 0)}</td>
                    <td class="num">${money(row.generated_usd, "USD")}</td>
                    <td class="num">${money(row.settled_usd, "USD")}</td>
                    <td class="num"><strong>${money(row.pending_usd, "USD")}</strong></td>
                  </tr>`,
                      )
                      .join("")
                  : tableEmpty(5, "Sin comisiones", "No hay comisiones generadas en el período.", "commissions")
              }
            </tbody>
          </table>
        </div>
      </section>
    </div>
  `;
}

function renderSettlements(data) {
  const rows = data.rows || [];
  return `
    <div class="stack">
      <div class="stat-grid">
        ${statCard("Total liquidado", money(data.total_usd, "USD"), formatRange(data), "settlements", "brand")}
        ${statCard("Liquidaciones", number(rows.length, 0), "Registradas en el período", "file", "blue")}
      </div>
      <section class="card">
        <header class="card-head"><div><h2>Liquidaciones del período</h2><p>Detalle por trabajador y estado.</p></div></header>
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr><th>Liquidación</th><th>Quincena</th><th>Registrada</th><th class="num">Monto</th><th class="num">USD</th><th>Estado</th></tr>
            </thead>
            <tbody>
              ${
                rows.length
                  ? rows
                      .map(
                        (row) => `
                  <tr>
                    <td><span class="cell-main">${escapeHtml(row.settlement_number)}</span></td>
                    <td class="nowrap">${date(row.period_start)} – ${date(row.period_end)}</td>
                    <td class="nowrap">${date(row.settlement_date)}</td>
                    <td class="num">${money(row.total_amount, row.currency_code)}</td>
                    <td class="num"><strong>${money(row.total_amount_usd, "USD")}</strong></td>
                    <td>${statusPill(row.status)}</td>
                  </tr>`,
                      )
                      .join("")
                  : tableEmpty(6, "Sin liquidaciones", "No hay liquidaciones en el período.", "settlements")
              }
            </tbody>
          </table>
        </div>
      </section>
    </div>
  `;
}

function formatRange(data) {
  return `Del ${date(data.from)} al ${date(data.to)}`;
}

function exportCurrent() {
  if (!lastData) {
    toast("No hay datos para exportar", "info");
    return;
  }
  try {
    if (activeTab === "summary") {
      downloadCsv("reporte-resumen.csv", [
        { Indicador: "Servicios", Valor: lastData.total_services },
        { Indicador: "Importe acordado USD", Valor: lastData.total_agreed_usd },
        { Indicador: "Cobrado USD", Valor: lastData.total_collected_usd },
        { Indicador: "Por cobrar USD", Valor: lastData.receivable_usd },
        { Indicador: "Participación empresa USD", Valor: lastData.company_share_usd },
        { Indicador: "Comisiones generadas USD", Valor: lastData.commissions_generated_usd },
        { Indicador: "Comisiones pendientes USD", Valor: lastData.commissions_pending_usd },
        { Indicador: "Liquidaciones pagadas USD", Valor: lastData.settlements_paid_usd },
      ]);
    } else if (activeTab === "revenue") {
      downloadCsv(
        "reporte-ingresos.csv",
        (lastData.rows || []).map((row) => ({
          Moneda: row.currency_code,
          Pagos: row.payment_count,
          "Importe original": row.original_amount,
          "USD": row.usd_amount,
        })),
      );
    } else if (activeTab === "services") {
      const rows = [];
      ["by_customer", "by_type", "by_status"].forEach((key) => {
        (lastData[key] || []).forEach((row) => {
          rows.push({
            Grupo: key.replace("by_", ""),
            Etiqueta: row.label,
            Servicios: row.count,
            "Acordado USD": row.agreed_usd,
            "Cobrado USD": row.collected_usd,
            "Pendiente USD": row.pending_usd,
          });
        });
      });
      downloadCsv("reporte-servicios.csv", rows);
    } else if (activeTab === "commissions") {
      downloadCsv(
        "reporte-comisiones.csv",
        (lastData.rows || []).map((row) => ({
          Trabajador: row.worker_name,
          Comisiones: row.commission_count,
          "Generado USD": row.generated_usd,
          "Liquidado USD": row.settled_usd,
          "Pendiente USD": row.pending_usd,
        })),
      );
    } else {
      downloadCsv(
        "reporte-liquidaciones.csv",
        (lastData.rows || []).map((row) => ({
          Liquidación: row.settlement_number,
          Quincena: `${row.period_start} – ${row.period_end}`,
          Registrada: row.settlement_date,
          Moneda: row.currency_code,
          Monto: row.total_amount,
          "USD": row.total_amount_usd,
          Estado: statusLabel(row.status),
        })),
      );
    }
    toast("Reporte exportado", "success");
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}
