# Git Commit Auto — 更新记录 / Changelog

中文更新记录

1.1.1
• 新增：填入消息后可自动打开并聚焦侧栏式 Commit 窗口，需授予可选 IDE 命令权限。
• 改进：重新打开插件面板时恢复自动生成检测，复用未变化的请求结果，并保护手动草稿。
• 改进：设置改为弹出面板，固定显示取消、保存、关闭按钮，增加未保存修改提示；保存成功后关闭。

1.1.0
• 改进：正文与预览改为只读，显式填入时完整替换 Commit 消息；自动更新继续保护手动草稿。
• 修复：面板渲染与草稿同步时机，提高初始化和显示稳定性。
• 修复：成功提交后的预览清理；剩余勾选文件不再阻止旧结果清理，同时保留新的手动草稿和生成结果。

1.0.2
• 新增：面板内删除标签确认，支持取消和 Escape 关闭。
• 修复：标签添加与重新添加流程，适配宿主沙箱。
• 改进：生成结束后刷新面板状态；插件重启后通过只读同步恢复面板，不重放操作。

1.0.1
• 改进：连续读取真实 SSE 输出，支持原生任务取消，并向其他项目面板同步生成状态。
• 改进：清空已填入的 Commit 消息时，同步清理关联预览与生成缓存；显式生成始终请求新结果。
• 改进：设置底部操作固定可见，区分「保存」与「校验并保存」。
• 修复：面板初始化；取消或失败后丢弃等待中的标签修改及操作。

1.0.0
• 首个正式版本：根据勾选文件与代码片段生成 AI 提交信息，支持流式显示。
• 支持全局自定义迭代标签、可选 [标签] 前缀，以及正文与标签预览。
• 支持多套自定义 API 配置、密钥链存储、自定义提示词与中英文提交信息。
• 支持可选自动生成、自动填入和自动复制，并保护手动草稿。

English release notes

1.1.1
• Added: open and focus non-modal Commit after filling a message, using optional IDE command permission.
• Improved: recheck automatic generation when reopening the panel, reuse unchanged request results and protect manual drafts.
• Improved: popup settings with fixed Cancel, Save and Close actions, an unsaved-change indicator and close-on-success Save.

1.1.0
• Improved: read-only body and preview; explicit Submit replaces the entire Commit message while automatic updates preserve manual drafts.
• Fixed: panel rendering and draft synchronization timing for more reliable initialization and display.
• Fixed: cleanup after a successful commit, even with checked files remaining; newer drafts and generated results are preserved.

1.0.2
• Added: in-panel tag deletion confirmation with Cancel and Escape support.
• Fixed: adding and re-adding tags within the host sandbox.
• Improved: refresh panel state after generation and recover after plugin restarts through read-only synchronization, without replaying actions.

1.0.1
• Improved: continuous real SSE output with native task cancellation and generation activity shared across project panels.
• Improved: clearing a filled Commit message clears its linked preview and cache; explicit generation always requests fresh output.
• Improved: fixed settings actions and separate Save and Validate and save workflows.
• Fixed: panel initialization and discarding queued tag changes and actions after cancellation or failure.

1.0.0
• First stable release: AI commit messages from checked files and hunks with streaming output.
• Global custom iteration tags, optional [tag] prefixes, and separate body and tagged preview.
• Multiple custom API configurations, keychain storage, custom prompts, and Chinese or English commit messages.
• Optional automatic generation, filling and copying, with manual draft protection.
