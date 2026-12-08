/** Browser-only rendering of the real native Settings window, with synthetic profiles and keys. */
import { createRoot } from "react-dom/client";
import { SettingsWindow } from "../src/features/settings/window/SettingsWindow";
import { openSettings } from "../src/features/settings/model/staging";
import { projectSettings } from "../src/features/plugins/settings";
import { createMemoryPluginsBackend, setPluginsBackend } from "../src/features/plugins/backend";
import { useProject } from "../src/platform/project";
import { setLocale } from "../src/platform/i18n";
import { registerSettingsPages } from "../src/workbench/contributions";
import "../src/styles/global.css";
const id = "zhanghl.git-commit-tool";
const theme = new URLSearchParams(location.search).get("theme") === "light" ? "light" : "dark";
await setLocale("zh");
useProject.setState({
  settings: {
    appearance: { theme, locale: "zh" },
    plugins: {
      [id]: {
        configuration: "api",
        apiProfilesVersion: 2,
        selectedApiProfile: "example",
        apiProfiles: [
          {
            id: "example",
            name: "fshows",
            endpoint: "https://example.com/compatible-mode/v1",
            model: "qwen-flash",
            secret: "api-profile-example",
          },
        ],
        autoGenerate: true,
      },
    },
  } as never,
});
const keys: Record<string, boolean> = { "api-profile-example": true };
let result: { requestId: string; success: boolean } | undefined;
setPluginsBackend({
  ...createMemoryPluginsBackend([]),
  runCommand: async (_id, command, argument) => {
    if (command === "test-connection" && argument) {
      const draft = JSON.parse(argument) as { requestId: string; endpoint: string };
      result = { requestId: draft.requestId, success: !draft.endpoint.includes("fail") };
    }
    return JSON.stringify({ busy: false, secrets: keys, result, status: result && !result.success ? "HTTP 401" : "" });
  },
  setSecret: async (_id, name, value) => {
    keys[name] = Boolean(value);
  },
});
registerSettingsPages([{ id: "plugins", title: "Plugins", order: 10, component: () => null }]);
projectSettings(id, {
  title: "Git Commit Auto",
  properties: [{ key: "ideaSettingsLayout", title: "Layout", type: "boolean", default: true }],
});
openSettings(`plugins.${id.replace(/\./g, "-")}`);
createRoot(document.getElementById("root")!).render(<SettingsWindow />);
