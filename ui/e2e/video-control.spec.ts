import { expect, test, type Page, type TestInfo } from "@playwright/test";

const YELLOW = "d6b6e188b910d6bdd24d04b7a7ec5444";
interface Stream { streamId: string; name: string; device: string | null; live: boolean; stopped: boolean; media: object | null }

/** Stands in for the hub, which RCH's own tests drive against a video server. */
class Hub {
  settings = { apiUrl: "", webrtcUrl: "", publishUrl: "" };
  streams: Stream[] = [];
  revoked: string[] = [];

  async open(page: Page) {
    await page.route("**/*", async (route) => {
      const request = route.request();
      const { pathname } = new URL(request.url());
      const json = this.answer(request.method(), pathname, () => request.postDataJSON() as Record<string, string>);
      if (json === undefined) { await route.fallback(); }
      else if (json === null) { await route.fulfill({ status: 204 }); }
      else { await route.fulfill({ json }); }
    });
    await page.goto("/files");
    await page.getByRole("combobox", { name: "Auth Mode" }).selectOption("none");
    await page.getByRole("button", { name: "Log in", exact: true }).click();
    await expect(page).toHaveURL(/\/files$/);
    await page.locator(".panel-tabs").getByRole("button", { name: "Video control" }).click();
  }

  private answer(method: string, path: string, body: () => Record<string, string>): unknown {
    const fixed: Record<string, unknown> = {
      "/api/v1/app/info": { name: "Video fixture", version: "test" },
      "/api/r3akt/setup/status": { setup_required: false },
      "/Status": { status: "ok" }, "/File": [], "/Image": [],
      "/api/r3akt/teams": [{ uid: YELLOW, color: "YELLOW" }],
      "/api/r3akt/team-members": [{ uid: "ana", callsign: "Ana", team_uid: YELLOW }]
    };
    if (path in fixed) { return fixed[path]; }
    if (path === "/api/r3akt/rights/grants") {
      if (method === "GET") { return this.revoked.map((id) => ({ subject_type: "team_member", subject_id: id, granted: false })); }
      this.revoked = method === "DELETE" ? [body().subject_id] : [];
      return {};
    }
    if (path === "/Video/Server/Test") { return { version: "v1.23.0", problems: [] }; }
    if (path === "/Video/Server") {
      if (method === "PUT") { Object.assign(this.settings, body()); }
      return { settings: this.settings, fixed: [], canSave: true };
    }
    const [, area, , id, action] = path.split("/");
    if (area !== "Video") { return undefined; }
    if (method === "GET") {
      const on = Boolean(this.settings.apiUrl);
      return { enabled: on, playback: on, maxStreams: 32, server: on ? { reachable: true, version: "v1.23.0" } : null,
        items: on ? this.streams.map((stream) => ({ ...stream, teamColor: "YELLOW", operatorName: "Ana", startedAt: stream.live ? 1798081951 : null })) : [] };
    }
    if (!id) {
      const { name, device } = body();
      const streamId = `000000000000000${this.streams.length}`;
      this.streams.push({ streamId, name, device, live: false, stopped: false, media: null });
      return { streamId, publish: { url: `rtmp://video.example.org:1935/r3v-${streamId}?user=rch&pass=0123456789abcdef0123456789abcdef`, path: "p", user: "rch", key: "k" } };
    }
    if (method === "DELETE") { this.streams = this.streams.filter((stream) => stream.streamId !== id); return null; }
    this.streams.filter((stream) => stream.streamId === id)
      .forEach((stream) => { Object.assign(stream, { stopped: action === "Stop", live: false, media: null }); });
    return null;
  }

  send(name: string) {
    const media = { viewers: 2, bitrate: 2_100_000, codec: "H264", width: 1280, height: 720, recording: false };
    this.streams.filter((stream) => stream.name === name).forEach((stream) => { Object.assign(stream, { live: true, media }); });
  }
}

