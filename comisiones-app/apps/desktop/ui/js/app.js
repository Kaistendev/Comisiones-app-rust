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
      { route: "services", label: "Servicios y facturas", icon: "services" },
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
  services: { view: servicesView, title: "Servicios y facturas", group: "Operación" },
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
const INSTALLATION_MODE_KEY = "servitec.installationMode";

function nativeInvoke(command, args = {}) {
  const invoke = globalThis.__TAURI__?.core?.invoke;
  if (!invoke) throw new Error("Los comandos de configuración solo están disponibles en la aplicación de escritorio.");
  return invoke(command, args);
}

function errorMessage(error) {
  return error?.message || String(error || "Ocurrió un error inesperado");
}

function isDesktopApp() {
  return Boolean(globalThis.__TAURI__?.core?.invoke);
}

function setInstallationMode(mode) {
  localStorage.setItem(INSTALLATION_MODE_KEY, mode);
}

function updateHostControlsVisibility() {
  const hostControls = qs("#host-service-controls");
  if (hostControls) {
    hostControls.hidden =
      !isDesktopApp() || localStorage.getItem(INSTALLATION_MODE_KEY) !== "host";
  }
  const modeButton = qs("#change-installation-mode");
  if (modeButton) modeButton.hidden = !isDesktopApp();
}

function showSetup() {
  booted = false;
  qs("#boot").hidden = true;
  qs("#app-view").hidden = true;
  qs("#login-view").hidden = true;
  qs("#setup-view").hidden = false;
  qs("#setup-choice").hidden = false;
  qs("#host-setup-panel").hidden = true;
  qs("#station-setup-panel").hidden = true;
  const stationUrl = qs("#station-api-url");
  if (stationUrl) stationUrl.value = state.baseUrl;
}

function showSetupResult(id, message, status = "") {
  const result = qs(id);
  if (!result) return;
  result.textContent = message;
  result.className = `setup-result${status ? ` ${status}` : ""}`;
  result.hidden = !message;
}

function databaseSetupValues() {
  return {
    host: qs("#pg-host").value.trim(),
    port: Number(qs("#pg-port").value),
    database: qs("#pg-database").value.trim(),
    username: qs("#pg-username").value.trim(),
    password: qs("#pg-password").value,
  };
}

function normalizeApiUrl(value) {
  const url = new URL(value.trim());
  if (!["http:", "https:"].includes(url.protocol)) {
    throw new Error("La dirección debe comenzar con http:// o https://");
  }
  if (url.username || url.password) {
    throw new Error("No incluyas credenciales en la URL de la API");
  }
  return url.href.replace(/\/+$/, "");
}

async function verifyStationConnection() {
  const form = qs("#station-setup-form");
  const input = qs("#station-api-url");
  let url;
  try {
    url = normalizeApiUrl(input.value);
    setBaseUrl(url);
    input.value = url;
  } catch (error) {
    showSetupResult("#station-setup-result", errorMessage(error), "error");
    return false;
  }

  const button = qs("#test-station");
  showSetupResult("#station-setup-result", "Probando la conexión…");
  setBusy(button, true, "Probando…");
  try {
    const health = await api.health();
    form.dataset.verifiedUrl = url;
    showSetupResult(
      "#station-setup-result",
      `Conexión correcta · ${health.service || "ServiTec"} ${health.version || ""}`,
      "ok",
    );
    return true;
  } catch (error) {
    form.dataset.verifiedUrl = "";
    showSetupResult("#station-setup-result", errorMessage(error), "error");
    return false;
  } finally {
    setBusy(button, false);
  }
}

