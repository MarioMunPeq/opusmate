import { defineConfig, devices } from "@playwright/test";
const port = process.env.OPUSMATE_TEST_PORT ?? "1433";
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: "./e2e",
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  reporter: "list",
  use: {
    baseURL,
    trace: "retain-on-failure",
    ...(process.env.OPUSMATE_TEST_CHANNEL === "chrome" ? { channel: "chrome" as const } : {}),
    ...devices["Desktop Chrome"],
  },
  webServer: {
    command: `node ./node_modules/vite/bin/vite.js --host 127.0.0.1 --port ${port} --strictPort`,
    url: baseURL,
    reuseExistingServer: true,
    timeout: 30_000,
  },
});
