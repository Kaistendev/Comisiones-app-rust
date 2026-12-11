import { api } from "../api.js";
import {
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
  bindPagination,
  today,
} from "../ui.js";
import { state, canWrite } from "../state.js";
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

export async function render(container, params = {}) {
  setTitle("Servicios", "Trabajos realizados para los clientes y su estado de cobro.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    canWrite()
      ? {
          label: "Nuevo servicio",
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
            <input type="search" name="q" value="${escapeHtml(filters.q)}" placeholder="Código, descripción, nota o pedido…" />
          </span>
        </label>
        <label class="field">
          <span class="field-label">Cliente</span>
          <select name="customer_id">${customerOptions(filters.customer_id)}</select>
        </label>
        <label class="field">
          <span class="field-label">Trabajador</span>
          <select name="worker_id">${workerOptions(filters.worker_id)}</select>
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            <option value="">Todos</option>
            ${["pending", "in_progress", "finished", "cancelled"]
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

      <div class="table-card">
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr>
                <th>Servicio</th>
                <th>Cliente</th>
                <th>Fecha</th>
                <th>Trabajadores</th>
                <th class="num">Acordado</th>
                <th class="num">Pagado</th>
                <th class="num">Saldo</th>
                <th>Estado</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(serviceRow).join("")
                  : tableEmpty(
                      9,
                      "No hay servicios",
                      filters.q ||
                        filters.customer_id ||
                        filters.worker_id ||
                        filters.status ||
                        filters.from ||
                        filters.to
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Registre el primer servicio para comenzar.",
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
        if (button.dataset.action === "edit") openForm(container, service);
        else openDetail(container, service.id);
      });
    });
  });

  if (params.service) {
    history.replaceState(null, "", "#/services");
    openDetail(container, params.service);
  } else if (params.new === "1") {
    history.replaceState(null, "", "#/services");
    openForm(container, null, params);
  }
}

