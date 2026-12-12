// Utilidades compartidas por las pantallas de ServiTec.
import { api } from "../api.js";
import { state, customerById, workerById, currencyById } from "../state.js";
import {
  clean,
  escapeHtml,
  icon,
  modal,
  money,
  number,
  qs,
  statusPill,
  toast,
  toNumber,
  date,
  toMinorUnits,
} from "../ui.js";

export function round2(value) {
  const parsed = toNumber(value);
  return Math.round((parsed + Number.EPSILON) * 100) / 100;
}

export function decimalString(value) {
  const parsed = toNumber(value);
  return (Math.round((parsed + Number.EPSILON) * 100) / 100).toFixed(2);
}

export function serviceBalance(service) {
  const agreed = toNumber(service.agreed_usd);
  const paid = toNumber(service.paid_usd);
  return Math.max(0, round2(agreed - paid));
}

export function serviceBalanceOriginal(service) {
  const agreed = toNumber(service.agreed_amount);
  const agreedUsd = toNumber(service.agreed_usd);
  const paidUsd = toNumber(service.paid_usd);
  if (agreedUsd <= 0) return 0;
  const remainingUsd = Math.max(0, agreedUsd - paidUsd);
  const rate = toNumber(service.agreed_exchange_rate, 1) || 1;
  const originalByRate = remainingUsd * rate;
  return round2(Math.min(agreed, originalByRate));
}

export function statusOptions(items) {
  return items
    .map(
      ([value, label]) =>
        `<option value="${escapeHtml(value)}">${escapeHtml(label)}</option>`,
    )
    .join("");
}

export function tableEmpty(colspan, title, message = "", iconName = "inbox") {
  return `
    <tr>
      <td colspan="${colspan}">
        <div class="empty-state compact">
          <span class="empty-icon">${icon(iconName, 24)}</span>
          <h3>${escapeHtml(title)}</h3>
          ${message ? `<p>${escapeHtml(message)}</p>` : ""}
        </div>
      </td>
    </tr>
  `;
}

export function moneyCell(value, code = "USD", extraClass = "") {
  return `<span class="${extraClass}" style="font-variant-numeric:tabular-nums">${money(
    value,
    code,
  )}</span>`;
}

export function currencyTag(code) {
  return `<span class="tag">${escapeHtml(code || "—")}</span>`;
}

export function serviceTypeName(id) {
  return state.serviceTypes.find((type) => type.id === id)?.name || "—";
}

export function describeCustomer(id) {
  return customerById(id)?.name || "—";
}

export function describeWorker(id) {
  return workerById(id)?.name || "—";
}

export function customerOptions(selected = "", placeholder = "Todos los clientes") {
  return [
    `<option value="">${escapeHtml(placeholder)}</option>`,
    ...state.customers.map(
      (customer) =>
        `<option value="${customer.id}" ${
          String(selected) === String(customer.id) ? "selected" : ""
        }>${escapeHtml(customer.name)}</option>`,
    ),
  ].join("");
}

export function workerOptions(selected = "", placeholder = "Todos los trabajadores") {
  return [
    `<option value="">${escapeHtml(placeholder)}</option>`,
    ...state.workers.map(
      (worker) =>
        `<option value="${worker.id}" ${
          String(selected) === String(worker.id) ? "selected" : ""
        }>${escapeHtml(worker.name)}</option>`,
    ),
  ].join("");
}

export function serviceTypeOptions(selected = "") {
  return [
    `<option value="">Seleccione un tipo…</option>`,
    ...state.serviceTypes.map(
      (type) =>
        `<option value="${type.id}" ${
          String(selected) === String(type.id) ? "selected" : ""
        }>${escapeHtml(type.name)}</option>`,
    ),
  ].join("");
}

export function currencyOptions(selected = "", placeholder = "Seleccione moneda…") {
  return [
    `<option value="">${escapeHtml(placeholder)}</option>`,
    ...state.currencies
      .filter((currency) => currency.is_active)
      .map(
        (currency) =>
          `<option value="${currency.id}" ${
            String(selected) === String(currency.id) ? "selected" : ""
          }>${escapeHtml(currency.code)} · ${escapeHtml(currency.name)}</option>`,
      ),
  ].join("");
}

export function paymentMethodOptions(selected = "", placeholder = "Seleccione método…") {
  return [
    `<option value="">${escapeHtml(placeholder)}</option>`,
    ...state.paymentMethods
      .filter((method) => method.is_active)
      .map(
        (method) =>
          `<option value="${method.id}" ${
            String(selected) === String(method.id) ? "selected" : ""
          }>${escapeHtml(method.name)}</option>`,
      ),
  ].join("");
}

