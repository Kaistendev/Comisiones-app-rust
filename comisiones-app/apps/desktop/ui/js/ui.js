// Utilidades de interfaz: formato, componentes y diálogos.

const numberFormatter = new Intl.NumberFormat("es-VE", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

const integerFormatter = new Intl.NumberFormat("es-VE", {
  maximumFractionDigits: 0,
});

export function escapeHtml(value) {
  if (value === null || value === undefined) return "";
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#039;");
}

export const attr = escapeHtml;

export function parseDecimal(value) {
  if (value === null || value === undefined) return null;
  const text = String(value).trim().replace(/\s/g, "").replace(",", ".");
  if (!text) return null;
  return text;
}

export function toNumber(value, fallback = 0) {
  if (value === null || value === undefined || value === "") return fallback;
  const number = Number(String(value).replace(",", "."));
  return Number.isFinite(number) ? number : fallback;
}

function scaledInteger(value, digits) {
  if (value === null || value === undefined || value === "") return 0n;
  const text = String(value).trim().replace(",", ".");
  const match = /^([+-]?)(\d*)(?:\.(\d*))?$/.exec(text);
  if (!match || (!match[2] && !match[3])) return null;

  const factor = 10n ** BigInt(digits);
  const integer = BigInt(match[2] || "0");
  const fraction = (match[3] || "").padEnd(digits, "0");
  let result = integer * factor + BigInt(fraction.slice(0, digits) || "0");
  if ((match[3] || "")[digits] >= "5") result += 1n;
  return match[1] === "-" ? -result : result;
}

function roundedRatio(numerator, denominator) {
  const negative = numerator < 0n;
  const absolute = negative ? -numerator : numerator;
  const rounded = (absolute + denominator / 2n) / denominator;
  return negative ? -rounded : rounded;
}

export function toMinorUnits(value, digits = 2) {
  const scaled = scaledInteger(value, digits);
  return scaled === null
    ? Math.round(toNumber(value) * 10 ** digits)
    : Number(scaled);
}

export function multiplyMinorUnitsByRate(amountMinorUnits, rate) {
  const rateScaled = scaledInteger(rate, 10);
  if (rateScaled === null || rateScaled <= 0n) return 0;
  const result = roundedRatio(BigInt(amountMinorUnits) * rateScaled, 10_000_000_000n);
  return Number(result);
}

export function divideMinorUnitsByRate(amountMinorUnits, rate) {
  const rateScaled = scaledInteger(rate, 10);
  if (rateScaled === null || rateScaled <= 0n) return 0;
  const result = roundedRatio(BigInt(amountMinorUnits) * 10_000_000_000n, rateScaled);
  return Number(result);
}

export function money(value, code = "", options = {}) {
  const number = toNumber(value);
  const formatted = numberFormatter.format(number);
  if (code === "USD" || code === "$") return `$ ${formatted}`;
  if (code === "VES" || code === "Bs") return `Bs ${formatted}`;
  if (!code) return formatted;
  return `${formatted} ${code}`;
}

export function number(value, digits = 2) {
  const parsed = toNumber(value);
  return digits === 0
    ? integerFormatter.format(parsed)
    : new Intl.NumberFormat("es-VE", {
        minimumFractionDigits: digits,
        maximumFractionDigits: digits,
      }).format(parsed);
}

export function compactNumber(value) {
  const parsed = toNumber(value);
  if (Math.abs(parsed) >= 1_000_000) return `${number(parsed / 1_000_000, 1)} M`;
  if (Math.abs(parsed) >= 10_000) return `${number(parsed / 1_000, 1)} mil`;
  return number(parsed, 0);
}

export function date(value) {
  if (!value) return "—";
  const parsed = String(value).length <= 10 ? new Date(`${value}T00:00:00`) : new Date(value);
  if (Number.isNaN(parsed.getTime())) return String(value);
  return parsed.toLocaleDateString("es-VE", { day: "2-digit", month: "short", year: "numeric" });
}

export function dateTime(value) {
  if (!value) return "—";
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return String(value);
  return parsed.toLocaleString("es-VE", {
    day: "2-digit",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function inputDate(value) {
  if (!value) return "";
  return String(value).slice(0, 10);
}

export function today() {
  return new Date().toISOString().slice(0, 10);
}

export function monthStart() {
  const current = new Date();
  return new Date(current.getFullYear(), current.getMonth(), 1).toISOString().slice(0, 10);
}

export function addDays(value, days) {
  const parsed = new Date(`${value}T00:00:00`);
  parsed.setDate(parsed.getDate() + days);
  return parsed.toISOString().slice(0, 10);
}

export function initials(name, fallback = "?") {
  const parts = String(name || "")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (!parts.length) return fallback;
  return `${parts[0][0] || ""}${parts.length > 1 ? parts[parts.length - 1][0] : ""}`.toUpperCase();
}

const STATUS_LABELS = {
  pending: "Pendiente",
  confirmed: "Confirmado",
  voided: "Anulado",
  generated: "Generada",
  partially_settled: "Parcial",
  settled: "Liquidada",
  reversed: "Revertida",
  quote: "Presupuesto",
  in_process: "Factura en proceso",
  paid: "Pagada",
  quoted: "Cotizada",
  in_progress: "En proceso",
  finished: "Finalizado",
  cancelled: "Anulado",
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
  admin: "Administrador",
  operator: "Operador",
  finance: "Finanzas",
  viewer: "Consulta",
  person: "Persona",
  company: "Empresa",
};

const STATUS_CLASSES = {
  pending: "warn",
  confirmed: "ok",
  voided: "danger",
  generated: "info",
  partially_settled: "warn",
  settled: "ok",
  reversed: "danger",
  quote: "info",
  in_process: "warn",
  paid: "ok",
  quoted: "info",
  in_progress: "info",
  finished: "ok",
  cancelled: "danger",
  preview: "warn",
  completed: "ok",
  failed: "danger",
  valid: "ok",
  warning: "warn",
  error: "danger",
  imported: "ok",
  skipped: "muted",
  active: "ok",
  inactive: "muted",
};

export function statusLabel(status) {
  return STATUS_LABELS[status] || status || "—";
}

export function statusPill(status) {
  const tone = STATUS_CLASSES[status] || "muted";
  return `<span class="pill pill-${tone}"><span class="pill-dot"></span>${escapeHtml(
    statusLabel(status),
  )}</span>`;
}

export function roleLabel(role) {
  return STATUS_LABELS[role] || role || "—";
}

export function debounce(fn, delay = 350) {
  let timer;
  return (...args) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), delay);
  };
}

export function qs(selector, root = document) {
  return root.querySelector(selector);
}

export function qsa(selector, root = document) {
  return Array.from(root.querySelectorAll(selector));
}

export function serializeForm(form) {
  const values = {};
  const data = new FormData(form);
  for (const [key, value] of data.entries()) {
    if (key in values) {
      if (!Array.isArray(values[key])) values[key] = [values[key]];
      values[key].push(value);
    } else {
      values[key] = value;
    }
  }
  qsa('input[type="checkbox"][name]', form).forEach((input) => {
    if (!(input.name in values)) values[input.name] = input.checked;
    else if (Array.isArray(values[input.name])) {
      /* ya contiene los valores marcados */
    }
  });
  qsa('input[type="checkbox"][name]', form).forEach((input) => {
    if (!input.checked && !(values[input.name] instanceof Array)) {
      values[input.name] = false;
    }
  });
  return values;
}

export function clean(value) {
  if (value === null || value === undefined) return null;
  const text = String(value).trim();
  return text ? text : null;
}

export function setBusy(button, busy, busyLabel = "Procesando…") {
  if (!button) return;
  if (busy) {
    button.dataset.originalHtml = button.innerHTML;
    button.disabled = true;
    button.innerHTML = `<span class="spinner"></span>${escapeHtml(busyLabel)}`;
  } else {
    button.disabled = false;
    if (button.dataset.originalHtml) button.innerHTML = button.dataset.originalHtml;
    delete button.dataset.originalHtml;
  }
}

export function toast(message, type = "success", title = "") {
  const root = qs("#toast-root");
  if (!root) return;
  const node = document.createElement("div");
  node.className = `toast toast-${type}`;
  const iconName = type === "error" ? "alert-circle" : type === "info" ? "info" : "check-circle";
  node.innerHTML = `
    <span class="toast-icon">${icon(iconName, 19)}</span>
    <div class="toast-copy">
      ${title ? `<strong>${escapeHtml(title)}</strong>` : ""}
      <span>${escapeHtml(message)}</span>
    </div>
    <button type="button" class="toast-close" aria-label="Cerrar">${icon("x", 15)}</button>
  `;
  root.appendChild(node);
  requestAnimationFrame(() => node.classList.add("is-visible"));
  const dismiss = () => {
    node.classList.remove("is-visible");
    setTimeout(() => node.remove(), 220);
  };
  node.querySelector(".toast-close").addEventListener("click", dismiss);
  setTimeout(dismiss, type === "error" ? 7000 : 4200);
}

export function emptyState(title, message = "", iconName = "inbox") {
  return `
    <div class="empty-state">
      <span class="empty-icon">${icon(iconName, 28)}</span>
      <h3>${escapeHtml(title)}</h3>
      ${message ? `<p>${escapeHtml(message)}</p>` : ""}
    </div>
  `;
}

export function loadingState(message = "Cargando información…") {
  return `
    <div class="loading-state">
      <span class="spinner spinner-lg"></span>
      <p>${escapeHtml(message)}</p>
    </div>
  `;
}

export function skeletonRows(columns = 5, rows = 6) {
  return Array.from({ length: rows })
    .map(
      () =>
        `<tr class="skeleton-row">${Array.from({ length: columns })
          .map(() => `<td><span class="skeleton"></span></td>`)
          .join("")}</tr>`,
    )
    .join("");
}

export function setTitle(title, subtitle = "") {
  const titleNode = qs("#page-title");
  const subtitleNode = qs("#page-subtitle");
  if (titleNode) titleNode.textContent = title;
  if (subtitleNode) subtitleNode.textContent = subtitle;
}

export function setActions(actions = []) {
  const root = qs("#page-actions");
  if (!root) return;
  root.innerHTML = "";
  actions
    .filter(Boolean)
    .forEach((action) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = `btn ${action.variant ? `btn-${action.variant}` : "btn-primary"}`;
      if (action.title) button.title = action.title;
      if (action.disabled) button.disabled = true;
      button.innerHTML = `${action.icon ? icon(action.icon, 16) : ""}<span>${escapeHtml(
        action.label,
      )}</span>`;
      if (action.onClick) button.addEventListener("click", action.onClick);
      root.appendChild(button);
    });
}

