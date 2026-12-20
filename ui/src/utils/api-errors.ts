import { asRecord } from "./records";

export interface HttpErrorLike {
  status?: number;
  body?: unknown;
  message?: string;
}

export interface ApiErrorToast {
  message: string;
  tone: "warning" | "danger";
}

export const extractErrorDetail = (error: HttpErrorLike | undefined): string | undefined => {
  if (!error) {
    return undefined;
  }
  if (typeof error.body === "string" && error.body.trim()) {
    return error.body.trim();
  }
  const payload = asRecord(error.body);
  const detail = payload.detail;
  if (typeof detail === "string" && detail.trim()) {
    return detail.trim();
  }
  return undefined;
};

export const resolveApiErrorToast = (
  error: unknown,
  fallback: string,
  options?: { includeDetail?: boolean }
): ApiErrorToast => {
  const apiError = error as HttpErrorLike | undefined;
  if (apiError?.status === 401) {
    return { message: "Authentication required. Check your credentials.", tone: "warning" };
  }
  if (apiError?.status === 403) {
    return { message: "Forbidden. Your account lacks permission for this action.", tone: "warning" };
  }
  if (options?.includeDetail) {
    if (error instanceof Error && apiError?.status === undefined) {
      return { message: `${fallback}: ${error.message}`, tone: "warning" };
    }
    const detail = extractErrorDetail(apiError);
    return { message: detail ? `${fallback}: ${detail}` : fallback, tone: "danger" };
  }
  return { message: fallback, tone: "danger" };
};
