# ui: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `apps/ui/src/App.svelte`

**`const BARE: Route["name"][] = ["first-run", "no-daemon", "stopped"];`**

Screens that take the whole window, without navigation.

**`const showBanner = $derived($route.name !== "no-daemon" && $route.name !== "stopped");`**

The full-window screens explain the problem themselves; the banner would repeat it.

**`let otherNode = $state(false);`**

One-time notice: the service answers, and a separate per-user node runs too.

## `apps/ui/src/App.test.ts`

**`}`** (note)

ignore

## `apps/ui/src/lib/api.ts`

**`export type PowerPolicy = "balanced" | "always-on" | "saver";`**

Android's power policy (ruling R6: exactly these values).

**`export interface StreamHandle`**

A live view (log follow, probe) that can be stopped.

**`export type OnEnd = (error: UiError | null) => void;`**

Called once when a stream finishes: `null` for a normal end, or the error that ended it.

`export interface ProbeArgs` › **`nodePrefix: string;`**

Hex prefix of the node id to probe.

**`export function toUiError(e: unknown): UiError`**

Anything thrown by Tauri (a `UiError`, an ACL refusal string, an Error) as a `UiError`.

**`async function picked(p: Promise<string | null>): Promise<string | null>`**

A picker that rejects with `pickerCancelled` when nothing is chosen, as `string | null`.

**`setInfo: (info: { name?: string; tags?: string[] }) =>`**

Change this device's name and/or tags; an omitted field is left as it is.

**`declareFresh: () => call<void>("declare_fresh"),`**

The owner declares this node up to date (deletions other hosts cleaned up may return).

**`logsFollow: (lines: number, onLine: (line: string) => void, onEnd?: OnEnd) =>`**

Follow the daemon log: the last `lines` lines, then new ones as they arrive.

**`probe: (args: ProbeArgs, onSample: (s: ProbeSampleDto) => void, onEnd?: OnEnd) =>`**

Latency probe of one node: `count` samples, one every `intervalMs`.

**`desktop:`**

Desktop-only commands.

**`deployStaticDir: (`**

Deploy a site folder; `onProgress` receives the bytes sent so far.

**`locateMeshdDialog: () => picked(call<string>("locate_meshd_dialog")),`**

Locate meshd…: the system dialog, opened by Rust, which accepts only a file named
`meshd` / `meshd.exe` and remembers it. Its path, or `null` when cancelled.


**`pickFolder: () => picked(call<string>("pick_folder")),`**

A folder from the system dialog, or `null` when cancelled.

**`pickFile: (ext: string) => picked(call<string>("pick_file", { ext })),`**

A file with extension `ext` (e.g. "wasm") from the system dialog, or `null`.

**`defaultDeviceName: () => call<string>("default_device_name"),`**

This machine's host name, offered as the device name on First run.

**`android:`**

Android-only commands (the Rust side lands with the Android shell).

**`pickTree: () => picked(call<string | null>("pick_tree")),`**

A folder (SAF tree URI), or `null` when cancelled.

**`pickWasm: () => picked(call<string | null>("pick_wasm")),`**

A `.wasm` file copied to the app cache (its path), or `null` (ruling R5).

**`scan: async (): Promise<string> =>`**

Scan one QR code with the camera; resolves with its text. The plugin's `scan` fails
without the camera permission (it does not ask), so this asks first; a refusal is an
`io` error telling the user to paste the invite.


## `apps/ui/src/lib/connection.ts`

**`let shownThisSession = false;`**

Whether to show the one-time notice that a second, separate node runs as the user (both
the service and a per-user daemon answer; the app uses the service). Showing it once
marks it shown. Without storage it shows once per session.


`export function takeOtherNodeNotice(…)` › **`}`** (note)

Storage unavailable: once per session is the best we can do.

**`export function resetOtherNodeNoticeForTests(): void`**

For tests: forget the session flag.

## `apps/ui/src/lib/deploy.ts`

`export interface DeployRequest` › **`path: string;`**

Desktop path, Android tree URI (sites) or cached file path (wasm).

`export interface DeployState extends DeployRequest` › **`bytes: number;`**

Bytes read so far (sites).

**`export const deployState = writable<DeployState | null>(null);`**

`null` when no deploy is running and no outcome is waiting to be seen.

**`export interface RedeployTarget`**

