import { expect, test, type Page } from "@playwright/test";

const PORTRAIT = { width: 412, height: 915 };
const LANDSCAPE = { width: 915, height: 412 };
const menu = (page: Page) => page.locator("aside.cui-nav");
const width = async (page: Page, selector: string) =>
  page.locator(selector).evaluate((element) => Math.round(element.getBoundingClientRect().width));

test.use({ viewport: PORTRAIT });

test("the menu starts closed on a small screen and opens over the page", async ({ page }, info) => {
  await page.goto("/connect");
  const toggle = page.getByRole("button", { name: "Expand navigation" });
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByRole("button", { name: /pin navigation/i })).toHaveCount(0);
  const before = await width(page, "main");
  expect(before).toBe(PORTRAIT.width - 80);
  await page.screenshot({ path: info.outputPath("menu-closed.png") });

  await toggle.click();
  await expect(page.getByText("Checklists", { exact: true })).toBeVisible();
  await expect.poll(() => width(page, "aside.cui-nav")).toBe(256);
  expect(await width(page, "main")).toBe(before);
  await page.screenshot({ path: info.outputPath("menu-open.png") });

  // A page is picked.
  await menu(page).getByRole("link", { name: "Connect" }).click();
  await expect(toggle).toBeVisible();
  // A tap beside the menu.
  await toggle.click();
  await page.mouse.click(380, 600);
  await expect(toggle).toBeVisible();
  await expect.poll(() => width(page, "aside.cui-nav")).toBe(80);
});

test("the keyboard opens and leaves the menu", async ({ page }) => {
  await page.goto("/connect");
  const toggle = page.getByRole("button", { name: "Expand navigation" });
  await toggle.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Collapse navigation" })).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Tab");
  await expect(menu(page).getByRole("link", { name: "Home" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(toggle).toBeFocused();

  await page.keyboard.press("Enter");
  await menu(page).getByRole("link", { name: "About" }).focus();
  await page.keyboard.press("Tab");
  await expect(toggle).toBeVisible();
  await expect(menu(page).locator(":focus")).toHaveCount(0);
});

test("turning the device keeps the choice made on a wide screen", async ({ page }) => {
  await page.setViewportSize(LANDSCAPE);
  await page.goto("/connect");
  await expect(page.getByRole("button", { name: "Unpin navigation" })).toBeVisible();
  await page.setViewportSize(PORTRAIT);
  await page.getByRole("button", { name: "Expand navigation" }).click();
  await page.setViewportSize(LANDSCAPE);
  await expect(page.getByRole("button", { name: "Unpin navigation" })).toBeVisible();
  await expect.poll(() => width(page, "aside.cui-nav")).toBe(256);

  await page.getByRole("button", { name: "Collapse navigation" }).click();
  await page.setViewportSize(PORTRAIT);
  await page.setViewportSize(LANDSCAPE);
  await page.reload();
  await expect(page.getByRole("button", { name: "Expand navigation" })).toBeVisible();
});
