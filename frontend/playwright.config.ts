import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  fullyParallel: false,
  retries: 0,
  reporter: [['list'], ['html', { open: 'never', outputFolder: '../evidence/playwright-report' }]],
  use: { baseURL: 'http://127.0.0.1:8080', trace: 'retain-on-failure' },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
    { name: 'mobile', use: { ...devices['iPhone 13'], browserName: 'chromium' } }
  ],
  webServer: {
    command: 'cd .. && PERMIT_MIRROR_DB=evidence/runtime/e2e.sqlite cargo run -p permit-api',
    url: 'http://127.0.0.1:8080/api/health',
    timeout: 180_000,
    reuseExistingServer: false
  }
});

