import { api } from "../api.js";
import {
  bindPagination,
  dateTime,
  escapeHtml,
  icon,
  modal,
  pagination,
  qs,
  setActions,
  setTitle,
} from "../ui.js";
import { detailItem, errorMessage, jsonPreview, tableEmpty } from "./common.js";

const filters = {
  entity_type: "",
  action: "",
  from: "",
  to: "",
  page: 1,
  page_size: 25,
};

const ENTITY_TYPES = [
  ["user", "Usuario"],
  ["customer", "Cliente"],
  ["worker", "Trabajador"],
  ["service", "Servicio"],
  ["payment", "Pago"],
  ["commission", "Comisión"],
  ["settlement", "Liquidación"],
  ["exchange_rate", "Tasa de cambio"],
  ["service_type", "Tipo de servicio"],
  ["payment_method", "Método de pago"],
  ["excel_import", "Importación Excel"],
  ["auth", "Autenticación"],
];

const ACTIONS = [
  ["create", "Crear"],
  ["update", "Actualizar"],
  ["confirm", "Confirmar"],
  ["void", "Anular"],
  ["login", "Inicio de sesión"],
  ["logout", "Cierre de sesión"],
  ["preview", "Previsualizar"],
  ["import", "Importar"],
  ["assign", "Asignar"],
  ["unassign", "Retirar"],
];

export async function render(container) {
  setTitle("Auditoría", "Registro inmutable de las operaciones realizadas en el sistema.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
  ]);

  const params = { page: filters.page, page_size: filters.page_size };
  if (filters.entity_type) params.entity_type = filters.entity_type;
  if (filters.action) params.action = filters.action;
  if (filters.from) params.from = filters.from;
  if (filters.to) params.to = filters.to;

  const page = await api.get("/audit-logs", params);
  const pager = pagination(page);

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field">
          <span class="field-label">Entidad</span>
          <select name="entity_type">
            <option value="">Todas</option>
            ${ENTITY_TYPES.map(
              ([value, label]) =>
                `<option value="${value}" ${
                  filters.entity_type === value ? "selected" : ""
                }>${label}</option>`,
            ).join("")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Acción</span>
          <select name="action">
            <option value="">Todas</option>
            ${ACTIONS.map(
              ([value, label]) =>
                `<option value="${value}" ${
                  filters.action === value ? "selected" : ""
                }>${label}</option>`,
            ).join("")}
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

      <div class="table-card">
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr>
                <th>Fecha</th>
                <th>Usuario</th>
                <th>Acción</th>
                <th>Entidad</th>
                <th>Identificador</th>
                <th>IP</th>
                <th class="cell-actions">Detalle</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(auditRow).join("")
                  : tableEmpty(
                      7,
                      "Sin registros",
                      "No hay eventos para los filtros seleccionados.",
                      "audit",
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
    filters.entity_type = String(data.get("entity_type") || "");
    filters.action = String(data.get("action") || "");
    filters.from = String(data.get("from") || "");
    filters.to = String(data.get("to") || "");
    filters.page = 1;
    render(container);
  });
  qs("[data-clear]", container)?.addEventListener("click", () => {
    Object.assign(filters, {
      entity_type: "",
      action: "",
      from: "",
      to: "",
      page: 1,
    });
    render(container);
  });
  bindPagination(container, (pageNumber) => {
    filters.page = pageNumber;
    render(container);
  });

  container.querySelectorAll("[data-id]").forEach((row) => {
    const entry = page.items.find((item) => item.id === row.dataset.id);
    if (!entry) return;
    row.addEventListener("click", () => openDetail(entry));
  });
}

function auditRow(entry) {
  const hasChanges = entry.before_data !== null || entry.after_data !== null;
  return `
    <tr class="row-click" data-id="${entry.id}">
      <td class="nowrap">${dateTime(entry.created_at)}</td>
      <td>${entry.username ? `<span class="cell-main">${escapeHtml(entry.username)}</span>` : `<span class="muted">Sistema</span>`}</td>
      <td><span class="pill pill-muted"><span class="pill-dot"></span>${escapeHtml(actionLabel(entry.action))}</span></td>
      <td>${escapeHtml(entityLabel(entry.entity_type))}</td>
      <td class="mono small">${entry.entity_id ? escapeHtml(shortId(entry.entity_id)) : "—"}</td>
      <td class="mono small">${escapeHtml(entry.ip_address || "—")}</td>
      <td class="cell-actions">
        <div class="row-actions">
          <button type="button" class="icon-btn" title="Ver detalle" aria-label="Ver detalle">
            ${icon(hasChanges ? "eye" : "info", 15)}
          </button>
        </div>
      </td>
    </tr>
  `;
}

function openDetail(entry) {
  modal({
    title: "Evento de auditoría",
    subtitle: `${entityLabel(entry.entity_type)} · ${actionLabel(entry.action)}`,
    size: "lg",
    body: `
      <div class="stack">
        <div class="detail-grid">
          ${detailItem("Fecha y hora", dateTime(entry.created_at))}
          ${detailItem("Usuario", entry.username || "Sistema")}
          ${detailItem("Acción", actionLabel(entry.action))}
          ${detailItem("Entidad", entityLabel(entry.entity_type))}
          ${detailItem("Identificador", entry.entity_id || "—", { mono: true })}
          ${detailItem("Dirección IP", entry.ip_address || "—")}
        </div>

        ${
          entry.before_data !== null || entry.after_data !== null
            ? `<div class="grid-2">
                <div>
                  <div class="section-title"><h2>Antes</h2></div>
                  <pre class="mono code-block">${
                    entry.before_data === null
                      ? "Sin datos previos"
                      : escapeHtml(jsonPreview(entry.before_data))
                  }</pre>
                </div>
                <div>
                  <div class="section-title"><h2>Después</h2></div>
                  <pre class="mono code-block">${
                    entry.after_data === null
                      ? "Sin datos posteriores"
                      : escapeHtml(jsonPreview(entry.after_data))
                  }</pre>
                </div>
              </div>`
            : `<div class="notice">${icon("info", 16)} Este evento no registra cambios de datos.</div>`
        }
      </div>
    `,
    footer: `<button type="button" class="btn btn-ghost" data-close>Volver</button>`,
    onMount(root, close) {
      root.querySelector("[data-close]").addEventListener("click", close);
    },
  });
}

function entityLabel(value) {
  return ENTITY_TYPES.find(([key]) => key === value)?.[1] || value || "—";
}

function actionLabel(value) {
  return ACTIONS.find(([key]) => key === value)?.[1] || value || "—";
}

function shortId(value) {
  const text = String(value);
  return text.length > 13 ? `${text.slice(0, 8)}…${text.slice(-4)}` : text;
}
