import { fireEvent, render, screen, within } from "@testing-library/svelte";
import { tick } from "svelte";
import { get } from "svelte/store";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { member, running, service } from "./routes/fixtures";

const api = vi.hoisted(() => ({
  platform: vi.fn(),
  status: vi.fn(),
  members: vi.fn(),
  services: vi.fn(),
  configGet: vi.fn(),
  logsFollow: vi.fn(),
  resetIdentity: vi.fn(),
  desktop: { connection: vi.fn(), locateMeshd: vi.fn(), defaultDeviceName: vi.fn() },
  android: { nodeRunning: vi.fn(), powerPolicyGet: vi.fn() },
}));
vi.mock("./lib/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./lib/api")>()),
  api,
}));

import App from "./App.svelte";
import { resetOtherNodeNoticeForTests } from "./lib/connection";
import { route } from "./lib/router";
import { banner, members, services, status } from "./lib/stores";

let app: ReturnType<typeof render> | null = null;

beforeEach(() => {
  vi.clearAllMocks();
  history.replaceState(null, "", "#/");
  dispatchEvent(new HashChangeEvent("hashchange"));
  try {
    localStorage.clear();
  } catch {
    // ignore
  }
  resetOtherNodeNoticeForTests();
  status.set(null);
  banner.set(null);
  members.set([]);
  services.set([]);
  api.platform.mockResolvedValue("desktop-windows");
  api.members.mockResolvedValue([]);
  api.services.mockResolvedValue([]);
  api.configGet.mockResolvedValue([]);
  api.desktop.connection.mockResolvedValue({
    kind: "system",
    otherRunning: false,
    startError: null,
    noAccess: false,
  });
  api.desktop.locateMeshd.mockResolvedValue("meshd.exe");
  api.desktop.defaultDeviceName.mockResolvedValue("DESK");
  api.android.nodeRunning.mockResolvedValue(false);
  api.android.powerPolicyGet.mockResolvedValue("balanced");
});

afterEach(() => {
  app?.unmount();
  app = null;
});

async function settle() {
  for (let i = 0; i < 8; i++) await tick();
}

it("app_sends_desktop_to_no_daemon_when_unreachable", async () => {
  api.status.mockRejectedValue({
    code: "daemonUnreachable",
    message: "no daemon",
    hint: null,
    reason: null,
  });
  app = render(App);
  await settle();
  expect(get(route).name).toBe("no-daemon");
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
    "Meshnode isn't running on this computer",
  );
});

it("app_sends_android_to_node_stopped", async () => {
  api.platform.mockResolvedValue("android");
  api.status.mockRejectedValue({
    code: "notRunning",
    message: "stopped",
    hint: null,
    reason: null,
  });
  app = render(App);
  await settle();
  expect(get(route).name).toBe("stopped");
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Node stopped");
});

it("app_shows_the_second_node_notice_once", async () => {
  api.status.mockResolvedValue(running());
  api.desktop.connection.mockResolvedValue({
    kind: "system",
    otherRunning: true,
    startError: null,
    noAccess: false,
  });
  app = render(App);
  await settle();
  expect(screen.getByText(/A second, separate node is running as you/)).toBeInTheDocument();
  app.unmount();

  // A new session (the flag is reset), but storage remembers it was shown.
  resetOtherNodeNoticeForTests();
  app = render(App);
  await settle();
  expect(screen.queryByText(/A second, separate node is running as you/)).toBeNull();
});

it("app_removed_device_home_explains_and_offers_reset", async () => {
  api.status.mockResolvedValue(running({ state: "removed", name: "Desk" }));
  app = render(App);
  await settle();
  expect(get(route).name).toBe("home");
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
    "This device was removed from your mesh",
  );
  expect(screen.getByText(/can never rejoin with the same identity/)).toBeInTheDocument();

  // Reset from here: type the name, then First run takes over.
  api.resetIdentity.mockImplementation(async () => {
    api.status.mockResolvedValue(running({ state: "uninitialised", name: null }));
    return running({ state: "uninitialised", name: null });
  });
  await fireEvent.click(screen.getByRole("button", { name: "Reset identity…" }));
  const dialog = screen.getByRole("dialog");
  await fireEvent.input(within(dialog).getByLabelText("Type “Desk” to confirm"), {
    target: { value: "Desk" },
  });
  await fireEvent.click(within(dialog).getByRole("button", { name: "Reset identity" }));
  await settle();
  expect(api.resetIdentity).toHaveBeenCalledTimes(1);
  expect(get(route).name).toBe("first-run");
});

it("app_redeploy_handoff_closes_detail_and_opens_deploy", async () => {
  api.status.mockResolvedValue(running());
  api.members.mockResolvedValue([member({ id: "aa11", name: "Desk", isSelf: true })]);
  api.services.mockResolvedValue([service({ name: "blog", kind: "static" })]);
  members.set([member({ id: "aa11", name: "Desk", isSelf: true })]);
  services.set([service({ name: "blog", kind: "static" })]);
  history.replaceState(null, "", "#/services/blog");
  dispatchEvent(new HashChangeEvent("hashchange"));
  app = render(App);
  await settle();

  expect(screen.getByRole("dialog", { name: "blog" })).toBeInTheDocument();
  await fireEvent.click(screen.getByRole("button", { name: "Redeploy…" }));
  await vi.waitFor(() => expect(get(route).name).toBe("deploy"));
  await settle();

  expect(screen.queryByRole("dialog", { name: "blog" })).toBeNull();
  expect(screen.getByRole("dialog", { name: "Deploy a service" })).toBeInTheDocument();
});
