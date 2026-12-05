export type Morphology = "radial" | "crawler" | "tripod" | "bloom";
export type Terrain = "flat" | "ripple" | "steps";

export interface Config {
  morphology: Morphology;
  terrain: Terrain;
  nodes: number;
  stiffness: number;
  cadence: number;
  amplitude: number;
  damping: number;
}

export interface Point { x: number; y: number }
export interface Node extends Point { id: number; position: Point; velocity: Point; contact: boolean; phase: number }
export interface Link { from: number; to: number; tension: number; active: boolean }
export interface Metrics {
  distance: number;
  stability: number;
  efficiency: number;
  reachability: number;
  recovery: number;
  state: string;
}
export interface Frame {
  tick: number;
  time: number;
  nodes: Node[];
  links: Link[];
  metrics: Metrics;
  terrain: Point[];
  signature: number[];
}

export interface WasmLoom {
  tick(steps: number): string;
  impulse(x: number, y: number, strength: number): void;
}
