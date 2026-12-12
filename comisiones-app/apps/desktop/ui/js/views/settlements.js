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
  multiplyMinorUnitsByRate,
  divideMinorUnitsByRate,
} from "../ui.js";
import { reloadBalances } from "../catalogs.js";
import { state, canFinance, canWrite } from "../state.js";
import {
  askReason,
  currencyOptions,
  detailItem,
  errorMessage,
  iconButton,
  latestRateFor,
  paymentMethodOptions,
  settlementStatusActions,
  tableEmpty,
  toCents,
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
  setTitle("Liquidaciones", "Pagos a trabajadores contra sus comisiones pendientes.");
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
          <span class="field-label">Trabajador</span>
          <select name="worker_id">${workerOptions(filters.worker_id)}</select>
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
                <th>Liquidación</th>
                <th>Trabajador</th>
                <th class="num">Monto</th>
                <th class="num">Equivalente USD</th>
                <th>Método</th>
                <th class="num">Comisiones</th>
                <th>Estado</th>
                <th>Registrada</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(settlementRow).join("")
                  : tableEmpty(
                      9,
                      "No hay liquidaciones",
                      filters.worker_id || filters.status || filters.from || filters.to
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Cree una liquidación para pagar comisiones pendientes.",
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
        else if (action === "confirm") await confirmSettlement(container, settlement);
        else if (action === "void") await voidSettlement(container, settlement);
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
  return `
    <tr class="row-click" data-id="${settlement.id}">
      <td>
        <span class="cell-main">${escapeHtml(settlement.settlement_number)}</span>
        <span class="cell-sub">${date(settlement.settlement_date)}</span>
      </td>
      <td>${escapeHtml(settlement.worker_name)}</td>
      <td class="num">${money(settlement.total_amount, settlement.currency_code)}</td>
      <td class="num">${money(settlement.total_amount_usd, "USD")}</td>
      <td>${escapeHtml(settlement.payment_method_name)}</td>
      <td class="num">${settlement.details.length}</td>
      <td>${statusPill(settlement.status)}</td>
      <td class="nowrap">${date(settlement.created_at)}</td>
      <td class="cell-actions">
        ${settlementStatusActions(settlement)}
      </td>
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

  modal({
    title: settlement.settlement_number,
    subtitle: `${settlement.worker_name} · ${date(settlement.settlement_date)}`,
    size: "lg",
    body: `
      <div class="stack">
        <div class="summary-strip">
          <div class="summary-item">
            <span>Monto</span>
            <strong>${money(settlement.total_amount, settlement.currency_code)}</strong>
          </div>
          <div class="summary-item">
            <span>Equivalente USD</span>
            <strong>${money(settlement.total_amount_usd, "USD")}</strong>
          </div>
          <div class="summary-item">
            <span>Tasa</span>
            <strong>${settlement.exchange_rate ? String(settlement.exchange_rate) : "—"}</strong>
          </div>
          <div class="summary-item">
            <span>Estado</span>
            <strong>${statusPill(settlement.status)}</strong>
          </div>
        </div>

        <div class="detail-grid">
          ${detailItem("Trabajador", settlement.worker_name)}
          ${detailItem("Método de pago", settlement.payment_method_name)}
          ${detailItem("Referencia", settlement.reference || "—")}
          ${detailItem("Registrada", dateTime(settlement.created_at))}
          ${detailItem("Confirmada", settlement.confirmed_at ? dateTime(settlement.confirmed_at) : "—")}
          ${detailItem("Anulada", settlement.voided_at ? dateTime(settlement.voided_at) : "—")}
          ${detailItem("Notas", settlement.notes || "—")}
          ${detailItem("Comisiones incluidas", String(settlement.details.length))}
        </div>

        <div>
          <div class="section-title">
            <div>
              <h2>Detalle de comisiones</h2>
              <p>El detalle debe sumar exactamente el total en USD.</p>
            </div>
          </div>
          <div class="table-wrap" style="border:1px solid var(--line);border-radius:10px">
            <table class="table">
              <thead>
                <tr><th>Servicio</th><th class="num">Importe USD</th></tr>
              </thead>
              <tbody>
                ${
                  settlement.details.length
                    ? settlement.details
                        .map(
                          (detail) => `
                    <tr>
                      <td><span class="cell-main">${escapeHtml(detail.service_code)}</span></td>
                      <td class="num">${money(detail.amount_usd, "USD")}</td>
                    </tr>`,
                        )
                        .join("")
                    : `<tr><td colspan="2"><div class="empty-state compact"><h3>Sin detalle</h3></div></td></tr>`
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
        settlement.status === "pending" && canFinance()
          ? `<button type="button" class="btn btn-primary" data-confirm>${icon(
              "check-circle",
              15,
            )} Confirmar liquidación</button>`
          : ""
      }
      ${
        settlement.status !== "voided" && canFinance()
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
          title: "Confirmar liquidación",
          message:
            "Al confirmar la liquidación las comisiones incluidas quedarán marcadas como liquidadas. Esta acción es definitiva.",
          confirmText: "Confirmar liquidación",
        });
        if (!accepted) return;
        try {
          await api.post(`/settlements/${settlement.id}/confirm`, undefined, {
            headers: { "Idempotency-Key": setIdempotencyToken() },
          });
          toast("Liquidación confirmada correctamente");
          await reloadBalances();
          render(container);
          openDetail(container, settlement.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        }
      });
      root.querySelector("[data-void]")?.addEventListener("click", async () => {
        const reason = await askReason(
          "Anular liquidación",
          "Indique el motivo de la anulación. Si estaba confirmada, las comisiones volverán a quedar pendientes.",
        );
        if (reason === null) return;
        try {
          await api.post(`/settlements/${settlement.id}/void`, { reason });
          toast("Liquidación anulada correctamente");
          await reloadBalances();
          render(container);
          openDetail(container, settlement.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        }
      });
    },
  });
}