A service that asked to be redeployed. `kind` and `placement` are absent when the service is
gone, so Deploy can offer both kinds and start from the default placement.


**`export const redeployTarget = writable<RedeployTarget | null>(null);`**

Set by a service's detail sheet; taken by Deploy when it opens.

**`export function takeRedeployTarget(): RedeployTarget | null`**

Takes the pending target once, so the next plain deploy is unaffected.

**`let watchers = 0;`**

Open Deploy sheets: with one open the sheet shows "done", otherwise a toast does.

**`export function watchDeploy(): () => void`**

Registers an open Deploy sheet; returns its release.

**`export function startDeploy(req: DeployRequest): boolean`**

Starts a deploy unless one is already sending (then `false`). Success ends in "done" for an
open sheet, or a toast; failure stays in the store until dismissed, so it is shown inline
(on the Services list and in the Deploy sheet) and never lost.


**`export function dismissDeploy(): void`**

Forgets a finished deploy (done or failed). A deploy still sending is never dropped.

**`export function resetDeployForTests(): void`**

Test helper: back to no deploy at all.

## `apps/ui/src/lib/design/Banner.svelte`

`interface Props` › **`actions?: Snippet<[BannerState]>;`**

Platform actions: desktop (Run / Install / Locate), Android (Start).

## `apps/ui/src/lib/design/Button.svelte`

`interface Props extends HTMLButtonAttributes` › **`variant?: "primary" | "secondary" | "ghost" | "danger";`**

primary: the one main action; secondary: default; ghost: low emphasis; danger: destructive.

`interface Props extends HTMLButtonAttributes` › **`busy?: boolean;`**

Shows a spinner and disables the button while an action runs.

## `apps/ui/src/lib/design/Card.svelte`

`interface Props extends HTMLAttributes<HTMLElement>` › **`hue?: number | null;`**

A device's accent hue: draws its edge down the card's left side.

`interface Props extends HTMLAttributes<HTMLElement>` › **`arrive?: boolean;`**

Animates in once, when a member appears.

`interface Props extends HTMLAttributes<HTMLElement>` › **`muted?: boolean;`**

Dims the card, e.g. an offline device.

## `apps/ui/src/lib/design/Chip.svelte`

`interface Props` › **`selected?: boolean;`**

A toggle chip (filters, placement tags): renders a pressed/unpressed button.

`interface Props` › **`onremove?: () => void;`**

Adds a remove button (tag editors).

`interface Props` › **`hue?: number | null;`**

Tints the chip with a device's hue.

## `apps/ui/src/lib/design/Confirm.svelte`

`interface Props` › **`consequence: string;`**

The honest limit of the action, e.g. "A removed device can never rejoin…".

`interface Props` › **`typeToConfirm: string;`**

The device or service name the user must type, exactly.

## `apps/ui/src/lib/design/Field.svelte`

`interface Props extends Omit<HTMLInputAttributes, "value">` › **`help?: string;`**

Help under the field.

`interface Props extends Omit<HTMLInputAttributes, "value">` › **`error?: string | null;`**

An error under the field (with its hint), announced to screen readers.

`interface Props extends Omit<HTMLInputAttributes, "value">` › **`mono?: boolean;`**

Monospace input, for tickets, ids and addresses.

## `apps/ui/src/lib/design/Icon.svelte`

`interface Props` › **`label?: string;`**

A label makes the icon meaningful to screen readers; without one it is decorative.

## `apps/ui/src/lib/design/Monogram.svelte`

`interface Props` › **`hue: number;`**

The device's accent hue (`accentHue` from Rust).

`interface Props` › **`online?: boolean | null;`**

Shows the online state as a dot on the tile's corner (with text for screen readers).

## `apps/ui/src/lib/design/Ring.svelte`

`interface Props` › **`fraction: number;`**

How much is left, 0–1 (the invite countdown).

`interface Props` › **`label: string;`**

Accessible description, e.g. "Expires in 12 minutes".

## `apps/ui/src/lib/design/Sheet.svelte`

`interface Props` › **`wide?: boolean;`**

Wide sheets (service detail, deploy) get more room on desktop.

`interface Props` › **`footer?: Snippet;`**

Actions pinned to the sheet's bottom edge.

## `apps/ui/src/lib/design/base.css`

**`font-family: "Inter";`** (note)

