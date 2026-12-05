import { useCallback, useEffect, useRef, useState } from 'react';
import { api, type Project, type RunResult } from './api';
import { formatNumber, formatPercent } from './format';
import { INPUT_LIMITS, assertImportWithinBytes, assertProjectWithinInputLimits, assertTextWithinBytes } from './inputLimits';

type Phase = 'loading' | 'empty' | 'editing' | 'running' | 'result' | 'error';

export function App() {
  const [project, setProject] = useState<Project | null>(null);
  const [run, setRun] = useState<RunResult | null>(null);
  const [phase, setPhase] = useState<Phase>('loading');
  const [message, setMessage] = useState('Loading durable workspace…');
  const [sampleSize, setSampleSize] = useState(120);
  const [seed, setSeed] = useState(42);
  const [advanced, setAdvanced] = useState(false);
  const [trafficDraft, setTrafficDraft] = useState('[]');
  const statusRef = useRef<HTMLDivElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const fail = useCallback((error: unknown) => {
    setPhase('error');
    setMessage(error instanceof Error ? error.message : 'Unexpected request failure.');
    requestAnimationFrame(() => statusRef.current?.focus());
  }, []);

  useEffect(() => {
    void Promise.all([api.project(), api.latest()])
      .then(([saved, latest]) => {
        setProject(saved);
        if (saved) setTrafficDraft(JSON.stringify(saved.traces, null, 2));
        setRun(latest);
        setPhase(saved ? (latest ? 'result' : 'editing') : 'empty');
        setMessage(saved ? 'Accepted project restored from durable state.' : 'No project saved yet.');
      })
      .catch((error: unknown) => fail(error));
  }, [fail]);

  async function loadDemo() {
    setPhase('loading');
    setMessage('Loading a bounded synthetic migration…');
    try {
      const demo = await api.demo();
      setProject(demo);
      setTrafficDraft(JSON.stringify(demo.traces, null, 2));
      setRun(null);
      setPhase('editing');
      setMessage('Demo loaded locally. Review and save it before analysis.');
    } catch (error) { fail(error); }
  }

  async function save() {
    if (!project) return;
    setPhase('loading');
    setMessage('Validating both engines before committing…');
    try {
      assertProjectWithinInputLimits(project);
      const accepted = await api.save(project);
      setProject(accepted);
      setTrafficDraft(JSON.stringify(accepted.traces, null, 2));
      setRun(null);
      setPhase('editing');
      setMessage('Project accepted. Invalid future updates cannot replace it.');
    } catch (error) { fail(error); }
  }

  async function analyze() {
    setPhase('running');
    setMessage('Running deterministic, importance-weighted comparison…');
    try {
      const result = await api.run(seed, sampleSize);
      setRun(result);
      setPhase('result');
      setMessage(result.coverage_state === 'qualified'
        ? 'Analysis qualified by the frozen coverage gate.'
        : 'Analysis abstained: coverage is insufficient.');
      requestAnimationFrame(() => statusRef.current?.focus());
    } catch (error) { fail(error); }
  }

  function updatePolicy(field: 'cedar_policy' | 'rego_policy', value: string) {
    if (!project) return;
    try {
      assertTextWithinBytes(field === 'cedar_policy' ? 'Cedar policy' : 'Rego policy', value, INPUT_LIMITS.policyBytes);
      setProject({ ...project, [field]: value });
      setRun(null);
      setPhase('editing');
    } catch (error) { fail(error); }
  }

  function updateBoundedField(
    field: 'rego_query' | 'entities_json',
    label: string,
    value: string,
    limit: number
  ) {
    if (!project) return;
    try {
      assertTextWithinBytes(label, value, limit);
      setProject({ ...project, [field]: value });
      setRun(null);
      setPhase('editing');
    } catch (error) { fail(error); }
  }

  function updateTrafficDraft(value: string) {
    try {
      assertTextWithinBytes('Traffic JSON', value, INPUT_LIMITS.trafficBytes);
      setTrafficDraft(value);
      setPhase('editing');
    } catch (error) { fail(error); }
  }

  function applyTrafficDraft() {
    if (!project) return;
    try {
      assertTextWithinBytes('Traffic JSON', trafficDraft, INPUT_LIMITS.trafficBytes);
      const traces = JSON.parse(trafficDraft) as Project['traces'];
      if (!Array.isArray(traces)) throw new Error('Traffic JSON must be an array.');
      setProject({ ...project, traces });
      setRun(null);
      setPhase('editing');
      setMessage('Traffic draft applied locally. Validate & save to ask Rust to accept it.');
    } catch (error) {
      fail(error instanceof Error ? error : new Error('Traffic JSON could not be parsed.'));
    }
  }

  async function importFile(file: File) {
    try {
      assertImportWithinBytes(file.size);
      setPhase('loading');
      setMessage('Validating imported project in Rust…');
      const candidate: unknown = JSON.parse(await file.text());
      assertProjectWithinInputLimits(candidate);
      const accepted = await api.importProject(candidate);
      setProject(accepted);
      setTrafficDraft(JSON.stringify(accepted.traces, null, 2));
      setRun(null);
      setPhase('editing');
      setMessage('Imported project accepted and persisted.');
    } catch (error) { fail(error); }
  }

  async function exportProject() {
    try {
      const accepted = await api.exportProject();
      const url = URL.createObjectURL(new Blob([JSON.stringify(accepted, null, 2)], { type: 'application/json' }));
      const link = document.createElement('a');
      link.href = url;
      link.download = 'permit-mirror-project.json';
      link.click();
      URL.revokeObjectURL(url);
      setMessage('Exact accepted project exported.');
    } catch (error) { fail(error); }
  }

  return (
    <div className="app-shell">
      <header className="hero">
        <nav aria-label="Primary"><span className="brand"><i aria-hidden="true">PM</i> Permit Mirror</span><a href="#method">Method</a></nav>
        <div className="hero-copy">
          <p className="eyebrow">Authorization migration evidence</p>
          <h1>Find policy drift.<br /><em>Know when you haven’t.</em></h1>
          <p className="lede">Compare executable Cedar and Rego decisions against weighted traffic—then abstain when coverage cannot support a parity claim.</p>
        </div>
        <div className="engine-line" aria-label="Integrated policy engines">
          <span>AWS Cedar 4.15</span><b aria-hidden="true">×</b><span>Microsoft Regorus 0.15</span><b aria-hidden="true">→</b><span>Coverage gate</span>
        </div>
      </header>

      <main id="main">
        <div ref={statusRef} className={`status ${phase}`} role={phase === 'error' ? 'alert' : 'status'} aria-live={phase === 'error' ? 'assertive' : 'polite'} tabIndex={-1}>
          <span aria-hidden="true" />{message}
        </div>

        {phase === 'empty' && (
          <section className="empty-panel" aria-labelledby="empty-title">
            <p className="step">01 / Start</p><h2 id="empty-title">Rehearse before production traffic becomes the test.</h2>
            <p>Load a synthetic, clearly labelled policy migration with a planted rare mismatch. Nothing leaves this machine.</p>
            <button className="primary" onClick={() => void loadDemo()}>Load bounded demo <span>→</span></button>
          </section>
        )}

        {project && (
          <>
            <section className="workspace" aria-labelledby="workspace-title">
              <div className="section-heading"><div><p className="step">02 / Policies</p><h2 id="workspace-title">Executable comparison</h2></div><span className="trace-count">{project.traces.length} traffic strata</span></div>
              <label className="project-name">Project name<input value={project.name} maxLength={80} onChange={(event) => setProject({ ...project, name: event.target.value })} /></label>
              <div className="editors">
                <label><span><b>Cedar</b><small>Source policy</small></span><textarea aria-label="Cedar policy" spellCheck={false} value={project.cedar_policy} onChange={(event) => updatePolicy('cedar_policy', event.target.value)} /></label>
                <label><span><b>Rego</b><small>Migration candidate</small></span><textarea aria-label="Rego policy" spellCheck={false} value={project.rego_policy} onChange={(event) => updatePolicy('rego_policy', event.target.value)} /></label>
              </div>
              <div className="actions">
                <button className="secondary" onClick={() => void save()}>Validate &amp; save</button>
                <button className="text-button" aria-expanded={advanced} onClick={() => setAdvanced(!advanced)}>Traffic, mapping &amp; run controls {advanced ? '−' : '+'}</button>
                <button className="text-button" onClick={() => fileInputRef.current?.click()}>Import JSON</button>
                <button className="text-button" onClick={() => void exportProject()}>Export accepted JSON</button>
                <input ref={fileInputRef} className="visually-hidden" type="file" accept="application/json,.json" aria-label="Import project JSON" onChange={(event) => { const file = event.target.files?.[0]; if (file) void importFile(file); }} />
              </div>
              {advanced && <div className="advanced-grid">
                <div className="controls"><label>Sample draws<input type="number" min="1" max="2000" value={sampleSize} onChange={(event) => setSampleSize(Number(event.target.value))} /></label><label>Deterministic seed<input type="number" min="1" value={seed} onChange={(event) => setSeed(Number(event.target.value))} /></label></div>
                <label className="mapping-field">Rego decision query<input value={project.rego_query} onChange={(event) => updateBoundedField('rego_query', 'Rego query', event.target.value, INPUT_LIMITS.queryBytes)} /></label>
                <label className="mapping-field">Cedar entities JSON<textarea className="compact-editor" spellCheck={false} value={project.entities_json} onChange={(event) => updateBoundedField('entities_json', 'Cedar entities', event.target.value, INPUT_LIMITS.entitiesBytes)} /></label>
                <label className="mapping-field traffic-editor">Traffic strata JSON <small>Edit ids, entity UIDs, contexts, target/proposal probabilities, risk scores, and observed/synthetic provenance.</small><textarea spellCheck={false} value={trafficDraft} onChange={(event) => updateTrafficDraft(event.target.value)} /></label>
                <button className="secondary apply-traffic" onClick={applyTrafficDraft}>Apply traffic draft</button>
              </div>}
            </section>

            <section className="run-panel" aria-labelledby="run-title">
              <div><p className="step">03 / Evidence</p><h2 id="run-title">Measure the migration</h2><p>The proposal oversamples high-risk strata, carries exact p/q weights, and applies a frozen ESS gate.</p></div>
              <button className="primary" disabled={phase === 'running' || phase === 'loading'} onClick={() => void analyze()}>{phase === 'running' ? 'Comparing…' : 'Run comparison'} <span>→</span></button>
            </section>
          </>
        )}

        {run && (
          <section className="results" aria-labelledby="results-title">
            <div className="section-heading"><div><p className="step">04 / Result</p><h2 id="results-title">Coverage-qualified evidence</h2></div><span className={`verdict ${run.coverage_state}`}>{run.coverage_state === 'qualified' ? 'Qualified' : 'Insufficient coverage'}</span></div>
            <div className="metrics">
              <article><small>Weighted mismatch</small><strong>{formatPercent(run.weighted_mismatch_rate)}</strong><p>Corrected for proposal sampling</p></article>
              <article><small>Effective sample size</small><strong>{formatNumber(run.effective_sample_size)}</strong><p>{formatPercent(run.ess_ratio)} of {run.sample_size} draws</p></article>
              <article><small>Observed mismatches</small><strong>{run.raw_mismatch_count}</strong><p>Sample events, not unique traces</p></article>
            </div>
            {run.coverage_reasons.length > 0 && <div className="warning"><b>Why this run abstained</b><ul>{run.coverage_reasons.map((reason) => <li key={reason}>{reason}</li>)}</ul></div>}
            <div className="table-wrap"><table><caption>First 12 sampled policy decisions</caption><thead><tr><th>Trace</th><th>Cedar</th><th>Rego</th><th>Weight</th><th>Signal</th></tr></thead><tbody>{run.samples.slice(0, 12).map((sample, index) => <tr key={`${sample.trace_id}-${index}`}><td>{sample.trace_id}</td><td>{sample.cedar.allow ? 'Allow' : 'Deny'}</td><td>{sample.rego.allow ? 'Allow' : 'Deny'}</td><td>{formatNumber(sample.importance_weight)}</td><td>{sample.mismatch ? <mark>Mismatch</mark> : 'Aligned'}</td></tr>)}</tbody></table></div>
          </section>
        )}

        <section id="method" className="method"><p className="step">Method boundary</p><h2>A smaller, honest claim.</h2><div><p><b>What it establishes</b><br />Executable decisions differed on sampled requests, under a declared target and proposal distribution.</p><p><b>What it never establishes</b><br />Complete policy equivalence, future traffic coverage, identity correctness, or absence of authorization vulnerabilities.</p></div></section>
      </main>
      <footer><span>Local-first · deterministic · versioned</span><span>Observed ≠ synthetic ≠ inferred</span></footer>
    </div>
  );
}

