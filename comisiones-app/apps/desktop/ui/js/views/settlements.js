import { api, setIdempotencyToken } from "../api.js";
import {
  bindPagination,
  clean,
  date,
  dateTime,
  escapeHtml,
  icon,
  modal,
  money,
  pagination,
  qs,
  setActions,
  setBusy,
  setTitle,
  statusLabel,
  statusPill,
  toast,
  today,
} from "../ui.js";
import { reloadBalances } from "../catalogs.js";
import { state, canFinance } from "../state.js";
import {
  askReason,
  detailItem,
  errorMessage,
  paymentMethodOptions,
  settlementStatusActions,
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
  setTitle(
    "Liquidaciones quincenales",
    "Una sola liquidación por quincena con todo lo pendiente al corte.",
  );
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    canFinance()
      ? {
          label: "Nueva liquidación",
          icon: "plus",
          onClick: () => openForm(container),
        }
      : null,
  ]);

  const query = { page: filters.page, page_size: filters.page_size };
  if (filters.worker_id) query.worker_id = filters.worker_id;
  if (filters.status) query.status = filters.status;
  if (filters.from) query.from = filters.from;
  if (filters.to) query.to = filters.to;

  const page = await api.get("/settlements", query);
  const pager = pagination(page);

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field">
          <span class="field-label">Técnico incluido</span>
          <select name="worker_id">${workerOptions(filters.worker_id)}</select>
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            <option value="">Todos</option>
            ${["quoted", "paid", "voided"]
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
                <th>Quincena</th>
                <th>Liquidación</th>
                <th class="num">Técnicos</th>
                <th class="num">Comisiones</th>
                <th class="num">Total USD</th>
                <th>Estado</th>
                <th>Fecha de pago</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(settlementRow).join("")
                  : tableEmpty(
                      8,
                      "No hay liquidaciones",
                      filters.worker_id || filters.status || filters.from || filters.to
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Cree la liquidación de la quincena para pagar todas las comisiones pendientes.",
                      "settlements",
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
  bindPagination(container, (pageNumber) => {
    filters.page = pageNumber;
    render(container);
  });

  container.querySelectorAll("[data-id]").forEach((row) => {
    const settlement = page.items.find((item) => item.id === row.dataset.id);
    if (!settlement) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", async (event) => {
        event.stopPropagation();
        const action = button.dataset.action;
        if (action === "view") openDetail(container, settlement.id);
        else if (action === "pay") openPayForm(container, settlement);
        else if (action === "void") voidSettlement(container, settlement);
      });
    });
    row.addEventListener("click", () => openDetail(container, settlement.id));
  });

  if (params.new === "1") {
    history.replaceState(null, "", "#/settlements");
    openForm(container);
  }
}

function settlementRow(settlement) {
  const workers = new Set(settlement.details.map((detail) => detail.worker_id));
  return `
    <tr class="row-click" data-id="${settlement.id}">
      <td>
        <span class="cell-main">${date(settlement.period_start)} – ${date(settlement.period_end)}</span>
        <span class="cell-sub">Registrada el ${date(settlement.created_at)}</span>
      </td>
      <td><span class="cell-main">${escapeHtml(settlement.settlement_number)}</span></td>
      <td class="num">${workers.size}</td>
      <td class="num">${settlement.details.length}</td>
      <td class="num"><strong>${money(settlement.total_amount_usd, "USD")}</strong></td>
      <td>${statusPill(settlement.status)}</td>
      <td class="nowrap">${settlement.paid_date ? date(settlement.paid_date) : "—"}</td>
      <td class="cell-actions">${settlementStatusActions(settlement)}</td>
    </tr>
  `;
}

