import type { IconName } from "./design/Icon.svelte";
import type { LimitsDto, MemberDto, PlacementDto, ServiceDto } from "./api";

export const DEFAULT_LIMITS: LimitsDto = {
  memoryMb: 64,
  requestTimeoutMs: 10_000,
  maxBodyBytes: 8 * 1024 * 1024,
};

export const LIMIT_BOUNDS = {
  memoryMb: [1, 1024],
  timeoutS: [0.1, 300],
  bodyMiB: [0, 64],
} as const;
export const MAX_OUTBOUND = 64;
export const MAX_PLACEMENT = 64;
export const MAX_TAG = 32;
export const MIB = 1024 * 1024;

export function validServiceName(name: string): boolean {
  return /^[a-z0-9-]{1,32}$/.test(name);
}
export const NAME_RULE = "Use 1 to 32 lowercase letters, digits and dashes";

export function nameFromPath(path: string): string {
  let decoded = path;
  try {
    decoded = decodeURIComponent(path);
  } catch {}
  const last =
    decoded
      .split(/[/\\:]/)
      .filter(Boolean)
      .pop() ?? "";
  const base = last.replace(/\.wasm$/i, "");
  return base
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32)
    .replace(/-+$/, "");
}

export function displayPath(path: string): string {
  let decoded = path;
  try {
    decoded = decodeURIComponent(path);
  } catch {}
  return decoded.replace(/^content:\/\/[^/]+\/tree\//, "");
}

export function validOutbound(entry: string): boolean {
  const at = entry.lastIndexOf(":");
  if (at <= 0) return false;
  const host = entry.slice(0, at);
  const port = entry.slice(at + 1);
  return !/\s/.test(host) && /^\d{1,5}$/.test(port) && Number(port) <= 65_535;
}

export function hueOf(id: string): number {
  const n = parseInt(id.slice(0, 4), 16);
  return Number.isNaN(n) ? 172 : n % 360;
}

export interface HostView {
  id: string;
  name: string;
  hue: number;
}

export function hostsOf(s: ServiceDto, members: MemberDto[]): HostView[] {
  const byId = new Map(members.map((m) => [m.id, m]));
  return s.placedHosts.map((id) => {
    const m = byId.get(id);
    return m
      ? { id, name: m.name, hue: m.accentHue }
      : { id, name: id.slice(0, 6), hue: hueOf(id) };
  });
}

export function listNames(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export function kindOf(kind: ServiceDto["kind"]): { label: string; icon: IconName } {
  return kind === "wasm"
    ? { label: "WebAssembly", icon: "file" }
    : { label: "Static site", icon: "folder" };
}

export type Tone = "ok" | "warn" | "danger" | "quiet";

export function localState(s: ServiceDto): { text: string; tone: Tone; detail?: string } {
  switch (s.local.kind) {
    case "ready":
      return s.local.version >= s.version
        ? { text: "Running here", tone: "ok" }
        : { text: `Running v${s.local.version} here`, tone: "warn" };
    case "fetching":
      return { text: "Downloading here", tone: "warn" };
    case "failed":
      return { text: "Failed here", tone: "danger", detail: s.local.error };
    case "notPlaced":
      return { text: "Not on this device", tone: "quiet" };
  }
}

export function hostMembers(members: MemberDto[]): MemberDto[] {
  return members.filter((m) => m.role === "host" && m.effective);
}

export function selectedBy(p: PlacementDto, hosts: MemberDto[]): MemberDto[] {
  switch (p.kind) {
    case "allHosts":
      return hosts;
    case "tags":
      return hosts.filter((h) => h.tags.some((t) => p.tags.includes(t)));
    case "nodes":
      return hosts.filter((h) => p.ids.includes(h.id));
  }
}

export function placementReady(p: PlacementDto): boolean {
  if (p.kind === "tags") return p.tags.length > 0 && p.tags.length <= MAX_PLACEMENT;
  if (p.kind === "nodes") return p.ids.length > 0 && p.ids.length <= MAX_PLACEMENT;
  return true;
}

export function samePlacement(a: PlacementDto, b: PlacementDto): boolean {
  if (a.kind !== b.kind) return false;
  const set = (p: PlacementDto) =>
    p.kind === "tags" ? [...p.tags].sort() : p.kind === "nodes" ? [...p.ids].sort() : [];
  const [x, y] = [set(a), set(b)];
  return x.length === y.length && x.every((v, i) => v === y[i]);
}

export function plain(n: number): string {
  return String(Math.round(n * 100) / 100);
}
