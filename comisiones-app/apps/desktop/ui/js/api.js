import {
  state,
  setAccessToken,
  setRefreshToken,
  setSession,
  clearSession,
} from "./state.js";

export class ApiError extends Error {
  constructor(message, status = 0, code = "") {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

let refreshInFlight = null;

function buildUrl(path, params) {
  const base = state.baseUrl.replace(/\/+$/, "");
  const url = new URL(`${base}${path.startsWith("/") ? path : `/${path}`}`);
  if (params) {
    Object.entries(params).forEach(([key, value]) => {
      if (value === undefined || value === null || value === "") return;
      if (Array.isArray(value)) {
        value.forEach((item) => url.searchParams.append(key, item));
      } else {
        url.searchParams.set(key, value);
      }
    });
  }
  return url.toString();
}

async function readError(response) {
  let message = `Error HTTP ${response.status}`;
  let code = "";
  try {
    const data = await response.json();
    if (data && typeof data === "object") {
      message = data.error || data.message || message;
      code = data.code || "";
    }
  } catch {
    try {
      const text = await response.text();
      if (text) message = text;
    } catch {
      /* sin cuerpo */
    }
  }
  return new ApiError(message, response.status, code);
}

async function refreshSession() {
  if (!state.refreshToken) throw new ApiError("Sesión expirada", 401, "session_expired");
  if (!refreshInFlight) {
    refreshInFlight = (async () => {
      const response = await fetch(buildUrl("/auth/refresh"), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ refresh_token: state.refreshToken }),
      });
      if (!response.ok) {
        clearSession();
        globalThis.dispatchEvent?.(new CustomEvent("servitec:session-expired"));
        throw new ApiError("Sesión expirada. Inicie sesión nuevamente.", 401, "session_expired");
      }
      const payload = await response.json();
      setSession(payload);
      return payload;
    })().finally(() => {
      refreshInFlight = null;
    });
  }
  return refreshInFlight;
}

async function request(path, options = {}) {
  const {
    method = "GET",
    body,
    params,
    headers = {},
    formData,
    retry = true,
    signal,
  } = options;
  const finalHeaders = { Accept: "application/json", ...headers };
  if (state.accessToken) finalHeaders.Authorization = `Bearer ${state.accessToken}`;
  let payload;
  if (formData) {
    payload = formData;
  } else if (body !== undefined) {
    finalHeaders["Content-Type"] = "application/json";
    payload = JSON.stringify(body);
  }
  let response;
  try {
    response = await fetch(buildUrl(path, params), {
      method,
      headers: finalHeaders,
      body: payload,
      signal,
    });
  } catch (error) {
    if (error?.name === "AbortError") throw error;
    throw new ApiError(
      "No se pudo conectar con el servidor. Verifique la dirección y que el servidor esté activo.",
      0,
      "network_error",
    );
  }
  if (response.status === 401 && retry && !path.startsWith("/auth/")) {
    try {
      await refreshSession();
    } catch (error) {
      throw error;
    }
    return request(path, { ...options, retry: false });
  }
  if (!response.ok) throw await readError(response);
  if (response.status === 204) return null;
  const contentType = response.headers.get("content-type") || "";
  if (!contentType.includes("application/json")) {
    return response.text();
  }
  return response.json();
}

export const api = {
  get baseUrl() {
    return state.baseUrl;
  },

  async login(username, password) {
    const payload = await request("/auth/login", {
      method: "POST",
      body: { username, password },
      retry: false,
    });
    setSession(payload);
    return payload;
  },

  async logout() {
    if (!state.refreshToken) return;
    try {
      await request("/auth/logout", {
        method: "POST",
        body: { refresh_token: state.refreshToken },
        retry: false,
      });
    } catch {
      /* la sesión local se cierra igualmente */
    }
  },

  async me() {
    const user = await request("/auth/me");
    state.user = user;
    return user;
  },

  async refresh() {
    return refreshSession();
  },

  get(path, params) {
    return request(path, { params });
  },

  post(path, body, options = {}) {
    return request(path, { ...options, method: "POST", body });
  },

  patch(path, body) {
    return request(path, { method: "PATCH", body });
  },

  delete(path) {
    return request(path, { method: "DELETE" });
  },

  upload(path, file, fields = {}) {
    const formData = new FormData();
    formData.append("file", file, file.name);
    Object.entries(fields).forEach(([key, value]) => formData.append(key, value));
    return request(path, { method: "POST", formData });
  },

  health() {
    return request("/health", { retry: false });
  },
};

export function setIdempotencyToken() {
  if (globalThis.crypto?.randomUUID) return globalThis.crypto.randomUUID();
  return `idem-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function rememberSessionTokens(payload) {
  if (payload?.access_token) setAccessToken(payload.access_token);
  if (payload?.refresh_token) setRefreshToken(payload.refresh_token);
}
