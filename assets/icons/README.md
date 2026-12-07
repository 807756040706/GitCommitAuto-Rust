# IDEA 版图标

`commit-tool.png`、`commit-tool@2x.png`、`ai-toolbar.png` 逐字节复制自作者原项目 `GitCommitTool/src/main/resources/icons/`。

OpenIDEA 的包图标和视图、命令图标要求纯 SVG，不接受原版 `pluginIcon.svg` 中的 `<image>`。两个 SVG 将原版小尺寸 PNG 的像素颜色与透明度表示为路径，保持原图设计，不引用外部资源，且小于插件图标的 16 KiB 上限。正文生成按钮直接使用原版 `ai-toolbar.png` 的 data URI，编译进 WASM。

在 macOS 上重建 SVG：

```sh
swift scripts/vectorize-icon.swift assets/icons/commit-tool.png > assets/icons/commit-tool.svg
swift scripts/vectorize-icon.swift assets/icons/ai-toolbar.png > assets/icons/ai-toolbar.svg
python3 -c 'import base64,pathlib; p=pathlib.Path("assets/icons/ai-toolbar.png"); p.with_suffix(".uri").write_text("data:image/png;base64,"+base64.b64encode(p.read_bytes()).decode())'
```

构建插件不依赖 Swift；以上命令仅在更换原始图标时需要。两个 SVG 必须同时加入清单引用和打包白名单。
