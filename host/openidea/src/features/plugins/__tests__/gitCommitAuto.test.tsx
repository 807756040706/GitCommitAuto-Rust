import { useMemo } from "react";
import { setLocale } from "@/platform/i18n";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { SettingsFormContext, useSettingsPages } from "@/workbench/contributions";
import { useSettingsFormFor } from "@/features/settings/components/context";
import {
  applySettings,
  closeSettings,
  openSettings,
  stagedValue,
  useSettingsDialog,
} from "@/features/settings/model/staging";
import { MessagesHost } from "@/workbench/messages";
import { SettingsWindow } from "@/features/settings/window/SettingsWindow";
import { useProject } from "@/platform/project";
import { createMemoryPluginsBackend, setPluginsBackend } from "../backend";
import { projectSettings } from "../settings";
import { GitCommitAutoSettings } from "../GitCommitAutoSettings";
import { GIT_COMMIT_AUTO_ID as id, endpointOf, profilesOf } from "../gitCommitAutoModel";
const pageId = `plugins.${id.replace(/\./g, "-")}`;
const run = vi.fn(async (..._args: unknown[]) => JSON.stringify({ busy: false, secrets: {} }));
const writeKey = vi.fn(async () => {});
let dispose: () => void;
beforeEach(async () => {
  await setLocale("zh");
  useProject.setState({ settings: null, project: null });
  openSettings();
  run.mockReset();
  let requestId: string | undefined;
  run.mockImplementation(async (...args: unknown[]) => {
    if (args[1] === "test-connection") {
      expect(writeKey).not.toHaveBeenCalled();
      requestId = JSON.parse(String(args[2])).requestId;
      return "";
    }
    return JSON.stringify({ busy: false, secrets: {}, result: requestId ? { requestId, success: true } : undefined });
  });
  writeKey.mockClear();
  setPluginsBackend({ ...createMemoryPluginsBackend([]), runCommand: run, setSecret: writeKey });
  dispose = projectSettings(id, {
    title: "Git Commit Auto",
    properties: [{ key: "ideaSettingsLayout", title: "Layout", type: "boolean", default: true }],
  });
});
afterEach(() => {
  dispose();
  closeSettings();
  setPluginsBackend(null);
});
function Harness({ failApply = false, scope = "global" }: { failApply?: boolean; scope?: "global" | "project" }) {
  const form = useSettingsFormFor(pageId, scope);
  const value = useMemo(() => (failApply ? { ...form, apply: async () => false } : form), [failApply, form]);
  return (
    <SettingsFormContext.Provider value={value}>
      <GitCommitAutoSettings />
    </SettingsFormContext.Provider>
  );
}
it("replaces only this plugin's native page and keeps the system Settings entry", () => {
  expect(useSettingsPages.getState().pages.get(pageId)?.component).toBe(GitCommitAutoSettings);
  render(<Harness />);
  expect(screen.getByRole("button", { name: "校验并保存" })).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: "提交窗口自动填充" })).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "自定义提示词" })).toBeInTheDocument();
  expect(screen.queryByText("反馈建议")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "发送" })).not.toBeInTheDocument();
  expect(screen.queryByLabelText("API 密钥")).not.toBeInTheDocument();
});
it("adds a named profile with exactly one key field and keeps secret values out of ordinary settings", async () => {
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "新增配置" }));
  expect(screen.getAllByLabelText("API 密钥")).toHaveLength(1);
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-secret" } });
  fireEvent.change(screen.getByRole("textbox", { name: "API 地址" }), { target: { value: "https://example.com/v1" } });
  fireEvent.change(screen.getByRole("textbox", { name: "模型名称" }), { target: { value: "test-model" } });
  const pending = stagedValue(useSettingsDialog.getState(), "global", "plugins");
  expect(JSON.stringify(pending)).not.toContain("synthetic-secret");
  expect(writeKey).not.toHaveBeenCalled();
  act(() => {
    closeSettings();
    openSettings();
  });
  expect(screen.queryByLabelText("API 密钥")).not.toBeInTheDocument();
  expect(writeKey).not.toHaveBeenCalled();
  await waitFor(() => expect(run).toHaveBeenCalled());
});
it("keeps key editing in memory and saves it only after successful verification", async () => {
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "新增配置" }));
  fireEvent.change(screen.getByRole("textbox", { name: "API 地址" }), { target: { value: "https://example.com/v1" } });
  fireEvent.change(screen.getByRole("textbox", { name: "模型名称" }), { target: { value: "m" } });
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-secret" } });
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(writeKey).toHaveBeenCalled());
  expect(writeKey).toHaveBeenCalledWith(id, expect.stringMatching(/^api-profile-/), "synthetic-secret");
  expect(JSON.stringify(useProject.getState().settings)).not.toContain("synthetic-secret");
  expect(screen.getByLabelText("API 密钥")).toHaveValue("");
});
it("does not test when applying the native form fails", async () => {
  render(<Harness failApply />);
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("设置未保存"));
  expect(run.mock.calls.some((c: unknown[]) => c[1] === "test-connection")).toBe(false);
});
it("accepts IDEA base URLs, preserves old profiles and honors an explicitly empty list", () => {
  expect(endpointOf("https://example.com/compatible-mode/v1/")).toBe(
    "https://example.com/compatible-mode/v1/chat/completions",
  );
  expect(endpointOf("https://example.com/v1/chat/completions")).toBe("https://example.com/v1/chat/completions");
  expect(() => endpointOf("https://user:pass@example.com/v1")).toThrow();
  expect(() => endpointOf("http://example.com/v1")).toThrow();
  expect(profilesOf({ customModel: "old-model" }).find((p) => p.id === "custom")?.model).toBe("old-model");
  expect(profilesOf({ apiProfiles: [] })).toEqual([]);
});