const picture = async (page: Page, info: TestInfo, name: string) => {
  await page.screenshot({ path: info.outputPath(`${name}.png`), fullPage: true });
  const wrong = await page.evaluate(() => [
    ...(document.documentElement.scrollWidth > window.innerWidth ? ["the page scrolls sideways"] : []),
    ...[...document.querySelectorAll(".video-control *")].filter((element) => {
      const { left, right, width } = element.getBoundingClientRect();
      return width > 1 && (left < 0 || right > window.innerWidth + 1);
    }).map((element) => `outside: ${element.className}`),
    ...[...document.querySelectorAll(".video-control .cui-btn")]
      .filter((element) => element.getBoundingClientRect().height < 44)
      .map((element) => `too small: ${element.textContent}`)
  ]);
  expect(wrong, name).toEqual([]);
};

test("the operator sets up a server, and adds, stops, starts and removes a video", async ({ page }, info) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  const hub = new Hub();
  await hub.open(page);
  const control = page.getByRole("region", { name: "Video control" });
  await expect(control.getByText("Not set up")).toBeVisible();
  await control.getByLabel("API address").fill("http://127.0.0.1:9997");
  await control.getByRole("button", { name: "Test" }).click();
  await expect(control.getByText("MediaMTX v1.23.0 answers and is set up for this hub.")).toBeVisible();
  await picture(page, info, "control-setup");
  await control.getByRole("button", { name: "Save" }).click();
  await expect(control.getByText("No videos yet")).toBeVisible();

  for (const name of ["Drone 1", "Binox north", "Night watch"]) {
    await control.getByRole("button", { name: "Add video" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Name").fill(name);
    await dialog.getByLabel("Team that hears of it").selectOption({ label: "Yellow team" });
    await dialog.getByLabel("Device").selectOption({ label: "Drone" });
    await dialog.getByLabel("Operator").selectOption({ label: "Ana" });
    if (name === "Drone 1") { await picture(page, info, "control-add"); }
    await dialog.getByRole("button", { name: "Add video" }).click();
    await expect(dialog.getByLabel("Address for the device")).toHaveValue(/^rtmp:.*pass=/);
    if (name === "Drone 1") { await picture(page, info, "control-address"); }
    await dialog.getByRole("button", { name: "Done" }).click();
  }
  hub.send("Drone 1");
  hub.send("Binox north");
  const drone = control.getByRole("listitem", { name: "Drone 1" });
  await expect(drone.getByText("Live", { exact: true })).toBeVisible();
  await expect(control.locator("dd").first()).toHaveText("2 of 3");
  await control.getByRole("button", { name: "Stop Binox north" }).click();
  await expect(control.locator("dd").first()).toHaveText("1 of 3");
  await expect(control.getByRole("button", { name: "Start Binox north" })).toBeVisible();

  const rights = control.getByRole("form", { name: "Videos from REM" });
  await expect(rights.getByText("Nobody is revoked.")).toBeVisible();
  await rights.getByLabel("Person or device").selectOption({ label: "Ana · Yellow team" });
  await rights.getByRole("button", { name: "Revoke" }).click();
  await expect(rights.getByRole("button", { name: "Allow again for Ana · Yellow team" })).toBeVisible();

  for (const [width, height] of [[1600, 1000], [1280, 800], [768, 1024], [390, 844]]) {
    await page.setViewportSize({ width, height });
    const menu = page.getByRole("button", { name: "Collapse navigation" });
    if (width === 390 && await menu.isVisible()) { await menu.click(); }
    await page.waitForTimeout(400);
    await picture(page, info, `control-${width}`);
  }
  await rights.getByRole("button", { name: "Allow again for Ana · Yellow team" }).click();
  await expect(rights.getByText("Nobody is revoked.")).toBeVisible();
  await control.getByRole("button", { name: "Remove Night watch" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Remove", exact: true }).click();
  await expect(control.getByRole("listitem", { name: "Night watch" })).toHaveCount(0);
});
