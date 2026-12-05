import type { Frame, Point } from "./types";

const PALETTE = {
  ink: "#f4f0e7",
  ember: "#ff6b35",
  cyan: "#4de1d3",
  violet: "#8b7cf6",
  terrain: "#222936",
};

function project(point: Point, width: number, height: number): Point {
  return { x: point.x * width, y: point.y * height };
}

export class Renderer {
  private readonly context: CanvasRenderingContext2D;
  private dpr = 1;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas 2D is unavailable");
    this.context = context;
    this.resize();
  }

  resize(): void {
    const bounds = this.canvas.getBoundingClientRect();
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = Math.round(bounds.width * this.dpr);
    this.canvas.height = Math.round(bounds.height * this.dpr);
    this.context.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
  }

  draw(frame: Frame): void {
    const ctx = this.context;
    const { width, height } = this.canvas.getBoundingClientRect();
    ctx.clearRect(0, 0, width, height);
    this.drawGrid(width, height, frame.time);
    this.drawTerrain(frame, width, height);
    this.drawLinks(frame, width, height);
    this.drawNodes(frame, width, height);
  }

  private drawGrid(width: number, height: number, time: number): void {
    const ctx = this.context;
    const glow = ctx.createRadialGradient(width * 0.54, height * 0.45, 0, width * 0.54, height * 0.45, width * 0.65);
    glow.addColorStop(0, `rgba(77, 225, 211, ${0.045 + Math.sin(time * 0.4) * 0.01})`);
    glow.addColorStop(0.56, "rgba(139, 124, 246, 0.018)");
    glow.addColorStop(1, "rgba(8, 11, 18, 0)");
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, width, height);
    ctx.strokeStyle = "rgba(255,255,255,0.035)";
    ctx.lineWidth = 1;
    for (let x = 0; x <= width; x += 36) {
      ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, height); ctx.stroke();
    }
    for (let y = 0; y <= height; y += 36) {
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(width, y); ctx.stroke();
    }
  }

  private drawTerrain(frame: Frame, width: number, height: number): void {
    const ctx = this.context;
    const points = frame.terrain.map((point) => project(point, width, height));
    if (points.length === 0) return;
    const first = points[0]!;
    ctx.beginPath(); ctx.moveTo(first.x, first.y);
    points.slice(1).forEach((point) => ctx.lineTo(point.x, point.y));
    ctx.lineTo(width, height); ctx.lineTo(0, height); ctx.closePath();
    const fill = ctx.createLinearGradient(0, height * 0.7, 0, height);
    fill.addColorStop(0, PALETTE.terrain); fill.addColorStop(1, "#0c1018");
    ctx.fillStyle = fill; ctx.fill();
    ctx.beginPath(); ctx.moveTo(first.x, first.y);
    points.slice(1).forEach((point) => ctx.lineTo(point.x, point.y));
    ctx.strokeStyle = "rgba(244,240,231,0.26)"; ctx.lineWidth = 1.5; ctx.stroke();
  }

  private drawLinks(frame: Frame, width: number, height: number): void {
    const ctx = this.context;
    for (const link of frame.links) {
      const fromNode = frame.nodes[link.from];
      const toNode = frame.nodes[link.to];
      if (!fromNode || !toNode) continue;
      const from = project(fromNode.position, width, height);
      const to = project(toNode.position, width, height);
      const heat = Math.abs(link.tension);
      ctx.beginPath(); ctx.moveTo(from.x, from.y); ctx.lineTo(to.x, to.y);
      ctx.strokeStyle = link.active
        ? `rgba(255, 107, 53, ${0.3 + heat * 0.7})`
        : `rgba(77, 225, 211, ${0.18 + heat * 0.45})`;
      ctx.lineWidth = link.active ? 2.2 : 1.1;
      ctx.stroke();
    }
  }

  private drawNodes(frame: Frame, width: number, height: number): void {
    const ctx = this.context;
    for (const node of frame.nodes) {
      const point = project(node.position, width, height);
      const radius = node.contact ? 7.5 : 6;
      ctx.shadowColor = node.contact ? PALETTE.ember : PALETTE.cyan;
      ctx.shadowBlur = node.contact ? 16 : 10;
      ctx.beginPath(); ctx.arc(point.x, point.y, radius, 0, Math.PI * 2);
      ctx.fillStyle = node.contact ? PALETTE.ember : PALETTE.ink; ctx.fill();
      ctx.shadowBlur = 0;
      ctx.beginPath(); ctx.arc(point.x, point.y, radius + 3, 0, Math.PI * 2);
      ctx.strokeStyle = node.contact ? "rgba(255,107,53,.36)" : "rgba(77,225,211,.3)";
      ctx.lineWidth = 1; ctx.stroke();
    }
  }
}