const modalStack = [];

export function modal(options) {
  const {
    title,
    subtitle = "",
    body = "",
    footer = "",
    size = "md",
    onMount,
    dismissible = true,
    stack = false,
  } = options;
  if (!stack) closeModal();
  const backdrop = document.createElement("div");
  backdrop.className = "modal-backdrop";
  backdrop.innerHTML = `
    <section class="modal modal-${size}" role="dialog" aria-modal="true" aria-labelledby="modal-title">
      <header class="modal-head">
        <div>
          <h2 id="modal-title">${escapeHtml(title)}</h2>
          ${subtitle ? `<p>${escapeHtml(subtitle)}</p>` : ""}
        </div>
        <button type="button" class="icon-btn modal-close" aria-label="Cerrar">${icon("x", 18)}</button>
      </header>
      <div class="modal-body">${body}</div>
      ${footer ? `<footer class="modal-foot">${footer}</footer>` : ""}
    </section>
  `;
  document.body.appendChild(backdrop);
  document.body.classList.add("has-modal");
  requestAnimationFrame(() => backdrop.classList.add("is-visible"));
  const instance = { close: () => {}, root: backdrop, element: backdrop.querySelector(".modal") };
  const close = () => {
    backdrop.classList.remove("is-visible");
    setTimeout(() => {
      backdrop.remove();
      if (!document.querySelector(".modal-backdrop")) document.body.classList.remove("has-modal");
    }, 180);
    const index = modalStack.indexOf(instance);
    if (index >= 0) modalStack.splice(index, 1);
  };
  instance.close = close;
  modalStack.push(instance);
  backdrop.querySelector(".modal-close").addEventListener("click", close);
  if (dismissible) {
    backdrop.addEventListener("mousedown", (event) => {
      if (event.target === backdrop) close();
    });
  }
  const focusTarget = backdrop.querySelector(
    "input:not([type=hidden]):not([disabled]), select:not([disabled]), textarea:not([disabled]), button.btn-primary",
  );
  setTimeout(() => focusTarget?.focus(), 60);
  if (onMount) onMount(backdrop, close);
  return instance;
}

