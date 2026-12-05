import { expect, test } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { rm } from 'node:fs/promises';
import path from 'node:path';
import type { Project } from '../src/api';

test.beforeEach(async ({ request }, testInfo) => {
  if (testInfo.title.includes('empty workspace') || testInfo.title.includes('real process restart')) return;
  const demo = await request.get('/api/demo');
  const project = await demo.json() as Project;
  await request.post('/api/import', { data: project });
});

test('loading resolves to an actionable empty workspace', async ({ page }) => {
  await page.route('**/api/project', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 500));
    await route.fulfill({ status: 200, contentType: 'application/json', body: 'null' });
  });
  await page.route('**/api/runs/latest', async (route) => {
    await route.fulfill({ status: 200, contentType: 'application/json', body: 'null' });
  });
  await page.goto('/');
  await expect(page.getByRole('status')).toContainText('Loading durable workspace');
  await expect(page.getByRole('button', { name: /load bounded demo/i })).toBeVisible();
});

test('happy path finds the planted migration mismatch', async ({ page }, testInfo) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Executable comparison' })).toBeVisible();
  await page.getByRole('button', { name: /traffic, mapping & run controls/i }).click();
  await expect(page.getByLabel('Rego decision query')).toBeVisible();
  await expect(page.getByLabel(/Cedar entities JSON/i)).toBeVisible();
  await expect(page.getByLabel(/Traffic strata JSON/i)).toBeVisible();
  await page.getByRole('button', { name: /traffic, mapping & run controls/i }).click();
  await page.getByRole('button', { name: /run comparison/i }).click();
  await expect(page.getByRole('heading', { name: 'Coverage-qualified evidence' })).toBeVisible();
  await expect(page.getByText('Mismatch', { exact: true }).first()).toBeVisible();
  await page.screenshot({ path: `../evidence/screenshots/${testInfo.project.name}-happy.png`, fullPage: true });
});

test('invalid Cedar is rejected and accepted state survives', async ({ page }) => {
  await page.goto('/');
  const cedar = page.getByLabel('Cedar policy');
  await cedar.fill('permit(');
  await page.getByRole('button', { name: /validate & save/i }).click();
  await expect(page.getByRole('alert')).toContainText('last accepted project is unchanged');
  await page.reload();
  await expect(cedar).not.toHaveValue('permit(');
});

test('real process restart restores accepted project and latest run', async ({ page }, testInfo) => {
  const port = 8091 + testInfo.workerIndex;
  const database = path.resolve(`../evidence/runtime/restart-${testInfo.workerIndex}.sqlite`);
  await rm(database, { force: true });
  await rm(`${database}-wal`, { force: true });
  await rm(`${database}-shm`, { force: true });

  const start = async (): Promise<ChildProcess> => {
    const child = spawn(path.resolve('../target/debug/permit-api'), [], {
      cwd: path.resolve('..'),
      env: {
        ...process.env,
        PORT: String(port),
        PERMIT_MIRROR_DB: database,
        PERMIT_MIRROR_FRONTEND: path.resolve('dist')
      },
      stdio: 'ignore'
    });
    for (let attempt = 0; attempt < 60; attempt += 1) {
      try {
        const health = await fetch(`http://127.0.0.1:${port}/api/health`);
        if (health.ok) return child;
      } catch { /* process is still starting */ }
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    child.kill('SIGTERM');
    throw new Error('restart test server did not become healthy');
  };
  const stop = async (child: ChildProcess) => {
    child.kill('SIGTERM');
    await new Promise<void>((resolve) => {
      if (child.exitCode !== null) resolve();
      else child.once('exit', () => resolve());
    });
  };

  let server = await start();
  const demo = await fetch(`http://127.0.0.1:${port}/api/demo`).then(async (response) => await response.json() as Project);
  await fetch(`http://127.0.0.1:${port}/api/import`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(demo) });
  await fetch(`http://127.0.0.1:${port}/api/run`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ seed: 42, sample_size: 32 }) });
  await stop(server);

  server = await start();
  await page.goto(`http://127.0.0.1:${port}`);
  await expect(page.getByLabel('Project name')).toHaveValue(demo.name);
  await expect(page.getByRole('heading', { name: 'Coverage-qualified evidence' })).toBeVisible();
  await page.screenshot({ path: `../evidence/screenshots/${testInfo.project.name}-restored.png`, fullPage: true });
  await stop(server);
});
