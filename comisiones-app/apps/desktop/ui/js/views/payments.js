import { api, setIdempotencyToken } from "../api.js";
import {
  bindPagination,
  clean,
  confirmDialog,
  date,
  dateTime,
  escapeHtml,
  icon,
  modal,
  money,
  number,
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
import { state, canWrite, canFinance } from "../state.js";
import {
  cents,
  currencyOptions,
  currencyCodeOf,
  detailItem,
  errorMessage,
  iconButton,
  latestRateFor,
  paymentMethodOptions,
  paymentStatusActions,
  round2,
  serviceBalance,
  serviceBalanceOriginal,
  serviceOptions,
  tableEmpty,
  toCents,
  askReason,
} from "./common.js";

const filters = {
  q: "",
  status: "",
  from: "",
  to: "",
  page: 1,
  page_size: 20,
};

export async function render(container, params = {}) {
  setTitle("Pagos", "Cobros recibidos, sus aplicaciones y la generación de comisiones.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    canWrite()
      ? {
          label: "Registrar pago",
          icon: "plus",
          onClick: () => openForm(container),
        }
      : null,
  ]);

  const query = { page: filters.page, page_size: filters.page_size };
  if (filters.q) query.q = filters.q;
  if (filters.status) query.status = filters.status;
  if (filters.from) query.from = filters.from;
  if (filters.to) query.to = filters.to;

  const page = await api.get("/payments", query);
  const pager = pagination(page);

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field grow">
          <span class="field-label">Buscar</span>
          <span class="search-input">
            ${icon("search", 16)}
            <input type="search" name="q" value="${escapeHtml(filters.q)}" placeholder="Número de pago o referencia…" />
          </span>
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="status">
            <option value="">Todos</option>
            ${["pending", "confirmed", "voided"]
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
                <th>Pago</th>
                <th>Método</th>
                <th>Servicios</th>
                <th class="num">Importe</th>
                <th class="num">Equivalente USD</th>
                <th>Estado</th>
                <th>Registrado</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(paymentRow).join("")
                  : tableEmpty(
                      8,
                      "No hay pagos",
                      filters.q || filters.status || filters.from || filters.to
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Registre el primer cobro para comenzar.",
                      "payments",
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
    filters.status = String(data.get("status") || "");
    filters.from = String(data.get("from") || "");
    filters.to = String(data.get("to") || "");
    filters.page = 1;
    render(container);
  });
  qs("[data-clear]", container)?.addEventListener("click", () => {
    Object.assign(filters, { q: "", status: "", from: "", to: "", page: 1 });
    render(container);
  });
  bindPagination(container, (pageNumber) => {
    filters.page = pageNumber;
    render(container);
  });

  container.querySelectorAll("[data-id]").forEach((row) => {
    const payment = page.items.find((item) => item.id === row.dataset.id);
    if (!payment) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", async (event) => {
        event.stopPropagation();
        const action = button.dataset.action;
        if (action === "view") openDetail(container, payment.id);
        else if (action === "confirm") await confirmPayment(container, payment);
        else if (action === "void") await voidPayment(container, payment);
      });
    });
    row.addEventListener("click", () => openDetail(container, payment.id));
  });

  if (params.new === "1") {
    history.replaceState(null, "", "#/payments");
    openForm(container, params.service || "");
  } else if (params.payment) {
    history.replaceState(null, "", "#/payments");
    openDetail(container, params.payment);
  }
}