export function closeModal() {
  const current = modalStack[modalStack.length - 1];
  if (!current) return;
  current.close();
}

export function confirmDialog({
  title = "Confirmar acción",
  message = "",
  confirmText = "Continuar",
  cancelText = "Cancelar",
  danger = false,
  details = "",
}) {
  return new Promise((resolve) => {
    let resolved = false;
    const instance = modal({
      title,
      size: "sm",
      stack: true,
      body: `
        <p class="confirm-message">${escapeHtml(message)}</p>
        ${details ? `<div class="confirm-details">${details}</div>` : ""}
      `,
      footer: `
        <button type="button" class="btn btn-ghost" data-cancel>${escapeHtml(cancelText)}</button>
        <button type="button" class="btn ${danger ? "btn-danger" : "btn-primary"}" data-confirm>
          ${escapeHtml(confirmText)}
        </button>
      `,
      dismissible: true,
    });
    const finish = (value) => {
      if (resolved) return;
      resolved = true;
      instance.close();
      resolve(value);
    };
    instance.root.querySelector("[data-cancel]").addEventListener("click", () => finish(false));
    instance.root.querySelector("[data-confirm]").addEventListener("click", () => finish(true));
    instance.root.querySelector(".modal-close").addEventListener("click", () => finish(false));
    instance.root.addEventListener("mousedown", (event) => {
      if (event.target === instance.root) finish(false);
    });
    document.addEventListener(
      "keydown",
      (event) => {
        if (event.key === "Escape") finish(false);
      },
      { once: true },
    );
  });
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && modalStack.length) closeModal();
});

