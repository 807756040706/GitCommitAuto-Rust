# Git Commit Tool 图标

`commit-tool-vector.svg` 是唯一运行时图标。依据作者提供的 `GitCommitTool.svg` 与 `pluginIcon_dark.svg` 原图，保留蓝绿六边形、Git 分支和向右箭头，并为 16–40 像素显示简化高光、增强分支对比度。

原文件分别约 2.3 MB 和 2.9 MB；后者内嵌 PNG，不能直接用于 OpenIDEA。当前图标使用少量平滑曲线、圆形和渐变，不包含位图、脚本或外部引用，低于宿主包图标 16 KiB 上限。安装列表和侧边栏直接引用该 SVG，Commit 命令复用注册的视图图标，HTML 生成按钮在编译时内联同一文件。

早期版本将 20 像素 PNG 的像素逐格转换成路径，仍然保留低分辨率锯齿；该转换脚本及第二份图标已移除。`commit-tool.png`、`commit-tool@2x.png`、`ai-toolbar.png` 是 IDEA 项目的原始参考文件，不参与运行时显示或打包。

修改后运行 `python3 -m unittest discover -s tests` 与 `bash scripts/build.sh`；同时检查深浅背景的 16、20、40 像素预览和实际安装后的三个宿主入口，不能仅凭 SVG 扩展名判断清晰度。

资源采用新的 `commit-tool-vector.svg` 路径，让宿主在升级时重新注册视图图标；只覆盖旧路径的内容不会刷新已打开项目的图标贡献缓存。Commit 工具栏还可能保留已挂载的图标实例，需要重新打开项目后刷新。
