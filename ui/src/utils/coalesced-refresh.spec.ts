import { describe, expect, it } from "vitest";
import { createCoalescedRefresh } from "./coalesced-refresh";

const deferred = () => {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => {
    resolve = done;
  });
  return { promise, resolve };
};

describe("createCoalescedRefresh", () => {
  it("collapses requests made during a run into one follow-up run", async () => {
    const gates = [deferred(), deferred()];
    let calls = 0;
    const request = createCoalescedRefresh(() => gates[calls++].promise);

    const first = request();
    void request();
    void request();
    expect(calls).toBe(1);

    gates[0].resolve();
    await Promise.resolve();
    await Promise.resolve();
    expect(calls).toBe(2);

    gates[1].resolve();
    await first;
    expect(calls).toBe(2);
  });

  it("runs again for a request after the previous run finished", async () => {
    let calls = 0;
    const request = createCoalescedRefresh(async () => {
      calls += 1;
    });
    await request();
    await request();
    expect(calls).toBe(2);
  });

  it("releases the guard when a run fails", async () => {
    let calls = 0;
    const request = createCoalescedRefresh(async () => {
      calls += 1;
      if (calls === 1) {
        throw new Error("offline");
      }
    });
    await expect(request()).rejects.toThrow("offline");
    await request();
    expect(calls).toBe(2);
  });
});
