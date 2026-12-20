export interface ParsedCsvUpload {
  filename: string;
  base64: string;
  headers: string[];
  rows: string[][];
}

export const isCsvFilename = (filename: string): boolean => {
  const normalized = String(filename ?? "").toLowerCase();
  return normalized.endsWith(".csv") || normalized.endsWith(".cvf");
};

export const parseCsvRows = (payload: string): string[][] => {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;

  for (let index = 0; index < payload.length; index += 1) {
    const char = payload[index];
    if (inQuotes) {
      if (char === "\"") {
        if (payload[index + 1] === "\"") {
          cell += "\"";
          index += 1;
        } else {
          inQuotes = false;
        }
      } else {
        cell += char;
      }
      continue;
    }

    if (char === "\"") {
      inQuotes = true;
      continue;
    }
    if (char === ",") {
      row.push(cell);
      cell = "";
      continue;
    }
    if (char === "\n" || char === "\r") {
      if (char === "\r" && payload[index + 1] === "\n") {
        index += 1;
      }
      row.push(cell);
      rows.push(row);
      row = [];
      cell = "";
      continue;
    }
    cell += char;
  }

  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    rows.push(row);
  }
  return rows;
};

export const normalizeCsvRows = (rows: string[][]): string[][] => {
  return rows
    .map((row, rowIndex) =>
      row.map((cell, columnIndex) => {
        const cleanCell = rowIndex === 0 && columnIndex === 0 ? cell.replace(/^\uFEFF/, "") : cell;
        return cleanCell.trim();
      })
    )
    .filter((row) => row.some((cell) => cell.length > 0));
};

export const uint8ArrayToBase64 = (bytes: Uint8Array): string => {
  const chunkSize = 0x8000;
  let binary = "";
  for (let index = 0; index < bytes.length; index += chunkSize) {
    const chunk = bytes.subarray(index, index + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
};

export const escapeCsvCell = (value: string): string => {
  if (/[",\r\n]/.test(value)) {
    return `"${value.replace(/"/g, "\"\"")}"`;
  }
  return value;
};

export const serializeCsvRows = (rows: string[][]): string => {
  return rows.map((row) => row.map((cell) => escapeCsvCell(String(cell ?? ""))).join(",")).join("\n");
};

export const parseUploadedCsvBytes = (filename: string, bytes: Uint8Array): ParsedCsvUpload => {
  if (!isCsvFilename(filename)) {
    throw new Error("Select a file with .csv extension");
  }
  const text = new TextDecoder("utf-8").decode(bytes);
  const parsedRows = normalizeCsvRows(parseCsvRows(text));
  if (parsedRows.length < 2) {
    throw new Error("CSV must include a header row and at least one task row");
  }
  const headerRow = parsedRows[0];
  const taskRows = parsedRows.slice(1);
  const maxColumns = taskRows.reduce((max, row) => Math.max(max, row.length), headerRow.length);
  if (maxColumns <= 0) {
    throw new Error("CSV header row is empty");
  }
  const headers = Array.from({ length: maxColumns }, (_, index) => {
    const value = String(headerRow[index] ?? "").trim();
    return value || `Column ${index + 1}`;
  });
  const normalizedTaskRows = taskRows.map((row) =>
    headers.map((_, columnIndex) => String(row[columnIndex] ?? "").trim())
  );
  return {
    filename,
    base64: uint8ArrayToBase64(bytes),
    headers,
    rows: normalizedTaskRows
  };
};
