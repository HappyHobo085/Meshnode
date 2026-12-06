import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const tokens = readFileSync(`${process.cwd()}/src/lib/design/tokens.css`, "utf8");

it("device_accent_follows_the_hue_set_on_any_element", () => {
  const rule = /\*,\s*::before,\s*::after\s*\{([^}]*)\}/.exec(tokens)?.[1] ?? "";
  for (const name of ["--accent", "--accent-soft", "--accent-ink"]) {
    expect(rule, name).toMatch(new RegExp(String.raw`${name}:[^;]*var\(--h\)`));
  }
  const root = [...tokens.matchAll(/:root\s*\{([^}]*)\}/g)].map((m) => m[1]).join("\n");
  expect(root).not.toMatch(/--accent(-soft|-ink)?:/);
});
