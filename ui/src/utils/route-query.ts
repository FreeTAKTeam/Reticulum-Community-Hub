export const queryText = (value: unknown): string => {
  if (Array.isArray(value)) {
    return String(value[0] ?? "").trim();
  }
  return String(value ?? "").trim();
};

export const queryFlag = (value: unknown): boolean => {
  const token = queryText(value).toLowerCase();
  return token === "1" || token === "true" || token === "yes";
};
