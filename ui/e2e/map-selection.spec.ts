import { expect, test } from "@playwright/test";

const style = { version: 8, sources: {}, layers: [{ id: "background", type: "background", paint: { "background-color": "#202a30" } }] };

// Real clicks: the bar was once drawn under the map toolbar, which only a laid-out page shows.
for (const viewport of [{ width: 1400, height: 900 }, { width: 390, height: 844 }]) {
  test(`several selected events can be deleted at ${viewport.width}px`, async ({ page }) => {
    await page.setViewportSize(viewport);
    let events = [-63.004, -62.996].map((longitude, index) => ({ entry_uid: `ev${index}`, content: `Event ${index}`, latitude: 45, longitude }));
    await page.route(/^https:\/\//, (route) => route.fulfill({ json: style }));
    await page.route("http://127.0.0.1:18088/**", (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path.startsWith("/api/r3akt/log-entries")) {
        if (route.request().method() === "DELETE") events = events.filter((event) => !path.endsWith(`/${event.entry_uid}`));
        return route.fulfill({ json: events });
      }
      return route.fulfill({ json: path === "/Status" ? { status: "ok" } : [] });
    });
    await page.addInitScript(() => {
      localStorage.setItem("rth-ui-connection", JSON.stringify({ baseUrl: "http://127.0.0.1:18088", authMode: "apiKey", apiKey: "disposable-fixture", rememberSecrets: true }));
      localStorage.setItem("rth-ui-map-settings", JSON.stringify({ mapView: { lat: 45, lon: -63, zoom: 13 } }));
    });
    page.on("dialog", (dialog) => dialog.accept());
    await page.goto("/webmap");
    await expect(page.locator(".map-event-legend")).toBeVisible();
    await page.getByRole("button", { name: "Select", exact: false }).first().click();

    const bar = page.getByRole("toolbar", { name: "Map selection" });
    const map = (await page.locator(".maplibregl-canvas").boundingBox())!;
    const middle = { x: map.x + map.width / 2, y: map.y + map.height / 2 };
    // The event layer is drawn shortly after the legend, so drag again until it is there.
    await expect(async () => {
      await page.mouse.move(middle.x - 130, middle.y - 80);
      await page.mouse.down();
      await page.mouse.move(middle.x + 130, middle.y + 80, { steps: 4 });
      await page.mouse.up();
      await expect(bar).toContainText("2 events selected", { timeout: 500 });
    }).toPass({ timeout: 10_000 });

    await bar.getByRole("button", { name: "Delete" }).click({ timeout: 3000 });
    await expect.poll(() => events.length).toBe(0);
    await expect(bar).toContainText("Nothing selected");
  });
}
