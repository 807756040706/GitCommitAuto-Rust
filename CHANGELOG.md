# Git Commit Auto 更新记录 / Changelog

## 简体中文

### 1.1.2

- 补充插件市场中英文概览，集中介绍自动生成、迭代标签、API 配置和使用方法。
- 新增中英文版本日志，可在「新功能」页查看各版本的主要变化。
- 补充设置与操作截图，修复 Codeup 中的 README 图片链接，并支持点击查看原图。

### 1.1.1

- 填入消息后可自动打开并聚焦侧栏式 Commit 窗口，需授予「执行 IDE 命令」权限。
- 重新打开插件面板时恢复自动生成检测，复用未变化的结果，并保留手动修改的提交草稿。
- 设置使用弹出面板，底部固定显示「取消」「保存」「关闭」，提示未保存的修改，并在保存成功后关闭。

### 1.1.0

- 正文与预览改为只读，点击「提交」完整替换 Commit 消息，自动更新继续保留手动草稿。
- 修复插件面板初始化与显示问题，提高提交草稿同步的稳定性。
- 成功提交后，即使仍有未提交的勾选变更，也会清理旧预览，并保留新的手动草稿和生成结果。

### 1.0.2

- 删除标签前在面板内确认，支持取消和按 Escape 键关闭。
- 修复标签添加及删除后重新添加的问题。
- 生成结束后刷新面板，插件重启后恢复显示状态，不重复执行之前的操作。

### 1.0.1

- 持续显示真实流式输出，支持在原生任务进度中取消，并向其他项目面板同步生成状态。
- 清空已填入的 Commit 消息时，同步清理关联预览与缓存；手动生成始终请求新结果。
- 设置底部操作固定可见，区分「保存」与「校验并保存」。
- 修复面板初始化问题，取消或生成失败后不再执行等待中的标签修改及操作。

### 1.0.0

- 首个正式版本，根据勾选的文件与代码片段生成 AI 提交信息，支持流式显示。
- 支持全局自定义迭代标签、可选的 `[标签]` 前缀，以及独立的正文和带标签预览。
- 支持多套自定义 API 配置、系统密钥链、自定义提示词及中英文提交信息。
- 支持可选的自动生成、自动填入和自动复制，并保留手动修改的草稿。

## English

### 1.1.2

- Expand the marketplace overview in Chinese and English, covering automatic generation, iteration tags, API configuration and getting started.
- Add Chinese and English release history to the What's New tab.
- Add screenshots of settings and common actions, fix README image links on Codeup and link each screenshot to its full-size image.

### 1.1.1

- Open and focus the Commit tool window after filling a message, with optional Execute IDE commands permission.
- Recheck automatic generation when reopening the plugin panel, reuse unchanged results and preserve manually edited commit drafts.
- Use popup settings with fixed Cancel, Save and Close actions, an unsaved changes indicator and automatic closing after a successful save.

### 1.1.0

- Make the body and preview read-only; Submit replaces the entire Commit message while automatic updates preserve manual drafts.
- Fix plugin panel initialization and display issues, and improve commit draft synchronization.
- Clear the old preview after a successful commit, even when checked changes remain uncommitted, while preserving newer drafts and generated results.

### 1.0.2

- Confirm tag deletion inside the panel, with Cancel and Escape support.
- Fix adding tags and adding them again after deletion.
- Refresh the panel after generation and restore its display after a plugin restart without repeating previous actions.

### 1.0.1

- Display continuous streaming output, support cancellation through native task progress and share generation activity across project panels.
- Clear the linked preview and cache when a filled Commit message is cleared; manual generation always requests a fresh result.
- Keep settings actions visible and separate Save from Validate and save.
- Fix panel initialization and discard queued tag changes and actions after cancellation or generation failure.

### 1.0.0

- First stable release, with streaming AI commit messages generated from checked files and hunks.
- Add global custom iteration tags, optional `[tag]` prefixes, and separate body and tagged previews.
- Support multiple custom API configurations, the system keychain, custom prompts, and Chinese or English commit messages.
- Offer optional automatic generation, filling and copying while preserving manually edited drafts.
