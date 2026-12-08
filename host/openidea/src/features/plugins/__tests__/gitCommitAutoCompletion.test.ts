import { afterEach, describe, expect, it, vi } from "vitest";
const mocks = vi.hoisted(() => ({ run: vi.fn(), version: "0.2.5" }));
vi.mock("../store", () => ({
  runPluginCommand: mocks.run,
  isLive: (status: string) => status === "active",
  usePlugins: {
    getState: () => ({ plugins: [{ id: "zhanghl.git-commit-tool", status: "active", version: mocks.version }] }),
  },
}));
import { startGitCommitAutoCompletion, syncGitCommitAutoTags } from "../gitCommitAutoCompletion";
import { prepareCommitCompletion } from "@/workbench/commitCompletion";
afterEach(() => {
  mocks.run.mockReset();
  mocks.version = "0.2.5";
});
describe("Git Commit Auto lifecycle bridge", () => {
  it("syncs global selection without mounting a plugin view", () => {
    syncGitCommitAutoTags("other", "commit-tool");
    expect(mocks.run).not.toHaveBeenCalled();
    syncGitCommitAutoTags("zhanghl.git-commit-tool", "commit-tool");
    expect(mocks.run).toHaveBeenCalledWith("zhanghl.git-commit-tool", "sync-global-tags");
  });
  it("leaves older plugin versions alone during an upgrade", () => {
    mocks.version = "0.2.4";
    syncGitCommitAutoTags("zhanghl.git-commit-tool", "commit-tool");
    expect(mocks.run).not.toHaveBeenCalled();
  });
  it("captures before committing and clears only on the success callback", async () => {
    mocks.run.mockResolvedValueOnce("opaque receipt").mockResolvedValueOnce("cleared");
    const dispose = startGitCommitAutoCompletion();
    try {
      const finish = await prepareCommitCompletion("/p", "feat: message");
      expect(mocks.run).toHaveBeenCalledTimes(1);
      expect(await finish()).toBe(true);
      expect(mocks.run).toHaveBeenLastCalledWith("zhanghl.git-commit-tool", "finish-commit", "opaque receipt");
    } finally {
      dispose();
    }
  });
  it("isolates unavailable participants from the successful Git result", async () => {
    mocks.run.mockRejectedValueOnce(new Error("plugin unavailable"));
    const dispose = startGitCommitAutoCompletion();
    try {
      expect(await (await prepareCommitCompletion("/p", "feat: x"))()).toBe(false);
    } finally {
      dispose();
    }
  });
});