it("restores the selected legacy profile before editing or testing", async () => {
  useProject.setState({
    settings: { plugins: { [id]: { configuration: "deepseek", deepseekModel: "legacy-model" } } } as never,
  });
  closeSettings();
  openSettings();
  render(<Harness />);
  expect(screen.getByLabelText("配置名称")).toHaveValue("DeepSeek (legacy-model)");
  expect(screen.getByLabelText("模型名称")).toHaveValue("legacy-model");
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-secret" } });
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(writeKey).toHaveBeenCalled());
  const saved = useProject.getState().settings?.plugins?.[id] as Record<string, unknown>;
  expect(saved.selectedApiProfile).toBe("deepseek");
  expect(saved.configuration).toBe("api");
});
it("does not erase malformed persisted profiles by presenting them as an empty list", () => {
  useProject.setState({ settings: { plugins: { [id]: { apiProfiles: [null] } } } as never });
  closeSettings();
  openSettings();
  render(<Harness />);
  expect(screen.getByRole("alert")).toHaveTextContent("原数据未修改");
  expect(screen.queryByRole("button", { name: "新增配置" })).not.toBeInTheDocument();
  expect(useProject.getState().settings?.plugins?.[id]).toEqual({ apiProfiles: [null] });
});

it("ignores late status responses from a scope that is no longer selected", async () => {
  let finish!: (value: string) => void;
  run.mockImplementation(async (...args: unknown[]) =>
    args[5] === "global"
      ? new Promise<string>((resolve) => {
          finish = resolve;
        })
      : JSON.stringify({ busy: false, secrets: {}, status: "当前项目状态" }),
  );
  const { rerender } = render(<Harness scope="global" />);
  rerender(<Harness scope="project" />);
  await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("当前项目状态"));
  await act(async () => {
    finish(JSON.stringify({ busy: false, secrets: {}, status: "过时全局状态" }));
  });
  expect(screen.getByRole("status")).toHaveTextContent("当前项目状态");
});

it("allows slow connection status requests to finish before scheduling the next poll", async () => {
  vi.useFakeTimers();
  try {
    let calls = 0;
    run.mockImplementation(async () => {
      if (++calls === 1) return JSON.stringify({ busy: true, secrets: {}, status: "进行中" });
      await new Promise((resolve) => setTimeout(resolve, 750));
      return JSON.stringify({ busy: false, secrets: {}, status: "已完成" });
    });
    await act(async () => {
      render(<Harness />);
    });
    expect(screen.getByRole("button", { name: "取消校验" })).toBeInTheDocument();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1600);
    });
    expect(screen.getByRole("status")).toHaveTextContent("已完成");
    expect(screen.queryByRole("button", { name: "取消校验" })).not.toBeInTheDocument();
  } finally {
    vi.useRealTimers();
  }
});

it("native Apply cannot bypass failed connection verification", async () => {
  run.mockImplementation(async (...args: unknown[]) => {
    if (args[1] === "test-connection") throw new Error("HTTP 401");
    return JSON.stringify({ busy: false, secrets: {} });
  });
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "新增配置" }));
  fireEvent.change(screen.getByLabelText("API 地址"), { target: { value: "https://example.com/v1" } });
  fireEvent.change(screen.getByLabelText("模型名称"), { target: { value: "m" } });
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-secret" } });
  const before = useProject.getState().settings;
  await act(async () => {
    expect(await applySettings()).toBe(false);
  });
  expect(writeKey).not.toHaveBeenCalled();
  expect(useProject.getState().settings).toEqual(before);
});

it("ignores a success from another request and preserves edits after cancellation", async () => {
  let requestId = "";
  let cancelled = false;
  run.mockImplementation(async (...args: unknown[]) => {
    if (args[1] === "test-connection") {
      requestId = JSON.parse(String(args[2])).requestId;
      return "";
    }
    if (args[1] === "cancel-connection-test") {
      cancelled = true;
      return "";
    }
    return JSON.stringify({
      busy: !!requestId && !cancelled,
      secrets: {},
      result: { requestId: "old-request", success: true },
    });
  });
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(requestId).not.toBe(""));
  expect(writeKey).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByRole("button", { name: "取消校验" }));
  await waitFor(() => expect(screen.getByRole("alert")).toBeInTheDocument());
  expect(writeKey).not.toHaveBeenCalled();
  expect(useProject.getState().settings).toBeNull();
});

