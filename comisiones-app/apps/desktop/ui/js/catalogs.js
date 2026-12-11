import { api } from "./api.js";
import { state } from "./state.js";

let loadingPromise = null;

async function fetchList(path, params = {}) {
  try {
    const data = await api.get(path, params);
    return Array.isArray(data) ? data : data?.items || [];
  } catch {
    return [];
  }
}

async function fetchBalances() {
  try {
    return await api.get("/commissions/balances");
  } catch {
    return [];
  }
}

export async function loadCatalogs({ force = false } = {}) {
  if (loadingPromise && !force) return loadingPromise;
  loadingPromise = (async () => {
    const [currencies, paymentMethods, serviceTypes, customers, workers, balances] =
      await Promise.all([
        fetchList("/currencies"),
        fetchList("/payment-methods"),
        fetchList("/service-types", { is_active: true }),
        fetchList("/customers", { page_size: 200, is_active: true }),
        fetchList("/workers", { page_size: 200, is_active: true }),
        fetchBalances(),
      ]);
    state.currencies = currencies;
    state.paymentMethods = paymentMethods;
    state.serviceTypes = serviceTypes;
    state.customers = customers;
    state.workers = workers;
    state.balances = balances;
    return state;
  })().finally(() => {
    loadingPromise = null;
  });
  return loadingPromise;
}

export async function reloadCustomers() {
  state.customers = await fetchList("/customers", { page_size: 200, is_active: true });
  return state.customers;
}

export async function reloadWorkers() {
  state.workers = await fetchList("/workers", { page_size: 200, is_active: true });
  return state.workers;
}

export async function reloadServiceTypes() {
  state.serviceTypes = await fetchList("/service-types", { is_active: true });
  return state.serviceTypes;
}

export async function reloadPaymentMethods() {
  state.paymentMethods = await fetchList("/payment-methods");
  return state.paymentMethods;
}

export async function reloadCurrencies() {
  state.currencies = await fetchList("/currencies");
  return state.currencies;
}

export async function reloadBalances() {
  state.balances = await fetchBalances();
  return state.balances;
}

export function usdCurrency() {
  return state.currencies.find((currency) => currency.code === "USD") || null;
}

export function vesCurrency() {
  return state.currencies.find((currency) => currency.code === "VES") || null;
}

export function defaultMethod() {
  return state.paymentMethods[0] || null;
}
