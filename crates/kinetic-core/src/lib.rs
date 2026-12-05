//! Kinetic Loom's deterministic Rust simulation core.
//!
//! The browser is only a view: morphology, actuation, terrain contact,
//! reachability, recovery selection and metrics all execute here.

use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use wasm_bindgen::prelude::*;

const DT: f64 = 1.0 / 60.0;
const GRAVITY: f64 = 7.5;
const FLOOR_Y: f64 = 0.78;
const EPSILON: f64 = 1.0e-8;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
    fn scale(self, amount: f64) -> Self {
        Self::new(self.x * amount, self.y * amount)
    }
    fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    fn normalized(self) -> Self {
        self.scale(1.0 / self.length().max(EPSILON))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Morphology {
    Radial,
    Crawler,
    Tripod,
    Bloom,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Terrain {
    Flat,
    Ripple,
    Steps,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub morphology: Morphology,
    pub terrain: Terrain,
    pub nodes: usize,
    pub stiffness: f64,
    pub cadence: f64,
    pub amplitude: f64,
    pub damping: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            morphology: Morphology::Radial,
            terrain: Terrain::Ripple,
            nodes: 12,
            stiffness: 0.62,
            cadence: 1.15,
            amplitude: 0.24,
            damping: 0.982,
        }
    }
}

