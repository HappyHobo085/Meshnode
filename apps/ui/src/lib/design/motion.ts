export function reducedMotion(): boolean {
  return globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

export function dur(ms: 120 | 160 | 200): number {
  return reducedMotion() ? 0 : ms;
}

export function easeOut(t: number): number {
  return 1 - Math.pow(1 - t, 3);
}
