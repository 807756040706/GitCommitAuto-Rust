# GitCommitTool Rust 开发约定

- 本项目是 GitCommitTool 的独立 OpenIDEA 适配，原 Kotlin 项目只作为参考，不修改其文件。
- 使用 Rust、OpenIDEA 官方 Rust SDK 和 `wasm32-wasip2`；SDK 固定到 OpenIDEA v0.1.58，插件 API 1.21。
- 工具窗口使用官方 `Body::Html`，沿用 IDEA 版设计；设置由配套 OpenIDEA 宿主扩展提供原生 React 页面，按 IDEA 原版截图还原布局；权限使用宿主原生界面。展示层通过有类型的消息交给 Rust 处理，不获得网络、进程或凭证访问。生成后只填入消息，不自动执行 Git commit、push 或修改暂存区。
- 同时支持已有 Codex CLI 登录和 OpenAI 兼容 Chat Completions API。不得读取、复制或输出 Codex 凭证，不执行 login/logout。
- 只使用 `pending_commit` 返回的勾选文件和局部差异；不回退到整个仓库 diff。草稿变化后不得覆盖用户编辑。
- 迭代标签由用户选择并由插件确定性合并，不允许模型自行生成标签。标签和结果按项目隔离。
- 异步任务和排队计时器按项目隔离；项目关闭时取消，执行自动生成前复查开关。草稿写入和持久化失败须分别反馈。
- API Key 只使用宿主 secrets/keychain，不保存到 JSON、日志或插件包。
- HTML 回执按项目和 frame client 隔离；快照需区分插件实例重建。错误应答不依赖快照成功，失联只允许显式重连，不自动重放操作。编辑正文保留空白，仅输出时规范化。
- 验证：`cargo fmt --check`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings`、`bash scripts/build.sh`。
- 交付前使用 check 技能，说明真实验证范围；未执行的宿主运行或真实 API 验证不得宣称通过。

- 设置页和面板齿轮统一到系统原生设置，使用配套宿主的 GitCommitAutoSettings 组件；普通配置仍走原生设置事务，保留既有配置键，Global / This project 作用域由宿主管理。生成只读取宿主有效设置，不再让独立窗口存储覆盖。密钥始终由宿主安全凭证界面管理。

- Commit 工具栏图标复用已注册的视图图标名称，避免宿主 0.1.58 菜单缓存异步命令 SVG 的占位图标；构建执行 manifest 回归检查。

- Commit 工具栏仅贡献 generate，不再贡献 show；设置命令使用 host::open_settings(None)，禁止重新引入独立 HTML 设置入口。

- 安装列表、侧边栏、Commit 工具栏和 HTML 生成按钮共用 `assets/icons/commit-tool-vector.svg`。图标使用平滑几何路径，禁止将小 PNG 逐像素转成 SVG；保留纯 SVG、16 KiB 上限和小尺寸预览验证。

- 用户确认的设置验收基准为 IDEA 的 Git Commit Auto：左右字段、可命名配置、新增/删除、单个密钥、校验并保存、三项功能开关、拼接选项、大提示词框和打赏入口；用户后续明确移除整个反馈区。不能把“同分组”视为布局还原完成。
- 所有显示名称统一 Git Commit Auto，内部 id 保持 zhanghl.git-commit-tool；反馈区当前明确移除，不包含输入框和发送入口。复用原项目打赏二维码。
- 宿主扩展源码覆盖文件和补丁保存在 host/；只为本插件替换设置页面，不修改其他插件的页面。安装需配套宿主；官方 0.1.58 不能单独渲染该布局。命名配置密钥使用受限名称前缀，密钥值只进系统凭证存储，普通配置和名称索引不含密钥值。

- 命名配置使用独立持久迁移标记；删除全部配置后不恢复旧服务入口。面板自动预览不得写入 Commit，Commit 自动填充有独立冷却并保留草稿保护。
- 设置状态轮询一次只保留一个在途请求；切换 Global / This project 后，异步保存、校验及取消的回执刷新当前作用域，不使用旧作用域闭包。
- 宿主密钥名称登记仅应用到动态前缀声明，固定名称密钥保持原值语义；卸载门禁同时覆盖两者。名称索引不可读时走宿主原有失败/重试流程，保留密钥、数据与安装包。宿主修改后同步 host/ 补丁及覆盖文件，并用 prepare.py --check 验证。
