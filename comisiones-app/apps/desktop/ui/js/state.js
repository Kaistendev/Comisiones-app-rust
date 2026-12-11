// Estado compartido del cliente ServiTec.
// Los tokens se guardan en localStorage para sobrevivir al cierre de la ventana.
const STORAGE = {
  baseUrl: "servitec.baseUrl",
  access: "servitec.accessToken",
  refresh: "servitec.refreshToken",
};

function resolveDefaultBaseUrl() {
  // Cuando la interfaz la sirve el propio backend, la API vive en el mismo origen.
  if (typeof location !== "undefined" && /^https?:$/.test(location.protocol)) {
    return `${location.origin}/api/v1`;
  }
  // Ventana Tauri o archivo local: servidor de desarrollo por defecto.
  return "http://127.0.0.1:8080/api/v1";
}

export const DEFAULT_BASE_URL = resolveDefaultBaseUrl();

export const state = {
  baseUrl: localStorage.getItem(STORAGE.baseUrl) || DEFAULT_BASE_URL,
  accessToken: localStorage.getItem(STORAGE.access) || "",
  refreshToken: localStorage.getItem(STORAGE.refresh) || "",
  user: null,
  customers: [],
  workers: [],
  serviceTypes: [],
  currencies: [],
  paymentMethods: [],
  balances: [],
};

export function setBaseUrl(url) {
  const clean = (url || "").trim().replace(/\/+$/, "");
  state.baseUrl = clean || DEFAULT_BASE_URL;
  localStorage.setItem(STORAGE.baseUrl, state.baseUrl);
  return state.baseUrl;
}

export function setSession(payload) {
  state.accessToken = payload.access_token || "";
  state.refreshToken = payload.refresh_token || "";
  state.user = payload.user || state.user;
  localStorage.setItem(STORAGE.access, state.accessToken);
  localStorage.setItem(STORAGE.refresh, state.refreshToken);
}

export function setAccessToken(token) {
  state.accessToken = token || "";
  localStorage.setItem(STORAGE.access, state.accessToken);
}

export function setRefreshToken(token) {
  state.refreshToken = token || "";
  localStorage.setItem(STORAGE.refresh, state.refreshToken);
}

export function clearSession() {
  state.accessToken = "";
  state.refreshToken = "";
  state.user = null;
  localStorage.removeItem(STORAGE.access);
  localStorage.removeItem(STORAGE.refresh);
}

export function isAuthenticated() {
  return Boolean(state.accessToken);
}

export function canWrite() {
  return ["admin", "operator", "finance"].includes(state.user?.role);
}

export function canFinance() {
  return ["admin", "finance"].includes(state.user?.role);
}

export function canAdmin() {
  return state.user?.role === "admin";
}

export function currencyByCode(code) {
  return state.currencies.find((currency) => currency.code === code) || null;
}

export function currencyById(id) {
  return state.currencies.find((currency) => currency.id === id) || null;
}

export function currencyCode(id) {
  return currencyById(id)?.code || "";
}

export function customerById(id) {
  return state.customers.find((customer) => customer.id === id) || null;
}

export function workerById(id) {
  return state.workers.find((worker) => worker.id === id) || null;
}

export function serviceTypeById(id) {
  return state.serviceTypes.find((type) => type.id === id) || null;
}