impl Config {
    fn sanitized(mut self) -> Self {
        self.nodes = self.nodes.clamp(6, 24);
        self.stiffness = self.stiffness.clamp(0.08, 1.0);
        self.cadence = self.cadence.clamp(0.2, 3.0);
        self.amplitude = self.amplitude.clamp(0.0, 0.5);
        self.damping = self.damping.clamp(0.9, 0.999);
        self
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Node {
    pub id: usize,
    pub position: Vec2,
    pub velocity: Vec2,
    pub contact: bool,
    pub phase: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub tension: f64,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Metrics {
    pub distance: f64,
    pub stability: f64,
    pub efficiency: f64,
    pub reachability: f64,
    pub recovery: f64,
    pub state: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Frame {
    pub tick: u64,
    pub time: f64,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub metrics: Metrics,
    pub terrain: Vec<Vec2>,
    pub signature: [f64; 6],
}

#[derive(Clone, Debug)]
struct Spring {
    from: usize,
    to: usize,
    rest: f64,
    phase: f64,
    active: bool,
}

#[derive(Clone, Debug)]
struct RecoveryCase {
    signature: [f64; 6],
    phase_shift: f64,
    label: &'static str,
}

/// Stateful, deterministic simulation. This is exported to WebAssembly below.
pub struct Simulation {
    config: Config,
    nodes: Vec<Node>,
    springs: Vec<Spring>,
    tick: u64,
    origin_x: f64,
    energy_spent: f64,
    phase_shift: f64,
    recovery_label: &'static str,
    cases: Vec<RecoveryCase>,
}

impl Simulation {
    pub fn new(config: Config) -> Self {
        let config = config.sanitized();
        let (nodes, springs) = compile_body(&config);
        let origin_x = centroid(&nodes).x;
        Self {
            config,
            nodes,
            springs,
            tick: 0,
            origin_x,
            energy_spent: 0.0,
            phase_shift: 0.0,
            recovery_label: "nominal gait",
            cases: recovery_library(),
        }
    }

    pub fn step(&mut self, steps: usize) -> Frame {
        for _ in 0..steps.clamp(1, 8) {
            self.integrate();
        }
        self.frame()
    }

    pub fn impulse(&mut self, x: f64, y: f64, strength: f64) {
        let cursor = Vec2::new(x, y);
        for node in &mut self.nodes {
            let delta = node.position.sub(cursor);
            let falloff = 1.0 / (0.025 + delta.length().powi(2));
            node.velocity = node
                .velocity
                .add(delta.normalized().scale(strength * falloff * 0.0007));
        }
    }

    fn integrate(&mut self) {
        self.tick += 1;
        let time = self.tick as f64 * DT;
        let terrain = self.config.terrain;
        let stiffness = self.config.stiffness;
        let cadence = self.config.cadence;
        let amplitude = self.config.amplitude;
        let mut forces = vec![Vec2::new(0.0, GRAVITY); self.nodes.len()];

        for spring in &self.springs {
            let delta = self.nodes[spring.to]
                .position
                .sub(self.nodes[spring.from].position);
            let distance = delta.length().max(EPSILON);
            let wave = (time * cadence * TAU + spring.phase + self.phase_shift).sin();
            let target = if spring.active {
                spring.rest * (1.0 + amplitude * wave)
            } else {
                spring.rest
            };
            let force = delta
                .normalized()
                .scale((distance - target) * (18.0 + stiffness * 42.0));
            forces[spring.from] = forces[spring.from].add(force);
            forces[spring.to] = forces[spring.to].sub(force);
            self.energy_spent +=
                (distance - target).abs() * if spring.active { 0.002 } else { 0.0002 };
        }

        for (node, force) in self.nodes.iter_mut().zip(forces) {
            node.velocity = node.velocity.add(force.scale(DT));
            node.velocity = node.velocity.scale(self.config.damping);
            node.position = node.position.add(node.velocity.scale(DT));
            let floor = terrain_height(terrain, node.position.x);
            node.contact = node.position.y > floor;
            if node.contact {
                node.position.y = floor;
                if node.velocity.y > 0.0 {
                    node.velocity.y *= -0.18;
                }
                let drive = (time * cadence * TAU + node.phase + self.phase_shift).sin();
                node.velocity.x += drive * amplitude * 0.009;
                node.velocity.x *= 0.88;
            }
        }

        if self.tick % 90 == 0 {
            let signature = self.signature();
            if let Some(best) = nearest_case(signature, &self.cases) {
                self.phase_shift = lerp(self.phase_shift, best.phase_shift, 0.35);
                self.recovery_label = best.label;
            }
        }
    }

    fn signature(&self) -> [f64; 6] {
        let center = centroid(&self.nodes);
        let contacts = self.nodes.iter().filter(|node| node.contact).count() as f64;
        let mean_speed = self
            .nodes
            .iter()
            .map(|node| node.velocity.length())
            .sum::<f64>()
            / self.nodes.len() as f64;
        let spread_x = self
            .nodes
            .iter()
            .map(|node| (node.position.x - center.x).abs())
            .sum::<f64>()
            / self.nodes.len() as f64;
        let spread_y = self
            .nodes
            .iter()
            .map(|node| (node.position.y - center.y).abs())
            .sum::<f64>()
            / self.nodes.len() as f64;
        [
            center.y,
            contacts / self.nodes.len() as f64,
            mean_speed,
            spread_x,
            spread_y,
            self.config.amplitude,
        ]
    }

    fn frame(&self) -> Frame {
        let center = centroid(&self.nodes);
        let signature = self.signature();
        let upright = (1.0 - ((center.y - 0.54) / 0.36).abs()).clamp(0.0, 1.0);
        let contact_ratio = signature[1];
        let stability =
            (upright * 0.58 + (1.0 - (contact_ratio - 0.28).abs()) * 0.42).clamp(0.0, 1.0);
        let distance = (center.x - self.origin_x).max(0.0);
        let efficiency = (distance / (0.08 + self.energy_spent)).clamp(0.0, 1.0);
        let reachability = ((signature[3] + signature[4]) * 2.4).clamp(0.0, 1.0);
        let recovery = (1.0 - signature[2] * 0.45).clamp(0.0, 1.0);
        let links = self
            .springs
            .iter()
            .map(|spring| {
                let distance = self.nodes[spring.to]
                    .position
                    .sub(self.nodes[spring.from].position)
                    .length();
                Link {
                    from: spring.from,
                    to: spring.to,
                    tension: ((distance / spring.rest) - 1.0).clamp(-1.0, 1.0),
                    active: spring.active,
                }
            })
            .collect();
        let terrain = (0..96)
            .map(|index| {
                let x = -0.1 + index as f64 / 76.0;
                Vec2::new(x, terrain_height(self.config.terrain, x))
            })
            .collect();

        Frame {
            tick: self.tick,
            time: self.tick as f64 * DT,
            nodes: self.nodes.clone(),
            links,
            metrics: Metrics {
                distance,
                stability,
                efficiency,
                reachability,
                recovery,
                state: self.recovery_label,
            },
            terrain,
            signature,
        }
    }
}

fn compile_body(config: &Config) -> (Vec<Node>, Vec<Spring>) {
    let count = config.nodes;
    let center = Vec2::new(0.27, 0.46);
    let mut nodes = Vec::with_capacity(count + 1);
    match config.morphology {
        Morphology::Crawler => {
            for index in 0..count {
                let lane = if index % 2 == 0 { -1.0 } else { 1.0 };
                let column = (index / 2) as f64;
                nodes.push(Node {
                    id: index,
                    position: Vec2::new(0.12 + column * 0.055, 0.56 + lane * 0.055),
                    velocity: Vec2::default(),
                    contact: false,
                    phase: index as f64 * 0.72,
                });
            }
        }
        Morphology::Tripod => {
            nodes.push(Node {
                id: 0,
                position: center,
                velocity: Vec2::default(),
                contact: false,
                phase: 0.0,
            });
            for index in 1..count {
                let leg = (index - 1) % 3;
                let ring = 1 + (index - 1) / 3;
                let angle = leg as f64 * TAU / 3.0 + 0.45;
                let radius = 0.055 * ring as f64;
                nodes.push(Node {
                    id: index,
                    position: center.add(Vec2::new(angle.cos(), angle.sin()).scale(radius)),
                    velocity: Vec2::default(),
                    contact: false,
                    phase: leg as f64 * TAU / 3.0,
                });
            }
        }
        Morphology::Bloom | Morphology::Radial => {
            let radius = if config.morphology == Morphology::Bloom {
                0.17
            } else {
                0.13
            };
            for index in 0..count {
                let angle = index as f64 * TAU / count as f64;
                let wobble = if config.morphology == Morphology::Bloom && index % 2 == 0 {
                    1.34
                } else {
                    1.0
                };
                nodes.push(Node {
                    id: index,
                    position: center
                        .add(Vec2::new(angle.cos(), angle.sin()).scale(radius * wobble)),
                    velocity: Vec2::default(),
                    contact: false,
                    phase: angle,
                });
            }
        }
    }

    let mut springs = Vec::new();
    for index in 0..nodes.len() {
        let next = (index + 1) % nodes.len();
        springs.push(spring_between(
            &nodes,
            index,
            next,
            index as f64 * 0.63,
            true,
        ));
        if nodes.len() > 7 {
            let brace = (index + nodes.len() / 2) % nodes.len();
            if index < brace {
                springs.push(spring_between(
                    &nodes,
                    index,
                    brace,
                    index as f64 * 0.31,
                    index % 2 == 0,
                ));
            }
        }
    }
    (nodes, springs)
}

fn spring_between(nodes: &[Node], from: usize, to: usize, phase: f64, active: bool) -> Spring {
    Spring {
        from,
        to,
        rest: nodes[to].position.sub(nodes[from].position).length(),
        phase,
        active,
    }
}

fn centroid(nodes: &[Node]) -> Vec2 {
    nodes
        .iter()
        .fold(Vec2::default(), |sum, node| sum.add(node.position))
        .scale(1.0 / nodes.len() as f64)
}

fn terrain_height(terrain: Terrain, x: f64) -> f64 {
    match terrain {
        Terrain::Flat => FLOOR_Y,
        Terrain::Ripple => FLOOR_Y + (x * 18.0).sin() * 0.025 + (x * 7.0).cos() * 0.014,
        Terrain::Steps => FLOOR_Y - ((x * 7.0).floor() % 3.0) * 0.025,
    }
}

fn recovery_library() -> Vec<RecoveryCase> {
    vec![
        RecoveryCase {
            signature: [0.55, 0.25, 0.18, 0.09, 0.09, 0.24],
            phase_shift: 0.0,
            label: "nominal gait",
        },
        RecoveryCase {
            signature: [0.69, 0.5, 0.35, 0.15, 0.05, 0.24],
            phase_shift: 1.2,
            label: "low-profile recovery",
        },
        RecoveryCase {
            signature: [0.43, 0.08, 0.55, 0.08, 0.18, 0.24],
            phase_shift: -0.85,
            label: "airborne reset",
        },
        RecoveryCase {
            signature: [0.62, 0.7, 0.12, 0.18, 0.04, 0.34],
            phase_shift: 2.1,
            label: "contact release",
        },
    ]
}

fn nearest_case(signature: [f64; 6], cases: &[RecoveryCase]) -> Option<&RecoveryCase> {
    cases.iter().min_by(|left, right| {
        squared_distance(signature, left.signature)
            .total_cmp(&squared_distance(signature, right.signature))
    })
}

fn squared_distance(left: [f64; 6], right: [f64; 6]) -> f64 {
    left.iter().zip(right).map(|(a, b)| (a - b).powi(2)).sum()
}

fn lerp(from: f64, to: f64, amount: f64) -> f64 {
    from + (to - from) * amount
}

#[wasm_bindgen]
pub struct KineticLoom {
    simulation: Simulation,
}

#[wasm_bindgen]
impl KineticLoom {
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str) -> Result<KineticLoom, JsError> {
        let config =
            serde_json::from_str(config_json).map_err(|error| JsError::new(&error.to_string()))?;
        Ok(Self {
            simulation: Simulation::new(config),
        })
    }

    pub fn tick(&mut self, steps: usize) -> Result<String, JsError> {
        serde_json::to_string(&self.simulation.step(steps))
            .map_err(|error| JsError::new(&error.to_string()))
    }

    pub fn impulse(&mut self, x: f64, y: f64, strength: f64) {
        self.simulation.impulse(x, y, strength);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_morphology_compiles_to_a_connected_frame() {
        for morphology in [
            Morphology::Radial,
            Morphology::Crawler,
            Morphology::Tripod,
            Morphology::Bloom,
        ] {
            let mut simulation = Simulation::new(Config {
                morphology,
                ..Config::default()
            });
            let frame = simulation.step(3);
            assert_eq!(frame.nodes.len(), 12);
            assert!(frame.links.len() >= 12);
            assert!(
                frame
                    .nodes
                    .iter()
                    .all(|node| node.position.x.is_finite() && node.position.y.is_finite())
            );
        }
    }

    #[test]
    fn configuration_is_bounded_before_simulation() {
        let simulation = Simulation::new(Config {
            nodes: 99,
            stiffness: -2.0,
            cadence: 8.0,
            amplitude: 5.0,
            damping: 0.1,
            ..Config::default()
        });
        assert_eq!(simulation.nodes.len(), 24);
        assert_eq!(simulation.config.stiffness, 0.08);
        assert_eq!(simulation.config.cadence, 3.0);
        assert_eq!(simulation.config.amplitude, 0.5);
    }

    #[test]
    fn deterministic_runs_produce_identical_signatures() {
        let mut first = Simulation::new(Config::default());
        let mut second = Simulation::new(Config::default());
        assert_eq!(first.step(8).signature, second.step(8).signature);
    }

    #[test]
    fn impulse_changes_motion_without_breaking_the_frame() {
        let mut simulation = Simulation::new(Config::default());
        let before = simulation.step(1).signature;
        simulation.impulse(0.3, 0.5, 0.8);
        let after = simulation.step(1).signature;
        assert_ne!(before[2], after[2]);
        assert!(after.iter().all(|value| value.is_finite()));
    }
}
