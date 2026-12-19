export interface QrShape {
  viewBox: string;
  d: string;
}

const VIEWBOX = /^[\d.\s-]+$/;
const PATH_DATA = /^[MmHhVvLlZz\d.,\s-]+$/;

export function parseQr(svg: string): QrShape | null {
  if (!svg) return null;
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  const root = doc.documentElement;
  if (root.localName !== "svg" || doc.getElementsByTagName("parsererror").length > 0) return null;
  const viewBox = root.getAttribute("viewBox")?.trim() ?? "";
  if (!VIEWBOX.test(viewBox)) return null;
  const paths = Array.from(
    root.getElementsByTagName("path"),
    (p) => p.getAttribute("d")?.trim() ?? "",
  );
  if (paths.length === 0 || !paths.every((d) => PATH_DATA.test(d))) return null;
  return { viewBox, d: paths.join("") };
}
