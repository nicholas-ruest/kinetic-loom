import "./style.css";
import init, { KineticLoom } from "../pkg/kinetic_core.js";
import { distance, metricTone, percent } from "./format";
import { Renderer } from "./renderer";
import type { Config, Frame, Morphology, Terrain, WasmLoom } from "./types";

const config: Config = {
  morphology: "radial",
  terrain: "ripple",
  nodes: 12,
  stiffness: 0.62,
  cadence: 1.15,
  amplitude: 0.24,
  damping: 0.982,
};

const root = document.querySelector<HTMLElement>("#app");
if (!root) throw new Error("Application root is missing");

root.innerHTML = `
  <header class="masthead">
    <a class="brand" href="#" aria-label="Kinetic Loom home"><span class="brand-mark">KL</span><span>Kinetic Loom</span></a>
    <div class="status"><span class="pulse"></span> Rust/WASM core active</div>
    <a class="source" href="https://github.com/nicholas-ruest/permit-mirror" target="_blank" rel="noreferrer">View source ↗</a>
  </header>
  <section class="hero">
    <div><p class="eyebrow">Behavior, woven into matter</p><h1>Compile motion<br><em>into the body.</em></h1></div>
    <p class="lede">Shape a soft robot, tune its physical rhythm, then push it off balance. The Rust simulation finds a recovery from the body’s reachable states—not from a scripted animation.</p>
  </section>
  <section class="studio">
    <aside class="controls">
      <div class="control-heading"><span>01</span><h2>Body recipe</h2></div>
      <label>Morphology</label>
      <div class="segmented" data-control="morphology">
        <button class="active" data-value="radial">Radial</button><button data-value="crawler">Crawler</button><button data-value="tripod">Tripod</button><button data-value="bloom">Bloom</button>
      </div>
      <label>Terrain</label>
      <div class="segmented terrain" data-control="terrain">
        <button data-value="flat">Flat</button><button class="active" data-value="ripple">Ripple</button><button data-value="steps">Steps</button>
      </div>
      <div class="slider-row"><div><label for="nodes">Body nodes</label><output id="nodes-output">12</output></div><input id="nodes" type="range" min="6" max="24" step="2" value="12"></div>
      <div class="slider-row"><div><label for="stiffness">Stiffness</label><output id="stiffness-output">62%</output></div><input id="stiffness" type="range" min="8" max="100" value="62"></div>
      <div class="slider-row"><div><label for="cadence">Cadence</label><output id="cadence-output">1.15 Hz</output></div><input id="cadence" type="range" min="20" max="300" value="115"></div>
      <div class="slider-row"><div><label for="amplitude">Actuation</label><output id="amplitude-output">24%</output></div><input id="amplitude" type="range" min="0" max="50" value="24"></div>
      <button id="rebuild" class="primary">Compile body <span>⌘↵</span></button>
      <p class="hint">Click or drag in the simulation to disturb the body.</p>
    </aside>
    <div class="viewport-wrap">
      <div class="viewport-top"><span>LIVE SIMULATION · 60 HZ</span><span id="clock">T+00:00.0</span></div>
      <canvas id="simulation" aria-label="Interactive soft robot simulation"></canvas>
      <div class="legend"><span><i class="active-link"></i> active muscle</span><span><i class="passive-link"></i> passive brace</span><span><i class="contact-node"></i> terrain contact</span></div>
      <div class="gesture">PUSH TO TEST RECOVERY</div>
    </div>
    <aside class="telemetry">
      <div class="control-heading"><span>02</span><h2>Emergent motion</h2></div>
      <div class="metric hero-metric"><span>Distance</span><strong id="distance">0.00 m</strong><small>forward travel</small></div>
      <div class="metric"><div><span>Stability</span><strong id="stability">—</strong></div><div class="bar"><i id="stability-bar"></i></div></div>
      <div class="metric"><div><span>Efficiency</span><strong id="efficiency">—</strong></div><div class="bar"><i id="efficiency-bar"></i></div></div>
      <div class="metric"><div><span>Reachability</span><strong id="reachability">—</strong></div><div class="bar"><i id="reachability-bar"></i></div></div>
      <div class="metric"><div><span>Recovery</span><strong id="recovery">—</strong></div><div class="bar"><i id="recovery-bar"></i></div></div>
      <div class="state-card"><span>Nearest recovery case</span><strong id="state">nominal gait</strong><p>RuVector-style state signature matching chooses a phase response; it never certifies the motion.</p></div>
      <div class="provenance"><span>COMPOSITION</span><p><b>WorldGraph</b> typed body-state graph</p><p><b>RuVector</b> nearest recovery case</p><p><b>Isaac Capture</b> frame vocabulary</p><p><b>AetherUX</b> declarative body recipe</p></div>
    </aside>
  </section>
  <section class="explain"><p class="eyebrow">What makes it different</p><div class="explain-grid"><h2>A controller asks a body to move.<br><em>Kinetic Loom asks which motions the body already contains.</em></h2><div><p>The simulation compiles a body recipe into a typed spring graph, measures reachable shapes, and retrieves a bounded recovery response after contact or disturbance.</p><p>This is an interactive demonstration of today’s frontier research signal—not a safety claim or hardware certification.</p></div></div></section>
  <footer><span>Kinetic Loom · Apache-2.0</span><span>Rust functional core · TypeScript view layer</span></footer>
`;

