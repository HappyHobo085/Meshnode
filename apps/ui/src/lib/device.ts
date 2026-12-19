import { writable } from "svelte/store";
import type { IconName } from "./design/Icon.svelte";
import { api, type Platform } from "./api";
import type { JoinRefusalDto } from "./generated/JoinRefusalDto";

export const chosenName = writable<string | null>(null);

export function defaultDeviceName(
  platform: Platform | null,
  ua: string = globalThis.navigator?.userAgent ?? "",
): string {
  switch (platform) {
    case "android": {
      const model = /Android [\d.]+; ([^;)]+?)(?: Build\/[^;)]*)?[;)]/.exec(ua)?.[1]?.trim();
      return model && model !== "K" && model !== "wv" ? model : "Android phone";
    }
    case "desktop-windows":
      return "Windows PC";
    case "desktop-macos":
      return "Mac";
    case "desktop-linux":
      return "Linux PC";
    default:
      return "";
  }
}

export async function suggestedName(platform: Platform | null): Promise<string> {
  if (platform !== null && platform !== "android") {
    try {
      const host = (await api.desktop.defaultDeviceName()).trim();
      if (host) return host;
    } catch {}
  }
  return defaultDeviceName(platform);
}

export function platformOf(platform: string): { icon: IconName; label: string } {
  const p = platform.toLowerCase();
  if (p.includes("android") || p.includes("ios")) return { icon: "phone", label: "Phone" };
  if (p.includes("windows")) return { icon: "desktop", label: "Windows" };
  if (p.includes("mac")) return { icon: "laptop", label: "Mac" };
  if (p.includes("linux")) return { icon: "server", label: "Linux" };
  return { icon: "desktop", label: platform || "Unknown" };
}

export function refusalText(reason: JoinRefusalDto | null): string | null {
  switch (reason) {
    case "expired":
      return "This invite has expired";
    case "used":
      return "This invite was already used";
    case "unknown":
      return "This invite isn't known to that mesh";
    case "wrongMesh":
      return "This invite is for a different mesh";
    case "removed":
      return "This device was removed from that mesh";
    case "inviterUnavailable":
      return "The device that made this invite can't be reached";
    default:
      return null;
  }
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await globalThis.navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
