import { api, setIdempotencyToken } from "../api.js";
import {
  bindPagination,
  clean,
  confirmDialog,
  date,
  escapeHtml,
  icon,
  modal,
  money,
  pagination,
  qs,
  setActions,
  setBusy,
  setTitle,
  toast,
  statusPill,
  statusLabel,
  today,
} from "../ui.js";
import { state, canWrite, canFinance } from "../state.js";
import { reloadBalances, reloadCustomers } from "../catalogs.js";
import {
  customerOptions,
  workerOptions,
  serviceTypeOptions,
  currencyOptions,
  serviceBalance,
  detailItem,
  errorMessage,
  iconButton,
  tableEmpty,
  latestRateFor,
  paymentMethodOptions,
} from "./common.js";

const filters = {
  q: "",
  customer_id: "",
  worker_id: "",
  status: "",
  from: "",
  to: "",
  page: 1,
  page_size: 20,
};

const STATUS_OPTIONS = ["quote", "in_process", "paid", "cancelled"];

export async function render(container, params = {}) {
  setTitle(
    "Servicios y facturas",
    "Presupuestos, facturas y trabajos realizados para los clientes.",
  );
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    canWrite()
      ? {
          label: "Nuevo presupuesto",
          icon: "plus",
          onClick: () => openForm(container),
        }
      : null,
  ]);

  const query = {
    page: filters.page,
    page_size: filters.page_size,
  };
  if (filters.q) query.q = filters.q;
  if (filters.customer_id) query.customer_id = filters.customer_id;
  if (filters.worker_id) query.worker_id = filters.worker_id;
  if (filters.status) query.status = filters.status;
  if (filters.from) query.from = filters.from;
  if (filters.to) query.to = filters.to;

  const page = await api.get("/services", query);
  const pager = pagination(page);

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field grow">
          <span class="field-label">Buscar</span>
          <span class="search-input">
            ${icon("search", 16)}
            <input type="search" name="q" value="${escapeHtml(filters.q)}" placeholder="Factura, presupuesto, descripción, nota o pedido…" />
          </span>
        </label>
        <label class="field">
          <span class="field-label">Cliente</span>
          <select name="customer_id">${customerOptions(filters.customer_id)}</select>
        </label>
        <label class="field">
          <span class="field-label">Técnico</span>
          <select name="worker_id">${workerOptions(filters.worker_id)}</select>
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            <option value="">Todos</option>
            ${STATUS_OPTIONS.map(
              (status) =>
                `<option value="${status}" ${
                  filters.status === status ? "selected" : ""
                }>${statusLabel(status)}</option>`,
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
                <th>Documento</th>
                <th>Cliente</th>
                <th>Fecha</th>
                <th>Técnicos</th>
                <th class="num">Total</th>
                <th>Estado</th>
                <th>Factura</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(serviceRow).join("")
                  : tableEmpty(
                      8,
                      "No hay servicios",
                      filters.q ||
                        filters.customer_id ||
                        filters.worker_id ||
                        filters.status ||
                        filters.from ||
                        filters.to
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Cree el primer presupuesto para comenzar.",
                      "services",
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
    filters.q = String(data.get("q") || "").trim();
    filters.customer_id = String(data.get("customer_id") || "");
    filters.worker_id = String(data.get("worker_id") || "");
    filters.status = String(data.get("status") || "");
    filters.from = String(data.get("from") || "");
    filters.to = String(data.get("to") || "");
    filters.page = 1;
    render(container);
  });
  qs("[data-clear]", container)?.addEventListener("click", () => {
    Object.assign(filters, {
      q: "",
      customer_id: "",
      worker_id: "",
      status: "",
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
    const service = page.items.find((item) => item.id === row.dataset.id);
    if (!service) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", (event) => {
        event.stopPropagation();
        handleAction(container, service, button.dataset.action);
      });
    });
    row.addEventListener("click", () => openDetail(container, service.id));
  });

  if (params.service) {
    history.replaceState(null, "", "#/services");
    openDetail(container, params.service);
  } else if (params.new === "1") {
    history.replaceState(null, "", "#/services");
    openForm(container, null, params);
  }
}

