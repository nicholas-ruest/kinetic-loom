export const percent = (value: number): string => `${Math.round(value * 100)}%`;
export const distance = (value: number): string => `${(value * 10).toFixed(2)} m`;

export function metricTone(value: number): "high" | "mid" | "low" {
  if (value >= 0.72) return "high";
  if (value >= 0.4) return "mid";
  return "low";
}
