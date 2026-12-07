# GitCommitTool Rust 开发约定

- 本项目是 GitCommitTool 的独立 OpenIDEA 适配，原 Kotlin 项目只作为参考，不修改其文件。
- 使用 Rust、OpenIDEA 官方 Rust SDK 和 `wasm32-wasip2`；SDK 固定到 OpenIDEA v0.1.58，插件 API 1.21。
- 工具窗口使用官方 `Body::Html`，沿用 IDEA 版设计；设置使用官方独立 HTML 对话框，沿用 IDEA 分组布局；权限使用宿主原生界面。展示层通过有类型的消息交给 Rust 处理，不获得网络、进程或凭证访问。生成后只填入消息，不自动执行 Git commit、push 或修改暂存区。
- 同时支持已有 Codex CLI 登录和 OpenAI 兼容 Chat Completions API。不得读取、复制或输出 Codex 凭证，不执行 login/logout。
- 只使用 `pending_commit` 返回的勾选文件和局部差异；不回退到整个仓库 diff。草稿变化后不得覆盖用户编辑。
- 迭代标签由用户选择并由插件确定性合并，不允许模型自行生成标签。标签和结果按项目隔离。
- 异步任务和排队计时器按项目隔离；项目关闭时取消，执行自动生成前复查开关。草稿写入和持久化失败须分别反馈。
- API Key 只使用宿主 secrets/keychain，不保存到 JSON、日志或插件包。
- HTML 回执按项目和 frame client 隔离；快照需区分插件实例重建。错误应答不依赖快照成功，失联只允许显式重连，不自动重放操作。编辑正文保留空白，仅输出时规范化。
- 验证：`cargo fmt --check`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings`、`bash scripts/build.sh`。
- 交付前使用 check 技能，说明真实验证范围；未执行的宿主运行或真实 API 验证不得宣称通过。

- 独立设置按项目保存，首次读取继承宿主原生配置，保存采用版本指纹避免覆盖其他窗口修改；系统设置树只保留 Git Commit Tool 单节点，不区分新旧版本，保留配置键以兼容已有值。密钥只写入声明的宿主 secrets，HTML 只接收是否已设置，不回显密钥。
- Commit 工具栏图标复用已注册的视图图标名称，避免宿主 0.1.58 菜单缓存异步命令 SVG 的占位图标；构建执行 manifest 回归检查。

- Commit 工具栏仅贡献 generate，不再贡献 show。宿主 0.1.58 的独立 Settings 窗口不投射插件 dialogs，也不处理 revealView，不能在原生页放置调用 reveal_view 的跳转按钮；完整设置对话框从项目面板齿轮打开。

- 安装列表、侧边栏、Commit 工具栏和 HTML 生成按钮共用 `assets/icons/commit-tool-vector.svg`。图标使用平滑几何路径，禁止将小 PNG 逐像素转成 SVG；保留纯 SVG、16 KiB 上限和小尺寸预览验证。