async function openDetail(container, settlementId) {
  let settlement;
  try {
    settlement = await api.get(`/settlements/${settlementId}`);
  } catch (error) {
    toast(errorMessage(error), "error");
    return;
  }
  const workers = new Map();
  settlement.details.forEach((detail) => {
    const entry = workers.get(detail.worker_id) || {
      name: detail.worker_name,
      count: 0,
      total: 0,
    };
    entry.count += 1;
    entry.total += Number(detail.amount_usd || 0);
    workers.set(detail.worker_id, entry);
  });

  modal({
    title: settlement.settlement_number,
    subtitle: `Quincena ${date(settlement.period_start)} – ${date(settlement.period_end)}`,
    size: "lg",
    body: `
      <div class="stack">
        <div class="summary-strip">
          <div class="summary-item">
            <span>Total de la quincena</span>
            <strong>${money(settlement.total_amount_usd, "USD")}</strong>
          </div>
          <div class="summary-item">
            <span>Técnicos</span>
            <strong>${workers.size}</strong>
          </div>
          <div class="summary-item">
            <span>Comisiones</span>
            <strong>${settlement.details.length}</strong>
          </div>
          <div class="summary-item">
            <span>Estado</span>
            <strong>${statusPill(settlement.status)}</strong>
          </div>
        </div>

        <div class="detail-grid">
          ${detailItem("Inicio de quincena", date(settlement.period_start))}
          ${detailItem("Cierre de quincena", date(settlement.period_end))}
          ${detailItem("Método de pago", settlement.payment_method_name || "—")}
          ${detailItem("Referencia", settlement.reference || "—")}
          ${detailItem("Registrada", dateTime(settlement.created_at))}
          ${detailItem("Pagada", settlement.paid_at ? dateTime(settlement.paid_at) : "—")}
          ${detailItem("Anulada", settlement.voided_at ? dateTime(settlement.voided_at) : "—")}
          ${detailItem("Notas", settlement.notes || "—")}
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Resumen por técnico</h2>
              <p>Todo lo pendiente al cierre de la quincena, sin importar la fecha del servicio.</p>
            </div>
          </div>
          <div class="table-wrap" style="border:1px solid var(--line);border-radius:10px">
            <table class="table">
              <thead>
                <tr><th>Técnico</th><th class="num">Comisiones</th><th class="num">Total USD</th></tr>
              </thead>
              <tbody>
                ${
                  workers.size
                    ? Array.from(workers.values())
                        .map(
                          (worker) => `
                    <tr>
                      <td class="cell-main">${escapeHtml(worker.name)}</td>
                      <td class="num">${worker.count}</td>
                      <td class="num">${money(worker.total, "USD")}</td>
                    </tr>`,
                        )
                        .join("")
                    : `<tr><td colspan="3"><div class="empty-state compact"><h3>Sin detalle</h3></div></td></tr>`
                }
              </tbody>
            </table>
          </div>
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Detalle de comisiones</h2>
              <p>El detalle debe sumar exactamente el total del encabezado.</p>
            </div>
          </div>
          <div class="table-wrap" style="border:1px solid var(--line);border-radius:10px">
            <table class="table">
              <thead>
                <tr><th>Técnico</th><th>Factura</th><th>Pago</th><th class="num">Importe USD</th></tr>
              </thead>
              <tbody>
                ${
                  settlement.details.length
                    ? settlement.details
                        .map(
                          (detail) => `
                    <tr>
                      <td class="cell-main">${escapeHtml(detail.worker_name)}</td>
                      <td>${escapeHtml(detail.service_code)}</td>
                      <td>${escapeHtml(detail.payment_number)}</td>
                      <td class="num">${money(detail.amount_usd, "USD")}</td>
                    </tr>`,
                        )
                        .join("")
                    : `<tr><td colspan="4"><div class="empty-state compact"><h3>Sin detalle</h3></div></td></tr>`
                }
              </tbody>
            </table>
          </div>
        </div>
      </div>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-close>Volver</button>
      ${
        settlement.status === "quoted" && canFinance()
          ? `<button type="button" class="btn btn-primary" data-pay>${icon(
              "check-circle",
              15,
            )} Pagar liquidación</button>`
          : ""
      }
      ${
        settlement.status === "quoted" && canFinance()
          ? `<button type="button" class="btn btn-danger-ghost" data-void>${icon(
              "trash",
              15,
            )} Anular</button>`
          : ""
      }
    `,
    onMount(root, close) {
      root.querySelector("[data-close]").addEventListener("click", close);
      qs("[data-pay]", root)?.addEventListener("click", () => {
        close();
        openPayForm(container, settlement);
      });
      qs("[data-void]", root)?.addEventListener("click", () => {
        close();
        voidSettlement(container, settlement);
      });
    },
  });
}

