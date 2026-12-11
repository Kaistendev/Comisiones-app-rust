import { api } from "../api.js";
import {
  bindPagination,
  clean,
  date,
  dateTime,
  escapeHtml,
  icon,
  modal,
  pagination,
  qs,
  roleLabel,
  setActions,
  setBusy,
  setTitle,
  statusPill,
  toast,
} from "../ui.js";
import { state } from "../state.js";
import { errorMessage, iconButton, tableEmpty } from "./common.js";

const filters = { q: "", page: 1, page_size: 20 };

const ROLES = [
  ["admin", "Administrador", "Acceso total, usuarios y auditoría."],
  ["operator", "Operador", "Registra clientes, servicios y pagos."],
  ["finance", "Finanzas", "Tasas, confirmaciones y liquidaciones."],
  ["viewer", "Consulta", "Solo lectura de la información."],
];

export async function render(container) {
  setTitle("Usuarios y roles", "Cuentas con acceso al sistema y sus permisos.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => render(container),
    },
    {
      label: "Nuevo usuario",
      icon: "plus",
      onClick: () => openForm(container),
    },
  ]);

  const params = { page: filters.page, page_size: filters.page_size };
  if (filters.q) params.q = filters.q;
  const page = await api.get("/users", params);
  const pager = pagination(page);

  container.innerHTML = `
    <div class="stack">
      <form class="filters" data-filter-form>
        <label class="field grow">
          <span class="field-label">Buscar</span>
          <span class="search-input">
            ${icon("search", 16)}
            <input type="search" name="q" value="${escapeHtml(filters.q)}" placeholder="Usuario o nombre completo…" />
          </span>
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
                <th>Usuario</th>
                <th>Rol</th>
                <th>Estado</th>
                <th>Último acceso</th>
                <th>Creado</th>
                <th class="cell-actions">Acciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                page.items.length
                  ? page.items.map(userRow).join("")
                  : tableEmpty(
                      6,
                      "Sin usuarios",
                      filters.q ? "Pruebe con otro criterio de búsqueda." : "No hay cuentas registradas.",
                      "users",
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
    filters.q = String(new FormData(form).get("q") || "").trim();
    filters.page = 1;
    render(container);
  });
  qs("[data-clear]", container)?.addEventListener("click", () => {
    filters.q = "";
    filters.page = 1;
    render(container);
  });
  bindPagination(container, (pageNumber) => {
    filters.page = pageNumber;
    render(container);
  });

  container.querySelectorAll("[data-id]").forEach((row) => {
    const user = page.items.find((item) => item.id === row.dataset.id);
    if (!user) return;
    row.querySelectorAll("[data-action]").forEach((button) => {
      button.addEventListener("click", () => {
        if (button.dataset.action === "edit") openForm(container, user);
        else openPassword(container, user);
      });
    });
  });
}

function userRow(user) {
  const isSelf = user.id === state.user?.id;
  return `
    <tr data-id="${user.id}">
      <td>
        <span class="cell-main">${escapeHtml(user.full_name)}</span>
        <span class="cell-sub">@${escapeHtml(user.username)}${isSelf ? " · usted" : ""}</span>
      </td>
      <td>${escapeHtml(roleLabel(user.role))}</td>
      <td>${statusPill(user.is_active ? "active" : "inactive")}</td>
      <td class="nowrap">${user.last_login_at ? dateTime(user.last_login_at) : "—"}</td>
      <td class="nowrap">${date(user.created_at)}</td>
      <td class="cell-actions">
        <div class="row-actions">
          ${iconButton("edit", "edit", "Editar usuario")}
          ${iconButton("password", "lock", "Cambiar contraseña")}
        </div>
      </td>
    </tr>
  `;
}

function openForm(container, user = null) {
  const editing = Boolean(user);
  modal({
    title: editing ? "Editar usuario" : "Nuevo usuario",
    subtitle: editing ? `@${user.username}` : "Cree una cuenta y asigne un rol.",
    size: "md",
    body: `
      <form id="user-form" class="form-grid">
        <label class="field">
          <span class="field-label">Usuario <span class="req">*</span></span>
          <input name="username" value="${escapeHtml(user?.username || "")}" ${
            editing ? "disabled" : "required"
          } minlength="3" maxlength="40" autocomplete="off" autofocus />
          ${
            editing
              ? `<span class="field-help">El nombre de usuario no se puede modificar.</span>`
              : `<span class="field-help">Mínimo 3 caracteres, sin espacios.</span>`
          }
        </label>
        <label class="field">
          <span class="field-label">Nombre completo <span class="req">*</span></span>
          <input name="full_name" value="${escapeHtml(user?.full_name || "")}" required maxlength="120" />
        </label>
        <label class="field span-2">
          <span class="field-label">Rol <span class="req">*</span></span>
          <select name="role" required>
            ${ROLES.map(
              ([value, label, description]) =>
                `<option value="${value}" ${
                  (user?.role || "operator") === value ? "selected" : ""
                }>${label} — ${description}</option>`,
            ).join("")}
          </select>
        </label>
        ${
          editing
            ? `<label class="check span-2">
                <input type="checkbox" name="is_active" ${user.is_active ? "checked" : ""} ${
                  user.id === state.user?.id ? "disabled" : ""
                } />
                <span>Cuenta activa${
                  user.id === state.user?.id ? " (no puede desactivar su propia cuenta)" : ""
                }</span>
              </label>`
            : `<label class="field span-2">
                <span class="field-label">Contraseña inicial <span class="req">*</span></span>
                <input type="password" name="password" required minlength="6" autocomplete="new-password" />
                <span class="field-help">Mínimo 6 caracteres. El usuario podrá cambiarla luego.</span>
              </label>`
        }
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="user-save">${
        editing ? "Guardar cambios" : "Crear usuario"
      }</button>
    `,
    onMount(root, close) {
      const form = qs("#user-form", root);
      const save = qs("#user-save", root);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      save.addEventListener("click", submit);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });

      async function submit() {
        const data = new FormData(form);
        const fullName = clean(data.get("full_name"));
        const role = String(data.get("role") || "");
        if (!fullName || !role) {
          toast("Nombre y rol son obligatorios", "error");
          return;
        }
        setBusy(save, true, editing ? "Guardando…" : "Creando…");
        try {
          if (editing) {
            const payload = { full_name: fullName, role };
            if (user.id !== state.user?.id) {
              payload.is_active = Boolean(qs('input[name="is_active"]', form)?.checked);
            }
            await api.patch(`/users/${user.id}`, payload);
            toast("Usuario actualizado correctamente");
          } else {
            const username = clean(data.get("username"));
            const password = String(data.get("password") || "");
            if (!username || username.length < 3) {
              toast("El usuario debe tener al menos 3 caracteres", "error");
              setBusy(save, false);
              return;
            }
            if (password.length < 6) {
              toast("La contraseña debe tener al menos 6 caracteres", "error");
              setBusy(save, false);
              return;
            }
            await api.post("/users", {
              username,
              password,
              full_name: fullName,
              role,
            });
            toast("Usuario creado correctamente");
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

function openPassword(container, user) {
  modal({
    title: "Cambiar contraseña",
    subtitle: `@${user.username} · ${user.full_name}`,
    size: "sm",
    body: `
      <form id="password-form" class="form-grid">
        <label class="field span-2">
          <span class="field-label">Nueva contraseña <span class="req">*</span></span>
          <input type="password" name="password" required minlength="6" autocomplete="new-password" autofocus />
          <span class="field-help">Mínimo 6 caracteres.</span>
        </label>
        <label class="field span-2">
          <span class="field-label">Confirmar contraseña <span class="req">*</span></span>
          <input type="password" name="confirm" required minlength="6" autocomplete="new-password" />
        </label>
      </form>
    `,
    footer: `
      <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
      <button type="button" class="btn btn-primary" id="password-save">Actualizar contraseña</button>
    `,
    onMount(root, close) {
      const form = qs("#password-form", root);
      const save = qs("#password-save", root);
      root.querySelector("[data-cancel]").addEventListener("click", close);
      save.addEventListener("click", submit);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        submit();
      });

      async function submit() {
        const data = new FormData(form);
        const password = String(data.get("password") || "");
        const confirmValue = String(data.get("confirm") || "");
        if (password.length < 6) {
          toast("La contraseña debe tener al menos 6 caracteres", "error");
          return;
        }
        if (password !== confirmValue) {
          toast("Las contraseñas no coinciden", "error");
          return;
        }
        setBusy(save, true, "Actualizando…");
        try {
          await api.patch(`/users/${user.id}`, { password });
          toast("Contraseña actualizada correctamente");
          close();
        } catch (error) {
          toast(errorMessage(error), "error");
        } finally {
          setBusy(save, false);
        }
      }
    },
  });
}
