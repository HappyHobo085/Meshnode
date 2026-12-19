export const LEVELS = ["trace", "debug", "info", "warn", "error"] as const;
export type Level = (typeof LEVELS)[number];

export const LOG_CAPACITY = 10_000;
export const LOG_HISTORY = 1000;

const TOKEN = /^\S*\s+(TRACE|DEBUG|INFO|WARN|ERROR)\b|^(TRACE|DEBUG|INFO|WARN|ERROR)\b/;
const LOGFMT = /(?:^|\s)level=(trace|debug|info|warn|error)\b/i;

export function levelOf(line: string): Level | null {
  const m = TOKEN.exec(line);
  if (m) return (m[1] ?? m[2])!.toLowerCase() as Level;
  const f = LOGFMT.exec(line.slice(0, 80));
  return f ? (f[1]!.toLowerCase() as Level) : null;
}

export interface Piece {
  text: string;
  hit: boolean;
}

export function splitMatches(text: string, query: string): Piece[] {
  if (!query) return [{ text, hit: false }];
  const hay = text.toLowerCase();
  const needle = query.toLowerCase();
  const out: Piece[] = [];
  let from = 0;
  for (let at = hay.indexOf(needle); at !== -1; at = hay.indexOf(needle, from)) {
    if (at > from) out.push({ text: text.slice(from, at), hit: false });
    out.push({ text: text.slice(at, at + needle.length), hit: true });
    from = at + needle.length;
  }
  if (from < text.length) out.push({ text: text.slice(from), hit: false });
  return out;
}