function wireSetup() {
  if (!isDesktopApp()) return;

  qs("#choose-host-mode")?.addEventListener("click", () => {
    qs("#setup-choice").hidden = true;
    qs("#host-setup-panel").hidden = false;
    qs("#pg-host").focus();
  });
  qs("#choose-station-mode")?.addEventListener("click", () => {
    qs("#setup-choice").hidden = true;
    qs("#station-setup-panel").hidden = false;
    qs("#station-api-url").focus();
  });
  document.querySelectorAll("[data-setup-back]").forEach((button) => {
    button.addEventListener("click", () => {
      qs("#setup-choice").hidden = false;
      qs("#host-setup-panel").hidden = true;
      qs("#station-setup-panel").hidden = true;
    });
  });

  qs("#test-postgres")?.addEventListener("click", async (event) => {
    const button = event.currentTarget;
    showSetupResult("#host-setup-result", "Probando la conexión a PostgreSQL…");
    setBusy(button, true, "Probando…");
    try {
      await nativeInvoke("test_postgres_connection", { setup: databaseSetupValues() });
      showSetupResult("#host-setup-result", "Conexión correcta. La base puede prepararse desde este equipo.", "ok");
    } catch (error) {
      showSetupResult("#host-setup-result", errorMessage(error), "error");
    } finally {
      setBusy(button, false);
    }
  });

  qs("#host-setup-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    const form = event.currentTarget;
    if (!form.reportValidity()) return;
    const button = qs("#configure-host-submit");
    showSetupResult(
      "#host-setup-result",
      "Preparando la base y aplicando migraciones. No cierres ServiTec durante este proceso…",
    );
    setBusy(button, true, "Preparando…");
    try {
      const result = await nativeInvoke("configure_host", {
        setup: databaseSetupValues(),
        bindAddress: qs("#server-bind").value.trim(),
        adminUsername: qs("#initial-admin-username").value.trim(),
        adminPassword: qs("#initial-admin-password").value,
        adminName: qs("#initial-admin-name").value.trim(),
      });
      setInstallationMode("host");
      setBaseUrl(result.stationUrl);
      qs("#server-url").value = state.baseUrl;
      qs("#pg-password").value = "";
      qs("#initial-admin-password").value = "";
      updateServerHint();
      showLogin();
      qs("#host-service-controls").open = true;
      await refreshHostServiceControls();
      toast(
        result.databaseCreated
          ? "Base creada y servicio iniciado correctamente"
          : "Base existente preparada y servicio iniciado correctamente",
        "success",
      );
    } catch (error) {
      showSetupResult("#host-setup-result", errorMessage(error), "error");
    } finally {
      setBusy(button, false);
    }
  });

  qs("#test-station")?.addEventListener("click", verifyStationConnection);
  qs("#station-setup-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!event.currentTarget.reportValidity()) return;
    let url;
    try {
      url = normalizeApiUrl(qs("#station-api-url").value);
    } catch (error) {
      showSetupResult("#station-setup-result", errorMessage(error), "error");
      return;
    }
    if (event.currentTarget.dataset.verifiedUrl !== url && !(await verifyStationConnection())) return;
    setInstallationMode("station");
    updateHostControlsVisibility();
    showLogin();
  });

  qs("#change-installation-mode")?.addEventListener("click", showSetup);
}

async function refreshHostServiceControls() {
  if (!isDesktopApp() || localStorage.getItem(INSTALLATION_MODE_KEY) !== "host") return;
  try {
    const status = await nativeInvoke("get_server_service_status");
    qs("#host-service-state").textContent = status.state;
    qs("#host-station-url").textContent = status.stationUrl || "No se pudo determinar la dirección";
    const error = qs("#host-service-error");
    error.textContent = status.lastError || "";
    error.hidden = !status.lastError;
    qs("#install-host-service").hidden = status.installed;
    qs('[data-service-action="start"]').disabled = !status.installed || status.state === "En ejecución";
    qs('[data-service-action="stop"]').disabled = !status.installed || status.state !== "En ejecución";
    qs('[data-service-action="restart"]').disabled = !status.installed;
    qs("#remove-host-service").disabled = !status.installed;
  } catch (error) {
    qs("#host-service-state").textContent = "No disponible";
    const message = qs("#host-service-error");
    message.textContent = errorMessage(error);
    message.hidden = false;
  }
}

async function runHostServiceAction(command, button) {
  setBusy(button, true, "Aplicando…");
  try {
    await nativeInvoke(command);
    await refreshHostServiceControls();
  } catch (error) {
    const message = qs("#host-service-error");
    message.textContent = errorMessage(error);
    message.hidden = false;
  } finally {
    setBusy(button, false);
  }
}

function wireHostServiceControls() {
  qs("#install-host-service")?.addEventListener("click", (event) => {
    runHostServiceAction("install_server_service", event.currentTarget);
  });
  qs("#refresh-host-service")?.addEventListener("click", (event) => {
    runHostServiceAction("get_server_service_status", event.currentTarget);
  });
  qs("#remove-host-service")?.addEventListener("click", async (event) => {
    const button = event.currentTarget;
    const accepted = await confirmDialog({
      title: "Quitar el servicio anfitrión",
      message: "Se detendrá y desregistrará el servicio de Windows. La configuración protegida y la base de PostgreSQL no se eliminarán.",
      confirmText: "Quitar servicio",
      danger: true,
    });
    if (accepted) runHostServiceAction("uninstall_server_service", button);
  });
  document.querySelectorAll("[data-service-action]").forEach((button) => {
    button.addEventListener("click", (event) => {
      const command = {
        start: "start_server_service",
        stop: "stop_server_service",
        restart: "restart_server_service",
      }[event.currentTarget.dataset.serviceAction];
      if (command) runHostServiceAction(command, event.currentTarget);
    });
  });
}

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
  qs("#setup-view").hidden = true;
  qs("#login-view").hidden = false;
  updateHostControlsVisibility();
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
  wireSetup();
  wireHostServiceControls();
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
  if (isDesktopApp()) {
    let hasHostConfiguration = false;
    try {
      hasHostConfiguration = await nativeInvoke("has_host_configuration");
    } catch {
      hasHostConfiguration = false;
    }
    let mode = localStorage.getItem(INSTALLATION_MODE_KEY);
    if (hasHostConfiguration && !mode) {
      mode = "host";
      setInstallationMode(mode);
    }
    if (!hasHostConfiguration && mode !== "station") {
      showSetup();
      return;
    }
    updateHostControlsVisibility();
    if (hasHostConfiguration && mode === "host") await refreshHostServiceControls();
  }
  if (isAuthenticated()) {
    await enterApp();
  } else {
    showLogin();
  }
}

bootstrap();

export { renderRoute, booted };
