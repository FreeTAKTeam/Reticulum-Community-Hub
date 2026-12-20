import { useToastStore } from "../stores/toasts";
import { resolveApiErrorToast } from "../utils/api-errors";

export const useApiErrorToast = (options?: { includeDetail?: boolean }) => {
  const toastStore = useToastStore();
  const handleApiError = (error: unknown, fallback: string) => {
    const { message, tone } = resolveApiErrorToast(error, fallback, options);
    toastStore.push(message, tone);
  };
  return { handleApiError };
};
