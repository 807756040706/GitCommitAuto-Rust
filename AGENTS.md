# GitCommitTool Rust 开发约定

- 本项目是 GitCommitTool 的独立 OpenIDEA 适配，原 Kotlin 项目只作为参考，不修改其文件。
- 使用 Rust、OpenIDEA 官方 Rust SDK 和 `wasm32-wasip2`；SDK 固定到 OpenIDEA v0.1.58，插件 API 1.21。
- 使用宿主原生表单和工具窗口。生成后只填入消息，不自动执行 Git commit、push 或修改暂存区。
- 同时支持已有 Codex CLI 登录和 OpenAI 兼容 Chat Completions API。不得读取、复制或输出 Codex 凭证，不执行 login/logout。
- 只使用 `pending_commit` 返回的勾选文件和局部差异；不回退到整个仓库 diff。草稿变化后不得覆盖用户编辑。
- 迭代标签由用户选择并由插件确定性合并，不允许模型自行生成标签。标签和结果按项目隔离。
- 异步任务和排队计时器按项目隔离；项目关闭时取消，执行自动生成前复查开关。草稿写入和持久化失败须分别反馈。
- API Key 只使用宿主 secrets/keychain，不保存到 JSON、日志或插件包。
- 验证：`cargo fmt --check`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings`、`bash scripts/build.sh`。
- 交付前使用 check 技能，说明真实验证范围；未执行的宿主运行或真实 API 验证不得宣称通过。
