import { api } from "../api.js";
import {
  bindPagination,
  date,
  downloadCsv,
  escapeHtml,
  icon,
  modal,
  money,
  number,
  pagination,
  qs,
  setActions,
  setTitle,
  statusLabel,
  statusPill,
  toast,
} from "../ui.js";
import { state } from "../state.js";
import {
  detailItem,
  errorMessage,
  iconButton,
  moneyCell,
  tableEmpty,
  workerOptions,
} from "./common.js";

const filters = {
  worker_id: "",
  status: "",
  from: "",
  to: "",
  page: 1,
  page_size: 20,
};

export async function render(container, params = {}) {
  if (params.worker) filters.worker_id = params.worker;
  setTitle("Comisiones", "Participación de cada trabajador sobre los pagos confirmados.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    {
      label: "Exportar comisiones",
      icon: "download",
      variant: "ghost",
      onClick: () => exportCurrent(container),
    },
  ]);

  const query = { page: filters.page, page_size: filters.page_size };
  if (filters.worker_id) query.worker_id = filters.worker_id;
  if (filters.status) query.status = filters.status;
  if (filters.from) query.from = filters.from;
  if (filters.to) query.to = filters.to;

  const [page, balances] = await Promise.all([
    api.get("/commissions", query),
    api.get("/commissions/balances"),
  ]);
  const pager = pagination(page);
  const totals = balances.reduce(
    (acc, row) => {
      acc.generated += Number(row.generated_usd || 0);
      acc.settled += Number(row.settled_usd || 0);
      acc.pending += Number(row.pending_usd || 0);
      return acc;
    },
    { generated: 0, settled: 0, pending: 0 },
  );
  const pendingWorkers = balances.filter((row) => Number(row.pending_usd || 0) > 0);
  state.balances = balances;

  container.innerHTML = `
    <div class="stack">
      <div class="stat-grid">
        ${statCard("Comisiones generadas", money(totals.generated, "USD"), "Histórico acumulado", "commissions", "brand")}
        ${statCard("Liquidado", money(totals.settled, "USD"), "Pagado a trabajadores", "settlements", "blue")}
        ${statCard("Pendiente por liquidar", money(totals.pending, "USD"), `${number(
          pendingWorkers.length,
          0,
        )} trabajador${pendingWorkers.length === 1 ? "" : "es"} con saldo`, "clock", "amber")}
        ${statCard("Trabajadores con saldo", number(pendingWorkers.length, 0), "Saldos mayores que cero", "workers", "violet")}
      </div>

      <form class="filters" data-filter-form>
        <label class="field">
          <span class="field-label">Trabajador</span>
          <select name="worker_id">${workerOptions(filters.worker_id)}</select>
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            <option value="">Todos</option>
            ${["generated", "partially_settled", "settled", "reversed"]
              .map(
                (status) =>
                  `<option value="${status}" ${
                    filters.status === status ? "selected" : ""
                  }>${statusLabel(status)}</option>`,
              )
              .join("")}
          </select>
        </label>
        <label class="field date">
          <span class="field-label">Desde</span>
          <input type="date" name="from" value="${escapeHtml(filters.from)}" />
        </label>
        <label class="field date">
          <span class="field-label">Hasta</span>
          <input type="date" name="to" value="${escapeHtml(filters.to)}" />
        </label>
        <div class="filter-actions">
          <button type="submit" class="btn btn-primary">${icon("filter", 15)} Filtrar</button>
          <button type="button" class="btn btn-ghost" data-clear>Limpiar</button>
        </div>
      </form>

      ${
        pendingWorkers.length
          ? `<section class="card">
              <header class="card-head">
                <div>
                  <h2>Saldos pendientes por trabajador</h2>
                  <p>Importes aún no liquidados. Puede liquidarlos desde el módulo de liquidaciones.</p>
                </div>
                <button type="button" class="btn btn-ghost btn-sm" data-go-settlements>Ir a liquidaciones ${icon(
                  "chevron-right",
                  14,
                )}</button>
              </header>
              <div class="card-body">
                <div class="grid-3">
                  ${pendingWorkers
                    .map(
                      (row) => `
                    <div class="import-stat">
                      <span>${escapeHtml(row.worker_name)}</span>
                      <strong style="font-size:18px">${money(row.pending_usd, "USD")}</strong>
                      <div class="small muted">Generado ${money(row.generated_usd, "USD")} · Liquidado ${money(
                        row.settled_usd,
                        "USD",
                      )}</div>
                    </div>`,
                    )
                    .join("")}
                </div>
              </div>
            </section>`
          : ""
      }

      <div class="table-card">
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr>
                <th>Trabajador</th>
                <th>Servicio / pago</th>
                <th class="num">Base USD</th>
                <th class="num">Reparto</th>
                <th class="num">Importe</th>
                <th class="num">Ajustes</th>
                <th class="num">Liquidado</th>
                <th class="num">Pendiente</th>
                <th>Estado</th>
                <th>Generada</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(commissionRow).join("")
                  : tableEmpty(
                      11,
                      "No hay comisiones",
                      filters.worker_id || filters.status || filters.from || filters.to
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Las comisiones se generan al confirmar pagos aplicados a servicios.",
                      "commissions",
                    )
              }
            </tbody>
          </table>
        </div>
        <div class="table-foot">${pager.html}</div>
      </div>
    </div>
  `;

  const form = qs("[data-filter-form]", container);
  form?.addEventListener("submit", (event) => {
    event.preventDefault();
    const data = new FormData(form);
    filters.worker_id = String(data.get("worker_id") || "");
    filters.status = String(data.get("status") || "");
    filters.from = String(data.get("from") || "");
    filters.to = String(data.get("to") || "");
    filters.page = 1;
    render(container);
  });
  qs("[data-clear]", container)?.addEventListener("click", () => {
    Object.assign(filters, { worker_id: "", status: "", from: "", to: "", page: 1 });
    render(container);
  });
  qs("[data-go-settlements]", container)?.addEventListener("click", () => {
    location.hash = "#/settlements";
  });
  bindPagination(container, (pageNumber) => {
    filters.page = pageNumber;
    render(container);
  });
  container.querySelectorAll("[data-id]").forEach((row) => {
    const commission = page.items.find((item) => item.id === row.dataset.id);
    if (!commission) return;
    row.addEventListener("click", () => openDetail(commission));
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", (event) => {
        event.stopPropagation();
        if (button.dataset.action === "worker") {
          filters.worker_id = commission.worker_id;
          filters.page = 1;
          render(container);
        } else {
          openDetail(commission);
        }
      });
    });
  });

  async function exportCurrent() {
    try {
      const all = await api.get("/commissions", {
        ...query,
        page: 1,
        page_size: 500,
      });
      downloadCsv(
        "comisiones.csv",
        all.items.map((item) => ({
          Trabajador: item.worker_name,
          Servicio: item.service_code,
          Pago: item.payment_number,
          "Base USD": item.calculation_base_usd,
          "Porcentaje trabajadores": item.workers_percentage_snapshot,
          Participantes: item.participant_count_snapshot,
          "Importe USD": item.amount_usd,
          "Ajustes USD": item.adjusted_usd,
          "Liquidado USD": item.settled_usd,
          "Pendiente USD": item.pending_usd,
          Estado: statusLabel(item.status),
          Generada: date(item.generated_at),
        })),
      );
    } catch (error) {
      toast(errorMessage(error), "error");
    }
  }
}

