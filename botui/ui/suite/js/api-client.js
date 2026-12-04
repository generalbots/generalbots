
(function () {
  "use strict";

  const AUTH_TOKEN_KEY = "gb-access-token";
  const REFRESH_TOKEN_KEY = "gb-refresh-token";
  const SESSION_ID_KEY = "gb-session-id";

  function getAuthToken() {
    if (window.getGBAccessToken) {
      const token = window.getGBAccessToken();
      if (token) return token;
    }

    const cookies = document.cookie.split(";");
    for (const cookie of cookies) {
      const [name, value] = cookie.trim().split("=");
      if (name === "gb_session" || name === "session_id") {
        return value;
      }
    }

    let token = localStorage.getItem(AUTH_TOKEN_KEY);
    if (token) return token;
    token = sessionStorage.getItem(AUTH_TOKEN_KEY);
    return token || null;
  }

  function setAuthToken(token, persistent = true) {
    if (persistent) {
      localStorage.setItem(AUTH_TOKEN_KEY, token);
    } else {
      sessionStorage.setItem(AUTH_TOKEN_KEY, token);
    }
  }

  function clearAuthToken() {
    localStorage.removeItem(AUTH_TOKEN_KEY);
    sessionStorage.removeItem(AUTH_TOKEN_KEY);
    localStorage.removeItem(REFRESH_TOKEN_KEY);
    sessionStorage.removeItem(REFRESH_TOKEN_KEY);
    localStorage.removeItem(SESSION_ID_KEY);
    sessionStorage.removeItem(SESSION_ID_KEY);
    localStorage.removeItem("gb-token-expires");
    sessionStorage.removeItem("gb-token-expires");
  }

  function getSessionId() {
    return (
      localStorage.getItem(SESSION_ID_KEY) ||
      sessionStorage.getItem(SESSION_ID_KEY)
    );
  }

  function setSessionId(sessionId, persistent = true) {
    if (persistent) {
      localStorage.setItem(SESSION_ID_KEY, sessionId);
    } else {
      sessionStorage.setItem(SESSION_ID_KEY, sessionId);
    }
  }

  function buildHeaders(customHeaders = {}) {
    const headers = {
      "Content-Type": "application/json",
      ...customHeaders,
    };

    const token = getAuthToken();
    if (token) {
      headers["Authorization"] = `Bearer ${token}`;
    }

    const sessionId = getSessionId();
    if (sessionId) {
      headers["X-Session-ID"] = sessionId;
    }

    return headers;
  }

  async function request(url, options = {}) {
    const {
      method = "GET",
      body = null,
      headers = {},
      retries = 0,
      retryDelay = 1000,
      timeout = 30000,
      credentials = "same-origin",
      skipAuth = false,
    } = options;

    const requestHeaders = skipAuth
      ? { "Content-Type": "application/json", ...headers }
      : buildHeaders(headers);

    const fetchOptions = {
      method,
      headers: requestHeaders,
      credentials,
    };

    if (body && method !== "GET" && method !== "HEAD") {
      fetchOptions.body =
        typeof body === "string" ? body : JSON.stringify(body);
    }

    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), timeout);
    fetchOptions.signal = controller.signal;

    let lastError;
    let attempt = 0;

    while (attempt <= retries) {
      try {
        const response = await fetch(url, fetchOptions);
        clearTimeout(timeoutId);

        if (response.status === 401) {
          const error = new Error("Unauthorized");
          error.status = 401;
          error.response = response;

          window.dispatchEvent(
            new CustomEvent("api:unauthorized", { detail: { url, response } }),
          );

          throw error;
        }

        if (response.status === 403) {
          let errorBody;
          try {
            errorBody = await response.json();
          } catch {
            errorBody = { error: response.statusText };
          }
          const error = new Error(
            errorBody.message || errorBody.error || "Forbidden",
          );
          error.status = 403;
          error.body = errorBody;
          error.response = response;
          throw error;
        }

        if (!response.ok) {
          let errorBody;
          try {
            errorBody = await response.json();
          } catch {
            errorBody = { error: response.statusText };
          }
          const error = new Error(
            errorBody.message || errorBody.error || "Request failed",
          );
          error.status = response.status;
          error.body = errorBody;
          error.response = response;
          throw error;
        }

        const contentType = response.headers.get("content-type");
        if (contentType && contentType.includes("application/json")) {
          return await response.json();
        } else if (response.status === 204) {
          return null;
        } else {
          return await response.text();
        }
      } catch (err) {
        clearTimeout(timeoutId);
        lastError = err;

        if (err.status && err.status >= 400 && err.status < 500) {
          throw err;
        }

        if (err.name === "AbortError") {
          const error = new Error("Request timeout");
          error.status = 408;
          throw error;
        }

        attempt++;
        if (attempt <= retries) {
          await new Promise((resolve) =>
            setTimeout(resolve, retryDelay * attempt),
          );
        }
      }
    }

    throw lastError;
  }

  async function get(url, options = {}) {
    return request(url, { ...options, method: "GET" });
  }

  async function post(url, body, options = {}) {
    return request(url, { ...options, method: "POST", body });
  }

  async function put(url, body, options = {}) {
    return request(url, { ...options, method: "PUT", body });
  }

  async function patch(url, body, options = {}) {
    return request(url, { ...options, method: "PATCH", body });
  }

  async function del(url, options = {}) {
    return request(url, { ...options, method: "DELETE" });
  }

  async function upload(url, file, options = {}) {
    const { onProgress, ...restOptions } = options;

    return new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();

      xhr.open("POST", url);

      const token = getAuthToken();
      if (token) {
        xhr.setRequestHeader("Authorization", `Bearer ${token}`);
      }

      const sessionId = getSessionId();
      if (sessionId) {
        xhr.setRequestHeader("X-Session-ID", sessionId);
      }

      if (restOptions.headers) {
        Object.entries(restOptions.headers).forEach(([key, value]) => {
          xhr.setRequestHeader(key, value);
        });
      }

      if (onProgress && xhr.upload) {
        xhr.upload.onprogress = (event) => {
          if (event.lengthComputable) {
            const progress = Math.round((event.loaded / event.total) * 100);
            onProgress(progress, event.loaded, event.total);
          }
        };
      }

      xhr.onload = () => {
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            resolve(JSON.parse(xhr.responseText));
          } catch {
            resolve(xhr.responseText);
          }
        } else if (xhr.status === 401) {
          window.dispatchEvent(
            new CustomEvent("api:unauthorized", { detail: { url } }),
          );
          reject(new Error("Unauthorized"));
        } else {
          reject(new Error(xhr.statusText || "Upload failed"));
        }
      };

      xhr.onerror = () => reject(new Error("Network error"));
      xhr.ontimeout = () => reject(new Error("Upload timeout"));

      const formData = new FormData();
      if (file instanceof File) {
        formData.append("file", file);
      } else if (file instanceof FormData) {
        xhr.send(file);
        return;
      } else {
        formData.append("file", file);
      }

      xhr.send(formData);
    });
  }

  function initFromLoginResponse(response) {
    if (response.access_token) {
      setAuthToken(response.access_token, response.remember !== false);
    }
    var wsToken = response.session_token || response.token || "";
    if (wsToken.indexOf("eyJ") === 0) {
      localStorage.setItem("gb-ws-token", wsToken);
    }
    if (response.session_id) {
      setSessionId(response.session_id, response.remember !== false);
    }
  }

  function isAuthenticated() {
    return !!getAuthToken();
  }

  window.addEventListener("api:unauthorized", () => {
    clearAuthToken();

    if (
      !window.location.hash.includes("login") &&
      !window.location.pathname.includes("/auth/")
    ) {
      console.warn("Session expired. Please log in again.");
      window.dispatchEvent(new CustomEvent("auth:expired"));
    }
  });

  window.ApiClient = {
    request,
    get,
    post,
    put,
    patch,
    delete: del,
    upload,
    getAuthToken,
    setAuthToken,
    clearAuthToken,
    getSessionId,
    setSessionId,
    buildHeaders,
    initFromLoginResponse,
    isAuthenticated,
  };

  window.gbApi = window.ApiClient;
})();
