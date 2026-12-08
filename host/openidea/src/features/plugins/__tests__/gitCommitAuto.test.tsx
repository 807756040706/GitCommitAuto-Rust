import { useMemo } from "react";
import { setLocale } from "@/platform/i18n";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { SettingsFormContext, useSettingsPages } from "@/workbench/contributions";
import { useSettingsFormFor } from "@/features/settings/components/context";
import {
  applySettings,
  closeSettings,
  openSettings,
  stagedValue,
  useSettingsDialog,
} from "@/features/settings/model/staging";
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
  run.mockResolvedValue(JSON.stringify({ busy: false, secrets: {} }));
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
it("keeps key editing in memory and saves it before running verification", async () => {
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "新增配置" }));
  fireEvent.change(screen.getByRole("textbox", { name: "API 地址" }), { target: { value: "https://example.com/v1" } });
  fireEvent.change(screen.getByRole("textbox", { name: "模型名称" }), { target: { value: "m" } });
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-secret" } });
  fireEvent.click(screen.getByRole("button", { name: "校验并保存" }));
  await waitFor(() => expect(run).toHaveBeenCalledWith(id, "test-connection", null, null, [], "global"));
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
  await waitFor(() => expect(run).toHaveBeenCalledWith(id, "test-connection", null, null, [], "global"));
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

it("refreshes the current scope after saving a key staged in another scope", async () => {
  run.mockImplementation(async (...args: unknown[]) =>
    JSON.stringify({ busy: false, secrets: {}, status: args[5] === "project" ? "当前项目状态" : "全局状态" }),
  );
  const { rerender } = render(<Harness scope="global" />);
  fireEvent.click(screen.getByRole("button", { name: "新增配置" }));
  fireEvent.change(screen.getByLabelText("API 密钥"), { target: { value: "synthetic-secret" } });
  rerender(<Harness scope="project" />);
  await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("当前项目状态"));
  await act(async () => {
    await applySettings();
  });
  expect(writeKey).toHaveBeenCalled();
  expect(run.mock.calls.at(-1)?.[5]).toBe("project");
  expect(screen.getByRole("status")).toHaveTextContent("当前项目状态");
});

it.each(["test-connection", "cancel-connection-test"])(
  "refreshes the current scope after delayed %s",
  async (command) => {
    let finish!: (value: string) => void;
    run.mockImplementation(async (...args: unknown[]) => {
      if (args[1] === command)
        return new Promise<string>((resolve) => {
          finish = resolve;
        });
      return JSON.stringify({
        busy: command === "cancel-connection-test" && args[5] === "global",
        secrets: {},
        status: args[5] === "project" ? "当前项目状态" : "全局状态",
      });
    });
    const { rerender } = render(<Harness scope="global" />);
    const button = await screen.findByRole("button", {
      name: command === "test-connection" ? "校验并保存" : "取消校验",
    });
    fireEvent.click(button);
    await waitFor(() => expect(run.mock.calls.some((args) => args[1] === command)).toBe(true));
    rerender(<Harness scope="project" />);
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("当前项目状态"));
    await act(async () => {
      finish("ok");
    });
    expect(run.mock.calls.at(-1)?.[5]).toBe("project");
    expect(screen.getByRole("status")).toHaveTextContent("当前项目状态");
  },
);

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