function openPayForm(container, settlement) {
  if (!canFinance()) return;
  const methods = state.paymentMethods.filter((method) => method.is_active);
  const defaultMethod = settlement.payment_method_id || methods[0]?.id || "";
  const defaultPaidDate =
    settlement.paid_date ||
    (today() < settlement.period_end ? settlement.period_end : today());
  modal({
    title: "Pagar liquidación",
    subtitle: `${settlement.settlement_number} · ${money(settlement.total_amount_usd, "USD")}`,
    size: "sm",
    body: `
      <form id="settlement-pay-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Fecha de pago <span class="req">*</span></span>
          <input type="date" name="paid_date" value="${escapeHtml(
            defaultPaidDate,
          )}" min="${escapeHtml(settlement.period_end)}" required />
          <span class="field-help">No puede ser anterior al cierre de la quincena (${date(
            settlement.period_end,
          )}).</span>
        </label>
        <label class="field span-2">
          <span class="field-label">Método de pago</span>
          <select name="payment_method_id">${paymentMethodOptions(defaultMethod)}</select>
        </label>
        <label class="field span-2">
          <span class="field-label">Referencia</span>
          <input name="reference" maxlength="120" value="${escapeHtml(
            settlement.reference || "",
          )}" />
        </label>
        <label class="field span-2">
          <span class="field-label">Notas</span>
          <textarea name="notes" rows="2" maxlength="400">${escapeHtml(
            settlement.notes || "",
          )}</textarea>
        </label>
        <div class="notice span-2">${icon(
          "info",
          16,
        )} Al pagar la liquidación, las comisiones incluidas quedarán saldadas. Una liquidación pagada no se puede anular.</div>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="settlement-pay-save">${icon(
        "check-circle",
        15,
      )} Confirmar pago</button>
    `,
    onMount(root, close) {
      const form = qs("#settlement-pay-form", root);
      const save = qs("#settlement-pay-save", root);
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
        setBusy(save, true, "Pagando…");
        try {
          await api.post(
            `/settlements/${settlement.id}/pay`,
            {
              paid_date: paidDate,
              payment_method_id: String(data.get("payment_method_id") || "") || null,
              reference: clean(data.get("reference")),
              notes: clean(data.get("notes")),
            },
            { headers: { "Idempotency-Key": setIdempotencyToken() } },
          );
          await reloadBalances();
          toast("Liquidación pagada correctamente");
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

async function voidSettlement(container, settlement) {
  if (!canFinance()) return;
  const reason = await askReason(
    "Anular liquidación",
    "Indique el motivo. Las comisiones volverán a quedar pendientes para una próxima quincena.",
  );
  if (reason === null) return;
  try {
    await api.post(`/settlements/${settlement.id}/void`, { reason });
    await reloadBalances();
    toast("Liquidación anulada correctamente");
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

async function openForm(container) {
  if (!canFinance()) return;
  const options = fortnightOptions();
  const defaultStart = currentFortnightStart();
  const selected =
    options.find((option) => option.start === defaultStart) || options[0];

  modal({
    title: "Nueva liquidación quincenal",
    subtitle: "Se incluirán todas las comisiones pendientes al cierre de la quincena.",
    size: "lg",
    body: `
      <form id="settlement-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Quincena <span class="req">*</span></span>
          <select name="period" required>
            ${options
              .map(
                (option) =>
                  `<option value="${option.start}|${option.end}" ${
                    option.start === selected.start ? "selected" : ""
                  }>${escapeHtml(option.label)}</option>`,
              )
              .join("")}
          </select>
          <span class="field-help">Todo lo pendiente hasta la fecha de cierre, aunque el pago se haga después.</span>
        </label>
        <label class="field span-2">
          <span class="field-label">Notas</span>
          <input name="notes" maxlength="400" placeholder="Observaciones de la quincena" />
        </label>

        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Comisiones pendientes al corte</h2>
              <p>El servidor calcula el detalle automáticamente.</p>
            </div>
          </div>
          <div data-preview>
            <div class="empty-state compact"><h3>Cargando comisiones…</h3></div>
          </div>
          <div class="summary-strip" style="margin-top:12px">
            <div class="summary-item"><span>Total USD</span><strong data-total>—</strong></div>
            <div class="summary-item"><span>Comisiones</span><strong data-count>0</strong></div>
            <div class="summary-item"><span>Técnicos</span><strong data-workers>0</strong></div>
          </div>
        </div>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="settlement-save">Crear liquidación</button>
    `,
    onMount(root, close) {
      const form = qs("#settlement-form", root);
      const periodSelect = qs('select[name="period"]', form);
      const preview = qs("[data-preview]", form);
      const save = qs("#settlement-save", root);
      let lastPreview = null;

      async function loadPreview() {
        const [periodStart, periodEnd] = periodSelect.value.split("|");
        preview.innerHTML = `<div class="empty-state compact"><h3>Cargando comisiones…</h3></div>`;
        qs("[data-total]", form).textContent = "—";
        qs("[data-count]", form).textContent = "0";
        qs("[data-workers]", form).textContent = "0";
        try {
          lastPreview = await api.get("/settlements/preview", {
            period_start: periodStart,
            period_end: periodEnd,
          });
          qs("[data-total]", form).textContent = money(lastPreview.total_usd, "USD");
          qs("[data-count]", form).textContent = String(lastPreview.commission_count || 0);
          qs("[data-workers]", form).textContent = String(lastPreview.workers?.length || 0);
          preview.innerHTML = lastPreview.workers?.length
            ? `<div class="table-wrap" style="border:1px solid var(--line);border-radius:10px">
                 <table class="table">
                   <thead><tr><th>Técnico</th><th class="num">Comisiones</th><th class="num">Total USD</th></tr></thead>
                   <tbody>
                     ${lastPreview.workers
                       .map(
                         (worker) => `
                       <tr>
                         <td class="cell-main">${escapeHtml(worker.worker_name)}</td>
                         <td class="num">${worker.commission_count}</td>
                         <td class="num">${money(worker.amount_usd, "USD")}</td>
                       </tr>`,
                       )
                       .join("")}
                   </tbody>
                 </table>
               </div>`
            : `<div class="empty-state compact"><h3>Sin comisiones pendientes</h3><p>No hay comisiones pendientes al cierre de esta quincena.</p></div>`;
        } catch (error) {
          preview.innerHTML = `<div class="empty-state compact"><h3>No se pudo calcular la quincena</h3><p>${escapeHtml(
            errorMessage(error),
          )}</p></div>`;
        }
      }

      periodSelect.addEventListener("change", loadPreview);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      save.addEventListener("click", submit);

      async function submit() {
        const data = new FormData(form);
        const [periodStart, periodEnd] = String(periodSelect.value || "").split("|");
        if (!periodStart || !periodEnd) {
          toast("Seleccione la quincena a liquidar", "error");
          return;
        }
        if (!lastPreview || !lastPreview.commission_count) {
          toast("No hay comisiones pendientes en la quincena seleccionada", "error");
          return;
        }
        setBusy(save, true, "Creando…");
        try {
          const settlement = await api.post("/settlements", {
            period_start: periodStart,
            period_end: periodEnd,
            notes: clean(data.get("notes")),
          });
          await reloadBalances();
          toast("Liquidación creada correctamente");
          close();
          render(container);
          openDetail(container, settlement.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      }

      loadPreview();
    },
  });
}

function isoDate(value) {
  return `${value.getFullYear()}-${String(value.getMonth() + 1).padStart(2, "0")}-${String(
    value.getDate(),
  ).padStart(2, "0")}`;
}

function currentFortnightStart() {
  const now = new Date();
  const day = now.getDate();
  return isoDate(new Date(now.getFullYear(), now.getMonth(), day <= 15 ? 1 : 16));
}

function fortnightOptions() {
  const options = [];
  const now = new Date();
  for (let offset = -8; offset <= 2; offset += 1) {
    const base = new Date(now.getFullYear(), now.getMonth() + offset, 1);
    const year = base.getFullYear();
    const month = base.getMonth();
    const first = new Date(year, month, 1);
    const middle = new Date(year, month, 16);
    const middleEnd = new Date(year, month, 15);
    const last = new Date(year, month + 1, 0);
    options.push({
      start: isoDate(first),
      end: isoDate(middleEnd),
      label: `${date(isoDate(first))} – ${date(isoDate(middleEnd))}`,
    });
    options.push({
      start: isoDate(middle),
      end: isoDate(last),
      label: `${date(isoDate(middle))} – ${date(isoDate(last))}`,
    });
  }
  return options.reverse();
}
