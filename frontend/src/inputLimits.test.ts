import { describe, expect, it } from 'vitest';
import { INPUT_LIMITS, assertImportWithinBytes, assertTextWithinBytes } from './inputLimits';

describe('browser input boundaries', () => {
  it('measures UTF-8 bytes rather than JavaScript code units', () => {
    expect(() => assertTextWithinBytes('Query', 'é', 1)).toThrow(/2 bytes/);
    expect(() => assertTextWithinBytes('Query', 'é', 2)).not.toThrow();
  });

  it('rejects an oversized import before any file read is needed', () => {
    expect(() => assertImportWithinBytes(INPUT_LIMITS.importBytes + 1)).toThrow(/files must be at most/);
    expect(() => assertImportWithinBytes(INPUT_LIMITS.importBytes)).not.toThrow();
  });
});
