import { api, ApiError } from "./api.js";
import { loadCatalogs } from "./catalogs.js";
import {
  clearSession,
  isAuthenticated,
  setBaseUrl,
  state,
} from "./state.js";
import {
  confirmDialog,
  escapeHtml,
  icon,
  initials,
  loadingState,
  qs,
  roleLabel,
  setActions,
  setBusy,
  setTitle,
  toast,
} from "./ui.js";

import * as dashboardView from "./views/dashboard.js";
import * as servicesView from "./views/services.js";
import * as paymentsView from "./views/payments.js";
import * as commissionsView from "./views/commissions.js";
import * as settlementsView from "./views/settlements.js";
import * as customersView from "./views/customers.js";
import * as workersView from "./views/workers.js";
import * as catalogView from "./views/catalog.js";
import * as reportsView from "./views/reports.js";
import * as importsView from "./views/imports.js";
import * as usersView from "./views/users.js";
import * as auditView from "./views/audit.js";

const NAVIGATION = [
  {
    label: "Principal",
    items: [{ route: "dashboard", label: "Panel general", icon: "dashboard" }],
  },
  {
    label: "Operación",
    items: [
      { route: "services", label: "Servicios", icon: "services" },
      { route: "payments", label: "Pagos", icon: "payments" },
      { route: "commissions", label: "Comisiones", icon: "commissions" },
      { route: "settlements", label: "Liquidaciones", icon: "settlements" },
    ],
  },
  {
    label: "Datos",
    items: [
      { route: "customers", label: "Clientes", icon: "customers" },
      { route: "workers", label: "Trabajadores", icon: "workers" },
      { route: "catalog", label: "Catálogo y tasas", icon: "catalog" },
    ],
  },
  {
    label: "Análisis",
    items: [
      { route: "reports", label: "Reportes", icon: "reports" },
      { route: "imports", label: "Importar Excel", icon: "imports" },
    ],
  },
  {
    label: "Administración",
    adminOnly: true,
    items: [
      { route: "users", label: "Usuarios y roles", icon: "users" },
      { route: "audit", label: "Auditoría", icon: "audit" },
    ],
  },
];

const VIEWS = {
  dashboard: { view: dashboardView, title: "Panel general", group: "Principal" },
  services: { view: servicesView, title: "Servicios", group: "Operación" },
  payments: { view: paymentsView, title: "Pagos", group: "Operación" },
  commissions: { view: commissionsView, title: "Comisiones", group: "Operación" },
  settlements: { view: settlementsView, title: "Liquidaciones", group: "Operación" },
  customers: { view: customersView, title: "Clientes", group: "Datos" },
  workers: { view: workersView, title: "Trabajadores", group: "Datos" },
  catalog: { view: catalogView, title: "Catálogo y tasas", group: "Datos" },
  reports: { view: reportsView, title: "Reportes", group: "Análisis" },
  imports: { view: importsView, title: "Importar desde Excel", group: "Análisis" },
  users: { view: usersView, title: "Usuarios y roles", group: "Administración", adminOnly: true },
  audit: { view: auditView, title: "Auditoría", group: "Administración", adminOnly: true },
};

let currentRender = 0;
let booted = false;

function wireIcons() {
  document.querySelectorAll("[data-icon]").forEach((node) => {
    if (!node.innerHTML.trim()) node.innerHTML = icon(node.dataset.icon, 17);
  });
  const logout = qs("#logout-button");
  if (logout && !logout.innerHTML.trim()) logout.innerHTML = icon("logout", 17);
  const menu = qs("#menu-toggle");
  if (menu && !menu.innerHTML.trim()) menu.innerHTML = icon("menu", 19);
  const close = qs("#sidebar-close");
  if (close && !close.innerHTML.trim()) close.innerHTML = icon("x", 18);
}

function togglePassword() {
  const input = qs("#login-password");
  const button = qs("#toggle-password");
  if (!input || !button) return;
  const show = input.type === "password";
  input.type = show ? "text" : "password";
  button.textContent = show ? "Ocultar" : "Ver";
  button.setAttribute("aria-label", show ? "Ocultar contraseña" : "Mostrar contraseña");
}