const required = <T extends Element>(selector: string): T => {
  const element = document.querySelector<T>(selector);
  if (!element) throw new Error(`Missing ${selector}`);
  return element;
};

await init();
let loom: WasmLoom = new KineticLoom(JSON.stringify(config));
const canvas = required<HTMLCanvasElement>("#simulation");
const renderer = new Renderer(canvas);
let latestFrame: Frame | undefined;

function rebuild(): void {
  loom = new KineticLoom(JSON.stringify(config));
  required<HTMLButtonElement>("#rebuild").classList.add("flash");
  window.setTimeout(() => required<HTMLButtonElement>("#rebuild").classList.remove("flash"), 420);
}

document.querySelectorAll<HTMLDivElement>(".segmented").forEach((group) => {
  group.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button");
    if (!button) return;
    group.querySelectorAll("button").forEach((candidate) => candidate.classList.toggle("active", candidate === button));
    if (group.dataset.control === "morphology") config.morphology = button.dataset.value as Morphology;
    if (group.dataset.control === "terrain") config.terrain = button.dataset.value as Terrain;
    rebuild();
  });
});

function bindRange(id: "nodes" | "stiffness" | "cadence" | "amplitude", apply: (raw: number) => number, suffix: (value: number) => string): void {
  const input = required<HTMLInputElement>(`#${id}`);
  const output = required<HTMLOutputElement>(`#${id}-output`);
  input.addEventListener("input", () => {
    const value = apply(Number(input.value));
    config[id] = value;
    output.value = suffix(value);
  });
  input.addEventListener("change", rebuild);
}

bindRange("nodes", (value) => value, (value) => String(value));
bindRange("stiffness", (value) => value / 100, (value) => percent(value));
bindRange("cadence", (value) => value / 100, (value) => `${value.toFixed(2)} Hz`);
bindRange("amplitude", (value) => value / 100, (value) => percent(value));
required("#rebuild").addEventListener("click", rebuild);
window.addEventListener("keydown", (event) => { if ((event.metaKey || event.ctrlKey) && event.key === "Enter") rebuild(); });
window.addEventListener("resize", () => renderer.resize());

let pointerDown = false;
const push = (event: PointerEvent): void => {
  const bounds = canvas.getBoundingClientRect();
  loom.impulse((event.clientX - bounds.left) / bounds.width, (event.clientY - bounds.top) / bounds.height, pointerDown ? 0.9 : 0.65);
};
canvas.addEventListener("pointerdown", (event) => { pointerDown = true; canvas.setPointerCapture(event.pointerId); push(event); });
canvas.addEventListener("pointermove", (event) => { if (pointerDown) push(event); });
canvas.addEventListener("pointerup", () => { pointerDown = false; });

function updateMetric(id: keyof Pick<Frame["metrics"], "stability" | "efficiency" | "reachability" | "recovery">, value: number): void {
  required(`#${id}`).textContent = percent(value);
  const bar = required<HTMLElement>(`#${id}-bar`);
  bar.style.width = percent(value);
  bar.dataset.tone = metricTone(value);
}

function animate(): void {
  latestFrame = JSON.parse(loom.tick(1)) as Frame;
  renderer.draw(latestFrame);
  required("#distance").textContent = distance(latestFrame.metrics.distance);
  updateMetric("stability", latestFrame.metrics.stability);
  updateMetric("efficiency", latestFrame.metrics.efficiency);
  updateMetric("reachability", latestFrame.metrics.reachability);
  updateMetric("recovery", latestFrame.metrics.recovery);
  required("#state").textContent = latestFrame.metrics.state;
  const minutes = Math.floor(latestFrame.time / 60).toString().padStart(2, "0");
  const seconds = (latestFrame.time % 60).toFixed(1).padStart(4, "0");
  required("#clock").textContent = `T+${minutes}:${seconds}`;
  requestAnimationFrame(animate);
}

animate();