export function pagination(page, onChange) {
  const pageNumber = toNumber(page?.page, 1);
  const pageSize = toNumber(page?.page_size, 25);
  const total = toNumber(page?.total, 0);
  const pages = Math.max(1, Math.ceil(total / Math.max(1, pageSize)));
  const from = total === 0 ? 0 : (pageNumber - 1) * pageSize + 1;
  const to = Math.min(total, pageNumber * pageSize);
  return {
    html: `
      <div class="pagination">
        <span>${from}–${to} de ${number(total, 0)}</span>
        <div class="pagination-controls">
          <button type="button" class="icon-btn" data-page="${pageNumber - 1}" ${
            pageNumber <= 1 ? "disabled" : ""
          } aria-label="Página anterior">${icon("chevron-left", 17)}</button>
          <span class="page-counter">Página ${pageNumber} de ${pages}</span>
          <button type="button" class="icon-btn" data-page="${pageNumber + 1}" ${
            pageNumber >= pages ? "disabled" : ""
          } aria-label="Página siguiente">${icon("chevron-right", 17)}</button>
        </div>
      </div>
    `,
    pages,
    page: pageNumber,
    pageSize,
    total,
  };
}

export function bindPagination(root, onChange) {
  qsa("[data-page]", root).forEach((button) => {
    button.addEventListener("click", () => {
      const page = toNumber(button.dataset.page, 1);
      if (page >= 1) onChange(page);
    });
  });
}

