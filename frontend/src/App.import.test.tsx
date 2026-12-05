// @vitest-environment jsdom

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom/vitest';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { INPUT_LIMITS } from './inputLimits';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('project import boundaries', () => {
  it('does not transport a sub-1 MiB project with an oversized field', async () => {
    const acceptedProject = {
      schema_version: 1,
      name: 'Accepted project',
      cedar_policy: 'permit(principal, action, resource);',
      rego_policy: 'package permitmirror\ndefault allow := false',
      rego_query: 'data.permitmirror.allow',
      entities_json: '[]',
      traces: [{
        id: 'one',
        principal: 'User::"alice"',
        action: 'Action::"read"',
        resource: 'Document::"one"',
        context: {},
        target_probability: 1,
        risk_score: 1,
        proposal_probability: null,
        provenance: 'synthetic'
      }],
      epsilon: 0.2,
      min_ess_ratio: 0.1
    };
    const fetchMock = vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const path = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
      return Promise.resolve({
        ok: true,
        json: () => Promise.resolve(path === '/api/project' && init?.method === undefined ? acceptedProject : null)
      } as Response);
    });
    vi.stubGlobal('fetch', fetchMock);
    render(<App />);
    await screen.findByText('Accepted project restored from durable state.');

    const project = {
      ...acceptedProject,
      name: 'Oversized policy import',
      cedar_policy: 'x'.repeat(INPUT_LIMITS.policyBytes + 1)
    };
    const json = JSON.stringify(project);
    expect(new TextEncoder().encode(json).byteLength).toBeLessThan(INPUT_LIMITS.importBytes);
    const text = vi.fn(() => Promise.resolve(json));
    const file = { name: 'oversized.json', size: json.length, type: 'application/json', text } as unknown as File;

    fireEvent.change(screen.getByLabelText('Import project JSON'), { target: { files: [file] } });

    await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent(/Cedar policy is .* bytes/));
    expect(text).toHaveBeenCalledOnce();
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(fetchMock.mock.calls.every(([, init]) => init?.method === undefined)).toBe(true);
  });
});
