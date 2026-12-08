import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Checkbox, Input, Select } from "@/ui";
import { useTx } from "@/platform/i18n";
import { useSettingsForm } from "@/workbench/contributions";
import { ask } from "@/workbench/messages";
import { pluginsBackend } from "./backend";
import {
  GIT_COMMIT_AUTO_ID as id,
  endpointOf,
  profileLabel,
  profilesOf,
  validateProfiles,
  type ApiProfile,
  type AutoSettings,
} from "./gitCommitAutoModel";
import styles from "./GitCommitAutoSettings.module.css";
interface PendingApi {
  profiles: ApiProfile[];
  verifyIds: string[];
  selected: string | null;
  codexModel: string | null;
  keys: Record<string, string | null>;
}

const promptHint =
  "Custom system prompt for generating commit messages.\nLeave empty to use the default prompt.\n\nAvailable context:\n- Git diff is appended to the user message automatically\n\nExample:\nYou generate conventional commit messages.\nFormat: <type>(<scope>): <description>";
interface TestState {
  busy: boolean;
  status?: string;
  secrets: Record<string, boolean>;
  result?: { requestId: string; success: boolean };
}

/** Native Settings page for this plugin; edits participate in the host's Apply/Cancel transaction. */
export function GitCommitAutoSettings() {
  const tx = useTx();
  const form = useSettingsForm();
  const all = form.useValue("plugins") as Record<string, AutoSettings> | undefined;
  const settings = all?.[id] ?? {};
  let profiles: ApiProfile[] = [];
  let profileError = "";
  try {
    profiles = profilesOf(settings);
  } catch {
    profileError = tx("API profiles could not be read. The original data is unchanged; repair the profile settings.");
  }
  const legacy = profiles.find((p) => p.id === settings.configuration)?.id;
  const selected = String(settings.selectedApiProfile || legacy || profiles[0]?.id || "");
  const profile = profiles.find((p) => p.id === selected);
  const codex = (settings.configuration ?? "codex") === "codex";
  const [nameDraft, setNameDraft] = useState<string | null>(null);
  const [test, setTest] = useState<TestState>({ busy: false, secrets: {} });
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  const alive = useRef(true);
  const requests = useRef(0);
  const validation = useRef<AbortController | null>(null);
  const validationError = useRef("");
  const set = (key: string, value: unknown) => form.setMapEntry("plugins", [id, key], value);
  const refresh = useCallback(async () => {
    const request = ++requests.current;
    const raw = await pluginsBackend().runCommand(id, "settings-state", null, null, [], form.scope);
    if (alive.current && request === requests.current && raw) setTest(JSON.parse(raw) as TestState);
  }, [form.scope]);
  const currentRefresh = useRef(refresh);
  useEffect(() => {
    currentRefresh.current = refresh;
    alive.current = true;
    void refresh().catch(() => {
      /* Status needs an active project; editing still works. */
    });
    return () => {
      alive.current = false;
      // oxlint-disable-next-line react/exhaustive-deps -- this is a request generation counter, not a DOM node
      requests.current++;
    };
  }, [refresh]);
  useEffect(() => {
    if (!test.busy || validation.current) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        await refresh();
      } catch {
        if (alive.current && !stopped) setError(tx("Could not read connection status. Cancel the test and try again."));
      }
      if (!stopped) timer = setTimeout(() => void poll(), 500);
    };
    timer = setTimeout(() => void poll(), 500);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [test.busy, refresh, tx]);
  const pendingApi = form.useExternal<PendingApi | null>(
    "git-commit-auto-keys",
    null,
    async (pending) => {
      for (const [name, value] of Object.entries(pending?.keys ?? {})) {
        // oxlint-disable-next-line no-await-in-loop -- stop on the first secure-store failure
        await pluginsBackend().setSecret(id, name, value);
      }
      await currentRefresh.current().catch(() => {});
      return null;
    },
    async (pending) => {
      if (!pending) return;
      validateProfiles(pending.profiles);
      const controller = new AbortController();
      validation.current = controller;
      validationError.current = "";
      requests.current++;
      if (alive.current) setTest((state) => ({ ...state, busy: true, status: tx("Verifying…"), result: undefined }));
      try {
        const candidates = pending.profiles
          .filter((p) => pending.verifyIds.includes(p.id) || p.id === pending.selected)
          .map((p) => ({
            backend: "api",
            model: p.model,
            endpoint: endpointOf(p.endpoint),
            secret: p.secret,
            candidateKey: pending.keys[p.secret] ?? null,
          }));
        if (pending.codexModel !== null)
          candidates.push({
            backend: "codex",
            model: pending.codexModel,
            endpoint: "",
            secret: "",
            candidateKey: null,
          });
        for (const candidate of candidates) {
          if (candidate.backend === "api" && !candidate.model.trim())
            throw new Error(tx("Enter a profile name, API address, API key and model name."));
          if (candidate.backend === "api" && pending.keys[candidate.secret] === null)
            throw new Error(tx("Enter an API key."));
          const requestId = crypto.randomUUID();
          // The candidate key is IPC-only and never becomes a setting or a stored plugin value.
          // oxlint-disable-next-line no-await-in-loop -- validate each changed profile before any writes
          await pluginsBackend().runCommand(
            id,
            "test-connection",
            JSON.stringify({ ...candidate, requestId }),
            null,
            [],
            form.scope,
            undefined,
            controller.signal,
          );
          const deadline = Date.now() + 65000;
          while (true) {
            if (controller.signal.aborted) throw new Error(tx("Connection verification failed."));
            // oxlint-disable-next-line no-await-in-loop -- one status request at a time
            const raw = await pluginsBackend().runCommand(
              id,
              "settings-state",
              null,
              null,
              [],
              form.scope,
              undefined,
              controller.signal,
            );
            const state = JSON.parse(raw ?? "null") as TestState | null;
            if (alive.current && state) setTest(state);
            if (state?.result?.requestId === requestId) {
              if (!state.result.success) throw new Error(state.status || tx("Connection verification failed."));
              break;
            }
            if (!state?.busy || Date.now() > deadline) throw new Error(tx("Connection verification failed."));
            // oxlint-disable-next-line no-await-in-loop -- the plugin completes the streaming request on its timer
            await new Promise((resolve) => setTimeout(resolve, 250));
          }
        }
      } catch (e) {
        validationError.current = e instanceof Error ? e.message : tx("Connection verification failed.");
        if (alive.current) {
          setError(validationError.current);
          setTest((state) => ({ ...state, busy: false, status: "", result: undefined }));
        }
        throw e;
      } finally {
        if (validation.current === controller) validation.current = null;
      }
    },
  );
  const secrets = {
    value: pendingApi.value?.keys ?? {},
    saving: pendingApi.saving,
    set: (keys: Record<string, string | null>) => stageValidation(profiles, profile?.id, null, keys),
  };
  const stageValidation = (
    next: ApiProfile[],
    verifyId?: string,
    codexModel: string | null = null,
    keys = secrets.value,
    nextSelected: string | null = codex ? null : selected,
  ) => {
    pendingApi.set({
      profiles: next,
      verifyIds: [...new Set([...(pendingApi.value?.verifyIds ?? []), ...(verifyId ? [verifyId] : [])])].filter((key) =>
        next.some((p) => p.id === key),
      ),
      selected: nextSelected,
      codexModel: nextSelected === null ? (codexModel ?? String(settings.codexModel ?? "")) : null,
      keys,
    });
  };
  const busy = working || secrets.saving || test.busy;
  const saveProfiles = (next: ApiProfile[], nextSelected = selected, verifySelection = true) => {
    validateProfiles(next);
    set("apiProfilesVersion", 1);
    set("apiProfiles", next);
    set("selectedApiProfile", nextSelected);
    set("configuration", "api");
    const changed = next.find((p) => JSON.stringify(p) !== JSON.stringify(profiles.find((old) => old.id === p.id)));
    stageValidation(next, changed?.id, null, secrets.value, verifySelection ? nextSelected : "");
  };
  const update = (patch: Partial<ApiProfile>) => {
    if (!profile) return;
    try {
      saveProfiles(profiles.map((p) => (p.id === profile.id ? { ...p, ...patch } : p)));
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : tx("Settings were not saved. Check the values and try again."));
    }
  };
  const add = () => {
    if (profiles.length >= 128) {
      setError(tx("You can save up to 128 API profiles."));
      return;
    }
    const key = crypto.randomUUID();
    const next = { id: key, name: tx("New profile"), endpoint: "", model: "", secret: `api-profile-${key}` };
    saveProfiles([...profiles, next], key);
    setNameDraft(next.name);
    setError("");
  };
  const remove = async () => {
    if (!profile) return;
    const answer = await ask({
      title: tx("Delete profile"),
      body: tx`Delete profile “${profile.name}”?`,
      buttons: [
        { id: "cancel", label: tx("Cancel") },
        { id: "delete", label: tx("Delete profile"), primary: true },
      ],
    });
    if (answer.button !== "delete") return;
    const next = profiles.filter((p) => p.id !== profile.id);
    saveProfiles(next, next[0]?.id ?? "", false);
    // Keep stored keys until uninstall so removing a profile remains recoverable.
    if (Object.hasOwn(secrets.value, profile.secret)) {
      const pending = { ...secrets.value };
      delete pending[profile.secret];
      stageValidation(next, undefined, null, pending, "");
    }
    setNameDraft(null);
    setError("");
  };
  const verify = async () => {
    setWorking(true);
    setError("");
    validationError.current = "";
    try {
      if (!codex && !profile) throw new Error(tx("Enter a profile name, API address, API key and model name."));
      if (!codex) saveProfiles(profiles, profile!.id);
      else stageValidation(profiles, undefined, String(settings.codexModel ?? ""), secrets.value, null);
      if (!(await form.apply()) && !validationError.current)
        throw new Error(tx("Settings were not saved. Check the values and try again."));
    } catch (e) {
      if (alive.current) setError(e instanceof Error ? e.message : tx("Connection verification failed."));
    } finally {
      if (alive.current) setWorking(false);
    }
  };
  const commitName = () => {
    if (nameDraft?.trim() && profile && !codex) update({ name: nameDraft.trim() });
    setNameDraft(null);
  };
  const keyPending = profile ? secrets.value[profile.secret] : undefined;
  const keyStored = profile && keyPending !== null && test.secrets[profile.secret];
  if (profileError) return <p role="alert">{profileError}</p>;
  return (
    <>
      <div className={styles.page} aria-label={tx("Git Commit Auto settings")}>
        <section className={styles.section}>
          <h3>{tx("API configuration")}</h3>
          <p className={styles.description}>
            {tx(
              "All information stays on this device. API keys are encrypted in the operating system credential store.",
            )}
          </p>
          <div className={styles.grid}>
            <label className={styles.required} htmlFor="gca-name">
              {tx("Profile name:")}
            </label>
            <div className={styles.config}>
              <div className={styles.profilePicker}>
                <Input
                  id="gca-name"
                  maxLength={100}
                  aria-label={tx("Profile name")}
                  disabled={busy}
                  readOnly={codex}
                  value={nameDraft ?? (codex ? tx("Codex · Local sign-in") : profile ? profileLabel(profile) : "")}
                  onFocus={() => {
                    if (profile && !codex) setNameDraft(profile.name);
                  }}
                  onChange={(e) => setNameDraft(e.target.value)}
                  onBlur={commitName}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      commitName();
                    }
                  }}
                />
                <Select
                  className={styles.profileChoice}
                  aria-label={tx("Choose API profile")}
                  title={tx("Choose API profile")}
                  disabled={busy}
                  value={codex ? "codex" : selected}
                  renderValue={() => null}
                  options={[
                    { value: "codex", label: tx("Codex · Local sign-in") },
                    ...profiles.map((p) => ({ value: p.id, label: profileLabel(p), verbatim: true })),
                  ]}
                  onChange={(value) => {
                    if (value === "codex") {
                      set("configuration", "codex");
                      stageValidation(profiles, undefined, String(settings.codexModel ?? ""), secrets.value, null);
                    } else saveProfiles(profiles, value);
                    setNameDraft(null);
                    setError("");
                  }}
                />
              </div>
              <Button size="small" disabled={busy} onClick={add}>
                {tx("Add profile")}
              </Button>
              <Button size="small" disabled={busy || codex || !profile} onClick={() => void remove()}>
                {tx("Delete profile")}
              </Button>
            </div>
            {!codex && (
              <>
                <label className={styles.required} htmlFor="gca-endpoint">
                  {tx("API address:")}
                </label>
                <Input
                  id="gca-endpoint"
                  maxLength={2048}
                  aria-label={tx("API address")}
                  disabled={busy || !profile}
                  value={profile?.endpoint ?? ""}
                  onChange={(e) => update({ endpoint: e.target.value })}
                />
                <label className={styles.required} htmlFor="gca-key">
                  {tx("API key:")}
                </label>
                <Input
                  id="gca-key"
                  maxLength={8192}
                  type="password"
                  autoComplete="new-password"
                  aria-label={tx("API key")}
                  disabled={busy || !profile}
                  value={keyPending ?? ""}
                  placeholder={keyStored ? "••••••••••••••••••••••••" : ""}
                  onChange={(e) =>
                    profile && secrets.set({ ...secrets.value, [profile.secret]: e.target.value || null })
                  }
                />
              </>
            )}
            <label className={styles.required} htmlFor="gca-model">
              {tx("Model name:")}
            </label>
            <Input
              id="gca-model"
              maxLength={256}
              aria-label={tx("Model name")}
              disabled={busy || (!codex && !profile)}
              value={codex ? String(settings.codexModel ?? "") : (profile?.model ?? "")}
              onChange={(e) => {
                if (codex) {
                  set("codexModel", e.target.value);
                  stageValidation(profiles, undefined, e.target.value);
                } else update({ model: e.target.value });
              }}
            />
            <div className={styles.offset}>
              <span className={styles.status}>
                {codex
                  ? tx("Use the local Codex sign-in. Leave the model empty to use its default.")
                  : keyPending
                    ? tx("API key pending save")
                    : keyStored
                      ? tx("✓ API key securely stored: ••••••••")
                      : tx("API key is not set")}
              </span>
            </div>
            <div className={`${styles.offset} ${styles.actions}`}>
              <Button size="small" disabled={busy} onClick={() => void verify()}>
                {working ? tx("Verifying…") : tx("Verify and save")}
              </Button>
              {(test.busy || (pendingApi.saving && validation.current)) && (
                <Button
                  size="small"
                  onClick={() => {
                    validation.current?.abort();
                    void pluginsBackend()
                      .runCommand(id, "cancel-connection-test", null, null, [], form.scope)
                      .then(() => currentRefresh.current())
                      .catch(() => setError(tx("Could not cancel. Try again.")));
                  }}
                >
                  {tx("Cancel verification")}
                </Button>
              )}
              <span role="status">{test.status ?? ""}</span>
            </div>
            {error && (
              <p className={`${styles.offset} ${styles.error}`} role="alert">
                {error}
              </p>
            )}
          </div>
        </section>
        <section className={styles.section}>
          <h3>{tx("Features")}</h3>
          <div className={styles.language}>
            <span>{tx("Generation language:")}</span>
            <Select
              aria-label={tx("Generation language")}
              value={String(settings.language ?? "zh")}
              options={[
                { value: "zh", label: tx("Chinese") },
                { value: "en", label: tx("English") },
              ]}
              onChange={(v) => set("language", v)}
            />
          </div>
          <div className={styles.feature}>
            <Checkbox
              label={tx("Generate when the panel opens")}
              checked={settings.panelAutoGenerate === true}
              onChange={(v) => set("panelAutoGenerate", v)}
            />
            <p className={styles.description}>
              {tx("Generate an AI commit message when the Git Commit Auto panel opens")}
            </p>
          </div>
          <div className={styles.feature}>
            <Checkbox
              label={tx("Copy to clipboard automatically")}
              checked={settings.autoCopy === true}
              onChange={(v) => set("autoCopy", v)}
            />
            <p className={styles.description}>{tx("Copy the generated commit message to the clipboard")}</p>
          </div>
          <div className={styles.feature}>
            <Checkbox
              label={tx("Fill the commit window automatically")}
              checked={settings.autoGenerate === true}
              onChange={(v) => set("autoGenerate", v)}
            />
            <p className={styles.description}>
              {tx("Generate and fill the message when the Commit window opens; preserve manually edited messages.")}
            </p>
          </div>
          <div className={styles.radios}>
            {[
              [true, tx("Include tag")],
              [false, tx("Exclude tag")],
            ].map(([value, label]) => (
              <label key={String(value)}>
                <input
                  type="radio"
                  name="gca-merge"
                  checked={(settings.commitListenerMergeTag !== false) === value}
                  onChange={() => set("commitListenerMergeTag", value)}
                />
                {label}
              </label>
            ))}
          </div>
        </section>
        <section className={styles.section}>
          <h3>{tx("Prompt settings")}</h3>
          <Checkbox
            label={tx("Use a custom prompt instead of the default")}
            checked={settings.useCustomPrompt === true}
            onChange={(v) => set("useCustomPrompt", v)}
          />
          <textarea
            className={styles.prompt}
            aria-label={tx("Custom prompt")}
            placeholder={tx(promptHint)}
            value={String(settings.customPrompt ?? "")}
            onChange={(e) => set("customPrompt", e.target.value)}
          />
        </section>
      </div>
    </>
  );
}