export function downloadCsv(filename, rows) {
  if (!rows?.length) {
    toast("No hay datos para exportar", "info");
    return;
  }
  const headers = Object.keys(rows[0]);
  const escapeCell = (value) => {
    const text = value === null || value === undefined ? "" : String(value);
    return `"${text.replaceAll('"', '""')}"`;
  };
  const csv = [
    headers.map(escapeCell).join(";"),
    ...rows.map((row) => headers.map((header) => escapeCell(row[header])).join(";")),
  ].join("\r\n");
  const blob = new Blob([`\ufeff${csv}`], { type: "text/csv;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}

export function selectOptions(items, selected, options = {}) {
  const { placeholder = "Seleccione…", valueKey = "id", labelKey = "name" } = options;
  return [
    `<option value="">${escapeHtml(placeholder)}</option>`,
    ...items.map((item) => {
      const value = item[valueKey] ?? "";
      const label = typeof labelKey === "function" ? labelKey(item) : item[labelKey];
      return `<option value="${attr(value)}" ${String(selected) === String(value) ? "selected" : ""}>${escapeHtml(
        label,
      )}</option>`;
    }),
  ].join("");
}

const ICONS = {
  dashboard:
    '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
  services:
    '<path d="M14.7 6.3a4 4 0 0 0-5.4 5.4L3 18l3 3 6.3-6.3a4 4 0 0 0 5.4-5.4l-2.4 2.4-2.1-2.1 2.5-2.3Z"/>',
  payments:
    '<rect x="2.5" y="5" width="19" height="14" rx="2.5"/><path d="M2.5 10h19"/><path d="M6 15h4"/>',
  commissions:
    '<path d="M19 5 5 19"/><circle cx="7" cy="7" r="2.5"/><circle cx="17" cy="17" r="2.5"/>',
  settlements:
    '<path d="M4 20h16"/><path d="M6 16V9"/><path d="M10 16V5"/><path d="M14 16v-4"/><path d="M18 16V7"/><path d="M3 20h18"/>',
  customers:
    '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
  workers:
    '<circle cx="9" cy="7" r="4"/><path d="M2 21v-2a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v2"/><path d="m16 11 2 2 4-4"/>',
  catalog:
    '<path d="m12 2 9 5-9 5-9-5 9-5Z"/><path d="m3 12 9 5 9-5"/><path d="m3 17 9 5 9-5"/>',
  reports:
    '<path d="M3 3v18h18"/><path d="M7 16v-5"/><path d="M12 16V7"/><path d="M17 16v-3"/>',
  imports:
    '<path d="M12 16V4"/><path d="m7 9 5-5 5 5"/><path d="M4 16v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4"/>',
  users:
    '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z"/><path d="m9 12 2 2 4-4"/>',
  audit:
    '<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l3 2"/>',
  logout:
    '<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><path d="m16 17 5-5-5-5"/><path d="M21 12H9"/>',
  plus: '<path d="M12 5v14"/><path d="M5 12h14"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/>',
  refresh:
    '<path d="M20 11a8 8 0 0 0-14.9-4M4 5v6h6"/><path d="M4 13a8 8 0 0 0 14.9 4M20 19v-6h-6"/>',
  edit: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
  eye: '<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/>',
  check: '<path d="m5 12 5 5L20 7"/>',
  "check-circle": '<circle cx="12" cy="12" r="9"/><path d="m8.5 12 2.5 2.5 4.5-5"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  trash: '<path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/><path d="M10 11v5"/><path d="M14 11v5"/>',
  download:
    '<path d="M12 4v12"/><path d="m7 11 5 5 5-5"/><path d="M4 20h16"/>',
  upload:
    '<path d="M12 16V4"/><path d="m7 9 5-5 5 5"/><path d="M4 20h16"/>',
  "chevron-left": '<path d="m15 18-6-6 6-6"/>',
  "chevron-right": '<path d="m9 18 6-6-6-6"/>',
  "chevron-down": '<path d="m6 9 6 6 6-6"/>',
  "alert-circle": '<circle cx="12" cy="12" r="9"/><path d="M12 8v5"/><path d="M12 16h.01"/>',
  "alert-triangle": '<path d="M10.3 3.6 2.6 17a2 2 0 0 0 1.7 3h15.4a2 2 0 0 0 1.7-3L13.7 3.6a2 2 0 0 0-3.4 0Z"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><path d="M12 8h.01"/>',
  inbox:
    '<path d="M4 4h16v16H4z"/><path d="M4 13h5l2 3h2l2-3h5"/>',
  menu: '<path d="M3 6h18"/><path d="M3 12h18"/><path d="M3 18h18"/>',
  filter: '<path d="M3 5h18"/><path d="M6 12h12"/><path d="M10 19h4"/>',
  calendar:
    '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M16 3v4"/><path d="M8 3v4"/><path d="M3 11h18"/>',
  link: '<path d="M10 13a5 5 0 0 0 7 0l2-2a5 5 0 0 0-7-7l-1 1"/><path d="M14 11a5 5 0 0 0-7 0l-2 2a5 5 0 0 0 7 7l1-1"/>',
  server:
    '<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01"/><path d="M7 16.5h.01"/>',
  shield:
    '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  file: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/>',
  "file-spreadsheet":
    '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/><path d="M8 13h8"/><path d="M8 17h8"/><path d="M11 13v4"/>',
  wallet:
    '<path d="M20 7V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2v-2"/><path d="M21 12h-6a2 2 0 0 0 0 4h6v-4Z"/>',
  building:
    '<rect x="4" y="2" width="16" height="20" rx="2"/><path d="M9 22v-4h6v4"/><path d="M8 6h.01"/><path d="M16 6h.01"/><path d="M12 6h.01"/><path d="M12 10h.01"/><path d="M8 10h.01"/><path d="M16 10h.01"/><path d="M8 14h.01"/><path d="M16 14h.01"/>',
  phone:
    '<path d="M22 16.9v3a2 2 0 0 1-2.2 2 19.8 19.8 0 0 1-8.6-3.1 19.5 19.5 0 0 1-6-6A19.8 19.8 0 0 1 2.1 4.2 2 2 0 0 1 4.1 2h3a2 2 0 0 1 2 1.7c.1.9.3 1.8.6 2.6a2 2 0 0 1-.5 2.1L8 9.6a16 16 0 0 0 6.4 6.4l1.2-1.2a2 2 0 0 1 2.1-.5c.8.3 1.7.5 2.6.6a2 2 0 0 1 1.7 2Z"/>',
  mail: '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="m22 7-10 7L2 7"/>',
  percent: '<path d="M19 5 5 19"/><circle cx="7" cy="7" r="2.5"/><circle cx="17" cy="17" r="2.5"/>',
};

export function icon(name, size = 18, className = "") {
  const path = ICONS[name] || ICONS.info;
  return `<svg class="icon ${className}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`;
}
