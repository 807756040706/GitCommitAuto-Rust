import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { PluginEvent } from "@/bindings";
import { setLocale } from "@/platform/i18n";
import { MessagesHost } from "@/workbench/messages";
import { createMemoryPluginsBackend, setPluginsBackend } from "../backend";
import { activateSettingsPages } from "../settingsPages";
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  setPluginsBackend(null);
});
it("answers network permission requests in the standalone Settings window", async () => {
  await setLocale("en");
  let receive!: (event: PluginEvent) => void;
  const answerPrompt = vi.fn().mockResolvedValue(undefined);
  setPluginsBackend({
    ...createMemoryPluginsBackend([]),
    answerPrompt,
    onEvent: (handler) => {
      receive = handler;
      return () => {};
    },
  });
  dispose = activateSettingsPages();
  render(<MessagesHost />);
  act(() =>
    receive({
      type: "promptRequested",
      pluginId: "zhanghl.git-commit-tool",
      promptId: "local-test",
      prompt: { kind: "netPermission", host: "127.0.0.1", sessionOnly: false },
    }),
  );
  fireEvent.click(await screen.findByRole("button", { name: "Allow once" }));
  await waitFor(() => expect(answerPrompt).toHaveBeenCalledWith("local-test", ["once"]));
  act(() =>
    receive({
      type: "promptRequested",
      pluginId: "zhanghl.git-commit-tool",
      promptId: "closed-test",
      prompt: { kind: "netPermission", host: "127.0.0.1", sessionOnly: false },
    }),
  );
  await screen.findByRole("button", { name: "Deny" });
  act(() => receive({ type: "promptClosed", promptId: "closed-test" }));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Deny" })).not.toBeInTheDocument());
  expect(answerPrompt).toHaveBeenCalledTimes(1);
});
