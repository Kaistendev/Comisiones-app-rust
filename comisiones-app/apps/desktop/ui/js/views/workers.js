import { api } from "../api.js";
import {
  clean,
  confirmDialog,
  date,
  escapeHtml,
  icon,
  money,
  modal,
  pagination,
  qs,
  setActions,
  setBusy,
  setTitle,
  toast,
  statusPill,
  bindPagination,
} from "../ui.js";
import { reloadBalances, reloadWorkers } from "../catalogs.js";
import { state, canWrite } from "../state.js";
import { errorMessage, iconButton, tableEmpty } from "./common.js";

const filters = { q: "", is_active: "", page: 1, page_size: 20 };

export async function render(container) {
  setTitle("Trabajadores", "Equipo que recibe comisiones por los servicios realizados.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    canWrite()
      ? {
          label: "Nuevo trabajador",
          icon: "plus",
          onClick: () => openForm(container),
        }
      : null,
  ]);

  const params = {};
  if (filters.q) params.q = filters.q;
  if (filters.is_active !== "") params.is_active = filters.is_active;
  params.page = filters.page;
  params.page_size = filters.page_size;

  const page = await api.get("/workers", params);
  const pager = pagination(page);
  await reloadBalances();
  const balances = new Map(state.balances.map((row) => [row.worker_id, row]));

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field grow">
          <span class="field-label">Buscar</span>
          <span class="search-input">
            ${icon("search", 16)}
            <input type="search" name="q" value="${escapeHtml(filters.q)}" placeholder="Nombre, cédula, teléfono o correo…" />
          </span>
        </label>
        <label class="field">
          <span class="field-label">Estado</span>
          <select name="is_active">
            <option value="" ${filters.is_active === "" ? "selected" : ""}>Todos</option>
            <option value="true" ${filters.is_active === "true" ? "selected" : ""}>Activos</option>
            <option value="false" ${filters.is_active === "false" ? "selected" : ""}>Inactivos</option>
          </select>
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
                <th>Trabajador</th>
                <th>Cédula</th>
                <th>Contacto</th>
                <th class="num">Comisiones pendientes</th>
                <th>Estado</th>
                <th>Registrado</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map((worker) => workerRow(worker, balances.get(worker.id))).join("")
                  : tableEmpty(
                      7,
                      "No hay trabajadores",
                      filters.q || filters.is_active !== ""
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Registre el primer trabajador para asignarlo a servicios.",
                      "workers",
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
    filters.is_active = String(data.get("is_active") || "");
    filters.page = 1;
    render(container);
  });
  qs("[data-clear]", container)?.addEventListener("click", () => {
    filters.q = "";
    filters.is_active = "";
    filters.page = 1;
    render(container);
  });
  bindPagination(container, (pageNumber) => {
    filters.page = pageNumber;
    render(container);
  });

  container.querySelectorAll("[data-id]").forEach((row) => {
    const worker = page.items.find((item) => item.id === row.dataset.id);
    if (!worker) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", async (event) => {
        event.stopPropagation();
        if (button.dataset.action === "edit") {
          openForm(container, worker);
        } else if (button.dataset.action === "commissions") {
          location.hash = `#/commissions?worker=${worker.id}`;
        } else if (button.dataset.action === "toggle") {
          await toggleWorker(container, worker);
        }
      });
    });
  });
}

function workerRow(worker, balance) {
  const pending = balance ? Number(balance.pending_usd || 0) : 0;
  return `
    <tr data-id="${worker.id}">
      <td>
        <span class="cell-main">${escapeHtml(worker.name)}</span>
        ${worker.email ? `<span class="cell-sub">${escapeHtml(worker.email)}</span>` : ""}
      </td>
      <td>
        ${
          worker.identification_number
            ? `<span class="mono">${escapeHtml(worker.identification_number)}</span>`
            : `<span class="muted">Sin registrar</span>`
        }
      </td>
      <td>${escapeHtml(worker.phone || "—")}</td>
      <td class="num">${money(pending, "USD")}</td>
      <td>${statusPill(worker.is_active ? "active" : "inactive")}</td>
      <td class="nowrap">${date(worker.created_at)}</td>
      <td class="cell-actions">
        <div class="row-actions">
          ${iconButton("commissions", "commissions", "Ver comisiones", "text-info")}
          ${canWrite() ? iconButton("edit", "edit", "Editar trabajador") : ""}
          ${
            canWrite()
              ? iconButton(
                  "toggle",
                  worker.is_active ? "trash" : "check-circle",
                  worker.is_active ? "Desactivar trabajador" : "Reactivar trabajador",
                  worker.is_active ? "is-danger" : "text-ok",
                )
              : ""
          }
        </div>
      </td>
    </tr>
  `;
}