function handleAction(container, service, action) {
  if (action === "edit") openForm(container, service);
  else if (action === "view") openDetail(container, service.id);
  else if (action === "invoice") issueInvoice(container, service);
  else if (action === "pay") openPayForm(container, service);
  else if (action === "reopen") reopenInvoice(container, service);
  else if (action === "cancel") cancelDocument(container, service);
}

function serviceRow(service) {
  const workers = service.workers.filter((worker) => worker.is_active);
  return `
    <tr class="row-click" data-id="${service.id}">
      <td>
        <span class="cell-main">${escapeHtml(service.invoice_number || service.code)}</span>
        <span class="cell-sub">${escapeHtml(service.description)}</span>
      </td>
      <td>${escapeHtml(service.customer_name)}</td>
      <td class="nowrap">${date(service.service_date)}</td>
      <td>
        ${
          workers.length
            ? workers
                .slice(0, 3)
                .map((worker) => `<span class="tag">${escapeHtml(worker.worker_name)}</span>`)
                .join(" ")
            : `<span class="muted">Sin registrar</span>`
        }
        ${workers.length > 3 ? `<span class="small muted"> +${workers.length - 3}</span>` : ""}
      </td>
      <td class="num">
        ${
          service.agreed_amount !== null && service.agreed_amount !== undefined
            ? `${money(service.agreed_amount, service.agreed_currency_code)}<span class="cell-sub">${money(
                service.agreed_usd,
                "USD",
              )}</span>`
            : "—"
        }
      </td>
      <td>${statusPill(service.status)}</td>
      <td>
        ${
          service.invoice_number
            ? `<span class="cell-main">${escapeHtml(service.invoice_number)}</span>
               <span class="cell-sub">${date(service.invoice_date)}</span>`
            : `<span class="muted">Sin emitir</span>`
        }
      </td>
      <td class="cell-actions">
        <div class="row-actions">${rowActions(service)}</div>
      </td>
    </tr>
  `;
}

function rowActions(service) {
  const buttons = [iconButton("view", "eye", "Ver detalle")];
  if (service.status === "quote") {
    if (canWrite()) {
      buttons.push(iconButton("edit", "edit", "Editar presupuesto"));
      buttons.push(iconButton("invoice", "file", "Emitir factura", "text-info"));
      buttons.push(iconButton("cancel", "trash", "Anular presupuesto", "is-danger"));
    }
  } else if (service.status === "in_process") {
    if (canFinance()) {
      buttons.push(iconButton("pay", "check-circle", "Marcar como pagada", "text-ok"));
    }
    if (canWrite()) {
      buttons.push(iconButton("cancel", "trash", "Anular factura", "is-danger"));
    }
  } else if (service.status === "paid" && canFinance()) {
    buttons.push(iconButton("reopen", "refresh", "Revertir a en proceso", "text-warn"));
  }
  return buttons.join("");
}

