import { registerCommitCompletion } from "@/workbench/commitCompletion";
import { runPluginCommand, usePlugins, isLive } from "./store";
const ID = "zhanghl.git-commit-tool";
function supported(): boolean {
  return usePlugins.getState().plugins.some((p) => {
    if (p.id !== ID || !isLive(p.status)) return false;
    const [major = 0, minor = 0, patch = 0] = p.version.split(".").map(Number);
    return major > 0 || minor > 2 || (minor === 2 && patch >= 5);
  });
}
export function syncGitCommitAutoTags(pluginId: string, view: string): void {
  if (pluginId === ID && view === "commit-tool" && supported()) void runPluginCommand(ID, "sync-global-tags");
}
export function startGitCommitAutoCompletion(): () => void {
  return registerCommitCompletion(async (root, message) => {
    if (!root || !supported()) return null;
    const ticket = await runPluginCommand(ID, "capture-commit", JSON.stringify({ root, message }));
    if (!ticket) return null;
    return async () => (await runPluginCommand(ID, "finish-commit", ticket)) === "cleared";
  });
}
