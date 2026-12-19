import { get, writable } from "svelte/store";
import {
  api,
  toUiError,
  type DeployOptsDto,
  type PlacementDto,
  type Platform,
  type UiError,
} from "./api";
import type { ServiceKindDto } from "./generated/ServiceKindDto";
import { refreshNow, toast } from "./stores";

export interface DeployRequest {
  name: string;
  kind: ServiceKindDto;
  path: string;
  opts: DeployOptsDto;
  platform: Platform | null;
}

export interface DeployState extends DeployRequest {
  bytes: number;
  status: "sending" | "done" | "failed";
  error?: UiError;
}

export const deployState = writable<DeployState | null>(null);

export interface RedeployTarget {
  name: string;
  kind?: ServiceKindDto;
  placement?: PlacementDto;
}

export const redeployTarget = writable<RedeployTarget | null>(null);

export function takeRedeployTarget(): RedeployTarget | null {
  const target = get(redeployTarget);
  redeployTarget.set(null);
  return target;
}

let run = 0;
let watchers = 0;

export function watchDeploy(): () => void {
  watchers++;
  return () => {
    watchers--;
  };
}

export function deploying(): boolean {
  return get(deployState)?.status === "sending";
}

export function startDeploy(req: DeployRequest): boolean {
  if (deploying()) return false;
  const id = ++run;
  deployState.set({ ...req, bytes: 0, status: "sending" });
  const onProgress = (n: number) => {
    if (id === run) deployState.update((d) => (d ? { ...d, bytes: n } : d));
  };
  void (async () => {
    try {
      if (req.kind === "wasm") {
        await api.deployWasmFile(req.path, req.name, req.opts);
      } else if (req.platform === "android") {
        await api.android.deployStaticTree(req.path, req.name, req.opts, onProgress);
      } else {
        await api.desktop.deployStaticDir(req.path, req.name, req.opts, onProgress);
      }
      await refreshNow();
      if (id !== run) return;
      if (watchers > 0) {
        deployState.update((d) => (d ? { ...d, status: "done" } : d));
      } else {
        deployState.set(null);
        toast(`Deployed ${req.name}`);
      }
    } catch (e) {
      if (id !== run) return;
      deployState.update((d) => (d ? { ...d, status: "failed", error: toUiError(e) } : d));
    }
  })();
  return true;
}

export function dismissDeploy(): void {
  if (!deploying()) deployState.set(null);
}

export function resetDeployForTests(): void {
  run++;
  watchers = 0;
  deployState.set(null);
  redeployTarget.set(null);
}
