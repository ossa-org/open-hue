import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  outputDir: "../test-results",
  timeout: 300_000,
  workers: 1,
  forbidOnly: Boolean(process.env.CI),
  reporter: "list",
  expect: { timeout: 20_000 },
  use: {
    browserName: "chromium",
    channel: process.env.E2E_CHANNEL,
    ignoreHTTPSErrors: true,
    locale: "en-GB",
    viewport: { width: 1280, height: 800 },
    actionTimeout: 20_000,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    launchOptions: { args: ["--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] },
  },
});
