export type TransportAuthStatus = "ok" | "unauthenticated" | "forbidden";

export interface TransportContext {
  readonly requestIdentity: string;
  readonly authMode: string;
  readonly token: string;
  readonly apiKey: string;
  readonly authHeader: string;
  readonly isRemoteTarget: boolean;
  readonly authValidationError: string;
  readonly hasActiveAuthSession: boolean;
  resolveUrl(path: string): string;
  resolveWsUrl(path: string): string;
  hasValidAuthConfig(): boolean;
  setOnline(): void;
  setOffline(message?: string): void;
  setAuthStatus(status: TransportAuthStatus, message?: string): void;
  registerWsConnection(): void;
  unregisterWsConnection(): void;
}

type TransportContextProvider = () => TransportContext;

let activeProvider: TransportContextProvider | null = null;

export const registerTransportContextProvider = (provider: TransportContextProvider): void => {
  activeProvider = provider;
};

export const getTransportContext = (): TransportContext => {
  if (!activeProvider) {
    throw new Error("TransportContext provider has not been registered.");
  }
  return activeProvider();
};