```text
Fonts: bundled variable woff2 under the SIL OFL 1.1 (each font's OFL.txt sits beside it in
   static/fonts). The CSP forbids remote fonts, so they are served from the app itself.
```

**`.num`** (note)

Tabular numbers wherever figures update in place (RTT, counts, sizes).

**`:focus`** (note)

Focus: a visible two-tone ring on keyboard focus only.

**`.truncate`** (note)

Long user text (device names, tags, service names) never widens its container.

**`0%`** (note)

The online dot: a gentle pulse, the one ambient motion in the app.

**`from`** (note)

A member card arriving.

## `apps/ui/src/lib/design/contrast.test.ts`

**`const TOKENS: Record<string, [string, string]> = {};`**

Each `--name: light-dark(a, b)` token as its [light, dark] values.

**`function parse(c: string, hue = 0): Rgba`**

Parses #rrggbb, `rgb(r g b / a)` and `hsl(var(--h) s% l% / a)` (with `hue` for --h).

**`function over(fg: Rgba, bg: Rgba): Rgba`**

`fg` (possibly translucent) composited over an opaque `bg`.

**`const TEXT = ["ink", "ink-2", "ink-3", "signal", "ok", "warn", "danger"];`**

Text tokens used for body, label or status text in the screens.

**`const PLAIN_BACKGROUNDS = ["bg", "surface", "surface-2"];`**

Backgrounds they sit on: the page, a card (a muted card keeps --surface; only its edge
dims), and the inset fields (gateway URL, ticket box, port pills, segments).


**`const TINTED: [string, string][] = [`**

Tinted panels: [text, translucent background] composited over --surface.

**On** `["signal", "signal-soft"],`

"This device" pill

**On** `["ink", "signal-soft"],`

selected role tile title

**On** `["ink-2", "signal-soft"],`

selected role tile description

**On** `["danger", "danger-soft"],`

Join error

**On** `["ink-2", "danger-soft"],`

Join error hint

**On** `["ink", "danger-soft"],`

failed-deploy message (Services list, Deploy sheet)

**On** `["ok", "ok-soft"],`

service state "Running here"

**On** `["warn", "warn-soft"],`

service state "Downloading here"

**On** `["ink-2", "surface-2"],`

service kind tile, outbound entries

**On** `["ink", "warn-soft"],`

log search highlight, "Disconnected" strip

**On** `["ink-2", "warn-soft"],`

"Restart Meshnode to apply" note, disconnected detail

**On** `["danger", "surface-2"],`

failed probe marks' legend, log error level on a hovered row

**On** `["warn", "surface-2"],`

log warn level on a hovered row

## `apps/ui/src/lib/design/motion.ts`

**`export function reducedMotion(): boolean`**

True when the user asked for reduced motion; Svelte transitions then take 0 ms.

**`export function dur(ms: 120 | 160 | 200): number`**

A transition duration (≤ 200 ms by design), or 0 under reduced motion.

**`export function easeOut(t: number): number`**

Svelte-transition easing matching `--ease-out` (a soft deceleration).

## `apps/ui/src/lib/design/tokens.css`

**`:root`** (note)

Meshnode design tokens: "a calm network of your own devices".

Dark is soft graphite, light is warm paper. Every colour is one `light-dark()` pair, so
the theme follows `prefers-color-scheme` through `color-scheme`, and `[data-theme]` on
<html> overrides it (set from Settings). The app chrome stays quiet and nearly
colourless; colour belongs to the devices: each one's `--h` (its accent hue, from Rust)
drives `--accent` on its monogram and card edge, identical on every screen.

Contrast (WCAG AA, 4.5:1 for text): ink, ink-2 and ink-3 are checked against both
`--bg` and `--surface` in both themes; status colours pass as text on `--surface`.


**`--bg: light-dark(#f2f0ea, #16181b);`** (note)

Surfaces: graphite (dark) / paper (light).

**`--ink: light-dark(#211f1b, #ebe8e2);`** (note)

Ink. ink-3 is the quietest text still at AA (≥ 4.5:1 on bg and surface).

**`--signal: light-dark(#1b6b63, #67c9b9);`** (note)

```text
The app's own signal colour: links, primary actions, focus. A cool sea-glass teal that
     sits apart from any device hue at 70 % saturation.
```

**`--ok: light-dark(#23733f, #72d08f);`** (note)

Status (always paired with text, never colour alone).

**`--h: 172;`** (note)