export function serviceOptions(selected = "", placeholder = "Seleccione un servicio…", services = []) {
  return [
    `<option value="">${escapeHtml(placeholder)}</option>`,
    ...services.map((service) => {
      const balance = serviceBalance(service);
      return `<option value="${service.id}" data-balance="${balance}" ${
        String(selected) === String(service.id) ? "selected" : ""
      }>${escapeHtml(service.code)} · ${escapeHtml(service.customer_name)} · ${
        service.description
      } — saldo ${money(balance, "USD")}</option>`;
    }),
  ].join("");
}

export function usdCurrencyId() {
  return state.currencies.find((currency) => currency.code === "USD")?.id || "";
}

/**
 * Devuelve la última tasa conocida "unidades de la moneda por 1 USD".
 * Si el servidor solo registró la tasa inversa (USD → moneda), se invierte.
 */
export async function latestRateFor(currencyId) {
  const currency = currencyById(currencyId);
  if (!currency) return "";
  if (currency.code === "USD") return "1";
  const usd = state.currencies.find((item) => item.code === "USD");
  if (!usd) return "";
  try {
    const rates = await api.get("/exchange-rates");
    const direct = rates.find(
      (rate) =>
        rate.source_currency_id === currencyId && rate.target_currency_id === usd.id,
    );
    if (direct) return String(direct.rate);
    const inverse = rates.find(
      (rate) =>
        rate.source_currency_id === usd.id && rate.target_currency_id === currencyId,
    );
    if (inverse && Number(inverse.rate) > 0) {
      return String((1 / Number(inverse.rate)).toFixed(6));
    }
  } catch {
    /* sin conexión o sin tasas: el usuario puede escribirla */
  }
  return "";
}

export function toCents(value) {
  return toMinorUnits(value, 2);
}

export function cents(value) {
  return (toNumber(value) / 100).toFixed(2);
}

export function formatRate(value) {
  const parsed = toNumber(value);
  if (!parsed) return "—";
  return new Intl.NumberFormat("es-VE", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 6,
  }).format(parsed);
}

export function vesCurrencyId() {
  return state.currencies.find((currency) => currency.code === "VES")?.id || "";
}

export function currencyCodeOf(id) {
  return currencyById(id)?.code || "";
}

export function paymentStatusActions(payment, handlers) {
  if (payment.status === "pending") {
    return `
      <div class="row-actions">
        <button type="button" class="icon-btn" data-action="view" title="Ver detalle">${icon(
          "eye",
          16,
        )}</button>
        <button type="button" class="icon-btn text-ok" data-action="confirm" title="Confirmar pago">${icon(
          "check-circle",
          17,
        )}</button>
        <button type="button" class="icon-btn is-danger" data-action="void" title="Anular pago">${icon(
          "trash",
          16,
        )}</button>
      </div>
    `;
  }
  if (payment.status === "confirmed") {
    return `
      <div class="row-actions">
        <button type="button" class="icon-btn" data-action="view" title="Ver detalle">${icon(
          "eye",
          16,
        )}</button>
        <button type="button" class="icon-btn is-danger" data-action="void" title="Anular pago">${icon(
          "trash",
          16,
        )}</button>
      </div>
    `;
  }
  return `
    <div class="row-actions">
      <button type="button" class="icon-btn" data-action="view" title="Ver detalle">${icon(
        "eye",
        16,
      )}</button>
    </div>
  `;
}

export function settlementStatusActions(settlement) {
  if (settlement.status === "pending") {
    return `
      <div class="row-actions">
        <button type="button" class="icon-btn" data-action="view" title="Ver detalle">${icon(
          "eye",
          16,
        )}</button>
        <button type="button" class="icon-btn text-ok" data-action="confirm" title="Confirmar liquidación">${icon(
          "check-circle",
          17,
        )}</button>
        <button type="button" class="icon-btn is-danger" data-action="void" title="Anular liquidación">${icon(
          "trash",
          16,
        )}</button>
      </div>
    `;
  }
  if (settlement.status === "confirmed") {
    return `
      <div class="row-actions">
        <button type="button" class="icon-btn" data-action="view" title="Ver detalle">${icon(
          "eye",
          16,
        )}</button>
        <button type="button" class="icon-btn is-danger" data-action="void" title="Anular liquidación">${icon(
          "trash",
          16,
        )}</button>
      </div>
    `;
  }
  return `
    <div class="row-actions">
      <button type="button" class="icon-btn" data-action="view" title="Ver detalle">${icon(
        "eye",
        16,
      )}</button>
    </div>
  `;
}

export function detailItem(label, value, options = {}) {
  const { mono = false, html = false } = options;
  return `
    <div class="detail-item">
      <span class="label">${escapeHtml(label)}</span>
      <span class="value ${mono ? "mono" : ""}">${html ? value : escapeHtml(value ?? "—")}</span>
    </div>
  `;
}

export function summaryItem(label, value, options = {}) {
  const { total = false, code = "" } = options;
  return `
    <div class="summary-item ${total ? "summary-total" : ""}">
      <span>${escapeHtml(label)}</span>
      <strong>${money(value, code)}</strong>
    </div>
  `;
}

