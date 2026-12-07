# Git Commit Tool · OpenIDEA

基于作者的 IDEA 插件 GitCommitTool，使用 Rust 和 OpenIDEA 官方 SDK 独立适配。原 Kotlin 项目不受影响。

## 功能

- **Codex / API 双模式**：默认 Codex，复用本机 CLI 的已有登录；也支持 OpenAI、DeepSeek、通义千问和自定义 OpenAI 兼容 Chat Completions 地址。四个 API 槽位分别保存地址、模型和密钥。
- **项目独立的迭代标签**：单选、新增、删除、清空、从分支识别候选。重复添加选中已有标签。模型给出的方括号前缀会被移除，最终前缀只由用户所选标签决定。
- **精确变更范围**：使用 OpenIDEA `pending_commit`，包含 Commit 面板勾选的文件和局部变更，不读取未勾选的完整仓库差异。勾选的新增文件也包含在内。
- **预览和草稿保护**：支持编辑正文、复制和填入。生成期间消息、勾选内容或 Amend 改变时保留结果，不覆盖现有草稿。标签切换仅同步插件仍拥有的消息。
- **流式 API / Codex 结果预览**：兼容 API 按 SSE 显示内容，Codex 在 CLI 发出已完成的消息时显示；不会将推理内容作为提交消息。支持取消和 180 秒超时。
- **中英文生成和自定义提示词**：原插件的提示词保留在 `prompts/`。工具窗口复用 IDEA 版的“当前分支 → 标签列表 → 不拼接标签 → 拼接标签”布局和基于原图的小尺寸矢量图标，支持拖动或用方向键调整分区大小，跟随宿主主题。独立设置窗口沿用 IDEA 的 API 配置、功能设置、提示词设置分组；权限使用宿主原生界面。
- **可选自动生成**：默认关闭。启用并授予 `events.input` 后，用户执行 `vcs.commit` / `toolwindow.commit` 动作时，若消息为空且有勾选变更则生成；每个项目当前插件实例内 60 秒冷却。并非所有宿主打开面板的路径都会发出这两个动作，其他路径使用生成按钮。

插件只生成和填写消息，不执行 Git commit/push，也不更改暂存区。实际提交和提交后消息清理由 OpenIDEA 管理。

正文可编辑并自动保存，“复制正文”不带标签；下方预览的“复制”和“填入提交信息”包含所选标签。点击操作前会先保存最新编辑，生成过程中可以取消。

## 构建

要求 Rust stable（支持 edition 2024）、`wasm32-wasip2` target，以及 Python 3.11+（或 Python 3.9+ 配合 `tomli`）。

```bash
rustup target add wasm32-wasip2
rustup component add rustfmt clippy
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
bash scripts/build.sh
```

输出：

- `dist/plugin.wasm`
- `dist/zhanghl.git-commit-tool-0.1.4.oiplugin`
- 同名 `.sha256` 校验文件

SDK 源码固定为 OpenIDEA v0.1.58（API 1.21.0），在 `vendor/openidea-plugin` 中保留，`UPSTREAM.json` 记录上游 Git blob 哈希；打包时校验其完整性。打包脚本按白名单收集文件，验证 WASM 组件和清单引用；不冒充官方 `openidea-plugin check`。

## 安装和使用

1. 使用 OpenIDEA 0.1.58 或支持插件 API 1.21 的版本。
2. **Settings → Plugins → 齿轮菜单 → Install Plugin from Package File…**，选择 `.oiplugin`。这是本地未签名开发包，尚未发布市场。
3. 查看权限：基础权限用于读取项目、读取/填写提交草稿、保存标签和复制消息；使用 Codex 授予 `process:codex`；API 模式授予 `secrets` 和对应域名。自定义域名通过 `net:ask` 由宿主询问，插件不绕过权限。
4. 打开右侧 **Git Commit Tool**，选择 Codex / OpenAI / DeepSeek / 通义千问 / 自定义 API，再通过单选列表选择标签，或在列表下方输入名称后添加。
5. Commit 面板勾选文件，点击插件 **生成 Commit 信息**，或 Commit 消息工具栏中唯一的插件图标 **Git Commit Tool: 生成提交信息**。“打开标签与预览”工具栏入口已移除；标签与预览仍在右侧工具面板使用。
6. 检查最终预览和提交面板，再自行提交。首次使用没有标签时不会添加任何方括号前缀。

