import type { ConnectionDto } from "./api";

const KEY = "meshnode.otherNodeNoticeShown";

let shownThisSession = false;
export function takeOtherNodeNotice(c: ConnectionDto | null): boolean {
  if (!c?.otherRunning || shownThisSession) return false;
  shownThisSession = true;
  try {
    if (localStorage.getItem(KEY) === "1") return false;
    localStorage.setItem(KEY, "1");
  } catch {}
  return true;
}

export function resetOtherNodeNoticeForTests(): void {
  shownThisSession = false;
}