function updateServerHint() {
  const hint = qs("#server-hint");
  if (!hint) return;
  try {
    const url = new URL(state.baseUrl);
    hint.textContent = `Servidor: ${url.host}`;
  } catch {
    hint.textContent = "Servidor local de ServiTec";
  }
}

function showLogin(message = "") {
  booted = false;
  qs("#boot").hidden = true;
  qs("#app-view").hidden = true;
  qs("#login-view").hidden = false;
  const error = qs("#login-error");
  if (message) {
    error.textContent = message;
    error.hidden = false;
  } else {
    error.hidden = true;
  }
  const serverUrl = qs("#server-url");
  if (serverUrl) serverUrl.value = state.baseUrl;
  updateServerHint();
  setTimeout(() => qs("#login-username")?.focus(), 80);
}

function showApp() {
  booted = true;
  qs("#boot").hidden = true;
  qs("#login-view").hidden = true;
  qs("#app-view").hidden = false;
  const user = state.user;
  if (!user) return;
  qs("#user-name").textContent = user.full_name || user.username;
  qs("#user-role").textContent = roleLabel(user.role);
  qs("#user-avatar").textContent = initials(user.full_name || user.username);
  qs("#user-card").title = `${user.full_name} (@${user.username})`;
  buildNavigation();
  if (!location.hash || location.hash === "#") {
    location.hash = "#/dashboard";
  } else {
    renderRoute();
  }
}

function buildNavigation() {
  const nav = qs("#nav");
  if (!nav) return;
  const activeRoute = currentRouteName();
  nav.innerHTML = NAVIGATION.filter(
    (group) => !group.adminOnly || state.user?.role === "admin",
  )
    .map(
      (group) => `
        <div class="nav-group">
          <div class="nav-group-label">${escapeHtml(group.label)}</div>
          ${group.items
            .map(
              (item) => `
                <button type="button" class="nav-item ${
                  item.route === activeRoute ? "is-active" : ""
                }" data-route="${item.route}">
                  ${icon(item.icon, 18)}
                  <span>${escapeHtml(item.label)}</span>
                </button>
              `,
            )
            .join("")}
        </div>
      `,
    )
    .join("");
  nav.querySelectorAll("[data-route]").forEach((button) => {
    button.addEventListener("click", () => {
      closeSidebar();
      if (location.hash === `#/${button.dataset.route}`) renderRoute(true);
      else location.hash = `#/${button.dataset.route}`;
    });
  });
}