it("keeps settings global with no scope switch, reset or donation even after editing", async () => {
  useProject.setState({ project: { root: "/synthetic", name: "synthetic" } as never });
  closeSettings();
  openSettings(pageId);
  useSettingsDialog.setState({ scopes: { [pageId]: "project" } });
  render(<SettingsWindow />);
  expect(screen.queryByRole("radio", { name: "This project" })).not.toBeInTheDocument();
  expect(screen.queryByRole("radio", { name: "Global" })).not.toBeInTheDocument();
  expect(screen.queryByText(/打赏/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "面板自动生成" }));
  expect(screen.queryByRole("button", { name: "重置" })).not.toBeInTheDocument();
  const state = useSettingsDialog.getState();
  expect(stagedValue(state, "global", "plugins")).toMatchObject({ [id]: { panelAutoGenerate: true } });
  expect(stagedValue(state, "project", "plugins")).not.toMatchObject({ [id]: { panelAutoGenerate: true } });
  await waitFor(() => expect(run).toHaveBeenCalledWith(id, "settings-state", null, null, [], "global"));
});

it("allows the global tag policy to change when automatic filling is disabled", () => {
  render(<Harness />);
  const option = screen.getByRole("radio", { name: "不拼接标签" });
  expect(option).toBeEnabled();
  fireEvent.click(option);
  expect(stagedValue(useSettingsDialog.getState(), "global", "plugins")).toMatchObject({
    [id]: { commitListenerMergeTag: false },
  });
});

it("never persists settings or keys when connection verification fails", async () => {
  const before = useProject.getState().settings;
  run.mockImplementation(async (...args: unknown[]) => {
    if (args[1] === "test-connection") throw new Error("API 请求失败（HTTP 401）：API Key 无效或没有权限");
    return JSON.stringify({ busy: false, secrets: {} });
  });
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "新增配置" }));
  fireEvent.change(screen.getByLabelText("API 地址"), { target: { value: "https://example.com/v1" } });
  fireEvent.change(screen.getByLabelText("模型名称"), { target: { value: "m" } });
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-failing-key" } });
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("401"));
  expect(writeKey).not.toHaveBeenCalled();
  expect(useProject.getState().settings).toEqual(before);
  expect(screen.getByLabelText("API 密钥")).toHaveValue("synthetic-failing-key");
});

it("validates the final selection without testing untouched profiles visited in the dropdown", async () => {
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "选择配置" }));
  fireEvent.click(screen.getByRole("option", { name: "自定义 API" }));
  fireEvent.click(screen.getByRole("button", { name: "选择配置" }));
  fireEvent.click(screen.getByRole("option", { name: "Codex · 本机登录" }));
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(run.mock.calls.some((args) => args[1] === "test-connection")).toBe(true));
  await waitFor(() => expect(useSettingsDialog.getState().saving).toBe(false));
  const checked = run.mock.calls
    .filter((args) => args[1] === "test-connection")
    .map((args) => JSON.parse(String(args[2])).backend);
  expect(checked).toEqual(["codex"]);
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

it("deleting a profile does not test the unconfigured automatic fallback", async () => {
  useProject.setState({
    settings: {
      plugins: { [id]: { configuration: "custom", customEndpoint: "https://example.com/v1", customModel: "m" } },
    } as never,
  });
  closeSettings();
  openSettings();
  render(
    <>
      <Harness />
      <MessagesHost />
    </>,
  );
  fireEvent.click(screen.getByRole("button", { name: "删除配置" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "删除配置" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await act(async () => {
    expect(await applySettings()).toBe(true);
  });
  expect(run.mock.calls.some((args) => args[1] === "test-connection")).toBe(false);
  const saved = useProject.getState().settings?.plugins?.[id] as Record<string, unknown>;
  expect((saved.apiProfiles as { id: string }[]).some((p) => p.id === "custom")).toBe(false);
});

it("a failed streaming result keeps the previous persisted settings and key", async () => {
  let requestId = "";
  run.mockImplementation(async (...args: unknown[]) => {
    if (args[1] === "test-connection") {
      requestId = JSON.parse(String(args[2])).requestId;
      return "";
    }
    return JSON.stringify({
      busy: false,
      secrets: { "api-custom": true },
      status: "连接失败：响应不完整",
      result: requestId ? { requestId, success: false } : undefined,
    });
  });
  useProject.setState({
    settings: {
      plugins: {
        [id]: { configuration: "custom", customEndpoint: "https://example.com/v1", customModel: "old-model" },
      },
    } as never,
  });
  closeSettings();
  openSettings();
  const before = useProject.getState().settings;
  render(<Harness />);
  fireEvent.change(screen.getByLabelText("模型名称"), { target: { value: "changed-model" } });
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "candidate-key" } });
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("响应不完整"));
  expect(writeKey).not.toHaveBeenCalled();
  expect(useProject.getState().settings).toEqual(before);
  expect(screen.getByLabelText("API 密钥")).toHaveValue("candidate-key");
});