function paymentRow(payment) {
  const services = payment.applications.map((application) => application.service_code);
  return `
    <tr class="row-click" data-id="${payment.id}">
      <td>
        <span class="cell-main">${escapeHtml(payment.payment_number)}</span>
        <span class="cell-sub">${date(payment.payment_date)}</span>
      </td>
      <td>${escapeHtml(payment.payment_method_name)}</td>
      <td>
        ${
          services.length
            ? services.map((code) => `<span class="tag">${escapeHtml(code)}</span>`).join(" ")
            : `<span class="muted">Sin aplicar</span>`
        }
      </td>
      <td class="num">${money(payment.original_amount, payment.currency_code)}</td>
      <td class="num">${payment.usd_equivalent === null ? "—" : money(payment.usd_equivalent, "USD")}</td>
      <td>${statusPill(payment.status)}</td>
      <td class="nowrap">${date(payment.created_at)}</td>
      <td class="cell-actions">
        ${paymentStatusActions(payment)}
      </td>
    </tr>
  `;
}

async function openDetail(container, paymentId) {
  let payment;
  try {
    payment = await api.get(`/payments/${paymentId}`);
  } catch (error) {
    toast(errorMessage(error), "error");
    return;
  }
  const appliedTotal = payment.applications.reduce(
    (total, application) => total + Number(application.applied_original_amount || 0),
    0,
  );
  let services = [];
  if (payment.status === "pending" && canWrite()) {
    try {
      const page = await api.get("/services", { page_size: 200 });
      services = page.items || [];
    } catch {
      services = [];
    }
  }

  modal({
    title: payment.payment_number,
    subtitle: `${payment.payment_method_name} · ${date(payment.payment_date)}`,
    size: "lg",
    body: `
      <div class="stack">
        <div class="summary-strip">
          <div class="summary-item">
            <span>Importe</span>
            <strong>${money(payment.original_amount, payment.currency_code)}</strong>
          </div>
          <div class="summary-item">
            <span>Equivalente USD</span>
            <strong>${payment.usd_equivalent === null ? "—" : money(payment.usd_equivalent, "USD")}</strong>
          </div>
          <div class="summary-item">
            <span>Aplicado</span>
            <strong>${money(appliedTotal, payment.currency_code)}</strong>
          </div>
          <div class="summary-item">
            <span>Estado</span>
            <strong>${statusPill(payment.status)}</strong>
          </div>
        </div>

        <div class="detail-grid">
          ${detailItem("Método de pago", payment.payment_method_name)}
          ${detailItem("Referencia", payment.reference || "—")}
          ${detailItem(
            "Tasa aplicada",
            payment.applied_exchange_rate ? String(payment.applied_exchange_rate) : "—",
            { mono: true },
          )}
          ${detailItem("Registrado", dateTime(payment.created_at))}
          ${detailItem("Confirmado", payment.confirmed_at ? dateTime(payment.confirmed_at) : "—")}
          ${detailItem("Anulado", payment.voided_at ? dateTime(payment.voided_at) : "—")}
          ${detailItem("Notas", payment.notes || "—")}
          ${detailItem("Histórico", payment.is_historical ? "Sí" : "No")}
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Aplicaciones del pago</h2>
              <p>Cada aplicación genera comisiones al confirmar el pago.</p>
            </div>
          </div>
          <div class="table-wrap" style="border:1px solid var(--line);border-radius:10px">
            <table class="table">
              <thead>
                <tr>
                  <th>Servicio</th>
                  <th class="num">Aplicado</th>
                  <th class="num">USD</th>
                  <th class="num">Empresa</th>
                  <th class="num">Trabajadores</th>
                  <th class="num">Participantes</th>
                </tr>
              </thead>
              <tbody>
                ${
                  payment.applications.length
                    ? payment.applications
                        .map(
                          (application) => `
                    <tr>
                      <td><span class="cell-main">${escapeHtml(application.service_code)}</span></td>
                      <td class="num">${money(
                        application.applied_original_amount,
                        payment.currency_code,
                      )}</td>
                      <td class="num">${money(application.applied_usd_amount, "USD")}</td>
                      <td class="num">${
                        Number(application.company_share_usd) > 0
                          ? money(application.company_share_usd, "USD")
                          : "—"
                      }</td>
                      <td class="num">${
                        Number(application.workers_pool_usd) > 0
                          ? money(application.workers_pool_usd, "USD")
                          : "—"
                      }</td>
                      <td class="num">${application.participant_count || "—"}</td>
                    </tr>`,
                        )
                        .join("")
                    : `<tr><td colspan="6"><div class="empty-state compact"><h3>Sin aplicaciones</h3><p>Aplique el pago a un servicio antes de confirmarlo.</p></div></td></tr>`
                }
              </tbody>
            </table>
          </div>
        </div>

        ${
          payment.status === "pending" && canWrite()
            ? `<form class="filters" data-add-application>
                <label class="field grow">
                  <span class="field-label">Aplicar a un servicio</span>
                  <select name="service_id">${serviceOptions(
                    "",
                    "Seleccione un servicio…",
                    services,
                  )}</select>
                </label>
                <label class="field">
                  <span class="field-label">Importe (${escapeHtml(payment.currency_code)})</span>
                  <input type="number" name="amount" step="0.01" min="0.01" placeholder="0.00" />
                </label>
                <div class="filter-actions">
                  <button type="submit" class="btn btn-secondary">${icon("plus", 15)} Aplicar</button>
                </div>
              </form>`
            : ""
        }
      </div>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-close>Volver</button>
      ${
        payment.status === "pending" && canFinance()
          ? `<button type="button" class="btn btn-primary" data-confirm>${icon(
              "check-circle",
              15,
            )} Confirmar pago</button>`
          : ""
      }
      ${
        payment.status !== "voided" && canFinance()
          ? `<button type="button" class="btn btn-danger-ghost" data-void>${icon(
              "trash",
              15,
            )} Anular</button>`
          : ""
      }
    `,
    onMount(root, close) {
      root.querySelector("[data-close]").addEventListener("click", close);
      root.querySelector("[data-confirm]")?.addEventListener("click", async () => {
        const accepted = await confirmDialog({
          title: "Confirmar pago",
          message:
            "Al confirmar el pago se generarán las comisiones de los trabajadores asignados. Esta acción es definitiva y solo puede revertirse anulando el pago.",
          confirmText: "Confirmar pago",
        });
        if (!accepted) return;
        try {
          await api.post(`/payments/${payment.id}/confirm`, undefined, {
            headers: { "Idempotency-Key": setIdempotencyToken() },
          });
          toast("Pago confirmado y comisiones generadas");
          await reloadBalances();
          render(container);
          openDetail(container, payment.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        }
      });
      root.querySelector("[data-void]")?.addEventListener("click", async () => {
        const reason = await askReason(
          "Anular pago",
          payment.status === "confirmed"
            ? "Se generarán ajustes negativos sobre las comisiones. Indique el motivo."
            : "Indique el motivo de la anulación.",
        );
        if (reason === null) return;
        try {
          await api.post(`/payments/${payment.id}/void`, { reason });
          toast("Pago anulado correctamente");
          await reloadBalances();
          render(container);
          openDetail(container, payment.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        }
      });

      const addForm = qs("[data-add-application]", root);
      addForm?.addEventListener("submit", async (event) => {
        event.preventDefault();
        const data = new FormData(addForm);
        const serviceId = String(data.get("service_id") || "");
        const amount = String(data.get("amount") || "").trim();
        if (!serviceId || !amount || Number(amount) <= 0) {
          toast("Seleccione un servicio e indique un importe mayor que cero", "error");
          return;
        }
        const button = qs('button[type="submit"]', addForm);
        setBusy(button, true, "Aplicando…");
        try {
          await api.post(`/payments/${payment.id}/applications`, {
            service_id: serviceId,
            applied_original_amount: amount,
          });
          toast("Aplicación registrada");
          openDetail(container, payment.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(button, false);
        }
      });
    },
  });
}

async function confirmPayment(container, payment) {
  if (!canFinance()) return;
  const accepted = await confirmDialog({
    title: "Confirmar pago",
    message: `¿Confirmar el pago ${payment.payment_number} por ${money(
      payment.original_amount,
      payment.currency_code,
    )}? Se generarán las comisiones de los trabajadores asignados.`,
    confirmText: "Confirmar pago",
  });
  if (!accepted) return;
  try {
    await api.post(`/payments/${payment.id}/confirm`, undefined, {
      headers: { "Idempotency-Key": setIdempotencyToken() },
    });
    toast("Pago confirmado y comisiones generadas");
    await reloadBalances();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

async function voidPayment(container, payment) {
  if (!canFinance()) return;
  const reason = await askReason(
    "Anular pago",
    payment.status === "confirmed"
      ? "Se generarán ajustes negativos sobre las comisiones. Indique el motivo."
      : "Indique el motivo de la anulación.",
  );
  if (reason === null) return;
  try {
    await api.post(`/payments/${payment.id}/void`, { reason });
    toast("Pago anulado correctamente");
    await reloadBalances();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

async function openForm(container, preselectedService = "") {
  if (!canWrite()) return;
  let services = [];
  try {
    const page = await api.get("/services", { page_size: 200 });
    services = page.items || [];
  } catch (error) {
    toast(errorMessage(error), "error");
    return;
  }
  const defaultCurrency =
    state.currencies.find((currency) => currency.code === "USD")?.id ||
    state.currencies[0]?.id ||
    "";
  let rowCounter = 0;

  modal({
    title: "Registrar pago",
    subtitle: "Cree un pago pendiente y aplíquelo a uno o más servicios.",
    size: "lg",
    body: `
      <form id="payment-form" class="form-grid">
        <label class="field">
          <span class="field-label">Fecha del pago <span class="req">*</span></span>
          <input type="date" name="payment_date" value="${today()}" required />
        </label>
        <label class="field">
          <span class="field-label">Método de pago <span class="req">*</span></span>
          <select name="payment_method_id" required>
            ${paymentMethodOptions("", "Seleccione un método…")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Moneda <span class="req">*</span></span>
          <select name="currency_id" required>${currencyOptions(defaultCurrency)}</select>
        </label>
        <label class="field">
          <span class="field-label">Importe recibido <span class="req">*</span></span>
          <input type="number" name="original_amount" step="0.01" min="0.01" placeholder="0.00" required />
        </label>
        <label class="field span-2" data-rate-field>
          <span class="field-label">Tasa aplicada (unidades de la moneda por 1 USD)</span>
          <span class="input-wrap">
            <input type="number" name="exchange_rate" step="0.000001" min="0" placeholder="Ej. 2990" />
            <button type="button" class="input-action" data-fetch-rate>Usar tasa actual</button>
          </span>
          <span class="field-help" data-rate-help>Para USD la tasa es 1.</span>
        </label>
        <label class="field">
          <span class="field-label">Referencia</span>
          <input name="reference" maxlength="120" placeholder="Número de operación…" />
        </label>
        <label class="field">
          <span class="field-label">Notas</span>
          <input name="notes" maxlength="400" placeholder="Observaciones del cobro" />
        </label>

        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Aplicaciones</h2>
              <p>Indique a qué servicios se aplica el pago. Puede dejarlo vacío y aplicar después.</p>
            </div>
            <button type="button" class="btn btn-secondary btn-sm" data-add-row>${icon(
              "plus",
              14,
            )} Agregar servicio</button>
          </div>
          <div class="stack" data-application-rows></div>
          <div class="summary-strip" data-payment-summary style="margin-top:12px">
            <div class="summary-item"><span>Aplicado</span><strong data-applied>—</strong></div>
            <div class="summary-item"><span>Equivalente USD</span><strong data-usd>—</strong></div>
            <div class="summary-item"><span>Restante</span><strong data-remaining>—</strong></div>
          </div>
        </div>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="payment-save">Registrar pago</button>
    `,
    onMount(root, close) {
      const form = qs("#payment-form", root);
      const currencySelect = qs('select[name="currency_id"]', form);
      const rateInput = qs('input[name="exchange_rate"]', form);
      const amountInput = qs('input[name="original_amount"]', form);
      const rowsRoot = qs("[data-application-rows]", form);
      const rateHelp = qs("[data-rate-help]", form);

      const currentCurrency = () =>
        state.currencies.find((currency) => currency.id === currencySelect.value) || null;
      const currentRate = () => {
        const currency = currentCurrency();
        if (!currency) return 0;
        if (currency.code === "USD") return 1;
        return Number(rateInput.value || 0);
      };

      const syncRateField = () => {
        const currency = currentCurrency();
        const isUsd = currency?.code === "USD";
        rateInput.disabled = !currency || isUsd;
        if (isUsd) rateInput.value = "1";
        rateHelp.textContent = isUsd
          ? "Para USD la tasa es 1."
          : "Unidades de la moneda por 1 USD. Obligatoria para monedas distintas de USD.";
        updateBalances();
        recalc();
      };

      function serviceOf(select) {
        return services.find((service) => service.id === select.value) || null;
      }

      function balanceFor(service) {
        const currency = currentCurrency();
        if (!service || !currency) return 0;
        const rate = currentRate();
        if (currency.code === "USD") return round2(serviceBalance(service));
        if (service.agreed_currency_code === currency.code) {
          return round2(serviceBalanceOriginal(service));
        }
        if (rate > 0) return round2(serviceBalance(service) * rate);
        return 0;
      }

      function updateRow(row) {
        const select = qs('select[name="service_id"]', row);
        const hint = qs("[data-row-hint]", row);
        const service = serviceOf(select);
        if (!service) {
          hint.textContent = "Elija el servicio al que se aplica el cobro.";
          return;
        }
        const balance = balanceFor(service);
        hint.textContent = `Saldo disponible: ${money(balance, currentCurrency()?.code || "")} · ${money(
          serviceBalance(service),
          "USD",
        )}`;
      }

      function updateBalances() {
        rowsRoot.querySelectorAll("[data-row]").forEach(updateRow);
      }

      function recalc() {
        const currency = currentCurrency();
        const rate = currentRate();
        const originalCents = toCents(amountInput.value);
        let appliedCents = 0;
        rowsRoot.querySelectorAll("[data-row]").forEach((row) => {
          appliedCents += toCents(qs('input[name="amount"]', row).value);
        });
        const usdCents =
          currency?.code === "USD"
            ? originalCents
            : rate > 0
              ? toCents(Number(originalCents) / 100 / rate)
              : 0;
        const remaining = originalCents - appliedCents;
        qs("[data-applied]", form).textContent = money(appliedCents / 100, currency?.code || "");
        qs("[data-usd]", form).textContent = money(usdCents / 100, "USD");
        qs("[data-remaining]", form).textContent = money(remaining / 100, currency?.code || "");
        const summary = qs("[data-payment-summary]", form);
        summary.classList.toggle("is-error", remaining < 0);
      }

      function addRow(preselect = "") {
        rowCounter += 1;
        const id = `payment-row-${rowCounter}`;
        const row = document.createElement("div");
        row.dataset.row = id;
        row.className = "filters";
        row.style.margin = "0";
        row.innerHTML = `
          <label class="field grow">
            <span class="field-label">Servicio</span>
            <select name="service_id">${serviceOptions("", "Seleccione un servicio…", services)}</select>
            <span class="field-help" data-row-hint>Elija el servicio al que se aplica el cobro.</span>
          </label>
          <label class="field">
            <span class="field-label">Importe aplicado</span>
            <span class="input-wrap">
              <input type="number" name="amount" step="0.01" min="0" placeholder="0.00" />
              <button type="button" class="input-action" data-use-balance>Saldo</button>
            </span>
          </label>
          <div class="filter-actions">
            <button type="button" class="icon-btn is-danger" data-remove title="Quitar">${icon(
              "trash",
              15,
            )}</button>
          </div>
        `;
        rowsRoot.appendChild(row);
        const select = qs('select[name="service_id"]', row);
        const amount = qs('input[name="amount"]', row);
        if (preselect) select.value = preselect;
        select.addEventListener("change", () => {
          updateRow(row);
          const service = serviceOf(select);
          if (service && !amount.value) {
            const balance = balanceFor(service);
            if (balance > 0) amount.value = balance.toFixed(2);
          }
          recalc();
        });
        amount.addEventListener("input", recalc);
        qs("[data-use-balance]", row).addEventListener("click", () => {
          const service = serviceOf(select);
          if (!service) return;
          const balance = balanceFor(service);
          amount.value = balance.toFixed(2);
          recalc();
        });
        qs("[data-remove]", row).addEventListener("click", () => {
          row.remove();
          recalc();
        });
        updateRow(row);
        if (preselect) {
          const service = serviceOf(select);
          const balance = service ? balanceFor(service) : 0;
          if (balance > 0) amount.value = balance.toFixed(2);
        }
        recalc();
      }

      currencySelect.addEventListener("change", syncRateField);
      rateInput.addEventListener("input", () => {
        updateBalances();
        recalc();
      });
      amountInput.addEventListener("input", recalc);
      qs("[data-add-row]", form).addEventListener("click", () => addRow());
      qs("[data-fetch-rate]", form).addEventListener("click", async () => {
        const value = await latestRateFor(currencySelect.value);
        if (value) {
          rateInput.value = value;
          toast("Tasa más reciente cargada", "info");
          updateBalances();
          recalc();
        } else {
          toast("No hay una tasa registrada para esa moneda", "info");
        }
      });

      qs("[data-cancel]", root).addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      qs("#payment-save", root).addEventListener("click", submit);

      syncRateField();
      addRow(preselectedService);

      async function submit() {
        const data = new FormData(form);
        const currency = currentCurrency();
        const amount = String(data.get("original_amount") || "").trim();
        if (!data.get("payment_method_id") || !currency || !amount || Number(amount) <= 0) {
          toast("Método, moneda e importe son obligatorios", "error");
          return;
        }
        const rate = currentRate();
        if (currency.code !== "USD" && rate <= 0) {
          toast("Indique la tasa aplicada al pago", "error");
          return;
        }
        const applications = [];
        let invalidRow = false;
        rowsRoot.querySelectorAll("[data-row]").forEach((row) => {
          const serviceId = qs('select[name="service_id"]', row).value;
          const applied = String(qs('input[name="amount"]', row).value || "").trim();
          if (!serviceId && !applied) return;
          if (!serviceId || !applied || Number(applied) <= 0) {
            invalidRow = true;
            return;
          }
          applications.push({
            service_id: serviceId,
            applied_original_amount: applied,
          });
        });
        if (invalidRow) {
          toast("Complete el servicio y el importe en cada aplicación", "error");
          return;
        }
        const appliedTotal = applications.reduce(
          (total, application) => total + toCents(application.applied_original_amount),
          0,
        );
        if (appliedTotal > toCents(amount)) {
          toast("Las aplicaciones no pueden superar el importe del pago", "error");
          return;
        }
        const payload = {
          payment_date: data.get("payment_date") || today(),
          payment_method_id: data.get("payment_method_id"),
          currency_id: currency.id,
          original_amount: amount,
          reference: clean(data.get("reference")),
          notes: clean(data.get("notes")),
          applications,
        };
        if (currency.code !== "USD") payload.exchange_rate = String(rate);

        const save = qs("#payment-save", root);
        setBusy(save, true, "Registrando…");
        try {
          const payment = await api.post("/payments", payload);
          toast(
            applications.length
              ? "Pago registrado. Confírmelo para generar las comisiones."
              : "Pago pendiente registrado. Aplique el cobro antes de confirmarlo.",
          );
          close();
          render(container);
          openDetail(container, payment.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      }
    },
  });
}
