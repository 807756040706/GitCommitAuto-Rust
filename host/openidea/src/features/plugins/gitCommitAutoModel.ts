export const GIT_COMMIT_AUTO_ID = "zhanghl.git-commit-tool";
export interface ApiProfile {
  id: string;
  name: string;
  endpoint: string;
  model: string;
  secret: string;
}
export type AutoSettings = Record<string, unknown>;
// Legacy keys are read only to preserve configured profiles; new installations start empty.
const legacyIds = ["openai", "deepseek", "qwen", "custom"];
export function profilesOf(settings: AutoSettings, storedKeys: Record<string, boolean> = {}): ApiProfile[] {
  let profiles: ApiProfile[] = [];
  if (settings.apiProfiles !== undefined) {
    if (!Array.isArray(settings.apiProfiles)) throw new Error("API 配置无法识别，原数据未修改");
    validateProfiles(settings.apiProfiles as ApiProfile[]);
    profiles = settings.apiProfiles as ApiProfile[];
  }
  if (profiles.length === 0 && Number(settings.apiProfilesVersion ?? 0) === 0) {
    profiles = legacyIds.flatMap((id) => {
      const endpoint = String(settings[`${id}Endpoint`] ?? "");
      const model = String(settings[`${id}Model`] ?? "");
      return endpoint.trim() && model.trim() ? [{ id, name: model, endpoint, model, secret: `api-${id}` }] : [];
    });
  }
  if (Number(settings.apiProfilesVersion ?? 0) >= 2) return profiles;
  // Remove old empty drafts and unused built-in scaffolding, but retain existing credentials.
  const oldPresets: Record<string, [string, string, string]> = {
    openai: ["OpenAI", "https://api.openai.com/v1", "gpt-4o-mini"],
    deepseek: ["DeepSeek", "https://api.deepseek.com/v1", "deepseek-chat"],
    qwen: ["通义千问", "https://dashscope.aliyuncs.com/compatible-mode/v1", "qwen-plus"],
  };
  return profiles.filter((p) => {
    const preset = oldPresets[p.id];
    const untouched =
      preset &&
      p.name === preset[0] &&
      p.endpoint.replace(/\/chat\/completions\/?$/, "").replace(/\/$/, "") === preset[1] &&
      p.model === preset[2];
    return p.endpoint.trim() && p.model.trim() && (!untouched || storedKeys[p.secret]);
  });
}
export function profileLabel(p: ApiProfile): string {
  return p.model ? `${p.name} (${p.model})` : p.name;
}
export function validateProfiles(profiles: ApiProfile[]): void {
  if (profiles.length > 128) throw new Error("最多保存 128 个 API 配置");
  if (new TextEncoder().encode(JSON.stringify(profiles)).length > 256 * 1024) throw new Error("API 配置过大");
  const ids = new Set<string>();
  for (const p of profiles) {
    if (
      !p ||
      typeof p !== "object" ||
      ![p.id, p.name, p.model, p.endpoint, p.secret].every((v) => typeof v === "string") ||
      !/^[a-zA-Z0-9-]{1,64}$/.test(p.id) ||
      ids.has(p.id) ||
      !p.name.trim() ||
      [...p.name].length > 100 ||
      [...p.name].some((c) => c.codePointAt(0)! < 32 || (c.codePointAt(0)! >= 127 && c.codePointAt(0)! <= 159)) ||
      new TextEncoder().encode(p.model).length > 256 ||
      new TextEncoder().encode(p.endpoint).length > 2048 ||
      !(
        ["api-openai", "api-deepseek", "api-qwen", "api-custom"].includes(p.secret) ||
        /^api-profile-[a-zA-Z0-9-]{1,64}$/.test(p.secret)
      )
    )
      throw new Error("请填写有效的配置名称、API 地址和模型名称");
    ids.add(p.id);
  }
}
export function endpointOf(raw: string): string {
  const base = raw.trim().replace(/\/+$/, "");
  const url = new URL(base);
  if (
    (url.protocol !== "https:" &&
      !(url.protocol === "http:" && ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname))) ||
    url.username ||
    url.password ||
    url.search ||
    url.hash
  )
    throw new Error("API 地址需为 HTTPS（本机服务可用 HTTP），不能包含账号、密码、查询串或片段");
  return base.endsWith("/chat/completions") ? base : `${base}/chat/completions`;
}