async function openDetail(container, serviceId) {
  let service;
  try {
    service = await api.get(`/services/${serviceId}`);
  } catch (error) {
    toast(errorMessage(error), "error");
    return;
  }
  const workers = service.workers.filter((worker) => worker.is_active);
  const available = state.workers.filter(
    (worker) => worker.is_active && !workers.some((row) => row.worker_id === worker.id),
  );
  const balance = serviceBalance(service);
  const editable = service.status === "quote";

  modal({
    title: service.invoice_number || service.code,
    subtitle: `${service.customer_name} · ${statusLabel(service.status)}`,
    size: "lg",
    body: `
      <div class="stack">
        <div class="summary-strip">
          <div class="summary-item">
            <span>Total del documento</span>
            <strong>${
              service.agreed_amount !== null && service.agreed_amount !== undefined
                ? money(service.agreed_amount, service.agreed_currency_code)
                : "Sin importe"
            }</strong>
          </div>
          <div class="summary-item">
            <span>Equivalente USD</span>
            <strong>${money(service.agreed_usd || 0, "USD")}</strong>
          </div>
          <div class="summary-item">
            <span>Saldo</span>
            <strong>${money(balance, "USD")}</strong>
          </div>
          <div class="summary-item">
            <span>Estado</span>
            <strong>${statusPill(service.status)}</strong>
          </div>
        </div>

        <div class="detail-grid">
          ${detailItem("Cliente", service.customer_name)}
          ${detailItem("Fecha del servicio", date(service.service_date))}
          ${detailItem("Tipo principal", service.service_type_name)}
          ${detailItem("Número de nota", service.note_number || "—")}
          ${detailItem("Número de pedido", service.order_number || "—")}
          ${detailItem("Descripción", service.description)}
          ${detailItem("Tasa aplicada", service.agreed_exchange_rate ? String(service.agreed_exchange_rate) : "—", { mono: true })}
          ${detailItem("Factura", service.invoice_number || "Sin emitir")}
          ${detailItem("Fecha de factura", service.invoice_date ? date(service.invoice_date) : "—")}
          ${detailItem("Fecha de pago", service.paid_date ? date(service.paid_date) : "—")}
          ${detailItem("Notas", service.notes || "—")}
          ${detailItem("Registrado", date(service.created_at))}
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Conceptos del documento</h2>
              <p>El total de la factura es la suma de todos los conceptos.</p>
            </div>
          </div>
          <div class="table-wrap" style="border:1px solid var(--line);border-radius:10px">
            <table class="table">
              <thead>
                <tr>
                  <th>Concepto</th>
                  <th>Tipo</th>
                  <th class="num">Cantidad</th>
                  <th class="num">Precio unitario</th>
                  <th class="num">Importe</th>
                </tr>
              </thead>
              <tbody>
                ${
                  service.items.length
                    ? service.items
                        .map(
                          (item) => `
                    <tr>
                      <td class="cell-main">${escapeHtml(item.description)}</td>
                      <td>${escapeHtml(item.service_type_name)}</td>
                      <td class="num">${item.quantity}</td>
                      <td class="num">${money(item.unit_price, service.agreed_currency_code)}</td>
                      <td class="num">${money(item.amount, service.agreed_currency_code)}</td>
                    </tr>`,
                        )
                        .join("")
                    : `<tr><td colspan="5"><div class="empty-state compact"><h3>Sin conceptos</h3></div></td></tr>`
                }
              </tbody>
            </table>
          </div>
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Técnicos que trabajaron en el servicio</h2>
              <p>Es solo un registro operativo: la comisión del 50 % se reparte en partes iguales entre todos los técnicos activos al marcar la factura como pagada.</p>
            </div>
          </div>
          <div class="stack" data-workers>
            ${
              workers.length
                ? workers
                    .map(
                      (worker) => `
                  <div class="row-split" style="padding:8px 12px;border:1px solid var(--line);border-radius:10px">
                    <div>
                      <span class="cell-main">${escapeHtml(worker.worker_name)}</span>
                      <span class="cell-sub">Registrado el ${date(worker.assigned_at)}</span>
                    </div>
                    ${
                      canWrite() && editable
                        ? `<button type="button" class="btn btn-ghost btn-sm text-danger" data-remove-worker="${worker.worker_id}">${icon(
                            "trash",
                            14,
                          )} Retirar</button>`
                        : ""
                    }
                  </div>
                `,
                    )
                    .join("")
                : `<div class="empty-state compact"><h3>Sin técnicos registrados</h3><p>Puede registrar quién trabajó en el servicio.</p></div>`
            }
          </div>
          ${
            canWrite() && editable && available.length
              ? `<form class="filters" data-add-worker style="margin-top:12px">
                  <label class="field grow">
                    <span class="field-label">Agregar técnico</span>
                    <select name="worker_id">
                      <option value="">Seleccione un técnico…</option>
                      ${available
                        .map(
                          (worker) =>
                            `<option value="${worker.id}">${escapeHtml(worker.name)}</option>`,
                        )
                        .join("")}
                    </select>
                  </label>
                  <div class="filter-actions">
                    <button type="submit" class="btn btn-secondary">${icon("plus", 15)} Registrar</button>
                  </div>
                </form>`
              : ""
          }
        </div>
      </div>
    `,
    footer: footerActions(service, editable),
    onMount(root, close) {
      root.querySelector("[data-close]").addEventListener("click", close);
      qs("[data-edit]", root)?.addEventListener("click", () => {
        close();
        openForm(container, service);
      });
      qs("[data-invoice]", root)?.addEventListener("click", () => {
        close();
        issueInvoice(container, service);
      });
      qs("[data-pay]", root)?.addEventListener("click", () => {
        close();
        openPayForm(container, service);
      });
      qs("[data-reopen]", root)?.addEventListener("click", () => {
        close();
        reopenInvoice(container, service);
      });
      qs("[data-cancel-document]", root)?.addEventListener("click", () => {
        close();
        cancelDocument(container, service);
      });
      root.querySelectorAll("[data-remove-worker]").forEach((button) => {
        button.addEventListener("click", async () => {
          const accepted = await confirmDialog({
            title: "Retirar técnico",
            message: "¿Desea retirar al técnico del registro operativo del servicio?",
            confirmText: "Retirar",
            danger: true,
          });
          if (!accepted) return;
          try {
            await api.delete(`/services/${service.id}/workers/${button.dataset.removeWorker}`);
            toast("Técnico retirado del servicio");
            close();
            openDetail(container, service.id);
          } catch (error) {
            toast(errorMessage(error), "error");
          }
        });
      });
      const addForm = qs("[data-add-worker]", root);
      addForm?.addEventListener("submit", async (event) => {
        event.preventDefault();
        const workerId = new FormData(addForm).get("worker_id");
        if (!workerId) return;
        try {
          await api.post(`/services/${service.id}/workers`, { worker_id: workerId });
          toast("Técnico registrado en el servicio");
          close();
          openDetail(container, service.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        }
      });
    },
  });
}

function footerActions(service, editable) {
  const buttons = [`<button type="button" class="btn btn-ghost" data-close>Volver</button>`];
  if (editable && canWrite()) {
    buttons.push(`<button type="button" class="btn btn-secondary" data-edit>${icon("edit", 15)} Editar</button>`);
    buttons.push(`<button type="button" class="btn btn-primary" data-invoice>${icon("file", 15)} Emitir factura</button>`);
    buttons.push(`<button type="button" class="btn btn-danger-ghost" data-cancel-document>${icon("trash", 15)} Anular</button>`);
  } else if (service.status === "in_process") {
    if (canFinance()) {
      buttons.push(`<button type="button" class="btn btn-primary" data-pay>${icon("check-circle", 15)} Marcar como pagada</button>`);
    }
    if (canWrite()) {
      buttons.push(`<button type="button" class="btn btn-danger-ghost" data-cancel-document>${icon("trash", 15)} Anular</button>`);
    }
  } else if (service.status === "paid" && canFinance()) {
    buttons.push(`<button type="button" class="btn btn-secondary" data-reopen>${icon("refresh", 15)} Revertir a en proceso</button>`);
  }
  return buttons.join("");
}

async function issueInvoice(container, service) {
  if (!canWrite()) return;
  const accepted = await confirmDialog({
    title: "Emitir factura",
    message: `Se asignará un número de factura al presupuesto ${service.code} por ${money(
      service.agreed_amount || 0,
      service.agreed_currency_code || "USD",
    )}. ¿Desea continuar?`,
    confirmText: "Emitir factura",
  });
  if (!accepted) return;
  try {
    await api.post(`/services/${service.id}/issue-invoice`, { invoice_date: today() });
    toast("Factura emitida correctamente");
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

function openPayForm(container, service) {
  if (!canFinance()) return;
  const methods = state.paymentMethods.filter((method) => method.is_active);
  const defaultMethod = methods[0]?.id || "";
  modal({
    title: "Marcar factura como pagada",
    subtitle: `${service.invoice_number || service.code} · ${money(service.agreed_usd || 0, "USD")}`,
    size: "sm",
    body: `
      <form id="pay-service-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Fecha de pago <span class="req">*</span></span>
          <input type="date" name="paid_date" value="${today()}" min="${escapeHtml(
            service.invoice_date || "",
          )}" required />
        </label>
        <label class="field span-2">
          <span class="field-label">Método de pago</span>
          <select name="payment_method_id">${paymentMethodOptions(defaultMethod)}</select>
        </label>
        <label class="field span-2">
          <span class="field-label">Referencia</span>
          <input name="reference" maxlength="120" value="${escapeHtml(
            service.invoice_number || "",
          )}" />
        </label>
        <div class="notice span-2">${icon(
          "info",
          16,
        )} Al confirmar, se generará el pago interno de la factura y la comisión del 50 % se repartirá en partes iguales entre todos los técnicos activos.</div>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="pay-service-save">${icon(
        "check-circle",
        15,
      )} Confirmar pago</button>
    `,
    onMount(root, close) {
      const form = qs("#pay-service-form", root);
      const save = qs("#pay-service-save", root);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      save.addEventListener("click", submit);

      async function submit() {
        const data = new FormData(form);
        const paidDate = String(data.get("paid_date") || "");
        if (!paidDate) {
          toast("Indique la fecha de pago", "error");
          return;
        }
        setBusy(save, true, "Registrando…");
        try {
          await api.post(
            `/services/${service.id}/mark-paid`,
            {
              paid_date: paidDate,
              payment_method_id: String(data.get("payment_method_id") || "") || null,
              reference: clean(data.get("reference")),
            },
            { headers: { "Idempotency-Key": setIdempotencyToken() } },
          );
          await reloadBalances();
          toast("Factura marcada como pagada y comisiones generadas");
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

async function reopenInvoice(container, service) {
  if (!canFinance()) return;
  const accepted = await confirmDialog({
    title: "Revertir factura",
    message:
      "La factura volverá a estar en proceso y se eliminarán las comisiones generadas, siempre que no hayan sido pagadas en una liquidación. ¿Desea continuar?",
    confirmText: "Revertir",
    danger: true,
  });
  if (!accepted) return;
  try {
    await api.post(`/services/${service.id}/reopen`);
    await reloadBalances();
    toast("Factura revertida a en proceso");
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

async function cancelDocument(container, service) {
  if (!canWrite()) return;
  const accepted = await confirmDialog({
    title: "Anular documento",
    message: `¿Desea anular ${service.invoice_number || service.code}? Esta acción no se puede deshacer.`,
    confirmText: "Anular",
    danger: true,
  });
  if (!accepted) return;
  try {
    await api.patch(`/services/${service.id}`, { status: "cancelled" });
    toast("Documento anulado");
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

function openForm(container, service = null, params = {}) {
  if (!canWrite()) return;
  const editing = Boolean(service);
  if (editing && service.status !== "quote") {
    toast("Solo se puede editar un presupuesto mientras está cotizado", "error");
    return;
  }
  const currency =
    service?.agreed_currency_id ||
    state.currencies.find((item) => item.code === "USD")?.id ||
    "";
  const assigned = new Set(
    (service?.workers || []).filter((worker) => worker.is_active).map((worker) => worker.worker_id),
  );
  const preselectCustomer = params.customer || "";
  const items = service?.items?.length
    ? service.items
    : [
        {
          service_type_id: service?.service_type_id || "",
          description: service?.description || "",
          quantity: "1",
          unit_price: service?.agreed_amount || "",
        },
      ];

  modal({
    title: editing ? "Editar presupuesto" : "Nuevo presupuesto",
    subtitle: editing
      ? service.code
      : "Arme el presupuesto con uno o varios conceptos y registre al cliente en el mismo flujo.",
    size: "lg",
    body: `
      <form id="service-form" class="form-grid">
        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Cliente</h2>
              <p>Puede usar un cliente existente o registrarlo aquí mismo.</p>
            </div>
            ${
              editing
                ? ""
                : `<label class="check" style="margin:0">
                    <input type="checkbox" name="new_customer" data-new-customer-toggle />
                    <span>Registrar cliente nuevo</span>
                  </label>`
            }
          </div>
          <div data-existing-customer>
            <label class="field">
              <span class="field-label">Cliente <span class="req">*</span></span>
              <select name="customer_id" ${editing ? "" : "required"}>
                ${customerOptions(service?.customer_id || preselectCustomer, "Seleccione un cliente…")}
              </select>
            </label>
          </div>
          ${
            editing
              ? ""
              : `<div class="form-grid" data-new-customer-fields hidden>
                  <label class="field">
                    <span class="field-label">Nombre del cliente <span class="req">*</span></span>
                    <input name="customer_name" maxlength="160" placeholder="Nombre o razón social" />
                  </label>
                  <label class="field">
                    <span class="field-label">Cédula o RIF <span class="req">*</span></span>
                    <input name="customer_identification" maxlength="30" placeholder="V-12345678 / J-12345678-9" />
                  </label>
                  <label class="field">
                    <span class="field-label">Tipo</span>
                    <select name="customer_type">
                      <option value="person">Persona</option>
                      <option value="company">Empresa</option>
                    </select>
                  </label>
                  <label class="field">
                    <span class="field-label">Teléfono</span>
                    <input name="customer_phone" maxlength="40" />
                  </label>
                  <label class="field span-2">
                    <span class="field-label">Correo electrónico</span>
                    <input type="email" name="customer_email" maxlength="160" />
                  </label>
                </div>`
          }
        </div>

        <label class="field">
          <span class="field-label">Fecha del servicio <span class="req">*</span></span>
          <input type="date" name="service_date" value="${escapeHtml(
            service?.service_date || today(),
          )}" required />
        </label>
        <label class="field">
          <span class="field-label">Número de nota</span>
          <input name="note_number" value="${escapeHtml(service?.note_number || "")}" maxlength="40" />
        </label>
        <label class="field">
          <span class="field-label">Número de pedido</span>
          <input name="order_number" value="${escapeHtml(service?.order_number || "")}" maxlength="40" />
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            <option value="quote" selected>Presupuesto (cotizado)</option>
            <option value="cancelled">Anulado</option>
          </select>
        </label>
        <label class="field span-2">
          <span class="field-label">Descripción general</span>
          <textarea name="description" rows="2" maxlength="600" placeholder="Detalle general del trabajo (opcional si los conceptos lo describen)">${escapeHtml(
            service?.description || "",
          )}</textarea>
        </label>

        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Moneda y tasa</h2>
              <p>Una sola moneda y una sola tasa para todo el documento. El total y su equivalente en USD se guardan al crear el presupuesto.</p>
            </div>
          </div>
          <div class="form-grid">
            <label class="field">
              <span class="field-label">Moneda del documento</span>
              <select name="agreed_currency_id">${currencyOptions(currency)}</select>
            </label>
            <label class="field" data-rate-field>
              <span class="field-label">Tasa (unidades de la moneda por 1 USD)</span>
              <span class="input-wrap">
                <input type="number" name="agreed_exchange_rate" step="0.000001" min="0" value="${escapeHtml(
                  service?.agreed_exchange_rate || "",
                )}" placeholder="Ej. 2990" />
                <button type="button" class="input-action" data-fetch-rate>Usar tasa actual</button>
              </span>
              <span class="field-help" data-rate-help>Se usa para calcular el equivalente en USD del documento.</span>
            </label>
          </div>
        </div>

        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Conceptos del presupuesto</h2>
              <p>Agregue todos los conceptos que formarán esta única factura.</p>
            </div>
            <button type="button" class="btn btn-secondary btn-sm" data-add-item>${icon(
              "plus",
              14,
            )} Agregar concepto</button>
          </div>
          <div class="stack" data-items></div>
          <div class="summary-strip" style="margin-top:12px">
            <div class="summary-item"><span>Total del documento</span><strong data-total-document>—</strong></div>
            <div class="summary-item"><span>Equivalente USD</span><strong data-total-usd>—</strong></div>
          </div>
        </div>

        ${
          editing
            ? `<div class="notice span-2">${icon(
                "info",
                16,
              )} Los técnicos se registran o retiran desde el detalle del presupuesto.</div>`
            : `<div class="form-section span-2">
                <div class="form-section-title">
                  <div>
                    <h2>Técnicos que trabajaron</h2>
                    <p>Opcional. La comisión del 50 % se reparte entre todos los técnicos activos, no solo entre los asignados.</p>
                  </div>
                </div>
                <div class="stack" data-worker-list>
                  ${
                    state.workers.filter((worker) => worker.is_active).length
                      ? state.workers
                          .filter((worker) => worker.is_active)
                          .map(
                            (worker) => `
                        <label class="check">
                          <input type="checkbox" name="worker_ids" value="${worker.id}" ${
                            assigned.has(worker.id) ? "checked" : ""
                          } />
                          <span>${escapeHtml(worker.name)}${
                            worker.identification_number
                              ? ` · ${escapeHtml(worker.identification_number)}`
                              : ""
                          }</span>
                        </label>`,
                          )
                          .join("")
                      : `<div class="empty-state compact"><h3>No hay técnicos activos</h3><p>Registre un trabajador para asignarlo al servicio.</p></div>`
                  }
                </div>
              </div>`
        }

        <label class="field span-2">
          <span class="field-label">Notas</span>
          <textarea name="notes" rows="2" maxlength="600">${escapeHtml(service?.notes || "")}</textarea>
        </label>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="service-save">${
        editing ? "Guardar cambios" : "Crear presupuesto"
      }</button>
    `,
    onMount(root, close) {
      const form = qs("#service-form", root);
      const save = qs("#service-save", root);
      const currencySelect = qs('select[name="agreed_currency_id"]', form);
      const rateInput = qs('input[name="agreed_exchange_rate"]', form);
      const rateHelp = qs("[data-rate-help]", form);
      const itemsContainer = qs("[data-items]", form);
      const newCustomerToggle = qs("[data-new-customer-toggle]", form);
      const existingCustomer = qs("[data-existing-customer]", form);
      const newCustomerFields = qs("[data-new-customer-fields]", form);
      const customerSelect = qs('select[name="customer_id"]', form);

      const currencyCode = () =>
        state.currencies.find((item) => item.id === currencySelect.value)?.code || "";
      const isUsd = () => currencyCode() === "USD";
      const rate = () => {
        if (!currencySelect.value) return 0;
        if (isUsd()) return 1;
        return Number(rateInput.value || 0);
      };

      const syncRate = () => {
        const code = currencyCode();
        rateInput.disabled = isUsd() || !code;
        if (isUsd()) rateInput.value = "1";
        rateHelp.textContent = isUsd()
          ? "Para USD la tasa es 1."
          : "Unidades de la moneda por 1 USD. Puede usar la última tasa registrada.";
        recalc();
      };

      const toggleCustomerMode = () => {
        const isNew = Boolean(newCustomerToggle?.checked);
        if (existingCustomer) existingCustomer.hidden = isNew;
        if (newCustomerFields) newCustomerFields.hidden = !isNew;
        if (customerSelect) customerSelect.required = !isNew;
        root.querySelectorAll("[data-new-customer-fields] input").forEach((input) => {
          if (input.name === "customer_name" || input.name === "customer_identification") {
            input.required = isNew;
          }
        });
      };

      function addItemRow(item = {}) {
        const row = document.createElement("div");
        row.className = "form-grid";
        row.dataset.item = "";
        row.style.cssText =
          "grid-template-columns:minmax(140px,1.1fr) minmax(160px,2fr) 90px 130px 110px 36px;align-items:end;padding:10px 12px;border:1px solid var(--line);border-radius:10px;gap:10px";
        row.innerHTML = `
          <label class="field">
            <span class="field-label">Tipo</span>
            <select data-item-type required>${serviceTypeOptions(item.service_type_id || "")}</select>
          </label>
          <label class="field">
            <span class="field-label">Descripción <span class="req">*</span></span>
            <input data-item-description maxlength="300" value="${escapeHtml(item.description || "")}" required />
          </label>
          <label class="field">
            <span class="field-label">Cantidad</span>
            <input data-item-quantity type="number" step="0.01" min="0.01" value="${escapeHtml(
              item.quantity ?? "1",
            )}" required />
          </label>
          <label class="field">
            <span class="field-label">Precio unitario</span>
            <input data-item-price type="number" step="0.01" min="0" value="${escapeHtml(
              item.unit_price ?? "",
            )}" required />
          </label>
          <div class="field">
            <span class="field-label">Importe</span>
            <strong data-item-amount style="padding:9px 0;display:block">—</strong>
          </div>
          <button type="button" class="icon-btn is-danger" data-remove-item title="Quitar concepto">${icon(
            "trash",
            16,
          )}</button>
        `;
        itemsContainer.appendChild(row);
        row.querySelector("[data-remove-item]").addEventListener("click", () => {
          if (itemsContainer.querySelectorAll("[data-item]").length <= 1) {
            toast("El presupuesto debe tener al menos un concepto", "error");
            return;
          }
          row.remove();
          recalc();
        });
        row.querySelectorAll("input,select").forEach((input) => {
          input.addEventListener("input", recalc);
          input.addEventListener("change", recalc);
        });
        recalc();
      }

      function readItems() {
        return Array.from(itemsContainer.querySelectorAll("[data-item]")).map((row) => ({
          service_type_id: qs("[data-item-type]", row).value,
          description: clean(qs("[data-item-description]", row).value),
          quantity: qs("[data-item-quantity]", row).value,
          unit_price: qs("[data-item-price]", row).value,
        }));
      }

      function recalc() {
        const code = currencyCode();
        let total = 0;
        itemsContainer.querySelectorAll("[data-item]").forEach((row) => {
          const quantity = Number(qs("[data-item-quantity]", row).value || 0);
          const price = Number(qs("[data-item-price]", row).value || 0);
          const amount = Math.round((quantity * price + Number.EPSILON) * 100) / 100;
          total += amount;
          qs("[data-item-amount]", row).textContent = money(amount, code || "");
        });
        total = Math.round((total + Number.EPSILON) * 100) / 100;
        const currentRate = rate();
        const usd = currentRate > 0 ? Math.round((total / currentRate + Number.EPSILON) * 100) / 100 : 0;
        qs("[data-total-document]", form).textContent = money(total, code || "");
        qs("[data-total-usd]", form).textContent =
          currentRate > 0 ? money(usd, "USD") : "Indique la tasa";
      }

      qs("[data-add-item]", form).addEventListener("click", () => addItemRow());
      newCustomerToggle?.addEventListener("change", toggleCustomerMode);
      currencySelect.addEventListener("change", syncRate);
      rateInput.addEventListener("input", recalc);
      qs("[data-fetch-rate]", form)?.addEventListener("click", async () => {
        const value = await latestRateFor(currencySelect.value);
        if (value) {
          rateInput.value = value;
          toast("Tasa más reciente cargada", "info");
          recalc();
        } else {
          toast("No hay una tasa registrada para esa moneda", "info");
        }
      });

      items.forEach((item) => addItemRow(item));
      toggleCustomerMode();
      syncRate();

      root.querySelector("[data-cancel]").addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      save.addEventListener("click", submit);

      async function submit() {
        const data = new FormData(form);
        const isNewCustomer = Boolean(newCustomerToggle?.checked);
        let customerId = String(data.get("customer_id") || "");
        const serviceDate = data.get("service_date") || today();
        const itemsPayload = readItems();
        if (!itemsPayload.length) {
          toast("Agregue al menos un concepto al presupuesto", "error");
          return;
        }
        const invalidItem = itemsPayload.find(
          (item) =>
            !item.service_type_id ||
            !item.description ||
            Number(item.quantity) <= 0 ||
            Number(item.unit_price) < 0 ||
            item.unit_price === "",
        );
        if (invalidItem) {
          toast("Complete tipo, descripción, cantidad y precio de cada concepto", "error");
          return;
        }
        if (isNewCustomer) {
          const name = clean(data.get("customer_name"));
          const identification = clean(data.get("customer_identification"));
          if (!name || !identification) {
            toast("Indique el nombre y la cédula o RIF del nuevo cliente", "error");
            return;
          }
        } else if (!customerId) {
          toast("Seleccione un cliente o registre uno nuevo", "error");
          return;
        }
        const currencyId = String(data.get("agreed_currency_id") || "");
        if (!currencyId) {
          toast("Seleccione la moneda del documento", "error");
          return;
        }
        if (!isUsd() && rate() <= 0) {
          toast("Indique la tasa de cambio del documento", "error");
          return;
        }

        setBusy(save, true, editing ? "Guardando…" : "Creando…");
        try {
          if (isNewCustomer) {
            const customer = await api.post("/customers", {
              name: clean(data.get("customer_name")),
              identification_number: clean(data.get("customer_identification")),
              customer_type: data.get("customer_type") || "person",
              phone: clean(data.get("customer_phone")),
              email: clean(data.get("customer_email")),
            });
            customerId = customer.id;
            await reloadCustomers();
          }
          const payload = {
            customer_id: customerId,
            service_type_id: itemsPayload[0].service_type_id,
            service_date: serviceDate,
            note_number: clean(data.get("note_number")),
            order_number: clean(data.get("order_number")),
            description: clean(data.get("description")),
            agreed_currency_id: currencyId,
            status: "quote",
            notes: clean(data.get("notes")),
            items: itemsPayload,
          };
          if (!isUsd()) payload.agreed_exchange_rate = String(rateInput.value);
          if (!editing) {
            payload.worker_ids = data.getAll("worker_ids");
          }
          if (editing) {
            await api.patch(`/services/${service.id}`, payload);
            toast("Presupuesto actualizado correctamente");
          } else {
            await api.post("/services", payload);
            toast("Presupuesto creado correctamente. Puede emitir la factura desde su detalle.");
          }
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
