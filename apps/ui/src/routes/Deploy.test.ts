import { fireEvent, render, screen } from "@testing-library/svelte";
import { get } from "svelte/store";
import { beforeEach, expect, it, vi } from "vitest";
import { member, running, service } from "./fixtures";

const api = vi.hoisted(() => ({
  platform: vi.fn(),
  status: vi.fn(),
  members: vi.fn(),
  services: vi.fn(),
  deployWasmFile: vi.fn(),
  desktop: { pickFolder: vi.fn(), pickFile: vi.fn(), deployStaticDir: vi.fn() },
  android: { pickTree: vi.fn(), pickWasm: vi.fn(), deployStaticTree: vi.fn() },
}));
vi.mock("../lib/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/api")>()),
  api,
}));

import { deployState, redeployTarget, resetDeployForTests, startDeploy } from "../lib/deploy";
import { members, services, status, toasts } from "../lib/stores";
import Deploy from "./Deploy.svelte";

const DESK = member({ id: "aa11", name: "Desk", isSelf: true, tags: ["desktop"] });
const DEFAULT_LIMITS = { memoryMb: 64, requestTimeoutMs: 10_000, maxBodyBytes: 8 * 1024 * 1024 };

beforeEach(() => {
  vi.clearAllMocks();
  api.platform.mockResolvedValue("desktop-windows");
  api.status.mockResolvedValue(running());
  api.members.mockResolvedValue([DESK]);
  api.services.mockResolvedValue([]);
  status.set(running());
  members.set([DESK]);
  services.set([]);
  toasts.set([]);
  resetDeployForTests();
});

function open(onclose = vi.fn()) {
  render(Deploy, { open: true, onclose });
  return onclose;
}

it("deploy_static_shows_progress_and_done", async () => {
  api.desktop.pickFolder.mockResolvedValue("C:\\Sites\\My Blog");
  let report: (n: number) => void = () => {};
  let finish: (s: unknown) => void = () => {};
  api.desktop.deployStaticDir.mockImplementation(
    (_p: string, _n: string, _o: unknown, onProgress: (n: number) => void) => {
      report = onProgress;
      onProgress(0);
      return new Promise((resolve) => (finish = resolve));
    },
  );
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  // The name is offered from the folder, in the daemon's alphabet.
  const name = await screen.findByLabelText("Service name");
  expect(name).toHaveValue("my-blog");
  await fireEvent.click(screen.getByRole("button", { name: "Next" }));

  expect(screen.getByRole("radio", { name: "All hosts" })).toBeChecked();
  await fireEvent.click(screen.getByRole("button", { name: "Deploy my-blog" }));

  expect(api.desktop.deployStaticDir).toHaveBeenCalledWith(
    "C:\\Sites\\My Blog",
    "my-blog",
    { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
    expect.any(Function),
  );
  const bar = await screen.findByRole("progressbar");
  expect(bar).toBeInTheDocument();
  expect(screen.getByText(/0 B read/)).toBeInTheDocument();

  report(640_000);
  await vi.waitFor(() => expect(screen.getByText(/640 kB read/)).toBeInTheDocument());
  report(1_200_000);
  await vi.waitFor(() => expect(screen.getByText(/1\.2 MB read/)).toBeInTheDocument());

  api.services.mockResolvedValue([service({ name: "my-blog" })]);
  finish(service({ name: "my-blog" }));
  expect(await screen.findByRole("heading", { name: "my-blog is deployed" })).toBeInTheDocument();
  expect(screen.queryByRole("progressbar")).toBeNull();
  expect(screen.getByRole("link", { name: "Open my-blog" })).toHaveAttribute(
    "href",
    "#/services/my-blog",
  );
});

it("deploy_picker_cancel_is_quiet", async () => {
  api.desktop.pickFolder.mockRejectedValue({
    code: "pickerCancelled",
    message: "cancelled",
    hint: null,
    reason: null,
  });
  api.desktop.pickFile.mockResolvedValue(null);
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  await vi.waitFor(() => expect(api.desktop.pickFolder).toHaveBeenCalled());
  await fireEvent.click(screen.getByRole("button", { name: /wasm/i }));
  await vi.waitFor(() => expect(api.desktop.pickFile).toHaveBeenCalledWith("wasm"));
  await new Promise((r) => setTimeout(r, 0));

  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.queryByLabelText("Service name")).toBeNull();
  // Still on the first step, ready to choose again.
  expect(screen.getByRole("button", { name: /site folder/i })).toBeEnabled();
});

