import { computed, ref } from "vue";
import { useToastStore } from "../stores/toasts";
import { parseUploadedCsvBytes, serializeCsvRows } from "../utils/checklist-csv";

export const useChecklistCsvUpload = () => {
  const toastStore = useToastStore();

  const csvImportFilename = ref("");
  const csvImportBase64 = ref("");
  const csvImportHeaders = ref<string[]>([]);
  const csvImportRows = ref<string[][]>([]);
  const csvImportPreviewRows = computed(() => csvImportRows.value.slice(0, 12));

  const clearCsvUpload = () => {
    csvImportFilename.value = "";
    csvImportBase64.value = "";
    csvImportHeaders.value = [];
    csvImportRows.value = [];
  };

  const prepareCsvUploadPicker = (event: MouseEvent) => {
    const uploadInput = event.currentTarget as HTMLInputElement | null;
    if (!uploadInput) return;
    uploadInput.value = "";
  };

  const handleCsvUpload = async (event: Event) => {
    const target = event.target as HTMLInputElement | null;
    const file = target?.files?.[0];
    if (!file) {
      clearCsvUpload();
      return;
    }
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const parsed = parseUploadedCsvBytes(file.name, bytes);
      csvImportFilename.value = parsed.filename;
      csvImportBase64.value = parsed.base64;
      csvImportHeaders.value = parsed.headers;
      csvImportRows.value = parsed.rows;
      toastStore.push(`Loaded ${file.name}: ${parsed.rows.length} task rows`, "info");
    } catch (error) {
      clearCsvUpload();
      if (error instanceof Error) {
        toastStore.push(`CSV upload failed: ${error.message}`, "warning");
        return;
      }
      toastStore.push("CSV upload failed", "warning");
    }
  };

  const downloadCsvPreview = () => {
    if (!csvImportHeaders.value.length || !csvImportRows.value.length) {
      throw new Error("Upload a CSV file before previewing");
    }
    const csvContent = serializeCsvRows([csvImportHeaders.value, ...csvImportRows.value]);
    const blob = new Blob([csvContent], { type: "text/csv" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = `preview-${csvImportFilename.value || "checklist.csv"}`;
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);
  };

  return {
    csvImportFilename,
    csvImportBase64,
    csvImportHeaders,
    csvImportRows,
    csvImportPreviewRows,
    clearCsvUpload,
    prepareCsvUploadPicker,
    handleCsvUpload,
    downloadCsvPreview
  };
};
