import { expect, test, type Page, type TestInfo } from "@playwright/test";
import { VideoServer, type Scene } from "./fixtures/video-server";

// Chrome and not Playwright's Chromium, which has no H.264.
test.use({ channel: "chrome", viewport: { width: 1600, height: 1000 } });
test.skip(!process.env.MEDIAMTX, "Set MEDIAMTX to a MediaMTX 1.23 program");

const streams: [string, Scene, string, string][] = [
  ["Drone 1", "drone", "Ana", "YELLOW"],
  ["Binox north", "binox", "Lena", "YELLOW"],
  ["Night watch", "nightVision", "Sofia", "RED"],
  ["Drone 2", "drone", "Marc", "RED"],
  ["Binox ridge", "binox", "Tom", "DARK_BLUE"],
  ["Drone 3", "drone", "Ivo", "DARK_BLUE"],
  ["Night gate", "nightVision", "Paul", "RED"],
  ["Drone 4", "drone", "Mia", "YELLOW"],
  ["Binox west", "binox", "Noor", "DARK_BLUE"]
];

const server = new VideoServer();
test.beforeAll(async () => { await server.start(process.env.MEDIAMTX ?? ""); });
test.afterAll(() => { server.stop(); });

/** Stands in for the hub: it lists what MediaMTX has and passes offers on. */
const openWall = async (page: Page, calls: { started: number; ended: number }) => {
  await page.route("**/*", async (route) => {
    const request = route.request();
    const { pathname } = new URL(request.url());
    const [, area, , id, action, session] = pathname.split("/");
    if (pathname === "/api/v1/app/info") { await route.fulfill({ json: { name: "Video fixture", version: "test" } }); }
    else if (pathname === "/api/r3akt/setup/status") { await route.fulfill({ json: { setup_required: false } }); }
    else if (pathname === "/Status") { await route.fulfill({ json: { status: "ok" } }); }
    else if (pathname === "/File" || pathname === "/Image") { await route.fulfill({ json: [] }); }
    else if (area === "Video" && action && request.method() === "POST") {
      const response = await server.play(id, (request.postDataJSON() as { offer: string }).offer);
      const answer = await response.text();
      if (response.status !== 201) { await route.fulfill({ status: response.status === 404 ? 409 : 422, json: { detail: answer } }); return; }
      calls.started += 1;
      await route.fulfill({ status: 201, json: { session: response.headers.get("location")?.split("/").pop(), answer } });
    } else if (area === "Video" && action) {
      calls.ended += 1;
      await server.end(id, session);
      await route.fulfill({ status: 204 });
    } else if (area === "Video") {
      const live = await server.live();
      await route.fulfill({ json: {
        enabled: true, playback: true, server: { reachable: true },
        items: streams.map(([name, device, operatorName, teamColor], index) => ({
          streamId: String(index), name, device, operatorName, teamColor, live: live.has(String(index)), startedAt: 1798081951
        }))
      } });
    } else { await route.fallback(); }
  });
  await page.goto("/files");
  await page.getByRole("combobox", { name: "Auth Mode" }).selectOption("none");
  await page.getByRole("button", { name: "Log in", exact: true }).click();
  await expect(page).toHaveURL(/\/files$/);
  await page.getByRole("button", { name: "Videos", exact: true }).first().click();
};

const wallOf = (page: Page) => page.getByRole("region", { name: "Video wall" });
const tile = (page: Page, name: string) => wallOf(page).getByRole("article", { name: `Video ${name}`, exact: true });
/** Every tile shows new pictures now, by its own measure. */
const expectPlaying = async (page: Page, count: number) => {
  await expect(wallOf(page).getByText("Live", { exact: true })).toHaveCount(count, { timeout: 30000 });
  await expect(wallOf(page).getByText(/ [1-9]\d* fps/)).toHaveCount(count, { timeout: 30000 });
};
const picture = async (page: Page, info: TestInfo, name: string) => {
  await page.screenshot({ path: info.outputPath(`${name}.png`) });
  const hidden = await page.evaluate(() => [...document.querySelectorAll(".video-tile, .wall-waiting")]
    .filter((element) => element.getBoundingClientRect().bottom > window.innerHeight)
    .map((element) => element.className));
  expect(hidden, `${name} fits the window`).toEqual([]);
  expect(await page.evaluate(() => window.scrollY), `${name} does not scroll`).toBe(0);
  console.log(name, await wallOf(page).getByText(/fps/).allInnerTexts());
};

