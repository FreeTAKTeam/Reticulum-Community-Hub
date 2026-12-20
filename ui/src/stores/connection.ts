import { computed, watch } from "vue";
import { ref } from "vue";
import { defineStore } from "pinia";
import { registerTransportContextProvider } from "../api/transport-context";
import { loadJson } from "../utils/storage";
import { saveJson } from "../utils/storage";
import { isLoopbackHost, assertSecureTransport } from "../utils/transport-security";

export type AuthMode = "none" | "bearer" | "apiKey" | "both";
export type ConnectionStatus = "online" | "offline" | "unknown";
export type AuthStatus = "ok" | "unauthenticated" | "forbidden" | "unknown";

interface ConnectionState {
  baseUrl: string;
  wsBaseUrl?: string;
  authMode: AuthMode;
  token?: string;
  apiKey?: string;
  rememberSecrets?: boolean;
}

const STORAGE_KEY = "rth-ui-connection";
const DEFAULT_LOCAL_HTTP = "http://127.0.0.1:8000";
const DEFAULT_LOCAL_WS = "ws://127.0.0.1:8000";

const isFileOrigin = (): boolean => {
  if (typeof window === "undefined") {
    return false;
  }
  return window.location.protocol === "file:" || window.location.protocol === "tauri:" || window.location.hostname === "tauri.localhost" || window.location.origin === "null";
};

const parseHost = (value: string): string => {
  const trimmed = value.trim();
  if (!trimmed) {
    return "";
  }
  try {
    return new URL(trimmed).hostname;
  } catch {
    return "";
  }
};

const normalizeOrigin = (value: string): string => {
  const trimmed = value.trim();
  if (!trimmed) {
    return "";
  }
  try {
    return new URL(trimmed).origin;
  } catch {
    return trimmed;
  }
};