function serviceRow(service) {
  const workers = service.workers.filter((worker) => worker.is_active);
  const balance = serviceBalance(service);
  return `
    <tr class="row-click" data-id="${service.id}">
      <td>
        <span class="cell-main">${escapeHtml(service.code)}</span>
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
            : `<span class="muted">Sin asignar</span>`
        }
        ${workers.length > 3 ? `<span class="small muted"> +${workers.length - 3}</span>` : ""}
      </td>
      <td class="num">
        ${
          service.agreed_amount
            ? `${money(service.agreed_amount, service.agreed_currency_code)}<span class="cell-sub">${money(
                service.agreed_usd,
                "USD",
              )}</span>`
            : "—"
        }
      </td>
      <td class="num">${money(service.paid_usd, "USD")}</td>
      <td class="num"><strong>${money(balance, "USD")}</strong></td>
      <td>${statusPill(service.status)}</td>
      <td class="cell-actions">
        <div class="row-actions">
          ${iconButton("view", "eye", "Ver detalle")}
          ${canWrite() ? iconButton("edit", "edit", "Editar servicio") : ""}
        </div>
      </td>
    </tr>
  `;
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

  modal({
    title: service.code,
    subtitle: service.customer_name,
    size: "lg",
    body: `
      <div class="stack">
        <div class="summary-strip">
          <div class="summary-item">
            <span>Acordado</span>
            <strong>${
              service.agreed_amount
                ? `${money(service.agreed_amount, service.agreed_currency_code)} · ${money(
                    service.agreed_usd,
                    "USD",
                  )}`
                : "Sin importe"
            }</strong>
          </div>
          <div class="summary-item">
            <span>Pagado</span>
            <strong>${money(service.paid_usd, "USD")}</strong>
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
          ${detailItem("Tipo de servicio", service.service_type_name)}
          ${detailItem("Fecha del servicio", date(service.service_date))}
          ${detailItem("Número de nota", service.note_number || "—")}
          ${detailItem("Número de pedido", service.order_number || "—")}
          ${detailItem("Descripción", service.description)}
          ${detailItem(
            "Tasa aplicada",
            service.agreed_exchange_rate ? String(service.agreed_exchange_rate) : "—",
            { mono: true },
          )}
          ${detailItem("Notas", service.notes || "—")}
          ${detailItem("Registrado", date(service.created_at))}
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Trabajadores asignados</h2>
              <p>El fondo de trabajadores se reparte en partes iguales entre los asignados.</p>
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
                      <span class="cell-sub">Asignado el ${date(worker.assigned_at)}</span>
                    </div>
                    ${
                      canWrite()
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
                : `<div class="empty-state compact"><h3>Sin trabajadores</h3><p>Asigne al menos un trabajador antes de confirmar pagos.</p></div>`
            }
          </div>
          ${
            canWrite() && available.length
              ? `<form class="filters" data-add-worker style="margin-top:12px">
                  <label class="field grow">
                    <span class="field-label">Agregar trabajador</span>
                    <select name="worker_id">${workerOptions("", "Seleccione un trabajador…")}</select>
                  </label>
                  <div class="filter-actions">
                    <button type="submit" class="btn btn-secondary">${icon("plus", 15)} Asignar</button>
                  </div>
                </form>`
              : ""
          }
        </div>
      </div>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-close>Volver</button>
      <button type="button" class="btn btn-secondary" data-pay>${icon("payments", 15)} Registrar pago</button>
      ${canWrite() ? `<button type="button" class="btn btn-primary" data-edit>${icon("edit", 15)} Editar</button>` : ""}
    `,
    onMount(root, close) {
      root.querySelector("[data-close]").addEventListener("click", close);
      root.querySelector("[data-pay]").addEventListener("click", () => {
        close();
        location.hash = `#/payments?new=1&service=${service.id}`;
      });
      root.querySelector("[data-edit]")?.addEventListener("click", () => {
        close();
        openForm(container, service);
      });
      root.querySelectorAll("[data-remove-worker]").forEach((button) => {
        button.addEventListener("click", async () => {
          const accepted = await confirmDialog({
            title: "Retirar trabajador",
            message:
              "¿Desea retirar al trabajador del servicio? No se podrá retirar si ya tiene comisiones generadas.",
            confirmText: "Retirar",
            danger: true,
          });
          if (!accepted) return;
          try {
            await api.delete(`/services/${service.id}/workers/${button.dataset.removeWorker}`);
            toast("Trabajador retirado del servicio");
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
          toast("Trabajador asignado correctamente");
          openDetail(container, service.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        }
      });
    },
  });
}

function openForm(container, service = null, params = {}) {
  if (!canWrite()) return;
  const editing = Boolean(service);
  const currency =
    service?.agreed_currency_id ||
    state.currencies.find((item) => item.code === "USD")?.id ||
    "";
  const assigned = new Set(
    (service?.workers || []).filter((worker) => worker.is_active).map((worker) => worker.worker_id),
  );
  const preselectCustomer = params.customer || "";

  modal({
    title: editing ? "Editar servicio" : "Nuevo servicio",
    subtitle: editing ? service.code : "Registre el trabajo y el importe acordado.",
    size: "lg",
    body: `
      <form id="service-form" class="form-grid">
        <label class="field">
          <span class="field-label">Cliente <span class="req">*</span></span>
          <select name="customer_id" required>
            ${customerOptions(service?.customer_id || preselectCustomer, "Seleccione un cliente…")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Tipo de servicio <span class="req">*</span></span>
          <select name="service_type_id" required>
            ${serviceTypeOptions(service?.service_type_id || "")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Fecha del servicio <span class="req">*</span></span>
          <input type="date" name="service_date" value="${escapeHtml(
            service?.service_date || today(),
          )}" required />
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            ${["pending", "in_progress", "finished", "cancelled"]
              .map(
                (status) =>
                  `<option value="${status}" ${
                    (service?.status || "pending") === status ? "selected" : ""
                  }>${statusLabel(status)}</option>`,
              )
              .join("")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Número de nota</span>
          <input name="note_number" value="${escapeHtml(service?.note_number || "")}" maxlength="40" />
        </label>
        <label class="field">
          <span class="field-label">Número de pedido</span>
          <input name="order_number" value="${escapeHtml(service?.order_number || "")}" maxlength="40" />
        </label>
        <label class="field span-2">
          <span class="field-label">Descripción <span class="req">*</span></span>
          <textarea name="description" rows="2" required maxlength="600">${escapeHtml(
            service?.description || "",
          )}</textarea>
        </label>

        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Importe acordado</h2>
              <p>El importe se convierte a USD con la tasa indicada y queda guardado.</p>
            </div>
          </div>
          <div class="form-grid">
            <label class="field">
              <span class="field-label">Importe</span>
              <input type="number" name="agreed_amount" step="0.01" min="0" value="${escapeHtml(
                service?.agreed_amount || "",
              )}" placeholder="0.00" />
            </label>
            <label class="field">
              <span class="field-label">Moneda</span>
              <select name="agreed_currency_id">${currencyOptions(currency)}</select>
            </label>
            <label class="field span-2" data-rate-field>
              <span class="field-label">Tasa (unidades de la moneda por 1 USD)</span>
              <span class="input-wrap">
                <input type="number" name="agreed_exchange_rate" step="0.000001" min="0" value="${escapeHtml(
                  service?.agreed_exchange_rate || "",
                )}" placeholder="Ej. 2990" />
                <button type="button" class="input-action" data-fetch-rate>Usar tasa actual</button>
              </span>
              <span class="field-help" data-rate-help>Se usa para guardar el equivalente en USD del servicio.</span>
            </label>
          </div>
        </div>

        ${
          editing
            ? `<div class="notice span-2">${icon(
                "info",
                16,
              )} Los trabajadores se asignan o retiran desde el detalle del servicio.</div>`
            : `<div class="form-section span-2">
                <div class="form-section-title">
                  <div>
                    <h2>Trabajadores asignados</h2>
                    <p>El fondo de trabajadores se repartirá en partes iguales.</p>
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
                            worker.phone ? ` · ${escapeHtml(worker.phone)}` : ""
                          }</span>
                        </label>`,
                          )
                          .join("")
                      : `<div class="empty-state compact"><h3>No hay trabajadores activos</h3><p>Registre un trabajador para asignarlo al servicio.</p></div>`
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
        editing ? "Guardar cambios" : "Crear servicio"
      }</button>
    `,
    onMount(root, close) {
      const form = qs("#service-form", root);
      const save = qs("#service-save", root);
      const currencySelect = qs('select[name="agreed_currency_id"]', form);
      const rateInput = qs('input[name="agreed_exchange_rate"]', form);
      const rateHelp = qs("[data-rate-help]", form);

      const syncRate = () => {
        const code = state.currencies.find((item) => item.id === currencySelect.value)?.code;
        const isUsd = code === "USD";
        rateInput.disabled = isUsd || !code;
        if (isUsd) rateInput.value = "1";
        rateHelp.textContent = isUsd
          ? "Para USD la tasa es 1."
          : "Unidades de la moneda por 1 USD. Puede usar la última tasa registrada.";
      };
      currencySelect.addEventListener("change", syncRate);
      qs("[data-fetch-rate]", form)?.addEventListener("click", async () => {
        const value = await latestRateFor(currencySelect.value);
        if (value) {
          rateInput.value = value;
          toast("Tasa más reciente cargada", "info");
        } else {
          toast("No hay una tasa registrada para esa moneda", "info");
        }
      });
      syncRate();

      root.querySelector("[data-cancel]").addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      save.addEventListener("click", submit);

      async function submit() {
        const data = new FormData(form);
        const customerId = String(data.get("customer_id") || "");
        const serviceTypeId = String(data.get("service_type_id") || "");
        const description = clean(data.get("description"));
        if (!customerId || !serviceTypeId || !description) {
          toast("Cliente, tipo y descripción son obligatorios", "error");
          return;
        }
        const amountText = String(data.get("agreed_amount") || "").trim();
        const currencyId = String(data.get("agreed_currency_id") || "");
        if (amountText && !currencyId) {
          toast("Seleccione la moneda del importe acordado", "error");
          return;
        }
        const payload = {
          customer_id: customerId,
          service_type_id: serviceTypeId,
          service_date: data.get("service_date") || today(),
          note_number: clean(data.get("note_number")),
          order_number: clean(data.get("order_number")),
          description,
          status: data.get("status") || "pending",
          notes: clean(data.get("notes")),
        };
        if (amountText) {
          payload.agreed_amount = amountText;
          payload.agreed_currency_id = currencyId;
          const code = state.currencies.find((item) => item.id === currencyId)?.code;
          const rate = String(data.get("agreed_exchange_rate") || "").trim();
          if (code !== "USD" && rate) payload.agreed_exchange_rate = rate;
        }
        if (!editing) {
          payload.worker_ids = data.getAll("worker_ids");
        }

        setBusy(save, true, editing ? "Guardando…" : "Creando…");
        try {
          if (editing) {
            await api.patch(`/services/${service.id}`, payload);
            toast("Servicio actualizado correctamente");
          } else {
            await api.post("/services", payload);
            toast("Servicio creado correctamente");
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
