import { describe, expect, it } from "vitest";
import { asRecord, isRecord, toStringList } from "./records";
import { queryFlag, queryText } from "./route-query";
import { extractErrorDetail, resolveApiErrorToast } from "./api-errors";

describe("records utilities", () => {
  it("guards and normalizes plain object records", () => {
    expect(isRecord({ a: 1 })).toBe(true);
    expect(isRecord(null)).toBe(false);
    expect(isRecord([])).toBe(false);
    expect(isRecord("text")).toBe(false);
    expect(asRecord({ ok: true })).toEqual({ ok: true });
    expect(asRecord(undefined)).toEqual({});
  });

  it("extracts trimmed non-empty string lists", () => {
    expect(toStringList([" a ", "", null, 42, "b"])).toEqual(["a", "42", "b"]);
    expect(toStringList("not-an-array")).toEqual([]);
  });
});

describe("route-query utilities", () => {
  it("normalizes single and array query values", () => {
    expect(queryText("  abc  ")).toBe("abc");
    expect(queryText([" first ", "second"])).toBe("first");
    expect(queryText(undefined)).toBe("");
    expect(queryFlag("true")).toBe(true);
    expect(queryFlag(["1"])).toBe(true);
    expect(queryFlag("yes")).toBe(true);
    expect(queryFlag("0")).toBe(false);
  });
});

describe("api-errors utilities", () => {
  it("extracts detail from string or object body", () => {
    expect(extractErrorDetail({ body: " Bad request " })).toBe("Bad request");
    expect(extractErrorDetail({ body: { detail: " Missing uid " } })).toBe("Missing uid");
    expect(extractErrorDetail({ body: {} })).toBeUndefined();
  });

  it("maps 401, 403, network errors, and fallback messages", () => {
    expect(resolveApiErrorToast({ status: 401 }, "Fallback")).toEqual({
      message: "Authentication required. Check your credentials.",
      tone: "warning"
    });
    expect(resolveApiErrorToast({ status: 403 }, "Fallback")).toEqual({
      message: "Forbidden. Your account lacks permission for this action.",
      tone: "warning"
    });
    expect(resolveApiErrorToast({ status: 500, body: { detail: "boom" } }, "Save failed")).toEqual({
      message: "Save failed",
      tone: "danger"
    });
    expect(
      resolveApiErrorToast({ status: 500, body: { detail: "boom" } }, "Save failed", { includeDetail: true })
    ).toEqual({
      message: "Save failed: boom",
      tone: "danger"
    });
    expect(
      resolveApiErrorToast(new Error("offline"), "Save failed", { includeDetail: true })
    ).toEqual({
      message: "Save failed: offline",
      tone: "warning"
    });
  });
});