const deriveWsBaseUrl = (origin: string): string => {
  const normalizedOrigin = normalizeOrigin(origin);
  if (!normalizedOrigin) {
    return "";
  }
  const scheme = normalizedOrigin.startsWith("https") ? "wss" : "ws";
  const host = normalizedOrigin.replace(/^https?:\/\//, "");
  return `${scheme}://${host}`;
};

const envValue = (...keys: string[]): string => {
  const env = import.meta.env as Record<string, string | undefined>;
  for (const key of keys) {
    const value = env[key]?.trim();
    if (value) {
      return value;
    }
  }
  return "";
};

const resolveDefaultBaseUrl = (): string => {
  const envBaseUrl = envValue("VITE_RCH_BASE_URL", "VITE_RTH_BASE_URL");
  if (envBaseUrl) {
    return envBaseUrl;
  }
  if (isFileOrigin()) {
    return DEFAULT_LOCAL_HTTP;
  }
  return "";
};

const resolveDefaultWsBaseUrl = (): string => {
  const envWsBaseUrl = envValue("VITE_RCH_WS_BASE_URL", "VITE_RTH_WS_BASE_URL");
  if (envWsBaseUrl) {
    return envWsBaseUrl;
  }
  if (isFileOrigin()) {
    return DEFAULT_LOCAL_WS;
  }
  return "";
};

const resolveConfiguredBaseUrl = (): string => normalizeOrigin(envValue("VITE_RCH_BASE_URL", "VITE_RTH_BASE_URL"));

const resolveConfiguredWsBaseUrl = (): string =>
  normalizeOrigin(envValue("VITE_RCH_WS_BASE_URL", "VITE_RTH_WS_BASE_URL"));

export const useConnectionStore = defineStore("connection", () => {
  const configuredBaseUrl = resolveConfiguredBaseUrl();
  const configuredWsBaseUrl = resolveConfiguredWsBaseUrl();
  const defaultBaseUrl = resolveDefaultBaseUrl();
  const defaultWsBaseUrl = resolveDefaultWsBaseUrl();
  const stored = loadJson<ConnectionState>(STORAGE_KEY, {
    baseUrl: defaultBaseUrl,
    wsBaseUrl: defaultWsBaseUrl,
    authMode: "none",
    token: "",
    apiKey: "",
    rememberSecrets: false
  });

  const rememberSecrets = ref<boolean>(stored.rememberSecrets ?? false);
  const initialBaseUrl = configuredBaseUrl || normalizeOrigin(stored.baseUrl ?? "") || defaultBaseUrl;
  const persistedWsBaseUrl =
    configuredBaseUrl && !configuredWsBaseUrl ? "" : normalizeOrigin(stored.wsBaseUrl ?? "");
  const derivedWsBaseUrl = deriveWsBaseUrl(initialBaseUrl);
  const initialWsBaseUrl =
    configuredWsBaseUrl && configuredWsBaseUrl !== derivedWsBaseUrl
      ? configuredWsBaseUrl
      : persistedWsBaseUrl && persistedWsBaseUrl !== derivedWsBaseUrl
      ? persistedWsBaseUrl
      : defaultWsBaseUrl && normalizeOrigin(defaultWsBaseUrl) !== derivedWsBaseUrl
        ? normalizeOrigin(defaultWsBaseUrl)
        : "";

  const baseUrl = ref<string>(initialBaseUrl);
  const wsBaseUrl = ref<string>(initialWsBaseUrl);
  const authMode = ref<AuthMode>(stored.authMode ?? "none");
  const token = ref<string>(rememberSecrets.value ? (stored.token ?? "") : "");
  const apiKey = ref<string>(rememberSecrets.value ? (stored.apiKey ?? "") : "");
  const status = ref<ConnectionStatus>("unknown");
  const statusMessage = ref<string>("");
  const authStatus = ref<AuthStatus>("unknown");
  const authMessage = ref<string>("");
  const isAuthenticated = ref<boolean>(false);
  const authenticatedRequestIdentity = ref<string>("");
  const lastAuthCheckAt = ref<number | null>(null);
  const wsConnections = ref(0);

  const resolveUrl = (path: string): string => {
    const origin = baseUrl.value || (isFileOrigin() ? DEFAULT_LOCAL_HTTP : window.location.origin);
    return `${origin}${path}`;
  };

  const resolveWsUrl = (path: string): string => {
    if (wsBaseUrl.value) {
      return `${wsBaseUrl.value}${path}`;
    }
    const origin = baseUrl.value || (isFileOrigin() ? DEFAULT_LOCAL_HTTP : window.location.origin);
    const scheme = origin.startsWith("https") ? "wss" : "ws";
    const host = origin.replace(/^https?:\/\//, "");
    return `${scheme}://${host}${path}`;
  };

  // Ephemeral identity only: never persist or log the included credentials.
  const configurationIdentity = computed(() => JSON.stringify([
    resolveUrl(""), resolveWsUrl(""), authMode.value, token.value, apiKey.value
  ]));
  const configurationRevision = ref(0);
  // Changing settings away and back must still supersede in-flight responses.
  const requestIdentity = computed(() => `${configurationRevision.value}:${configurationIdentity.value}`);
  watch(configurationIdentity, () => {
    configurationRevision.value += 1;
    isAuthenticated.value = false;
    authenticatedRequestIdentity.value = "";
    status.value = "unknown";
    statusMessage.value = "";
    authStatus.value = "unknown";
    authMessage.value = "";
    lastAuthCheckAt.value = null;
  }, { flush: "sync" });

  const authHeader = computed(() => {
    if (authMode.value === "bearer" || authMode.value === "both") {
      return token.value ? `Bearer ${token.value}` : "";
    }
    return "";
  });

  const baseUrlDisplay = computed(() => {
    if (baseUrl.value) {
      return baseUrl.value;
    }
    if (isFileOrigin()) {
      return DEFAULT_LOCAL_HTTP;
    }
    return "(same origin)";
  });

  const targetHost = computed(() => {
    if (baseUrl.value) {
      return parseHost(baseUrl.value);
    }
    if (isFileOrigin()) {
      return "127.0.0.1";
    }
    return window.location.hostname;
  });

  const isLocalTarget = computed(() => {
    const host = targetHost.value;
    if (!host) {
      return false;
    }
    return isLoopbackHost(host);
  });

  const isRemoteTarget = computed(() => {
    const host = targetHost.value;
    if (!host) {
      return false;
    }
    return !isLocalTarget.value;
  });

  const remoteAuthModeValid = computed(
    () => authMode.value === "bearer" || authMode.value === "apiKey" || authMode.value === "both"
  );

  const authValidationError = computed(() => {
    try {
      assertSecureTransport(resolveUrl(""), "http");
      assertSecureTransport(resolveWsUrl(""), "websocket");
    } catch (error) {
      return error instanceof Error ? error.message : "Invalid backend URL.";
    }
    if (isLocalTarget.value && authMode.value === "none") {
      return "";
    }
    if (!remoteAuthModeValid.value) {
      return "Remote backend requires authentication.";
    }
    if ((authMode.value === "bearer" || authMode.value === "both") && !token.value.trim()) {
      return "Bearer token is required for remote backend authentication.";
    }
    if ((authMode.value === "apiKey" || authMode.value === "both") && !apiKey.value.trim()) {
      return "API key is required for remote backend authentication.";
    }
    return "";
  });

  const hasActiveAuthSession = computed(
    () => isAuthenticated.value && authenticatedRequestIdentity.value === requestIdentity.value
  );

  const requiresLogin = computed(() => !hasActiveAuthSession.value);

  const statusLabel = computed(() => {
    if (status.value === "online") {
      return "Online";
    }
    if (status.value === "offline") {
      return "Offline";
    }
    return "Unknown";
  });

  const wsLabel = computed(() => (wsConnections.value > 0 ? "Live" : "Polling"));
  const authLabel = computed(() => {
    if (requiresLogin.value) {
      return "Login required";
    }
    if (authStatus.value === "forbidden") {
      return "Forbidden";
    }
    if (authStatus.value === "unauthenticated") {
      return "Not authenticated";
    }
    return "";
  });

  const setOffline = (message: string) => {
    status.value = "offline";
    statusMessage.value = message;
  };

  const setOnline = () => {
    status.value = "online";
    statusMessage.value = "";
  };

  const setAuthStatus = (next: AuthStatus, message?: string) => {
    authStatus.value = next;
    authMessage.value = message ?? "";
    lastAuthCheckAt.value = Date.now();
    if (next === "unauthenticated") {
      isAuthenticated.value = false;
      authenticatedRequestIdentity.value = "";
    }
  };

  const markAuthenticated = (expectedIdentity = requestIdentity.value): boolean => {
    if (expectedIdentity !== requestIdentity.value) { return false; }
    isAuthenticated.value = true;
    authenticatedRequestIdentity.value = expectedIdentity;
    authStatus.value = "ok";
    authMessage.value = "";
    lastAuthCheckAt.value = Date.now();
    return true;
  };

  const registerWsConnection = () => {
    wsConnections.value += 1;
  };

  const unregisterWsConnection = () => {
    wsConnections.value = Math.max(0, wsConnections.value - 1);
  };

  const persist = (includeSecrets = rememberSecrets.value) => {
    const normalizedBaseUrl = normalizeOrigin(baseUrl.value);
    const normalizedWsBaseUrl = normalizeOrigin(wsBaseUrl.value);
    const persistedWsUrl =
      normalizedWsBaseUrl && normalizedWsBaseUrl !== deriveWsBaseUrl(normalizedBaseUrl) ? normalizedWsBaseUrl : "";
    saveJson(STORAGE_KEY, {
      baseUrl: normalizedBaseUrl,
      wsBaseUrl: persistedWsUrl,
      authMode: authMode.value,
      token: includeSecrets ? token.value : "",
      apiKey: includeSecrets ? apiKey.value : "",
      rememberSecrets: includeSecrets
    });
  };

  const hasValidAuthConfig = (): boolean => !authValidationError.value;

  return {
    rememberSecrets,
    baseUrl,
    wsBaseUrl,
    authMode,
    token,
    apiKey,
    status,
    statusMessage,
    authStatus,
    authMessage,
    isAuthenticated,
    hasActiveAuthSession,
    requestIdentity,
    lastAuthCheckAt,
    resolveUrl,
    resolveWsUrl,
    authHeader,
    baseUrlDisplay,
    isLocalTarget,
    isRemoteTarget,
    authValidationError,
    requiresLogin,
    statusLabel,
    wsLabel,
    authLabel,
    setOffline,
    setOnline,
    setAuthStatus,
    markAuthenticated,
    registerWsConnection,
    unregisterWsConnection,
    persist,
    hasValidAuthConfig
  };
});

registerTransportContextProvider(() => useConnectionStore());