async function confirmSettlement(container, settlement) {
  if (!canFinance()) return;
  const accepted = await confirmDialog({
    title: "Confirmar liquidación",
    message: `¿Confirmar ${settlement.settlement_number} por ${money(
      settlement.total_amount_usd,
      "USD",
    )} a ${settlement.worker_name}?`,
    confirmText: "Confirmar",
  });
  if (!accepted) return;
  try {
    await api.post(`/settlements/${settlement.id}/confirm`, undefined, {
      headers: { "Idempotency-Key": setIdempotencyToken() },
    });
    toast("Liquidación confirmada correctamente");
    await reloadBalances();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

async function voidSettlement(container, settlement) {
  if (!canFinance()) return;
  const reason = await askReason(
    "Anular liquidación",
    "Indique el motivo de la anulación. Si estaba confirmada, las comisiones volverán a quedar pendientes.",
  );
  if (reason === null) return;
  try {
    await api.post(`/settlements/${settlement.id}/void`, { reason });
    toast("Liquidación anulada correctamente");
    await reloadBalances();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}

async function openForm(container) {
  if (!canFinance()) return;
  let balances = [];
  try {
    balances = await api.get("/commissions/balances");
  } catch (error) {
    toast(errorMessage(error), "error");
    return;
  }
  const withPending = balances.filter((row) => Number(row.pending_usd || 0) > 0);
  if (!withPending.length) {
    toast("No hay comisiones pendientes por liquidar", "info");
    return;
  }
  const defaultCurrency =
    state.currencies.find((currency) => currency.code === "USD")?.id ||
    state.currencies[0]?.id ||
    "";

  modal({
    title: "Nueva liquidación",
    subtitle: "Seleccione las comisiones pendientes del trabajador.",
    size: "lg",
    body: `
      <form id="settlement-form" class="form-grid">
        <label class="field">
          <span class="field-label">Trabajador <span class="req">*</span></span>
          <select name="worker_id" required>
            ${withPending
              .map(
                (row) =>
                  `<option value="${row.worker_id}">${escapeHtml(row.worker_name)} — ${money(
                    row.pending_usd,
                    "USD",
                  )} pendientes</option>`,
              )
              .join("")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Fecha de liquidación <span class="req">*</span></span>
          <input type="date" name="settlement_date" value="${today()}" required />
        </label>
        <label class="field">
          <span class="field-label">Moneda del pago <span class="req">*</span></span>
          <select name="currency_id" required>${currencyOptions(defaultCurrency)}</select>
        </label>
        <label class="field">
          <span class="field-label">Tasa (unidades de la moneda por 1 USD)</span>
          <span class="input-wrap">
            <input type="number" name="exchange_rate" step="0.0000000001" min="0" placeholder="1" />
            <button type="button" class="input-action" data-fetch-rate>Usar tasa actual</button>
          </span>
          <span class="field-help">El total en la moneda elegida se actualiza al cambiar el monto o la tasa.</span>
        </label>
        <label class="field">
          <span class="field-label">Método de pago <span class="req">*</span></span>
          <select name="payment_method_id" required>
            ${paymentMethodOptions("", "Seleccione un método…")}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Referencia</span>
          <input name="reference" maxlength="120" placeholder="Número de operación…" />
        </label>
        <label class="field span-2">
          <span class="field-label">Notas</span>
          <input name="notes" maxlength="400" placeholder="Observaciones de la liquidación" />
        </label>

        <div class="form-section span-2">
          <div class="form-section-title">
            <div>
              <h2>Comisiones a liquidar</h2>
              <p>Marque las comisiones y ajuste el importe si realiza una liquidación parcial.</p>
            </div>
            <div class="row-actions">
              <button type="button" class="btn btn-ghost btn-sm" data-select-all>Seleccionar todo</button>
              <button type="button" class="btn btn-ghost btn-sm" data-clear-all>Limpiar</button>
            </div>
          </div>
          <div class="stack" data-commission-list>
            <div class="empty-state compact"><h3>Cargando comisiones…</h3></div>
          </div>
          <div class="summary-strip" style="margin-top:12px">
            <div class="summary-item"><span>Detalle USD</span><strong data-total-usd>—</strong></div>
            <div class="summary-item"><span data-total-currency-label>Total a pagar</span><strong data-total-currency>—</strong></div>
            <div class="summary-item"><span>Comisiones</span><strong data-count>0</strong></div>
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
      const workerSelect = qs('select[name="worker_id"]', form);
      const currencySelect = qs('select[name="currency_id"]', form);
      const rateInput = qs('input[name="exchange_rate"]', form);
      const list = qs("[data-commission-list]", form);

      const currency = () =>
        state.currencies.find((item) => item.id === currencySelect.value) || null;
      const rate = () => {
        const current = currency();
        if (!current) return 0;
        if (current.code === "USD") return 1;
        return Number(rateInput.value || 0);
      };

      const syncRate = () => {
        const current = currency();
        const isUsd = current?.code === "USD";
        rateInput.disabled = !current || isUsd;
        if (isUsd) rateInput.value = "1";
        qs("[data-total-currency-label]", form).textContent = current?.code
          ? `Total a pagar en ${current.code}`
          : "Total a pagar";
        recalc();
      };

      function selectedRows() {
        return Array.from(list.querySelectorAll("[data-commission]")).filter(
          (row) => qs('input[name="selected"]', row).checked,
        );
      }

      function recalc() {
        const current = currency();
        let usdCents = 0;
        selectedRows().forEach((row) => {
          usdCents += toCents(qs('input[name="amount"]', row).value);
        });
        const totalCents = multiplyMinorUnitsByRate(
          usdCents,
          currency()?.code === "USD" ? "1" : rateInput.value,
        );
        qs("[data-total-usd]", form).textContent = money(usdCents / 100, "USD");
        qs("[data-total-currency]", form).textContent = money(
          totalCents / 100,
          current?.code || "",
        );
        qs("[data-count]", form).textContent = String(selectedRows().length);
      }

      async function loadCommissions() {
        const workerId = workerSelect.value;
        list.innerHTML = `<div class="empty-state compact"><h3>Cargando comisiones…</h3></div>`;
        try {
          const page = await api.get("/commissions", {
            worker_id: workerId,
            page_size: 200,
          });
          const pending = page.items.filter(
            (commission) => Number(commission.pending_usd || 0) > 0,
          );
          if (!pending.length) {
            list.innerHTML = `<div class="empty-state compact"><h3>Sin comisiones pendientes</h3><p>Este trabajador no tiene saldo por liquidar.</p></div>`;
            recalc();
            return;
          }
          list.innerHTML = pending
            .map(
              (commission, index) => `
              <div class="row-split" data-commission data-id="${commission.id}" style="padding:10px 12px;border:1px solid var(--line);border-radius:10px">
                <label class="check" style="margin:0">
                  <input type="checkbox" name="selected" ${
                    index === 0 ? "checked" : ""
                  } data-pending="${commission.pending_usd}" />
                  <span>
                    <span class="cell-main">${escapeHtml(commission.service_code)}</span>
                    <span class="cell-sub">${escapeHtml(
                      commission.payment_number,
                    )} · pendiente ${money(commission.pending_usd, "USD")}</span>
                  </span>
                </label>
                <label class="field" style="margin:0;max-width:160px">
                  <span class="field-label">Importe USD</span>
                  <input type="number" name="amount" step="0.01" min="0.01" value="${Number(
                    commission.pending_usd,
                  ).toFixed(2)}" />
                </label>
              </div>`,
            )
            .join("");
          list.querySelectorAll("[data-commission]").forEach((row) => {
            const checkbox = qs('input[name="selected"]', row);
            const amount = qs('input[name="amount"]', row);
            const syncSelection = () => {
              amount.disabled = !checkbox.checked;
              row.style.opacity = checkbox.checked ? "1" : "0.6";
              recalc();
            };
            checkbox.addEventListener("change", syncSelection);
            amount.addEventListener("input", recalc);
            syncSelection();
          });
          recalc();
        } catch (error) {
          list.innerHTML = `<div class="empty-state compact"><h3>No se pudieron cargar las comisiones</h3><p>${escapeHtml(
            errorMessage(error),
          )}</p></div>`;
        }
      }

      workerSelect.addEventListener("change", loadCommissions);
      currencySelect.addEventListener("change", syncRate);
      rateInput.addEventListener("input", recalc);
      qs("[data-fetch-rate]", form).addEventListener("click", async () => {
        const value = await latestRateFor(currencySelect.value);
        if (value) {
          rateInput.value = value;
          toast("Tasa más reciente cargada", "info");
          recalc();
        } else {
          toast("No hay una tasa registrada para esa moneda", "info");
        }
      });
      qs("[data-select-all]", form).addEventListener("click", () => {
        list.querySelectorAll("[data-commission]").forEach((row) => {
          const checkbox = qs('input[name="selected"]', row);
          checkbox.checked = true;
          const amount = qs('input[name="amount"]', row);
          if (!amount.value || Number(amount.value) <= 0) {
            amount.value = Number(checkbox.dataset.pending || 0).toFixed(2);
          }
          amount.disabled = false;
          row.style.opacity = "1";
        });
        recalc();
      });
      qs("[data-clear-all]", form).addEventListener("click", () => {
        list.querySelectorAll("[data-commission]").forEach((row) => {
          const checkbox = qs('input[name="selected"]', row);
          checkbox.checked = false;
          qs('input[name="amount"]', row).disabled = true;
          row.style.opacity = "0.6";
        });
        recalc();
      });

      qs("[data-cancel]", root).addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      qs("#settlement-save", root).addEventListener("click", submit);

      syncRate();
      loadCommissions();

      async function submit() {
        const data = new FormData(form);
        const workerId = String(data.get("worker_id") || "");
        const current = currency();
        const methodId = String(data.get("payment_method_id") || "");
        const currentRate = rate();
        if (!workerId || !current || !methodId) {
          toast("Trabajador, moneda y método son obligatorios", "error");
          return;
        }
        if (current.code !== "USD" && currentRate <= 0) {
          toast("Indique la tasa de cambio de la liquidación", "error");
          return;
        }
        const details = [];
        let invalid = false;
        let totalUsdCents = 0;
        selectedRows().forEach((row) => {
          const commissionId = row.dataset.id;
          const amountText = String(qs('input[name="amount"]', row).value || "").trim();
          const amountCents = toCents(amountText);
          const pendingCents = toCents(qs('input[name="selected"]', row).dataset.pending);
          if (!amountText || amountCents <= 0) {
            invalid = true;
            return;
          }
          if (amountCents > pendingCents) {
            invalid = true;
            return;
          }
          totalUsdCents += amountCents;
          details.push({
            commission_id: commissionId,
            amount_usd: (amountCents / 100).toFixed(2),
          });
        });
        if (invalid) {
          toast("Revise los importes: deben ser mayores que cero y no superar el pendiente", "error");
          return;
        }
        if (!details.length) {
          toast("Seleccione al menos una comisión", "error");
          return;
        }
        const currentRateText = current.code === "USD" ? "1" : rateInput.value;
        const totalCents = findCurrencyCents(totalUsdCents, currentRateText);
        const payload = {
          worker_id: workerId,
          settlement_date: data.get("settlement_date") || today(),
          currency_id: current.id,
          total_amount: (totalCents / 100).toFixed(2),
          payment_method_id: methodId,
          reference: clean(data.get("reference")),
          notes: clean(data.get("notes")),
          details,
        };
        if (current.code !== "USD") {
          payload.exchange_rate = currentRateText;
        } else {
          payload.exchange_rate = "1";
        }

        const save = qs("#settlement-save", root);
        setBusy(save, true, "Creando…");
        try {
          const settlement = await api.post("/settlements", payload);
          toast("Liquidación creada correctamente");
          await reloadBalances();
          close();
          render(container);
          openDetail(container, settlement.id);
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      }
    },
  });
}

/**
 * Busca el importe en moneda cuyo equivalente USD (redondeado a 2 decimales)
 * coincide exactamente con el detalle. Evita rechazos por diferencias de 0.01.
 */
function findCurrencyCents(totalUsdCents, rate) {
  const base = multiplyMinorUnitsByRate(totalUsdCents, rate);
  for (const delta of [0, -1, 1, -2, 2]) {
    const candidate = base + delta;
    if (candidate < 0) continue;
    const back = divideMinorUnitsByRate(candidate, rate);
    if (back === totalUsdCents) return candidate;
  }
  return base;
}
