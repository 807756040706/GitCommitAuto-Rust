# OpenIDEA 配套设置页面

Git Commit Auto 0.2.1 需要本目录提供的 OpenIDEA 宿主扩展。插件仍使用官方 Rust SDK/API 1.21；系统设置页面由宿主原生 React 控件绘制，未增加独立 HTML 设置窗口。反馈区已整块移除。

## 来源与范围

- 上游：`https://github.com/l0ng-ai/openidea`，tag `v0.1.58`。
- 固定提交：`df1af844087375e459b6cfb366c10e3e76ee990c`。
- `openidea-v0.1.58.patch`：现有宿主文件的修改。
- `openidea/`：新增页面、样式、测试和动态密钥名称模块。
- 仅给 `zhanghl.git-commit-tool` 且声明 `ideaSettingsLayout` 的插件替换设置布局。其他插件仍使用宿主标准表单。
- 动态密钥声明允许固定前缀下的非空字母、数字、`-`、`_` 后缀；不允许跨插件读取。名称索引没有密钥值，卸载会清理登记的名称。设置页输入只在应用时进入宿主凭证存储。
- 配置表、语言、提示词等仅使用全局配置，保留应用/取消行为；不显示作用域切换和重置按钮，旧项目覆盖不再生效。工具窗口不在启动时恢复展开，侧栏图标仍可手动打开。安装名称与设置节点始终是 Git Commit Auto，不提供新旧两个入口。

## 构建

要求 Rust stable、Node 22.22.2+、pnpm、Xcode 命令行工具，依赖版本遵循上游锁文件。使用单独源码目录，不把补丁应用到有未提交工作的上游项目。

```bash
git clone --depth 1 --branch v0.1.58 https://github.com/l0ng-ai/openidea ../OpenIDEA-GitCommitTool
python3 host/prepare.py ../OpenIDEA-GitCommitTool
cd ../OpenIDEA-GitCommitTool
pnpm install --frozen-lockfile
pnpm typecheck
pnpm vitest run src/features/plugins/__tests__/gitCommitAuto.test.tsx
cargo test --locked --release -p ide-host secret_names --lib
pnpm exec tauri build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'
codesign --force --deep --sign - --options runtime --entitlements src-tauri/Entitlements.plist --timestamp=none target/release/bundle/macos/OpenIDEA.app
codesign --verify --deep --strict target/release/bundle/macos/OpenIDEA.app
```

输出 `target/release/bundle/macos/OpenIDEA.app`。这是本地构建，使用 ad-hoc 签名，不是 OpenIDEA 官方签名或公证发行版。替换已安装应用前先退出 OpenIDEA 并备份原应用；不要退出 Codex 或修改其登录信息。重新打开同一项目，然后通过系统 Plugins 的安装包入口安装 `GitCommitTool-Rust/dist/zhanghl.git-commit-tool-0.2.1.oiplugin`。

只安装 `.oiplugin` 无法改变官方宿主的系统设置布局。后续升级官方 OpenIDEA 会替换本地宿主扩展，需要在对应上游版本重新适配、验证和构建；这里不修改或禁用宿主的更新设置。

## 验证

`python3 host/prepare.py ../OpenIDEA-GitCommitTool --check` 核对配套源码。页面交互测试使用模拟后端，不连接真实模型或发送反馈。浏览器可在 Vite 下打开 `/e2e/gitCommitAuto.html`，加 `?theme=light` 检查浅色；页面渲染实际 SettingsWindow，但它是测试数据，不能代替安装后的实机验收。

最终以安装后的系统 Settings 为准：同一 Git Commit Auto 节点、左右字段、可编辑配置名称和独立选择按钮、单个密钥框、三项功能开关、标签拼接选项、大提示词框；没有作用域切换、重置、打赏或反馈区。

当前配套宿主只针对本机桌面使用验收；命名配置密钥尚未接入 SSH 远程宿主转发，不将本地验证结果视为 Remote Development 支持。