export function pageHeaderMeta(page) {
  if (!page) return "";
  const total = Number(page.total || 0);
  return `${number(total, 0)} registro${total === 1 ? "" : "s"}`;
}

export function toQueryParams(filters) {
  const params = {};
  Object.entries(filters).forEach(([key, value]) => {
    if (value === "" || value === null || value === undefined) return;
    params[key] = value;
  });
  return params;
}

export function errorMessage(error) {
  if (!error) return "Ocurrió un error inesperado.";
  if (typeof error === "string") return error;
  return error.message || "Ocurrió un error inesperado.";
}

export function jsonPreview(value) {
  if (value === null || value === undefined) return "—";
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

export function statusLabel(status) {
  const map = {
    pending: "Pendiente",
    confirmed: "Confirmado",
    voided: "Anulado",
    generated: "Generada",
    partially_settled: "Parcial",
    settled: "Liquidada",
    reversed: "Revertida",
    in_progress: "En proceso",
    finished: "Finalizado",
    cancelled: "Cancelado",
    preview: "Previsualización",
    completed: "Completada",
    failed: "Fallida",
    valid: "Válida",
    warning: "Advertencia",
    error: "Error",
    imported: "Importada",
    skipped: "Omitida",
    active: "Activo",
    inactive: "Inactivo",
  };
  return map[status] || status || "—";
}

export function dateRangeFields(filters, options = {}) {
  const { fromKey = "from", toKey = "to" } = options;
  return `
    <label class="field date">
      <span class="field-label">Desde</span>
      <input type="date" name="${fromKey}" value="${escapeHtml(filters[fromKey] || "")}" />
    </label>
    <label class="field date">
      <span class="field-label">Hasta</span>
      <input type="date" name="${toKey}" value="${escapeHtml(filters[toKey] || "")}" />
    </label>
  `;
}

export function readFilters(root, keys) {
  const values = {};
  keys.forEach((key) => {
    const input = root.querySelector(`[name="${key}"]`);
    if (input) values[key] = input.value ?? "";
  });
  return values;
}

export function filterForm({ filters, fields, submitLabel = "Filtrar", clearLabel = "Limpiar" }) {
  return `
    <form class="filters" data-filter-form>
      ${fields(filters)}
      <div class="filter-actions">
        <button type="submit" class="btn btn-primary">${icon("filter", 15)} ${escapeHtml(
          submitLabel,
        )}</button>
        <button type="button" class="btn btn-ghost" data-clear>${escapeHtml(clearLabel)}</button>
      </div>
    </form>
  `;
}

export function moneyOrDash(value, code = "USD") {
  if (value === null || value === undefined || value === "") return "—";
  return money(value, code);
}

export function dateOrDash(value) {
  return value ? date(value) : "—";
}

export function statusPillWrap(status) {
  return statusPill(status);
}

export function rowActions(buttons) {
  return `<div class="row-actions">${buttons.join("")}</div>`;
}

export function iconButton(action, iconName, title, extraClass = "") {
  return `<button type="button" class="icon-btn ${extraClass}" data-action="${escapeHtml(
    action,
  )}" title="${escapeHtml(title)}" aria-label="${escapeHtml(title)}">${icon(iconName, 16)}</button>`;
}

export function safeWorkerName(id) {
  return workerById(id)?.name || "—";
}

export function customerTypeLabel(type) {
  return type === "company" ? "Empresa" : "Persona";
}

/**
 * Pide un motivo de anulación. Devuelve el texto o null si se cancela.
 * Se apila sobre el modal actual para no cerrar el detalle de origen.
 */
export function askReason(title, message) {
  return new Promise((resolve) => {
    let settled = false;
    const instance = modal({
      title,
      size: "sm",
      stack: true,
      body: `
        <p class="confirm-message">${escapeHtml(message)}</p>
        <label class="field">
          <span class="field-label">Motivo <span class="req">*</span></span>
          <textarea name="reason" rows="3" maxlength="400" placeholder="Describa el motivo…"></textarea>
        </label>
      `,
      footer: `
        <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
        <button type="button" class="btn btn-danger" data-accept>Anular</button>
      `,
      onMount(root, close) {
        const textarea = qs('textarea[name="reason"]', root);
        const finish = (value) => {
          if (settled) return;
          settled = true;
          close();
          resolve(value);
        };
        root.querySelector("[data-cancel]").addEventListener("click", () => finish(null));
        root.querySelector(".modal-close").addEventListener("click", () => finish(null));
        root.querySelector("[data-accept]").addEventListener("click", () => {
          const value = clean(textarea.value);
          if (!value) {
            toast("Debe indicar el motivo", "error");
            return;
          }
          finish(value);
        });
        setTimeout(() => textarea.focus(), 60);
      },
    });
    instance.root.addEventListener("mousedown", (event) => {
      if (event.target === instance.root && !settled) {
        settled = true;
        resolve(null);
      }
    });
  });
}
