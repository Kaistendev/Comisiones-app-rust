import { api } from "../api.js";
import {
  clean,
  confirmDialog,
  dateTime,
  escapeHtml,
  icon,
  modal,
  money,
  number,
  qs,
  setActions,
  setBusy,
  setTitle,
  statusPill,
  toast,
} from "../ui.js";
import { reloadPaymentMethods, reloadServiceTypes } from "../catalogs.js";
import { state, canFinance, canWrite } from "../state.js";
import {
  currencyOptions,
  errorMessage,
  formatRate,
  iconButton,
  tableEmpty,
} from "./common.js";

let activeTab = "types";

export async function render(container) {
  setTitle("Catálogo y tasas", "Tipos de servicio, métodos de pago, monedas y tasas de cambio.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
  ]);

  const [serviceTypes, paymentMethods, exchangeRates] = await Promise.all([
    api.get("/service-types"),
    api.get("/payment-methods"),
    api.get("/exchange-rates"),
  ]);

  const tabs = [
    ["types", "Tipos de servicio"],
    ["methods", "Métodos de pago"],
    ["rates", "Tasas de cambio"],
    ["currencies", "Monedas"],
  ];

  container.innerHTML = `
    <div class="stack">
      <div class="tab-row">
        <div class="tabs">
          ${tabs
            .map(
              ([id, label]) =>
                `<button type="button" class="tab ${
                  activeTab === id ? "is-active" : ""
                }" data-tab="${id}">${escapeHtml(label)}</button>`,
            )
            .join("")}
        </div>
        <div class="row-actions" data-tab-actions></div>
      </div>
      <div data-tab-content></div>
    </div>
  `;

  container.querySelectorAll("[data-tab]").forEach((button) => {
    button.addEventListener("click", () => {
      activeTab = button.dataset.tab;
      render(container);
    });
  });

  if (activeTab === "types") renderTypes(container, serviceTypes);
  else if (activeTab === "methods") renderMethods(container, paymentMethods);
  else if (activeTab === "rates") renderRates(container, exchangeRates);
  else renderCurrencies(container);
}

function tabActions(container, actions) {
  const root = qs("[data-tab-actions]", container);
  if (!root) return;
  root.innerHTML = "";
  actions.filter(Boolean).forEach((action) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = `btn ${action.variant ? `btn-${action.variant}` : "btn-primary"} btn-sm`;
    button.innerHTML = `${action.icon ? icon(action.icon, 15) : ""}<span>${escapeHtml(
      action.label,
    )}</span>`;
    button.addEventListener("click", action.onClick);
    root.appendChild(button);
  });
}

function renderTypes(container, serviceTypes) {
  tabActions(container, [
    canWrite()
      ? { label: "Nuevo tipo", icon: "plus", onClick: () => openTypeForm(container) }
      : null,
  ]);
  const content = qs("[data-tab-content]", container);
  content.innerHTML = `
    <div class="table-card">
      <div class="table-wrap">
        <table class="table">
          <thead>
            <tr>
              <th>Tipo de servicio</th>
              <th>Descripción</th>
              <th>Estado</th>
              <th>Actualizado</th>
              <th class="cell-actions">Acciones</th>
            </tr>
          </thead>
          <tbody>
            ${
              serviceTypes.length
                ? serviceTypes
                    .map(
                      (type) => `
                <tr data-id="${type.id}">
                  <td><span class="cell-main">${escapeHtml(type.name)}</span></td>
                  <td>${escapeHtml(type.description || "—")}</td>
                  <td>${statusPill(type.is_active ? "active" : "inactive")}</td>
                  <td class="nowrap">${dateTime(type.updated_at)}</td>
                  <td class="cell-actions">
                    <div class="row-actions">
                      ${
                        canWrite()
                          ? `${iconButton("edit", "edit", "Editar tipo")}
                             ${iconButton(
                               "toggle",
                               type.is_active ? "trash" : "check-circle",
                               type.is_active ? "Desactivar" : "Reactivar",
                               type.is_active ? "is-danger" : "text-ok",
                             )}`
                          : ""
                      }
                    </div>
                  </td>
                </tr>`,
                    )
                    .join("")
                : tableEmpty(5, "Sin tipos de servicio", "", "catalog")
            }
          </tbody>
        </table>
      </div>
    </div>
  `;
  content.querySelectorAll("[data-id]").forEach((row) => {
    const type = serviceTypes.find((item) => item.id === row.dataset.id);
    if (!type) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", async () => {
        if (button.dataset.action === "edit") {
          openTypeForm(container, type);
        } else {
          await toggleType(container, type);
        }
      });
    });
  });
}

function renderMethods(container, methods) {
  tabActions(container, [
    canWrite()
      ? { label: "Nuevo método", icon: "plus", onClick: () => openMethodForm(container) }
      : null,
  ]);
  const content = qs("[data-tab-content]", container);
  content.innerHTML = `
    <div class="table-card">
      <div class="table-wrap">
        <table class="table">
          <thead>
            <tr><th>Método de pago</th><th>Estado</th></tr>
          </thead>
          <tbody>
            ${
              methods.length
                ? methods
                    .map(
                      (method) => `
                <tr>
                  <td><span class="cell-main">${escapeHtml(method.name)}</span></td>
                  <td>${statusPill(method.is_active ? "active" : "inactive")}</td>
                </tr>`,
                    )
                    .join("")
                : tableEmpty(2, "Sin métodos de pago", "", "payments")
            }
          </tbody>
        </table>
      </div>
    </div>
    <div class="notice" style="margin-top:14px">
      ${icon("info", 16)}
      Los métodos de pago no se pueden editar ni eliminar: los pagos históricos conservan el nombre utilizado.
      Puede crear métodos nuevos cuando los existentes no cubran una operación.
    </div>
  `;
}

function renderRates(container, rates) {
  tabActions(container, [
    canFinance()
      ? { label: "Nueva tasa", icon: "plus", onClick: () => openRateForm(container) }
      : null,
  ]);
  const content = qs("[data-tab-content]", container);
  content.innerHTML = `
    <div class="notice" style="margin-bottom:14px">
      ${icon("info", 16)}
      La tasa se expresa como unidades de la moneda origen por 1 unidad de la moneda destino.
      Para convertir bolívares a USD registre origen <strong>VES</strong>, destino <strong>USD</strong>
      y la tasa vigente (por ejemplo, 2990).
    </div>
    <div class="table-card">
      <div class="table-wrap">
        <table class="table">
          <thead>
            <tr>
              <th>Vigente desde</th>
              <th>Conversión</th>
              <th class="num">Tasa</th>
              <th>Fuente</th>
              <th>Registrada</th>
            </tr>
          </thead>
          <tbody>
            ${
              rates.length
                ? rates
                    .map(
                      (rate) => `
                <tr>
                  <td class="nowrap">${dateTime(rate.effective_at)}</td>
                  <td>
                    <span class="cell-main">1 ${escapeHtml(
                      rate.target_currency_code,
                    )} = ${formatRate(rate.rate)} ${escapeHtml(rate.source_currency_code)}</span>
                    <span class="cell-sub">${escapeHtml(
                      rate.source_currency_code,
                    )} → ${escapeHtml(rate.target_currency_code)}</span>
                  </td>
                  <td class="num mono">${formatRate(rate.rate)}</td>
                  <td>${escapeHtml(rate.source || "—")}</td>
                  <td class="nowrap">${dateTime(rate.created_at)}</td>
                </tr>`,
                    )
                    .join("")
                : tableEmpty(5, "Sin tasas registradas", "Registre una tasa para valorar servicios en moneda local.", "percent")
            }
          </tbody>
        </table>
      </div>
    </div>
  `;
}

function renderCurrencies(container) {
  tabActions(container, []);
  const content = qs("[data-tab-content]", container);
  content.innerHTML = `
    <div class="table-card">
      <div class="table-wrap">
        <table class="table">
          <thead>
            <tr><th>Código</th><th>Nombre</th><th>Símbolo</th><th class="num">Decimales</th><th>Estado</th></tr>
          </thead>
          <tbody>
            ${state.currencies
              .map(
                (currency) => `
              <tr>
                <td><span class="cell-main">${escapeHtml(currency.code)}</span></td>
                <td>${escapeHtml(currency.name)}</td>
                <td>${escapeHtml(currency.symbol)}</td>
                <td class="num">${currency.minor_unit_digits}</td>
                <td>${statusPill(currency.is_active ? "active" : "inactive")}</td>
              </tr>`,
              )
              .join("")}
          </tbody>
        </table>
      </div>
    </div>
    <div class="notice" style="margin-top:14px">
      ${icon("info", 16)}
      Las monedas son datos de referencia del sistema. Los importes se guardan con precisión decimal y su
      equivalente en USD se calcula con la tasa aplicada en cada operación.
    </div>
  `;
}

function openTypeForm(container, type = null) {
  if (!canWrite()) return;
  const editing = Boolean(type);
  modal({
    title: editing ? "Editar tipo de servicio" : "Nuevo tipo de servicio",
    size: "md",
    body: `
      <form id="type-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Nombre <span class="req">*</span></span>
          <input name="name" value="${escapeHtml(type?.name || "")}" required maxlength="120" autofocus />
        </label>
        <label class="field span-2">
          <span class="field-label">Descripción</span>
          <textarea name="description" rows="3" maxlength="400">${escapeHtml(
            type?.description || "",
          )}</textarea>
        </label>
        ${
          editing
            ? `<label class="check span-2">
                <input type="checkbox" name="is_active" ${type.is_active ? "checked" : ""} />
                <span>Tipo activo</span>
              </label>`
            : ""
        }
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="type-save">Guardar</button>
    `,
    onMount(root, close) {
      const form = qs("#type-form", root);
      const save = qs("#type-save", root);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      save.addEventListener("click", submit);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      async function submit() {
        const data = new FormData(form);
        const name = clean(data.get("name"));
        if (!name) {
          toast("El nombre es obligatorio", "error");
          return;
        }
        const payload = {
          name,
          description: clean(data.get("description")),
        };
        if (editing) {
          payload.is_active = qs('input[name="is_active"]', form)?.checked ?? true;
        }
        setBusy(save, true, "Guardando…");
        try {
          if (editing) await api.patch(`/service-types/${type.id}`, payload);
          else await api.post("/service-types", payload);
          toast(editing ? "Tipo actualizado" : "Tipo creado");
          await reloadServiceTypes();
          close();
          render(container);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      }
    },
  });
}

function openMethodForm(container) {
  if (!canWrite()) return;
  modal({
    title: "Nuevo método de pago",
    size: "sm",
    body: `
      <form id="method-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Nombre <span class="req">*</span></span>
          <input name="name" required maxlength="80" autofocus placeholder="Ej. Zelle, Pago móvil…" />
        </label>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="method-save">Crear método</button>
    `,
    onMount(root, close) {
      const form = qs("#method-form", root);
      const save = qs("#method-save", root);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      const submit = async () => {
        const name = clean(new FormData(form).get("name"));
        if (!name) {
          toast("El nombre es obligatorio", "error");
          return;
        }
        setBusy(save, true, "Creando…");
        try {
          await api.post("/payment-methods", { name });
          toast("Método de pago creado");
          await reloadPaymentMethods();
          close();
          render(container);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      };
      save.addEventListener("click", submit);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
    },
  });
}

function openRateForm(container) {
  if (!canFinance()) return;
  const ves = state.currencies.find((currency) => currency.code === "VES")?.id || "";
  const usd = state.currencies.find((currency) => currency.code === "USD")?.id || "";
  const nowLocal = (() => {
    const date = new Date();
    date.setMinutes(date.getMinutes() - date.getTimezoneOffset());
    return date.toISOString().slice(0, 16);
  })();

  modal({
    title: "Nueva tasa de cambio",
    subtitle: "La tasa queda registrada con fecha de vigencia y autor.",
    size: "md",
    body: `
      <form id="rate-form" class="form-grid">
        <label class="field">
          <span class="field-label">Moneda origen <span class="req">*</span></span>
          <select name="source_currency_id" required>${currencyOptions(ves)}</select>
          <span class="field-help">Moneda en la que se expresa la tasa.</span>
        </label>
        <label class="field">
          <span class="field-label">Moneda destino <span class="req">*</span></span>
          <select name="target_currency_id" required>${currencyOptions(usd)}</select>
          <span class="field-help">Moneda de referencia (normalmente USD).</span>
        </label>
        <label class="field">
          <span class="field-label">Tasa <span class="req">*</span></span>
          <input type="number" name="rate" step="0.000001" min="0.000001" required placeholder="2990" />
          <span class="field-help" data-rate-preview>Unidades de origen por 1 unidad de destino.</span>
        </label>
        <label class="field">
          <span class="field-label">Vigente desde</span>
          <input type="datetime-local" name="effective_at" value="${nowLocal}" />
        </label>
        <label class="field span-2">
          <span class="field-label">Fuente</span>
          <input name="source" maxlength="120" placeholder="Ej. BCV, monitor de referencia…" />
        </label>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="rate-save">Registrar tasa</button>
    `,
    onMount(root, close) {
      const form = qs("#rate-form", root);
      const save = qs("#rate-save", root);
      const sourceSelect = qs('select[name="source_currency_id"]', form);
      const targetSelect = qs('select[name="target_currency_id"]', form);
      const rateInput = qs('input[name="rate"]', form);
      const preview = qs("[data-rate-preview]", form);
      const syncPreview = () => {
        const source = state.currencies.find((item) => item.id === sourceSelect.value);
        const target = state.currencies.find((item) => item.id === targetSelect.value);
        const rate = rateInput.value || "…";
        preview.textContent =
          source && target
            ? `1 ${target.code} = ${rate} ${source.code}`
            : "Unidades de origen por 1 unidad de destino.";
      };
      sourceSelect.addEventListener("change", syncPreview);
      targetSelect.addEventListener("change", syncPreview);
      rateInput.addEventListener("input", syncPreview);
      root.querySelector("[data-cancel]").addEventListener("click", close);

      const submit = async () => {
        const data = new FormData(form);
        const sourceId = String(data.get("source_currency_id") || "");
        const targetId = String(data.get("target_currency_id") || "");
        const rate = String(data.get("rate") || "").trim();
        if (!sourceId || !targetId || !rate || Number(rate) <= 0) {
          toast("Origen, destino y tasa son obligatorios", "error");
          return;
        }
        if (sourceId === targetId) {
          toast("La moneda origen y destino deben ser distintas", "error");
          return;
        }
        const payload = {
          source_currency_id: sourceId,
          target_currency_id: targetId,
          rate,
          source: clean(data.get("source")),
        };
        const effective = String(data.get("effective_at") || "");
        if (effective) payload.effective_at = new Date(effective).toISOString();
        setBusy(save, true, "Registrando…");
        try {
          await api.post("/exchange-rates", payload);
          toast("Tasa registrada correctamente");
          close();
          render(container);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      };
      save.addEventListener("click", submit);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      syncPreview();
    },
  });
}

async function toggleType(container, type) {
  const accepted = await confirmDialog({
    title: type.is_active ? "Desactivar tipo de servicio" : "Reactivar tipo de servicio",
    message: type.is_active
      ? `¿Desactivar “${type.name}”? Los servicios históricos conservarán el tipo.`
      : `¿Reactivar “${type.name}”?`,
    confirmText: type.is_active ? "Desactivar" : "Reactivar",
    danger: type.is_active,
  });
  if (!accepted) return;
  try {
    await api.patch(`/service-types/${type.id}`, { is_active: !type.is_active });
    toast(type.is_active ? "Tipo desactivado" : "Tipo reactivado");
    await reloadServiceTypes();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}
