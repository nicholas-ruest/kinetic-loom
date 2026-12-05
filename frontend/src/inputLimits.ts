import type { Project } from './api';

export const INPUT_LIMITS = {
  importBytes: 1024 * 1024,
  policyBytes: 128 * 1024,
  entitiesBytes: 256 * 1024,
  queryBytes: 4 * 1024,
  trafficBytes: 512 * 1024,
  contextBytes: 16 * 1024,
  nameCharacters: 80,
  traceIdBytes: 100,
  entityUidBytes: 256,
  traces: 250
} as const;

const encoder = new TextEncoder();

export function assertTextWithinBytes(label: string, value: string, limit: number): void {
  const bytes = encoder.encode(value).byteLength;
  if (bytes > limit) {
    throw new Error(`${label} is ${bytes.toLocaleString()} bytes; the browser limit is ${limit.toLocaleString()} bytes.`);
  }
}

export function assertImportWithinBytes(size: number): void {
  if (size > INPUT_LIMITS.importBytes) {
    throw new Error(`Import is ${size.toLocaleString()} bytes; files must be at most ${INPUT_LIMITS.importBytes.toLocaleString()} bytes.`);
  }
}

function record(value: unknown, label: string): Record<string, unknown> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    throw new Error(`${label} must be a JSON object.`);
  }
  return value as Record<string, unknown>;
}

function textField(project: Record<string, unknown>, field: string, label: string): string {
  const value = project[field];
  if (typeof value !== 'string') throw new Error(`${label} must be text.`);
  return value;
}

export function assertProjectWithinInputLimits(value: unknown): asserts value is Project {
  const project = record(value, 'Project');
  if (project.schema_version !== 1) throw new Error('Project schema_version must be exactly 1.');

  const name = textField(project, 'name', 'Project name');
  if (name.trim().length === 0 || Array.from(name).length > INPUT_LIMITS.nameCharacters) {
    throw new Error(`Project name must contain 1 to ${INPUT_LIMITS.nameCharacters} characters.`);
  }

  assertTextWithinBytes('Cedar policy', textField(project, 'cedar_policy', 'Cedar policy'), INPUT_LIMITS.policyBytes);
  assertTextWithinBytes('Rego policy', textField(project, 'rego_policy', 'Rego policy'), INPUT_LIMITS.policyBytes);
  assertTextWithinBytes('Rego query', textField(project, 'rego_query', 'Rego query'), INPUT_LIMITS.queryBytes);
  assertTextWithinBytes('Cedar entities', textField(project, 'entities_json', 'Cedar entities'), INPUT_LIMITS.entitiesBytes);

  const traces = project.traces;
  if (!Array.isArray(traces) || traces.length === 0 || traces.length > INPUT_LIMITS.traces) {
    throw new Error(`Traffic must contain 1 to ${INPUT_LIMITS.traces} traces.`);
  }
  assertTextWithinBytes('Traffic JSON', JSON.stringify(traces), INPUT_LIMITS.trafficBytes);

  traces.forEach((traceValue, index) => {
    const trace = record(traceValue, `Trace ${index + 1}`);
    assertTextWithinBytes(`Trace ${index + 1} id`, textField(trace, 'id', `Trace ${index + 1} id`), INPUT_LIMITS.traceIdBytes);
    for (const [field, label] of [['principal', 'principal'], ['action', 'action'], ['resource', 'resource']] as const) {
      assertTextWithinBytes(`Trace ${index + 1} ${label}`, textField(trace, field, `Trace ${index + 1} ${label}`), INPUT_LIMITS.entityUidBytes);
    }
    const context = record(trace.context, `Trace ${index + 1} context`);
    assertTextWithinBytes(`Trace ${index + 1} context`, JSON.stringify(context), INPUT_LIMITS.contextBytes);
  });
}