it("deploy_error_names_file", async () => {
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog");
  api.desktop.deployStaticDir.mockRejectedValue({
    code: "invalidArgument",
    message: "file too large: C:/Sites/blog/media/big.bin (80 MB, the limit is 64 MB)",
    hint: "Leave large files out of the site folder.",
    reason: null,
  });
  open();
  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  await fireEvent.click(await screen.findByRole("button", { name: "Next" }));
  await fireEvent.click(screen.getByRole("button", { name: "Deploy blog" }));

  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("/big.bin");
  expect(alert).toHaveTextContent("Leave large files out of the site folder.");
  // Inline, on the step that can retry it.
  expect(screen.getByRole("button", { name: "Deploy blog" })).toBeEnabled();
});

it("deploy_wasm_on_desktop_uses_the_file_picker", async () => {
  api.desktop.pickFile.mockResolvedValue("D:/build/Hello_World.wasm");
  api.deployWasmFile.mockResolvedValue(service({ name: "hello-world", kind: "wasm" }));
  open();
  await fireEvent.click(await screen.findByRole("button", { name: /wasm/i }));
  expect(await screen.findByLabelText("Service name")).toHaveValue("hello-world");
  await fireEvent.click(screen.getByRole("button", { name: "Next" }));
  await fireEvent.click(screen.getByRole("radio", { name: "Hosts with tags" }));
  await fireEvent.click(screen.getByRole("button", { name: "desktop" }));
  await fireEvent.click(screen.getByRole("button", { name: "Deploy hello-world" }));
  expect(api.deployWasmFile).toHaveBeenCalledWith("D:/build/Hello_World.wasm", "hello-world", {
    limits: DEFAULT_LIMITS,
    placement: { kind: "tags", tags: ["desktop"] },
    outbound: [],
  });
  expect(
    await screen.findByRole("heading", { name: "hello-world is deployed" }),
  ).toBeInTheDocument();
});