```text
Device accent: set `--h` (0–359) on any element; spec: hsl(var(--h) 70% 55%). The
     colours derived from it are computed per element (below the :root block).
```

**`--font-ui: "Inter", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;`** (note)

```text
Type: Inter for UI, JetBrains Mono for ids, tickets and logs.
     Scale: minor third (×1.2) on a 15 px base.
```

**On** `--fs-xs: 0.75rem;`

12

**On** `--fs-sm: 0.8125rem;`

13

**On** `--fs-md: 0.9375rem;`

15 base

**On** `--fs-lg: 1.125rem;`

18

**On** `--fs-xl: 1.375rem;`

22

**On** `--fs-2xl: 1.625rem;`

26

**On** `--fs-3xl: 2rem;`

32

**`--s-1: 4px;`** (note)

Spacing: 4-pt scale.

**`--r-xs: 4px;`** (note)

Radii: small controls are tighter than containers; pills for chips and toggles.

**`--shadow-weak: light-dark(rgb(60 50 30 / 0.06), rgb(0 0 0 / 0.35));`** (note)

```text
Elevation: graphite lifts with deep soft shadows and a faint top highlight; paper with a
     warm-tinted shadow. `light-dark()` only takes colours, so the shadows use colour tokens.
```

**`--dur-1: 120ms;`** (note)

Motion: short and soft; nothing longer than 200 ms.

**`--content-max: 1100px;`** (note)

Layout.

**`*,`** (note)

```text
The device accent is computed on every element, not once on :root: a custom property's
   var() references resolve where it is declared, so an :root-only --accent would keep the
   default hue even under a card or monogram that sets its own --h.
```

## `apps/ui/src/lib/design/touch.test.ts`

**`function coarseRules(source: string): string`**

The rules inside `@media (pointer: coarse) { … }` blocks of a component's <style>.

## `apps/ui/src/lib/device.ts`

**`export const chosenName = writable<string | null>(null);`**

The name typed on First run, carried over to Join so it isn't asked twice.

**`export function defaultDeviceName(`**

A starting name for this device. The webview can't read the host name, so on desktop it is
the kind of computer; on Android it is the phone model when the user agent still carries one
(reduced user agents send "K" instead), else "Android phone". Android exposes no other
source to the page; a `Build.MODEL` command would need a new Android command (deferred).


**`export async function suggestedName(platform: Platform | null): Promise<string>`**

The name First run and Join offer: the host name on desktop (spec §6.2), the phone model
on Android, and the platform's word when neither can be read.


`export async function suggestedName(…)` › **`}`** (note)

An older desktop shell without the command: fall through to the platform word.

**`export function platformOf(platform: string): { icon: IconName; label: string }`**

A member's platform (`std::env::consts::OS` from Rust) as an icon and a word.

**`export function refusalText(reason: JoinRefusalDto | null): string | null`**

Why an invite was refused, in the user's words.

**`export async function copyText(text: string): Promise<boolean>`**

Copies text to the clipboard; resolves `false` when the clipboard is unavailable.

## `apps/ui/src/lib/format.ts`

**`export function relativeTime(ms: number, now: number = Date.now()): string`**

"just now", "2 min ago", "3 h ago", "1 day ago", "2 days ago".

**`export function bytes(n: number): string`**

Decimal (SI) sizes: "999 B", "1.2 MB", "45 MB". One decimal below 10.

**`export function rtt(ms: number | null | undefined): string`**

Round-trip time: "—" when unknown, "<1 ms", "3.4 ms", "43 ms", "1.3 s".

**`export function clock(ms: number): string`**

A countdown clock, rounded up to the second: "15:00", "14:59", "0:01", "0:00".

**`export function gatewayOpenUrl(url: string): string`**

The address to open for the gateway at `url` (`http://<gateway.listen>`): a wildcard
listen address (`0.0.0.0`, `[::]`) is reached on this machine as `127.0.0.1`, the form
the desktop app's `open_url` accepts. Anything else is returned as it is.


## `apps/ui/src/lib/live.ts`

**`export type LiveState =`**

Where a live view (log follow, probe) stands:
- `connecting`: asked for, not yet open;
- `live`: items are arriving;
- `ended`: the stream finished normally;
- `disconnected`: the connection was lost (an error event, or the daemon unreachable);
  the view offers "Disconnected — Resume";