function currentRouteName() {
  const hash = location.hash.replace(/^#\/?/, "");
  const name = hash.split("?")[0].trim();
  return VIEWS[name] ? name : "dashboard";
}

function currentParams() {
  const hash = location.hash.replace(/^#\/?/, "");
  const queryIndex = hash.indexOf("?");
  const params = {};
  if (queryIndex >= 0) {
    new URLSearchParams(hash.slice(queryIndex + 1)).forEach((value, key) => {
      params[key] = value;
    });
  }
  return params;
}

async function renderRoute(force = false) {
  if (!state.user) return;
  const route = currentRouteName();
  const definition = VIEWS[route];
  if (definition.adminOnly && state.user.role !== "admin") {
    location.hash = "#/dashboard";
    return;
  }
  const renderId = ++currentRender;
  const content = qs("#page-content");
  if (!content) return;
  setTitle(definition.title, "");
  setActions([]);
  qs("#breadcrumb").textContent = `ServiTec / ${definition.group}`;
  content.innerHTML = loadingState();
  if (force) content.scrollTop = 0;
  window.scrollTo({ top: 0, behavior: "instant" });
  document.querySelectorAll("[data-route]").forEach((button) => {
    button.classList.toggle("is-active", button.dataset.route === route);
  });
  try {
    await loadCatalogs();
    if (renderId !== currentRender) return;
    await definition.view.render(content, currentParams());
  } catch (error) {
    if (renderId !== currentRender) return;
    if (error instanceof ApiError && (error.status === 401 || error.code === "session_expired")) {
      handleSessionExpired();
      return;
    }
    console.error(error);
    content.innerHTML = `
      <div class="card">
        <div class="card-body">
          <div class="empty-state">
            <span class="empty-icon">${icon("alert-triangle", 28)}</span>
            <h3>No se pudo cargar la pantalla</h3>
            <p>${escapeHtml(error?.message || "Ocurrió un error inesperado.")}</p>
            <button type="button" class="btn btn-secondary" id="retry-view">Reintentar</button>
          </div>
        </div>
      </div>
    `;
    qs("#retry-view", content)?.addEventListener("click", () => renderRoute(true));
  }
}

function handleSessionExpired() {
  clearSession();
  showLogin("Su sesión expiró. Inicie sesión nuevamente.");
}

function openSidebar() {
  qs("#sidebar")?.classList.add("is-open");
  qs("#sidebar-scrim")?.classList.add("is-visible");
}

function closeSidebar() {
  qs("#sidebar")?.classList.remove("is-open");
  qs("#sidebar-scrim")?.classList.remove("is-visible");
}

function wireLogin() {
  const form = qs("#login-form");
  if (!form) return;
  const username = qs("#login-username");
  const password = qs("#login-password");
  const error = qs("#login-error");
  const submit = qs("#login-submit");

  const serverUrl = qs("#server-url");
  if (serverUrl) {
    serverUrl.value = state.baseUrl;
    serverUrl.addEventListener("change", () => {
      setBaseUrl(serverUrl.value);
      serverUrl.value = state.baseUrl;
      updateServerHint();
      qs("#server-test-result").textContent = "";
    });
  }

  qs("#test-server")?.addEventListener("click", async (event) => {
    event.preventDefault();
    setBaseUrl(serverUrl?.value || state.baseUrl);
    if (serverUrl) serverUrl.value = state.baseUrl;
    updateServerHint();
    const result = qs("#server-test-result");
    const button = event.currentTarget;
    result.textContent = "";
    result.className = "inline-result";
    setBusy(button, true, "Probando…");
    try {
      const health = await api.health();
      result.textContent = `Conexión correcta · ${health.service || "ServiTec"} ${
        health.version || ""
      }`;
      result.classList.add("ok");
    } catch (error) {
      result.textContent = error.message;
      result.classList.add("error");
    } finally {
      setBusy(button, false);
    }
  });

  qs("#toggle-password")?.addEventListener("click", togglePassword);

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    error.hidden = true;
    setBaseUrl(serverUrl?.value || state.baseUrl);
    if (serverUrl) serverUrl.value = state.baseUrl;
    updateServerHint();
    setBusy(submit, true, "Iniciando sesión…");
    try {
      await api.login(username.value.trim(), password.value);
      await loadCatalogs({ force: true });
      await enterApp();
    } catch (loginError) {
      error.textContent = loginError.message || "No se pudo iniciar sesión";
      error.hidden = false;
      password.select();
    } finally {
      setBusy(submit, false);
    }
  });
}

async function enterApp() {
  if (!isAuthenticated()) {
    showLogin();
    return;
  }
  try {
    await api.me();
    await loadCatalogs();
    showApp();
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      handleSessionExpired();
      return;
    }
    // El servidor puede estar temporalmente inaccesible: se muestra la pantalla
    // de acceso con el detalle para que el usuario revise la conexión.
    showLogin(error.message);
  }
}

async function logout() {
  const accepted = await confirmDialog({
    title: "Cerrar sesión",
    message: "¿Desea cerrar la sesión actual de ServiTec?",
    confirmText: "Cerrar sesión",
    danger: true,
  });
  if (!accepted) return;
  await api.logout();
  clearSession();
  showLogin();
  toast("Sesión cerrada correctamente", "success");
}

async function bootstrap() {
  wireIcons();
  wireLogin();
  updateServerHint();
  qs("#logout-button")?.addEventListener("click", logout);
  qs("#menu-toggle")?.addEventListener("click", openSidebar);
  qs("#sidebar-close")?.addEventListener("click", closeSidebar);
  qs("#sidebar-scrim")?.addEventListener("click", closeSidebar);
  window.addEventListener("hashchange", () => {
    if (state.user) {
      closeSidebar();
      renderRoute();
    }
  });
  window.addEventListener("servitec:session-expired", handleSessionExpired);
  window.addEventListener("unhandledrejection", (event) => {
    if (event.reason instanceof ApiError) {
      toast(event.reason.message, "error");
      event.preventDefault();
    }
  });
  if (isAuthenticated()) {
    await enterApp();
  } else {
    showLogin();
  }
}

bootstrap();

export { renderRoute, booted };
