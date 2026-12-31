import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './tests',
  forbidOnly: !!process.env.CI,
  use: { baseURL: 'http://127.0.0.1:4331/nsh-setup/', screenshot: 'only-on-failure', trace: 'retain-on-failure' },
  webServer: { command: 'bun scripts/preview.mjs', url: 'http://127.0.0.1:4331/nsh-setup/', reuseExistingServer: !process.env.CI },
});