- `busy`: too many live views are open (the daemon allows 4), whether refused at the
  start or by the stream's first event;
- `failed`: it could not start for another reason.


`export interface Live` › **`close(): void;`**

Stops the stream; safe to call before it has opened and more than once.

**`export function openLive(`**

Opens a stream with `start` and reports its state through `onState`. Closing before the
stream has opened cancels it as soon as it does, so an unmounted view never leaks one.


**`export function onVisibilityChange(`**

Calls `hidden` when the page is hidden (the window minimised, the phone app
backgrounded) and `visible` when it is shown again. Returns the function that stops
listening. Live views use it to end their stream while nobody can see it.


## `apps/ui/src/lib/logs.ts`

**`export const LEVELS = ["trace", "debug", "info", "warn", "error"] as const;`**

Log levels, quietest first.

**`export const LOG_CAPACITY = 10_000;`**

The view keeps this many lines; older ones are dropped.

**`export const LOG_HISTORY = 1000;`**

Lines of history asked for when the view opens (or resumes).

**`export function levelOf(line: string): Level | null`**

The line's level token, or `null` for a line without one (a continuation line).

**`export function splitMatches(text: string, query: string): Piece[]`**

`text` split around case-insensitive matches of `query`, for highlighting.

## `apps/ui/src/lib/monogram.ts`

**`export function monogram(name: string): string`**

Two letters for a device's monogram: the first grapheme of the first two words, or
the first two graphemes of a single word, upper-cased. Graphemes (not code units)
keep emoji such as "👩‍💻" whole. An empty name gives "?".


## `apps/ui/src/lib/probe.test.ts`

**On** `const tens = Array.from({ length: 20 }, (_, i) => (i + 1) * 10);`

10..200

## `apps/ui/src/lib/probe.ts`

**`export const PROBE = { count: 20, intervalMs: 1000, timeoutMs: 30_000 } as const;`**

The latency probe Settings runs: 20 samples, one a second, each allowed 30 s.

**`export function percentile(values: readonly number[], p: number): number | null`**

The `p`th percentile (0–100) by the nearest-rank method: the smallest value with at least
p % of the values at or below it. `null` for no values.


`export interface ProbeSummary` › **`ok: number;`**

Samples that answered.

`export interface ProbeSummary` › **`failed: number;`**

Samples that failed (an error, or no time).

**`export function summarize(samples: readonly ProbeSampleDto[]): ProbeSummary`**

p50, p95 and max over the samples that answered, and how many failed.

**`export function niceCeiling(max: number): number`**

A round ceiling for the chart's y axis: 1, 2 or 5 × 10ⁿ, at least 10 ms.

## `apps/ui/src/lib/qr.ts`

**`export interface QrShape`**

The geometry of a QR code: everything needed to draw it, and nothing else.

**`export function parseQr(svg: string): QrShape | null`**

Reads the invite's QR (`InviteDto.qrSvg`) as data, never as markup: only the root
`viewBox` and the `d` of each `<path>` are kept, and both must look like plain geometry.
The caller draws a fresh `<svg>` from them, so nothing else from the string (attributes,
scripts, styles, links) can reach the page. `null` when the string is not a usable QR.


## `apps/ui/src/lib/ringbuffer.ts`

**`export class RingBuffer<T>`**

A fixed-capacity FIFO: once full, each push drops the oldest item. O(1) push.

`export class RingBuffer<T>` › **`toArray(): T[]`**

Oldest first.

`export class RingBuffer<T>` › **`slice(start: number, end: number = this.#length): T[]`**

Items `start` (inclusive) to `end` (exclusive), oldest first, like `Array.slice`
 with non-negative bounds; costs only the items returned.

## `apps/ui/src/lib/router.ts`

**`export type Route =`**

The app's screens, addressed by the URL hash (`#/services/blog`).

**`export function parseHash(hash: string): Route`**

Parse a location hash; anything unknown or malformed is Home.

**`export function hrefOf(route: Route): string`**

The hash for a route, suitable for `href` or `navigate`.

**`export const route = readable<Route>(parseHash(globalThis.location?.hash ?? ""), (set) =>`**

The current route, following `hashchange`.

**`export function navigate(to: Route, { replace = false }: { replace?: boolean } = {}): void`**

Go to a route. `replace` swaps the history entry (for redirects such as first run).

## `apps/ui/src/lib/service.ts`

