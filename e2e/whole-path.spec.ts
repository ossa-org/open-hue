import type { Page } from "@playwright/test";
import { expect, test } from "./home";

const PLUGIN_MEMORY_MIB = 24;

test.afterEach(async ({ home }, about) => {
  if (about.status !== about.expectedStatus) {
    await about.attach("portal.log", { body: home.portalLog() });
  }
});

/** Nobody's own bridge takes part: the search of the page finds none, and the address is typed in. */
async function findNothing(page: Page) {
  await page.route(/\/api\/bridges$/, (route) =>
    route.request().method() === "GET" ? route.fulfill({ json: [] }) : route.continue(),
  );
}

async function addWidget(page: Page, offer: string, room: string, size?: string) {
  await page.getByRole("button", { name: "Add widget", exact: true }).first().click();
  await page.locator(".offers").getByText(offer, { exact: true }).click();
  const sheet = page.getByRole("dialog");
  await sheet.locator("select").first().selectOption({ label: room });
  if (size) {
    await sheet.getByRole("button", { name: size, exact: true }).click();
  }
  await sheet.getByRole("button", { name: "Add", exact: true }).click();
  await expect(sheet).toHaveCount(0);
}

test("from an empty home to a room lit from the dashboard", async ({ page, home }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await findNothing(page);
  const hue = page.frameLocator("iframe");
  const bedroom = hue.locator(".room", { hasText: "Bedroom" });

  await test.step("the first person makes an account", async () => {
    await page.goto(home.address);
    await page.locator("input[name=username]").fill("Ala");
    await page.locator("input[type=password]").fill("correct horse battery");
    await page.locator("button[type=submit]").click();
    await page.getByRole("complementary", { name: "Safety" }).getByRole("button").last().click();
  });

  await test.step("the plugin is installed from a file", async () => {
    await page.goto(`${home.address}/settings/plugins`);
    await page.locator("input[type=file]").first().setInputFiles(home.package);
    await page.getByRole("button", { name: "Install", exact: true }).click();
    await expect(page.getByText("Running").first()).toBeVisible();
  });

  await test.step("the bridge is paired by its address", async () => {
    await page.goto(`${home.address}/open/open-hue`);
    await hue.getByRole("button", { name: "Add a bridge" }).click();
    await expect(hue.getByRole("heading", { name: "No bridge found" })).toBeVisible();
    await hue.getByRole("textbox", { name: "Address of the bridge" }).fill(home.bridgeAddress);
    await hue.getByRole("button", { name: "Connect" }).click();
    await expect(hue.getByRole("dialog")).toHaveCount(0);
    await expect(bedroom).toContainText("Off");
    await expect(hue.getByText("Connected")).toBeVisible();
  });

  await test.step("a room is lit, dimmed and colored", async () => {
    await bedroom.getByRole("button", { name: "On or off" }).click();
    await expect(bedroom).toContainText("2 of 2 on");
    await hue.locator(".room", { hasText: "Living room" }).getByRole("button", { name: "Living room" }).click();
    await hue.locator(".light", { hasText: "Sofa" }).getByRole("button", { name: /Sofa.+%/ }).click();
    await hue.getByRole("slider", { name: "Brightness" }).fill("30");
    await expect(hue.locator(".bar")).toContainText("30%");
    await hue.getByRole("slider", { name: "Color" }).fill("240");
    await expect(hue.getByRole("slider", { name: "Saturation" })).toBeVisible();
  });

  await test.step("the widgets of a room work on the dashboard", async () => {
    await page.getByRole("link", { name: "Open Home" }).click();
    await page.getByRole("button", { name: "New dashboard" }).click();
    await page.getByRole("dialog").getByLabel("Name").fill("Lights");
    await page.getByRole("button", { name: "Create" }).click();
    await addWidget(page, "Room", "Bedroom", "Small");
    await addWidget(page, "Room", "Living room", "Wide");
    await addWidget(page, "Scenes", "Living room");
    await addWidget(page, "Room", "Living room", "Large");
    await page.getByRole("button", { name: "Done" }).click();
    const faces = page.locator(".board > .widget");
    await expect(faces).toHaveCount(4);

    const small = faces.nth(0).frameLocator("iframe").getByRole("button", { name: "Bedroom" });
    await expect(small).toHaveAttribute("aria-pressed", "true");
    await small.click();
    await expect(small).toHaveAttribute("aria-pressed", "false");

    const night = faces.nth(2).frameLocator("iframe").getByRole("button", { name: "Night" });
    await night.click();
    await expect(night).toHaveAttribute("aria-pressed", "true");
    const large = faces.nth(3).frameLocator("iframe");
    await expect(large.getByRole("button", { name: "Night" })).toHaveAttribute("aria-pressed", "true");
    await page.screenshot({ path: test.info().outputPath("dashboard.png") });
  });

  await test.step("everything is still there after a restart", async () => {
    await home.restartPortal();
    await expect(async () => {
      await page.goto(`${home.address}/open/open-hue`);
      await expect(hue.getByText("Connected")).toBeVisible({ timeout: 5_000 });
    }).toPass({ timeout: 60_000 });
    await expect(bedroom).toContainText("Off");
  });

  await test.step("nothing broke on the way, and little memory is held", async () => {
    expect(errors).toEqual([]);
    const memory = home.memoryOf("bin/open-hue-plugin");
    console.log(`the plugin holds ${memory.toFixed(1)} MiB`);
    expect(memory).toBeLessThan(PLUGIN_MEMORY_MIB);
  });
});
