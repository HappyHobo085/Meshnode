import { toUiError, type OnEnd, type StreamHandle, type UiError } from "./api";

export type LiveState =
  | { kind: "idle" }
  | { kind: "connecting" }
  | { kind: "live" }
  | { kind: "ended" }
  | { kind: "disconnected"; error: UiError | null }
  | { kind: "busy"; error: UiError }
  | { kind: "failed"; error: UiError };

export interface Live {
  close(): void;
}

export function openLive(
  start: (onEnd: OnEnd) => Promise<StreamHandle>,
  onState: (s: LiveState) => void,
): Live {
  let closed = false;
  let finished = false;
  let handle: StreamHandle | null = null;
  const cancel = (h: StreamHandle) => void h.cancel().catch(() => {});

  onState({ kind: "connecting" });
  start((error) => {
    if (closed) return;
    finished = true;
    if (error?.code === "busy") onState({ kind: "busy", error });
    else onState(error ? { kind: "disconnected", error } : { kind: "ended" });
  }).then(
    (h) => {
      if (closed) {
        cancel(h);
        return;
      }
      handle = h;
      if (!finished) onState({ kind: "live" });
    },
    (e: unknown) => {
      if (closed) return;
      const error = toUiError(e);
      if (error.code === "busy") onState({ kind: "busy", error });
      else if (error.code === "daemonUnreachable") onState({ kind: "disconnected", error });
      else onState({ kind: "failed", error });
    },
  );

  return {
    close() {
      if (closed) return;
      closed = true;
      if (handle && !finished) cancel(handle);
    },
  };
}

type VisibilityDoc = Pick<Document, "visibilityState" | "addEventListener" | "removeEventListener">;

export function onVisibilityChange(
  handlers: { hidden: () => void; visible: () => void },
  doc: VisibilityDoc = document,
): () => void {
  const listener = () => {
    if (doc.visibilityState === "hidden") handlers.hidden();
    else handlers.visible();
  };
  doc.addEventListener("visibilitychange", listener);
  return () => doc.removeEventListener("visibilitychange", listener);
}