test("the wall plays what MediaMTX has, from one video to nine", async ({ page }, info) => {
  test.setTimeout(240000);
  const calls = { started: 0, ended: 0 };
  await openWall(page, calls);
  await expect(wallOf(page).getByText("No video is live")).toBeVisible();
  let sending = 0;
  for (const count of [1, 2, 3, 5]) {
    for (; sending < count; sending += 1) { await server.send(page, String(sending), streams[sending][1]); }
    await expectPlaying(page, count);
    await picture(page, info, `wall-${count}`);
    if (count === 2) {
      const [left, right] = await page.locator(".video-tile").evaluateAll((elements) =>
        elements.map((element) => element.getBoundingClientRect().top));
      expect(left, "two videos stand side by side").toBe(right);
    }
  }
  // Nobody was connected twice while others came.
  expect(calls).toEqual({ started: 5, ended: 0 });

  await test.step("one video is maximized and put back without a new connection", async () => {
    const binox = tile(page, "Binox north");
    await binox.getByRole("button", { name: "Maximize" }).focus();
    await page.keyboard.press("Enter");
    await expect(tile(page, "Drone 1")).toBeHidden();
    await expect(binox.getByText("Binoculars · Lena · Yellow team")).toBeVisible();
    await page.waitForTimeout(4000);
    await expect(binox.getByText("Live", { exact: true })).toBeVisible();
    await picture(page, info, "wall-maximized");
    await page.keyboard.press("Escape");
    await expect(tile(page, "Drone 1")).toBeVisible();
    await expect(wallOf(page).getByText("Live", { exact: true })).toHaveCount(5);
    await binox.locator("video").dblclick();
    await expect(tile(page, "Drone 1")).toBeHidden();
    await binox.getByRole("button", { name: "Back to all" }).click();
    expect(calls).toEqual({ started: 5, ended: 0 });
  });

  await test.step("a maximized video that ends gives way to the others", async () => {
    await tile(page, "Drone 1").getByRole("button", { name: "Maximize" }).click();
    await server.drop(page, "0");
    await expect(wallOf(page).getByText("Drone 1 ended")).toBeVisible({ timeout: 30000 });
    await expect(wallOf(page).getByText("4 live")).toBeVisible();
    await expectPlaying(page, 4);
    expect(calls.started).toBe(5);
  });

  await test.step("a phone shows them one below the other", async () => {
    await page.getByRole("button", { name: "Collapse navigation" }).click();
    await page.setViewportSize({ width: 412, height: 915 });
    await page.waitForTimeout(1000);
    const tiles = await page.locator(".video-tile").evaluateAll((elements) => elements.map((element) => {
      const { left, right } = element.getBoundingClientRect();
      return { left, right, inside: right <= window.innerWidth };
    }));
    await page.screenshot({ path: info.outputPath("wall-phone.png") });
    expect(tiles).toEqual(Array(4).fill({ ...tiles[0], inside: true }));
    console.log("phone", tiles[0]);
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.getByRole("button", { name: "Expand navigation" }).click();
  });

  await test.step("it comes back, and nine play together", async () => {
    await server.send(page, "0", "drone");
    for (; sending < 9; sending += 1) { await server.send(page, String(sending), streams[sending][1]); }
    await expectPlaying(page, 9);
    await picture(page, info, "wall-9");
  });

  await page.getByRole("button", { name: "Images", exact: true }).first().click();
  await expect.poll(() => calls.ended).toBe(calls.started);
});