function commissionRow(commission) {
  return `
    <tr class="row-click" data-id="${commission.id}">
      <td>
        <span class="cell-main">${escapeHtml(commission.worker_name)}</span>
        <span class="cell-sub">${escapeHtml(commission.payment_number)}</span>
      </td>
      <td>
        <span class="cell-main">${escapeHtml(commission.service_code)}</span>
        <span class="cell-sub">${escapeHtml(commission.payment_number)}</span>
      </td>
      <td class="num">${money(commission.calculation_base_usd, "USD")}</td>
      <td class="num">
        ${number(Number(commission.workers_percentage_snapshot) * 100, 0)}%
        <span class="cell-sub">${commission.participant_count_snapshot} part.</span>
      </td>
      <td class="num">${moneyCell(commission.amount_usd, "USD", "strong-num")}</td>
      <td class="num">${money(commission.adjusted_usd, "USD")}</td>
      <td class="num">${money(commission.settled_usd, "USD")}</td>
      <td class="num"><strong>${money(commission.pending_usd, "USD")}</strong></td>
      <td>${statusPill(commission.status)}</td>
      <td class="nowrap">${date(commission.generated_at)}</td>
      <td class="cell-actions">
        <div class="row-actions">
          ${iconButton("worker", "workers", "Ver comisiones del trabajador", "text-info")}
          ${iconButton("view", "eye", "Ver detalle")}
        </div>
      </td>
    </tr>
  `;
}

function openDetail(commission) {
  modal({
    title: `Comisión · ${commission.worker_name}`,
    subtitle: `${commission.payment_number} · ${commission.service_code}`,
    size: "md",
    body: `
      <div class="summary-strip">
        <div class="summary-item">
          <span>Importe generado</span>
          <strong>${money(commission.amount_usd, "USD")}</strong>
        </div>
        <div class="summary-item">
          <span>Ajustes</span>
          <strong>${money(commission.adjusted_usd, "USD")}</strong>
        </div>
        <div class="summary-item">
          <span>Liquidado</span>
          <strong>${money(commission.settled_usd, "USD")}</strong>
        </div>
        <div class="summary-item">
          <span>Pendiente</span>
          <strong>${money(commission.pending_usd, "USD")}</strong>
        </div>
      </div>
      <div class="detail-grid" style="margin-top:16px">
        ${detailItem("Trabajador", commission.worker_name)}
        ${detailItem("Estado", statusPill(commission.status), { html: true })}
        ${detailItem("Servicio", commission.service_code)}
        ${detailItem("Pago", commission.payment_number)}
        ${detailItem("Base de cálculo", money(commission.calculation_base_usd, "USD"))}
        ${detailItem("Participantes", String(commission.participant_count_snapshot))}
        ${detailItem(
          "Porcentaje trabajadores",
          `${number(Number(commission.workers_percentage_snapshot) * 100, 2)}%`,
        )}
        ${detailItem("Generada", date(commission.generated_at))}
      </div>
    `,
    footer: `<button type="button" class="btn btn-ghost" data-close>Volver</button>`,
    onMount(root, close) {
      root.querySelector("[data-close]").addEventListener("click", close);
    },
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
