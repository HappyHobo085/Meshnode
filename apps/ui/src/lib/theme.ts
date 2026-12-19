import { writable } from "svelte/store";

export type Theme = "system" | "light" | "dark";

const KEY = "meshnode.theme";

function load(): Theme {
  try {
    const v = localStorage.getItem(KEY);
    return v === "light" || v === "dark" ? v : "system";
  } catch {
    return "system";
  }
}

export const theme = writable<Theme>(load());

export function applyTheme(root: HTMLElement = document.documentElement): () => void {
  return theme.subscribe((t) => {
    if (t === "system") delete root.dataset.theme;
    else root.dataset.theme = t;
    try {
      if (t === "system") localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, t);
    } catch {}
  });
}