it("deploy_on_android_uses_the_tree_and_wasm_pickers", async () => {
  api.platform.mockResolvedValue("android");
  api.android.pickTree.mockResolvedValue(
    "content://com.android.externalstorage.documents/tree/primary%3ASites%2Fphotos",
  );
  api.android.deployStaticTree.mockResolvedValue(service({ name: "photos" }));
  api.android.pickWasm.mockResolvedValue("/data/user/0/app/cache/picked/tool.wasm");
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(await screen.findByLabelText("Service name")).toHaveValue("photos");
  await fireEvent.click(screen.getByRole("button", { name: "Next" }));
  await fireEvent.click(screen.getByRole("button", { name: "Deploy photos" }));
  expect(api.android.deployStaticTree).toHaveBeenCalledWith(
    "content://com.android.externalstorage.documents/tree/primary%3ASites%2Fphotos",
    "photos",
    { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
    expect.any(Function),
  );
  expect(api.desktop.pickFolder).not.toHaveBeenCalled();
  expect(await screen.findByRole("heading", { name: "photos is deployed" })).toBeInTheDocument();

  await fireEvent.click(screen.getByRole("button", { name: "Deploy another" }));
  await fireEvent.click(await screen.findByRole("button", { name: /wasm/i }));
  expect(await screen.findByLabelText("Service name")).toHaveValue("tool");
  expect(api.android.pickWasm).toHaveBeenCalled();
  expect(api.desktop.pickFile).not.toHaveBeenCalled();
});

it("deploy_name_follows_the_daemon_rules", async () => {
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog");
  services.set([service({ name: "blog", version: 3 })]);
  open();
  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  const name = await screen.findByLabelText("Service name");
  // An existing name is allowed: the deploy is its next version.
  expect(screen.getByText(/replaces blog v3/i)).toBeInTheDocument();
  await fireEvent.input(name, { target: { value: "My Blog!" } });
  await fireEvent.click(screen.getByRole("button", { name: "Next" }));
  expect(screen.getByRole("alert")).toHaveTextContent(
    "Use 1 to 32 lowercase letters, digits and dashes",
  );
  expect(screen.queryByRole("radio", { name: "All hosts" })).toBeNull();
});

/** Picks C:/Sites/blog and presses Deploy; the upload stays pending until `finish`. */
async function startBlog() {
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog");
  const done: { finish: (s: unknown) => void; fail: (e: unknown) => void } = {
    finish: () => {},
    fail: () => {},
  };
  api.desktop.deployStaticDir.mockReturnValue(
    new Promise((resolve, reject) => {
      done.finish = resolve;
      done.fail = reject;
    }),
  );
  const view = render(Deploy, { open: true, onclose: vi.fn() });
  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  await fireEvent.click(await screen.findByRole("button", { name: "Next" }));
  await fireEvent.click(screen.getByRole("button", { name: "Deploy blog" }));
  expect(await screen.findByRole("progressbar")).toBeInTheDocument();
  return { view, done };
}

it("deploy_reopened_while_sending_shows_it_and_cannot_start_another", async () => {
  const { view, done } = await startBlog();

  await view.rerender({ open: false, onclose: vi.fn() });
  await view.rerender({ open: true, onclose: vi.fn() });
  // The running deploy, not a fresh first step that could start a second one.
  expect(await screen.findByRole("progressbar", { name: "Deploying blog" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /site folder/i })).toBeNull();
  expect(screen.queryByRole("button", { name: /^Deploy / })).toBeNull();
  // Nor can anything else start one meanwhile.
  expect(
    startDeploy({
      name: "blog",
      kind: "static",
      path: "C:/Sites/blog",
      opts: { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
      platform: "desktop-windows",
    }),
  ).toBe(false);
  expect(api.desktop.deployStaticDir).toHaveBeenCalledTimes(1);

  done.finish(service({ name: "blog" }));
  // The sheet is open, so it says so itself.
  expect(await screen.findByRole("heading", { name: "blog is deployed" })).toBeInTheDocument();
});

it("deploy_closed_while_sending_ends_with_a_toast", async () => {
  const { view, done } = await startBlog();
  await view.rerender({ open: false, onclose: vi.fn() });
  done.finish(service({ name: "blog" }));
  await vi.waitFor(() => expect(get(toasts).map((t) => t.message)).toContain("Deployed blog"));
  expect(get(deployState)).toBeNull();
});

it("deploy_fail_after_close_shows_in_the_reopened_sheet", async () => {
  const { view, done } = await startBlog();
  await view.rerender({ open: false, onclose: vi.fn() });
  done.fail({
    code: "invalidArgument",
    message: "file too large: C:/Sites/blog/big.bin",
    hint: "Leave large files out of the site folder.",
    reason: null,
  });
  await vi.waitFor(() => expect(get(deployState)?.status).toBe("failed"));
  expect(get(toasts)).toEqual([]);

  await view.rerender({ open: true, onclose: vi.fn() });
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("Couldn't deploy blog");
  expect(alert).toHaveTextContent("big.bin");
  expect(alert).toHaveTextContent("Leave large files out of the site folder.");
  // Back on its placement step, ready to try again.
  expect(screen.getByRole("button", { name: "Deploy blog" })).toBeEnabled();
});

it("redeploy_prefills_placement_and_skips_the_name_step", async () => {
  const placed = service({
    name: "blog",
    kind: "static",
    version: 2,
    placement: { kind: "nodes", ids: ["aa11"] },
  });
  services.set([placed]);
  redeployTarget.set({ name: "blog", kind: "static", placement: placed.placement });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog-v3");
  api.desktop.deployStaticDir.mockResolvedValue(service({ name: "blog", version: 3 }));
  open();

  // The name is already known, so neither the step nor the field appears.
  expect(screen.getByRole("list", { name: "Steps" })).not.toHaveTextContent("Name");
  expect(screen.queryByRole("button", { name: /wasm/i })).toBeNull();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(screen.queryByLabelText("Service name")).toBeNull();
  expect(screen.getByRole("radio", { name: "Chosen hosts" })).toBeChecked();
  expect(screen.getByRole("button", { name: "Desk" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText(/replaces blog v2 with v3/i)).toBeInTheDocument();

  await fireEvent.click(screen.getByRole("button", { name: "Deploy blog" }));
  expect(api.desktop.deployStaticDir).toHaveBeenCalledWith(
    "C:/Sites/blog-v3",
    "blog",
    { limits: placed.limits, placement: placed.placement, outbound: placed.outbound },
    expect.any(Function),
  );
  expect(get(redeployTarget)).toBeNull();
});

it("redeploy_of_a_deployed_service_offers_only_its_own_kind", async () => {
  const worker = service({
    name: "worker",
    kind: "wasm",
    version: 4,
    placement: { kind: "tags", tags: ["desktop"] },
    limits: { memoryMb: 128, requestTimeoutMs: 2500, maxBodyBytes: 16 * 1024 * 1024 },
    outbound: ["db.lan:5432"],
  });
  services.set([worker]);
  redeployTarget.set({ name: "worker", kind: "wasm", placement: worker.placement });
  api.desktop.pickFile.mockResolvedValue("D:/build/worker-v5.wasm");
  api.deployWasmFile.mockResolvedValue(service({ name: "worker", kind: "wasm", version: 5 }));
  open();

  expect(screen.queryByRole("button", { name: /site folder/i })).toBeNull();
  expect(screen.getByRole("button", { name: /wasm/i })).toBeInTheDocument();

  await fireEvent.click(screen.getByRole("button", { name: /wasm/i }));
  expect(api.desktop.pickFile).toHaveBeenCalledWith("wasm");
  expect(screen.queryByLabelText("Service name")).toBeNull();
  expect(await screen.findByRole("radio", { name: "Hosts with tags" })).toBeChecked();
  expect(screen.getByRole("button", { name: "desktop" })).toHaveAttribute("aria-pressed", "true");

  await fireEvent.click(screen.getByRole("button", { name: "Deploy worker" }));
  expect(api.deployWasmFile).toHaveBeenCalledWith("D:/build/worker-v5.wasm", "worker", {
    limits: worker.limits,
    placement: worker.placement,
    outbound: worker.outbound,
  });
});

it("deploy_again_without_a_kind_offers_both_kinds", async () => {
  services.set([]);
  redeployTarget.set({ name: "gone" });
  api.desktop.pickFolder.mockResolvedValue(null);
  api.desktop.pickFile.mockResolvedValue("D:/build/gone.wasm");
  api.deployWasmFile.mockResolvedValue(service({ name: "gone", kind: "wasm" }));
  open();

  expect(screen.getByRole("button", { name: /site folder/i })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /wasm/i })).toBeInTheDocument();

  // Both pickers are reachable; cancelling the folder leaves the fixed name untouched.
  await fireEvent.click(screen.getByRole("button", { name: /site folder/i }));
  await vi.waitFor(() => expect(api.desktop.pickFolder).toHaveBeenCalled());
  expect(screen.queryByLabelText("Service name")).toBeNull();

  await fireEvent.click(screen.getByRole("button", { name: /wasm/i }));
  expect(screen.getByRole("radio", { name: "All hosts" })).toBeChecked();
  await fireEvent.click(screen.getByRole("button", { name: "Deploy gone" }));
  expect(api.deployWasmFile).toHaveBeenCalledWith("D:/build/gone.wasm", "gone", {
    limits: DEFAULT_LIMITS,
    placement: { kind: "allHosts" },
    outbound: [],
  });
});

it("redeploy_keeps_its_name_and_hides_an_older_deploy_failure", async () => {
  deployState.set({
    name: "first",
    kind: "static",
    path: "C:/Sites/first",
    opts: { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
    platform: "desktop-windows",
    bytes: 0,
    status: "failed",
    error: { code: "invalidArgument", message: "old failure", hint: null, reason: null },
  });
  services.set([service({ name: "blog", kind: "static" })]);
  redeployTarget.set({ name: "blog", kind: "static", placement: { kind: "allHosts" } });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog-v2");
  api.desktop.deployStaticDir.mockResolvedValue(service({ name: "blog", version: 2 }));
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(screen.queryByLabelText("Service name")).toBeNull();
  // The failure belongs to "first", not to this redeploy's "blog".
  expect(screen.queryByText(/old failure/)).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
  await fireEvent.click(screen.getByRole("button", { name: "Deploy blog" }));
  expect(api.desktop.deployStaticDir).toHaveBeenCalledWith(
    "C:/Sites/blog-v2",
    "blog",
    expect.objectContaining({ placement: { kind: "allHosts" } }),
    expect.any(Function),
  );
});

it("change_keeps_a_redeploys_name_and_kind", async () => {
  services.set([service({ name: "blog", kind: "static" })]);
  redeployTarget.set({ name: "blog", kind: "static", placement: { kind: "allHosts" } });
  api.desktop.pickFolder
    .mockResolvedValueOnce("C:/Sites/one")
    .mockResolvedValueOnce("C:/Sites/two");
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(screen.getByRole("radio", { name: "All hosts" })).toBeChecked();
  await fireEvent.click(screen.getByRole("button", { name: "Change" }));
  expect(screen.queryByRole("button", { name: /wasm/i })).toBeNull();
  await fireEvent.click(screen.getByRole("button", { name: /site folder/i }));
  expect(screen.queryByLabelText("Service name")).toBeNull();
  expect(screen.getByRole("button", { name: "Deploy blog" })).toBeInTheDocument();
});

it("a_later_plain_deploy_still_asks_for_a_name", async () => {
  redeployTarget.set({ name: "blog", kind: "static", placement: { kind: "allHosts" } });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog-v2");
  const view = render(Deploy, { open: true, onclose: vi.fn() });
  expect(screen.queryByLabelText("Service name")).toBeNull();

  // Picking consumes the redeploy intent; closing after that leaves nothing to re-arm.
  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(screen.queryByLabelText("Service name")).toBeNull();
  await view.rerender({ open: false, onclose: vi.fn() });
  await view.rerender({ open: true, onclose: vi.fn() });

  api.desktop.pickFolder.mockResolvedValue("C:/Sites/fresh");
  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(await screen.findByLabelText("Service name")).toHaveValue("fresh");
  expect(screen.getByRole("list", { name: "Steps" })).toHaveTextContent("Name");
  await fireEvent.click(screen.getByRole("button", { name: "Change" }));
  expect(screen.getByRole("button", { name: /wasm/i })).toBeInTheDocument();
});

it("abandoned_redeploy_does_not_hijack_the_next_plain_deploy", async () => {
  redeployTarget.set({ name: "blog", kind: "static", placement: { kind: "allHosts" } });
  const view = render(Deploy, { open: true, onclose: vi.fn() });
  expect(screen.queryByLabelText("Service name")).toBeNull();

  // No pick, no displacing outcome: closing abandons the request.
  await view.rerender({ open: false, onclose: vi.fn() });
  await view.rerender({ open: true, onclose: vi.fn() });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/fresh");
  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  expect(await screen.findByLabelText("Service name")).toHaveValue("fresh");
  await fireEvent.click(screen.getByRole("button", { name: "Change" }));
  expect(screen.getByRole("button", { name: /wasm/i })).toBeInTheDocument();
});

it("redeploy_shows_a_failure_of_its_own_service", async () => {
  deployState.set({
    name: "blog",
    kind: "static",
    path: "C:/Sites/blog-v1",
    opts: { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
    platform: "desktop-windows",
    bytes: 0,
    status: "failed",
    error: { code: "invalidArgument", message: "same failure", hint: null, reason: null },
  });
  services.set([service({ name: "blog", kind: "static" })]);
  redeployTarget.set({ name: "blog", kind: "static", placement: { kind: "allHosts" } });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog-v2");
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("Couldn't deploy blog");
  expect(alert).toHaveTextContent("same failure");
});

it("redeploy_target_survives_another_deploy_finishing", async () => {
  let finish: (s: unknown) => void = () => {};
  api.desktop.deployStaticDir.mockImplementation(
    () => new Promise((resolve) => (finish = resolve)),
  );
  startDeploy({
    name: "other",
    kind: "static",
    path: "C:/Sites/other",
    opts: { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
    platform: "desktop-windows",
  });
  const target = { name: "blog", kind: "static", placement: { kind: "allHosts" } } as const;
  redeployTarget.set({ ...target });
  services.set([service({ name: "blog", kind: "static" })]);
  open();

  expect(await screen.findByRole("progressbar", { name: "Deploying other" })).toBeInTheDocument();
  finish(service({ name: "other" }));
  expect(await screen.findByRole("button", { name: "Deploy another" })).toBeInTheDocument();
  await fireEvent.click(screen.getByRole("button", { name: "Deploy another" }));

  expect(get(redeployTarget)).toEqual(target);
});

it("redeploy_target_survives_a_route_change_from_the_open_link", async () => {
  let finish: (s: unknown) => void = () => {};
  api.desktop.deployStaticDir.mockImplementation(
    () => new Promise((resolve) => (finish = resolve)),
  );
  startDeploy({
    name: "other",
    kind: "static",
    path: "C:/Sites/other",
    opts: { limits: DEFAULT_LIMITS, placement: { kind: "allHosts" }, outbound: [] },
    platform: "desktop-windows",
  });
  const target = { name: "blog", kind: "static", placement: { kind: "allHosts" } } as const;
  redeployTarget.set({ ...target });
  const view = render(Deploy, { open: true, onclose: vi.fn() });

  expect(await screen.findByRole("progressbar", { name: "Deploying other" })).toBeInTheDocument();
  finish(service({ name: "other" }));
  const link = await screen.findByRole("link", { name: "Open other" });
  await fireEvent.click(link);
  // A bare link changes the route; the parent closes the sheet without calling close().
  await view.rerender({ open: false, onclose: vi.fn() });

  expect(get(redeployTarget)).toEqual(target);
});

it("invalid_redeploy_target_name_keeps_the_name_step", async () => {
  services.set([]);
  redeployTarget.set({ name: "BOGUS!", kind: "static", placement: { kind: "allHosts" } });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/fixed");
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  const field = await screen.findByLabelText("Service name");
  expect(field).toHaveValue("BOGUS!");
  expect(screen.getByRole("alert")).toHaveTextContent(/lowercase letters/i);
  expect(screen.getByRole("list", { name: "Steps" })).toHaveTextContent("Name");
  expect(screen.queryByRole("radio", { name: "All hosts" })).toBeNull();
});

it("redeploy_pick_and_change_keep_focus_in_the_sheet", async () => {
  services.set([service({ name: "blog", kind: "static" })]);
  redeployTarget.set({ name: "blog", kind: "static", placement: { kind: "allHosts" } });
  api.desktop.pickFolder.mockResolvedValue("C:/Sites/blog-v2");
  open();

  await fireEvent.click(await screen.findByRole("button", { name: /site folder/i }));
  await vi.waitFor(() => {
    const focused = document.activeElement as HTMLElement;
    expect(focused.tagName).toBe("H3");
    expect(focused).toHaveTextContent(/Where should blog run/i);
    expect(screen.getByRole("dialog")).toContainElement(focused);
  });
  await fireEvent.click(screen.getByRole("button", { name: "Change" }));
  await vi.waitFor(() => expect(document.activeElement).toHaveClass("source"));
});