function openForm(container, worker = null) {
  if (!canWrite()) return;
  const editing = Boolean(worker);
  modal({
    title: editing ? "Editar trabajador" : "Nuevo trabajador",
    subtitle: editing ? worker.name : "Registre los datos del miembro del equipo.",
    size: "md",
    body: `
      <form id="worker-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Nombre <span class="req">*</span></span>
          <input name="name" value="${escapeHtml(worker?.name || "")}" required maxlength="160" autofocus />
        </label>
        <label class="field span-2">
          <span class="field-label">Cédula o identificación ${
            editing ? "" : '<span class="req">*</span>'
          }</span>
          <input name="identification_number" value="${escapeHtml(
            worker?.identification_number || "",
          )}" maxlength="30" placeholder="V-12345678" ${editing ? "" : "required"} />
          ${
            editing
              ? `<span class="field-help">Puede completarla si el trabajador aún no la tenía registrada.</span>`
              : ""
          }
        </label>
        <label class="field">
          <span class="field-label">Teléfono</span>
          <input name="phone" value="${escapeHtml(worker?.phone || "")}" maxlength="40" />
        </label>
        <label class="field">
          <span class="field-label">Correo electrónico</span>
          <input type="email" name="email" value="${escapeHtml(worker?.email || "")}" maxlength="160" />
        </label>
        ${
          editing
            ? `<label class="check span-2">
                <input type="checkbox" name="is_active" ${worker.is_active ? "checked" : ""} />
                <span>Trabajador activo</span>
              </label>`
            : ""
        }
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="worker-save">${
        editing ? "Guardar cambios" : "Crear trabajador"
      }</button>
    `,
    onMount(root, close) {
      const form = qs("#worker-form", root);
      const save = qs("#worker-save", root);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });
      save.addEventListener("click", submit);

      async function submit() {
        const data = new FormData(form);
        const name = clean(data.get("name"));
        const identification = clean(data.get("identification_number"));
        if (!name) {
          toast("El nombre del trabajador es obligatorio", "error");
          return;
        }
        if (!editing && !identification) {
          toast("La cédula del trabajador es obligatoria", "error");
          return;
        }
        const payload = {
          name,
          phone: clean(data.get("phone")),
          email: clean(data.get("email")),
        };
        if (identification) payload.identification_number = identification;
        if (editing) {
          payload.is_active = qs('input[name="is_active"]', form)?.checked ?? true;
        }
        setBusy(save, true, editing ? "Guardando…" : "Creando…");
        try {
          if (editing) {
            await api.patch(`/workers/${worker.id}`, payload);
            toast("Trabajador actualizado correctamente");
          } else {
            await api.post("/workers", payload);
            toast("Trabajador creado correctamente");
          }
          await reloadWorkers();
          await reloadBalances();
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

async function toggleWorker(container, worker) {
  const deactivate = worker.is_active;
  const accepted = await confirmDialog({
    title: deactivate ? "Desactivar trabajador" : "Reactivar trabajador",
    message: deactivate
      ? `¿Desea desactivar a “${worker.name}”? Las comisiones históricas se conservarán.`
      : `¿Desea reactivar a “${worker.name}”?`,
    confirmText: deactivate ? "Desactivar" : "Reactivar",
    danger: deactivate,
  });
  if (!accepted) return;
  try {
    await api.patch(`/workers/${worker.id}`, { is_active: !worker.is_active });
    toast(deactivate ? "Trabajador desactivado" : "Trabajador reactivado");
    await reloadWorkers();
    await reloadBalances();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}
