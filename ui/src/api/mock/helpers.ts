export const nowIso = (): string => new Date().toISOString();

export const jsonResponse = (payload: unknown, status = 200): Response =>
  new Response(JSON.stringify(payload), {
    status,
    headers: { "Content-Type": "application/json" }
  });

export const textResponse = (payload: string, status = 200, contentType = "text/plain"): Response =>
  new Response(payload, {
    status,
    headers: { "Content-Type": contentType }
  });

export const parseBody = async (body: unknown): Promise<unknown> => {
  if (body === undefined || body === null) {
    return undefined;
  }
  if (typeof body === "string") {
    try {
      return JSON.parse(body);
    } catch {
      return body;
    }
  }
  return body;
};
