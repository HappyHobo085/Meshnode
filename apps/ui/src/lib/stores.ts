import { writable } from "svelte/store";
import { api } from "./api";
import type { MemberDto, ServiceDto, StatusDto, UiError } from "./api";

export const status = writable<StatusDto | null>(null);
export const members = writable<MemberDto[]>([]);
export const services = writable<ServiceDto[]>([]);

export type BannerKind = "unreachable" | "stopped" | "starting";
export interface BannerState {
  kind: BannerKind;
  error?: UiError;
}
export const banner = writable<BannerState | null>(null);

const BANNER_FOR: Partial<Record<UiError["code"], BannerKind>> = {
  daemonUnreachable: "unreachable",
  notRunning: "stopped",
  daemonStarting: "starting",
};

function fail(e: unknown): void {
  const error = e as UiError;
  const kind = error && typeof error === "object" ? BANNER_FOR[error.code] : undefined;
  if (kind) banner.set({ kind, error });
}

async function pollOnce(): Promise<void> {
  try {
    const s = await api.status();
    status.set(s);
    if (s.state === "running") {
      const [m, sv] = await Promise.all([api.members(), api.services()]);
      members.set(m);
      services.set(sv);
    } else {
      members.set([]);
      services.set([]);
    }
    banner.set(null);
  } catch (e) {
    fail(e);
  }
}

let inFlight: Promise<void> | null = null;
let again: Promise<void> | null = null;

function poll(): Promise<void> {
  if (!inFlight) {
    inFlight = pollOnce().finally(() => {
      inFlight = null;
    });
  }
  return inFlight;
}

export function refreshNow(): Promise<void> {
  if (!inFlight) return poll();
  again ??= inFlight.then(() => {
    again = null;
    return poll();
  });
  return again;
}

type VisibilityDoc = Pick<Document, "visibilityState" | "addEventListener" | "removeEventListener">;

export function startPoller({
  intervalMs = 2000,
  doc = document,
}: { intervalMs?: number; doc?: VisibilityDoc } = {}): () => void {
  const visible = () => doc.visibilityState === "visible";
  const tick = () => {
    if (visible() && !inFlight) void poll();
  };
  const onVisibility = () => tick();

  const timer = setInterval(tick, intervalMs);
  doc.addEventListener("visibilitychange", onVisibility);
  tick();
  return () => {
    clearInterval(timer);
    doc.removeEventListener("visibilitychange", onVisibility);
  };
}

export interface ToastItem {
  id: number;
  message: string;
}
export const toasts = writable<ToastItem[]>([]);
let toastSeq = 0;

export function toast(message: string, ms = 3200): void {
  const id = ++toastSeq;
  toasts.update((t) => [...t, { id, message }]);
  setTimeout(() => dismissToast(id), ms);
}

export function dismissToast(id: number): void {
  toasts.update((t) => t.filter((x) => x.id !== id));
}
