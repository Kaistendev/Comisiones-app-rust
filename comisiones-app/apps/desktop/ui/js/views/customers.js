import { api } from "../api.js";
import {
  bindPagination,
  clean,
  confirmDialog,
  date,
  debounce,
  escapeHtml,
  icon,
  modal,
  number,
  pagination,
  qs,
  setActions,
  setBusy,
  setTitle,
  toast,
  statusPill,
} from "../ui.js";
import { reloadCustomers } from "../catalogs.js";
import { customerTypeLabel, errorMessage, iconButton, tableEmpty } from "./common.js";

const filters = { q: "", is_active: "", page: 1, page_size: 20 };

export async function render(container) {
  setTitle("Clientes", "Personas y empresas atendidas por ServiTec.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    {
      label: "Nuevo cliente",
      icon: "plus",
      onClick: () => openForm(container),
    },
  ]);

  const params = {};
  if (filters.q) params.q = filters.q;
  if (filters.is_active !== "") params.is_active = filters.is_active;
  params.page = filters.page;
  params.page_size = filters.page_size;

  const page = await api.get("/customers", params);
  const pager = pagination(page);

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field grow">
          <span class="field-label">Buscar</span>
          <span class="search-input">
            ${icon("search", 16)}
            <input type="search" name="q" value="${escapeHtml(filters.q)}" placeholder="Nombre, cédula/RIF, teléfono o correo…" />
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
                <th>Cliente</th>
                <th>Tipo</th>
                <th>Contacto</th>
                <th>Registrado</th>
                <th>Estado</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(customerRow).join("")
                  : tableEmpty(
                      6,
                      "No hay clientes",
                      filters.q || filters.is_active !== ""
                        ? "Pruebe con otros criterios de búsqueda."
                        : "Registre el primer cliente para comenzar.",
                      "customers",
                    )
              }
            </tbody>
          </table>
        </div>
        <div class="table-foot">
          ${pager.html}
        </div>
      </div>
    </div>
  `;

  const form = qs("[data-filter-form]", container);
  const applyFilters = () => {
    const data = new FormData(form);
    filters.q = String(data.get("q") || "").trim();
    filters.is_active = String(data.get("is_active") || "");
    filters.page = 1;
    render(container);
  };
  form?.addEventListener("submit", (event) => {
    event.preventDefault();
    applyFilters();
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
    const id = row.dataset.id;
    const customer = page.items.find((item) => item.id === id);
    if (!customer) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", async (event) => {
        event.stopPropagation();
        if (button.dataset.action === "edit") {
          openForm(container, customer);
        } else if (button.dataset.action === "toggle") {
          await toggleCustomer(container, customer);
        }
      });
    });
  });
}

function customerRow(customer) {
  return `
    <tr data-id="${customer.id}">
      <td>
        <span class="cell-main">${escapeHtml(customer.name)}</span>
        ${customer.identification_number ? `<span class="cell-sub">${customer.customer_type === "company" ? "RIF" : "Cédula"}: ${escapeHtml(customer.identification_number)}</span>` : ""}
        ${customer.address ? `<span class="cell-sub">${escapeHtml(customer.address)}</span>` : ""}
      </td>
      <td><span class="tag">${escapeHtml(customerTypeLabel(customer.customer_type))}</span></td>
      <td>
        <span>${escapeHtml(customer.phone || "—")}</span>
        ${customer.email ? `<span class="cell-sub">${escapeHtml(customer.email)}</span>` : ""}
      </td>
      <td class="nowrap">${date(customer.created_at)}</td>
      <td>${statusPill(customer.is_active ? "active" : "inactive")}</td>
      <td class="cell-actions">
        <div class="row-actions">
          ${iconButton("edit", "edit", "Editar cliente")}
          ${iconButton(
            "toggle",
            customer.is_active ? "trash" : "check-circle",
            customer.is_active ? "Desactivar cliente" : "Reactivar cliente",
            customer.is_active ? "is-danger" : "text-ok",
          )}
        </div>
      </td>
    </tr>
  `;
}

function openForm(container, customer = null) {
  const editing = Boolean(customer);
  const instance = modal({
    title: editing ? "Editar cliente" : "Nuevo cliente",
    subtitle: editing ? customer.name : "Registre los datos de contacto.",
    size: "md",
    body: `
      <form id="customer-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Nombre <span class="req">*</span></span>
          <input name="name" value="${escapeHtml(customer?.name || "")}" required maxlength="160" autofocus />
        </label>
        <label class="field span-2">
          <span class="field-label">Cédula o RIF <span class="req">*</span></span>
          <input type="text" name="identification_number" value="${escapeHtml(customer?.identification_number || "")}" required maxlength="30" placeholder="${customer?.customer_type === "company" ? "J-12345678-9" : "V-12345678"}" />
        </label>
        <label class="field">
          <span class="field-label">Tipo</span>
          <select name="customer_type">
            <option value="person" ${customer?.customer_type !== "company" ? "selected" : ""}>Persona</option>
            <option value="company" ${customer?.customer_type === "company" ? "selected" : ""}>Empresa</option>
          </select>
        </label>
        <label class="field">
          <span class="field-label">Teléfono</span>
          <input name="phone" value="${escapeHtml(customer?.phone || "")}" maxlength="40" />
        </label>
        <label class="field span-2">
          <span class="field-label">Correo electrónico</span>
          <input type="email" name="email" value="${escapeHtml(customer?.email || "")}" maxlength="160" />
        </label>
        <label class="field span-2">
          <span class="field-label">Dirección</span>
          <input name="address" value="${escapeHtml(customer?.address || "")}" maxlength="240" />
        </label>
        <label class="field span-2">
          <span class="field-label">Notas</span>
          <textarea name="notes" rows="3" maxlength="600">${escapeHtml(customer?.notes || "")}</textarea>
        </label>
        ${
          editing
            ? `<label class="check span-2">
                <input type="checkbox" name="is_active" ${customer.is_active ? "checked" : ""} />
                <span>Cliente activo</span>
              </label>`
            : ""
        }
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="customer-save">${editing ? "Guardar cambios" : "Crear cliente"}</button>
    `,
    onMount(root, close) {
      const form = qs("#customer-form", root);
      const save = qs("#customer-save", root);
      const customerType = qs('select[name="customer_type"]', form);
      const identificationInput = qs('input[name="identification_number"]', form);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      customerType.addEventListener("change", () => {
        const isCompany = customerType.value === "company";
        identificationInput.placeholder = isCompany ? "J-12345678-9" : "V-12345678";
      });
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submitCustomer();
      });
      save.addEventListener("click", submitCustomer);

      async function submitCustomer() {
        const data = new FormData(form);
        const name = clean(data.get("name"));
        if (!name) {
          toast("El nombre del cliente es obligatorio", "error");
          return;
        }
        const identificationNumber = clean(data.get("identification_number"));
        if (!identificationNumber) {
          toast("La cédula o RIF es obligatorio", "error");
          return;
        }
        const payload = {
          name,
          customer_type: data.get("customer_type") || "person",
          identification_number: identificationNumber,
          phone: clean(data.get("phone")),
          email: clean(data.get("email")),
          address: clean(data.get("address")),
          notes: clean(data.get("notes")),
        };
        if (editing) {
          payload.is_active = qs('input[name="is_active"]', form)?.checked ?? true;
        }
        setBusy(save, true, editing ? "Guardando…" : "Creando…");
        try {
          if (editing) {
            await api.patch(`/customers/${customer.id}`, payload);
            toast("Cliente actualizado correctamente");
          } else {
            await api.post("/customers", payload);
            toast("Cliente creado correctamente");
          }
          await reloadCustomers();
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
  return instance;
}

async function toggleCustomer(container, customer) {
  const deactivate = customer.is_active;
  const accepted = await confirmDialog({
    title: deactivate ? "Desactivar cliente" : "Reactivar cliente",
    message: deactivate
      ? `¿Desea desactivar a “${customer.name}”? Los servicios históricos se conservarán.`
      : `¿Desea reactivar a “${customer.name}”?`,
    confirmText: deactivate ? "Desactivar" : "Reactivar",
    danger: deactivate,
  });
  if (!accepted) return;
  try {
    await api.patch(`/customers/${customer.id}`, { is_active: !customer.is_active });
    toast(deactivate ? "Cliente desactivado" : "Cliente reactivado");
    await reloadCustomers();
    render(container);
  } catch (error) {
    toast(errorMessage(error), "error");
  }
}