**`export const DEFAULT_LIMITS: LimitsDto =`**

The daemon's defaults for a new service (mesh-proto `Limits::default`).

**`export const LIMIT_BOUNDS =`**

The daemon's bounds (mesh-proto `service.rs`).

**`export function validServiceName(name: string): boolean`**

`[a-z0-9-]{1,32}`, as the daemon checks it.

**`export function nameFromPath(path: string): string`**

A service name offered from a picked path: its last segment (a file loses its extension),
lowercased, with everything outside the daemon's alphabet turned into single dashes.
Android tree URIs are percent-encoded (`…/tree/primary%3ASites%2Fblog`), so decode first.


`export function nameFromPath(…)` › **`}`** (note)

A path with a stray % stays as it is.

**`export function displayPath(path: string): string`**

The last segment of a path or tree URI, for showing what was picked.

`export function displayPath(…)` › **`}`** (note)

Shown as it is.

**`export function validOutbound(entry: string): boolean`**

A `host:port` outbound entry the daemon accepts (non-empty host, a u16 port).

**`export function hueOf(id: string): number`**

A host's accent hue from its id, as Rust derives it: first two bytes, mod 360.

**`export function hostsOf(s: ServiceDto, members: MemberDto[]): HostView[]`**

The hosts running `s`, named and coloured from `members` (an unknown id by its prefix).

**`export function listNames(names: string[]): string`**

"Desk", "Desk and Pixel", "Desk, Pixel and Server".

**`export function localState(s: ServiceDto): { text: string; tone: Tone; detail?: string }`**

How the service is doing on this device, in words (with a tone for colour).

**`export function hostMembers(members: MemberDto[]): MemberDto[]`**

Members that can run services: effective hosts.

**`export function selectedBy(p: PlacementDto, hosts: MemberDto[]): MemberDto[]`**

