import type { components } from './generated/api';

export type Project = components['schemas']['Project'];
export type RunResult = components['schemas']['RunResult'];
export type ApiErrorBody = components['schemas']['ApiErrorBody'];

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    ...init,
    headers: { 'content-type': 'application/json', ...init?.headers }
  });
  if (!response.ok) {
    const body = (await response.json()) as ApiErrorBody;
    throw new Error(`${body.message} ${body.recovery}`);
  }
  return (await response.json()) as T;
}

export const api = {
  project: () => request<Project | null>('/api/project'),
  demo: () => request<Project>('/api/demo'),
  save: (project: Project) => request<Project>('/api/project', { method: 'PUT', body: JSON.stringify(project) }),
  run: (seed: number, sampleSize: number) => request<RunResult>('/api/run', {
    method: 'POST', body: JSON.stringify({ seed, sample_size: sampleSize })
  }),
  latest: () => request<RunResult | null>('/api/runs/latest'),
  exportProject: () => request<Project>('/api/export'),
  importProject: (project: Project) => request<Project>('/api/import', {
    method: 'POST', body: JSON.stringify(project)
  })
};

