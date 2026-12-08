import { describe, expect, it, vi } from "vitest";
import { getAction } from "@/platform/actions";
import { registerVcsActions } from "../actions";
import { openCommit, commitFromContext } from "../commitUi";
import { useCommit } from "../commitStore";

vi.mock("../commitUi", async (original) => ({
  ...(await original<typeof import("../commitUi")>()),
  openCommit: vi.fn(),
  commitFromContext: vi.fn(),
}));

describe("opening a prepared commit message", () => {
  it("only opens the commit UI and keeps inclusion and message intact on repeated calls", () => {
    const dispose = registerVcsActions();
    const previous = useCommit.getState();
    const checks = new Map<string, "all" | "none">([
      ["chosen.txt", "all"],
      ["excluded.txt", "none"],
    ]);
    useCommit.setState({ checks, message: "user draft" });
    try {
      const action = getAction("vcs.openCommitMessage");
      expect(action).toBeDefined();
      action!.run({ ctx: {} });
      action!.run({ ctx: {} });
      expect(openCommit).toHaveBeenCalledTimes(2);
      expect(commitFromContext).not.toHaveBeenCalled();
      expect(useCommit.getState().checks).toBe(checks);
      expect(useCommit.getState().message).toBe("user draft");
    } finally {
      dispose();
      useCommit.setState(previous);
      vi.clearAllMocks();
    }
  });
});