Which of `hosts` a placement selects (the daemon's rule, for a live preview).

**`export function placementReady(p: PlacementDto): boolean`**

A placement that can be sent: tags or nodes need at least one entry.

**`export function plain(n: number): string`**

A limit value for an input: no trailing zeros ("10", "2.5", "0.75").

## `apps/ui/src/lib/stores.ts`

**`export const status = writable<StatusDto | null>(null);`**

The daemon's status, `null` until the first answer.

**`export const members = writable<MemberDto[]>([]);`**

Mesh members (empty until the node runs).

**`export const services = writable<ServiceDto[]>([]);`**

Deployed services (empty until the node runs).

**`export const banner = writable<BannerState | null>(null);`**

The top banner: the daemon can't be reached, the node is stopped, or it is starting.

**`function fail(e: unknown): void`**

Applies a poll failure: the daemon-level codes raise the banner, others are left to screens.

**`function poll(): Promise<void>`**

One poll, unless one is already running (then that one's promise).

**`export function refreshNow(): Promise<void>`**

Refresh now, e.g. right after a mutating command. If a poll is already running it may
have read the state from before the mutation, so a fresh one follows it.


**`export function startPoller(`**

Polls status, members and services every `intervalMs` while the page is visible (this
also pauses the Android app in the background). A tick while a poll is pending is
skipped, so requests never overlap. Returns `stop()`.


**`export const toasts = writable<ToastItem[]>([]);`**

Success toasts (errors are shown inline, near the control that failed).

## `apps/ui/src/lib/theme.ts`

**`export type Theme = "system" | "light" | "dark";`**

"system" follows `prefers-color-scheme`; the others pin `[data-theme]` on <html>.

**`export function applyTheme(root: HTMLElement = document.documentElement): () => void`**

Mirrors the theme onto <html> and remembers it. Call once at start-up.

`export function applyTheme(…)` › **`}`** (note)

Storage can be unavailable; the choice then lasts for this session only.

## `apps/ui/src/routes/AddDevice.svelte`

`interface Props` › **`now?: () => number;`**

The clock (tests pass a fake one).

**`const EXPIRY_MIN = [5, 15, 60] as const;`**

Invite lifetimes the daemon accepts, in minutes (ttl_s 300, 900, 3600).

**`let before: Set<string> | null = null;`**

Member ids present when the invite was made; anyone else has joined through it.

## `apps/ui/src/routes/DeclareFresh.svelte`

`interface Props` › **`disabled?: boolean;`**

The daemon declares only a running node (and refuses while it re-bootstraps).

## `apps/ui/src/routes/Deploy.svelte`

**`function rearmTarget()`**

Only another deploy's finished outcome may put an unused target back in the store.

**`function adopt()`**

A failed deploy comes back as its placement step, with the error, ready to retry.

**`function another()`**

Start again from the first step, forgetting a finished deploy.

**`function change()`**

"Change" keeps a redeploy's fixed name and kind; a fresh deploy starts over.

## `apps/ui/src/routes/Deploy.test.ts`

**`async function startBlog()`**

Picks C:/Sites/blog and presses Deploy; the upload stays pending until `finish`.

## `apps/ui/src/routes/DeviceCard.svelte`

`interface Props` › **`arrive?: boolean;`**

Slides in: the member has just appeared.

`interface Props` › **`now?: number;`**

The time "last seen" is measured from.

**`const FOLD = 5;`**

Tags shown before the rest fold behind "+n".

**`function openTags()`**

"Edit tags…" in another device's menu: a sheet with [`TagEditor`] that saves through
`setTagsOf` (any member may change another's tags). This device's tags are edited in
Settings instead.

## `apps/ui/src/routes/FirstRun.svelte`

**`const PREVIEW_HUE = 172;`**

The hue the preview tile uses before this device has an id (the app's own teal).

## `apps/ui/src/routes/Home.svelte`

**`const ordered = $derived(`**

This device first, then the others online first, then by name.

**`let openFailed: string | null = $state(null);`**

The address that could not be opened in the browser, shown inline.

## `apps/ui/src/routes/Home.test.ts`

**On** `const name = (i: number) => 'Device-${String(i).padStart(2, "0")}-${"x".repeat(20)}';`

30 chars

## `apps/ui/src/routes/Logs.svelte`

`interface Entry` › **`n: number;`**

Arrival number: a stable key.

**`const ROW = 20;`**

Every row is one line high, so the list can be windowed by arithmetic.

**`const OVERSCAN = 12;`**

Rows drawn beyond each edge of the viewport, so fast scrolling doesn't flash.

**`const FALLBACK_HEIGHT = 600;`**

The viewport height assumed before layout (and in tests, which have none).

**`let version = $state(0);`**

The buffer itself is not reactive. A new line bumps `version` only if no bump is waiting
to be read, so a burst of lines costs one state write, not one per line; `seen` (read
by the flush) re-arms it.


**`let pendingCount = 0;`**

Lines that arrived while paused (plain: read through `seen`).

**`const total = $derived.by(() =>`**

How many lines the view holds (live, or as frozen by Pause).

**`const matches: Entry[] | null = $derived.by(() =>`**

Only a filter needs every line; otherwise the view reads just its window.

**`const pool = $derived(Array.from({ length: rowsInView + 2 * OVERSCAN }, (_, i) => i));`**

One element per row the viewport can show, plus the overscan on each side.

**`function paint(el: HTMLElement, entry: Entry | undefined, q: string)`**

Draws one line into a pooled row: plain text, or text with the search hits marked
 (built from DOM nodes, never HTML strings).

**`let replaceOnFirstLine = false;`**

Set while (re)connecting: the lines on screen stay until the new stream's first line
arrives, so a Resume that fails again keeps the lines that explain the disconnect.


**`function resume()`**

"Disconnected — Resume": reconnect and follow again (a paused view would stay frozen).

**`let suspended = false;`**

Set while the page is hidden and its follow was ended for that reason.

## `apps/ui/src/routes/Logs.test.ts`

**`function setVisibility(state: DocumentVisibilityState)`**

Hides or shows the page, as minimising the window or backgrounding the phone does.

## `apps/ui/src/routes/NoDaemon.svelte`

**`const LOG_PATH: Record<Exclude<Platform, "android">, string> =`**

Where `meshd run` writes its log: `<user dir>/meshd.log` (apps/desktop `launch.rs`).

**`let meshd: string | null | undefined = $state(undefined);`**

The `meshd` found next to the app or on PATH; `undefined` while looking.

**`let startError: string | null = $state(null);`**

Why the daemon last refused to start (incompatible data), when it left that word.

**`let noAccess = $state(false);`**

The service is installed but this account may not reach it (Linux: not in the group).

**`const shown: Problem | null = $derived(`**

An action's problem first; otherwise the daemon's own refusal; otherwise no access.

`async function loadStartError(…)` › **`}`** (note)

No connection info: the screen works without it.

## `apps/ui/src/routes/OutboundEditor.svelte`

`interface Props` › **`value: string[];`**

The allowlist shown; changes come back through `onchange`.

## `apps/ui/src/routes/PlacementEditor.svelte`

`interface Props` › **`value: PlacementDto;`**

The placement shown; the editor is controlled, changes come back through `onchange`.

`interface Props` › **`hosts: MemberDto[];`**

Effective hosts: the devices a placement can select.

`interface Props` › **`service?: string;`**

The service's name, for the preview sentence.

**`const allTags = $derived(`**

Every tag a host carries, plus any already chosen or typed here.

## `apps/ui/src/routes/ProbeChart.svelte`

`interface Props` › **`devices: MemberDto[];`**

The other devices in the mesh (this one can't be probed).

**`let target = $state<MemberDto | null>(null);`**

The device the samples on screen belong to.

**`let pausedHidden = $state(false);`**

The measurement was stopped because the page was hidden.

## `apps/ui/src/routes/ResetIdentity.svelte`

**`export const RESET_WORD = "reset";`**

What to type when this device's name isn't known.

**`export function resetConfirmText(name: string | null | undefined): string`**

The text the user types to confirm a reset: this device's name, or `RESET_WORD`. The
daemon reports the name only while it can read the node or `meshd.toml`
(`status_info`); the in-process status Android uses may leave it out.


`interface Props` › **`disabled?: boolean;`**

The daemon accepts a reset only once the node was removed (`reset_identity_by`).

## `apps/ui/src/routes/ServiceDetail.svelte`

**`function redeploy()`**

Deploy picks up the target when its sheet opens: a new payload for this service.

## `apps/ui/src/routes/Services.svelte`

`interface Props` › **`detail?: string | null;`**

The service whose detail sheet is open (`#/services/:name`).

`interface Props` › **`deploying?: boolean;`**

The Deploy sheet is open (`#/deploy`).

**`const SHOWN = 4;`**

Hosts drawn as tiles before the rest fold into "+n".

## `apps/ui/src/routes/Services.test.ts`

**`async function startBlogFromTheList()`**

Opens Deploy over the list and starts "blog"; the upload stays pending.

## `apps/ui/src/routes/TagEditor.svelte`

A device's tags as removable chips plus an "Add a tag" field. Every add or remove calls
`onsave` with the whole new list at once; there is no separate save step. The list
shows the pending value until `onsave` settles, then follows the `tags` prop again. On
failure the error shows inline and a typed tag stays in the field.

**`const MAX_TAGS = 16;`**

The daemon's limits on a member's tags (mesh-proto `join.rs`), with `MAX_TAG_BYTES`.

## `apps/ui/src/routes/Settings.svelte`

**`const MAX_NAME_BYTES = 64;`**

The daemon's limit on this device's name (mesh-proto `join.rs`).

**`async function saveTags(next: string[])`**

Saves only the tags (`setInfo({ tags })`) as soon as [`TagEditor`] changes them. "Save
name" saves only the name, so neither step overwrites the other.

**`function mappingsValue(): { value: string } | { problem: string }`**

The mappings in `config set`'s format ("7801=sync,9000=web"), or the first problem.

**`<section class="group" aria-labelledby="{uid}-device">`** (note)

This device

**`<section class="group" aria-labelledby="{uid}-ports">`** (note)

Port mappings

**`<section class="group" aria-labelledby="{uid}-relay">`** (note)

Relay

**`<section class="group" aria-labelledby="{uid}-look">`** (note)

Appearance

**`<section class="group" aria-labelledby="{uid}-battery">`** (note)

Battery (Android)

**`<section class="group" aria-labelledby="{uid}-latency">`** (note)

Latency

**`<section class="group danger" aria-labelledby="{uid}-danger">`** (note)

Danger zone

## `apps/ui/src/routes/Settings.test.ts`

**On** `expect(api.desktop.connection).toHaveBeenCalledTimes(1);`

only by the desktop mount

## `apps/ui/src/routes/fixtures.ts`

**`export const QR_SVG =`**

A minimal QR as the Rust side renders it: one path, a viewBox, nothing else.

## `apps/ui/svelte.config.js`

**`export default`**

@type {import("@sveltejs/vite-plugin-svelte").SvelteConfig}