从旧版升级后，如果已打开的 Commit 工具栏仍显示旧图标，重新打开该项目即可刷新；不需要重新登录 Codex。安装列表应显示版本 0.1.4。

## Codex 模式

OpenIDEA 的登录 shell PATH 需能找到 `codex`，并已登录。无需拷贝 `auth.json`，插件不会执行 `login` / `logout`，不会退出 Codex 桌面端。

本版本使用 `codex exec --json --ephemeral --ignore-user-config`，要求 CLI 支持这些选项（开发环境为 `0.166.0-alpha.6`）。`--ignore-user-config` 忽略用户 `config.toml`，仍复用账号缓存；同时显式关闭 shell、应用、hooks、网络搜索和项目说明加载，并使用只读沙盒。项目信任、系统或受管理配置遵循 CLI 自身规则，不承诺屏蔽管理员配置的全部 MCP。传入的任务内容只有提示词和勾选差异。模型可在插件设置指定，留空使用 CLI 默认模型。

登录过期或 CLI 不兼容时显示错误，不自动打开浏览器。现有桌面端可以继续运行。

## API 配置

点击 **Git Commit Tool 面板右上角的设置按钮**，打开独立设置窗口。选择配置，填写完整 Chat Completions Endpoint、模型并保存。API Key 使用旁边的“保存密钥”单独保存；“保存并测试连接”只发送测试文本，不读取差异或改写提交草稿。

普通配置按当前项目保存，首次沿用 **Settings → Plugins → Git Commit Tool** 的已有配置；独立窗口保存后优先使用该项目配置。系统设置树仅保留一个 Git Commit Tool 节点，不按版本拆分。OpenIDEA 0.1.58 的独立系统设置窗口不承载插件 HTML 对话框，请回到项目窗口右侧 Git Commit Tool，点击右上角齿轮打开完整设置窗口。密钥为本机项目共用，保存或移除立即生效，取消窗口不会撤销密钥操作。API Key 由 OpenIDEA secrets 保存在系统密钥链；普通设置和项目状态不保存密钥。

默认地址和模型沿用原插件预设，可在设置中修改。只接受 HTTPS 或本机 HTTP，地址不能包含账号密码、查询串、URL 片段。自定义 HTTP 仅允许 `localhost`、`127.0.0.1`、`[::1]`。

先选对生成方式，再点击生成。宿主会按声明的权限询问外部域名访问。插件仅发送本次勾选差异及提示词，不发送标签历史或完整仓库。

## 边界

- 单次勾选差异最多约 200 KiB，宿主已截断时拒绝生成，避免对不完整改动作确定描述。
- 缓存仅在差异、模型、提示词、语言和后端一致时复用；手动修改正文会使缓存失效。“重新生成”始终重新请求。
- 生成失败、取消、输出截断、服务过滤、空输出均不改写 Commit 消息。
- 标签和最近一次正文按项目保存到插件私有存储，差异正文不保存。无法识别的状态版本或损坏数据不会被自动清空。
- 不读取 IDEA PasswordSafe，也不自动迁移原插件的密钥；在 OpenIDEA API 设置中重新填写即可。
- 首版不包含原插件的打赏、外部反馈和任意数量 API 配置管理；提供四个独立 API 配置槽位。宿主界面语言和本插件生成语言独立。

验证记录见 [适配验证](docs/适配验证.md)，架构见 [适配方案](docs/适配方案.md)。
