# 内嵌字体资源

- `embedded-font.otf`：从系统 Noto Sans CJK SC（Noto Sans CJK Regular TTC 的第 3 个 face，索引 2）用 fontTools `pyftsubset` 子集化得到的 TrueType/CFF 字体，供 `--features embedded-font` 的「内嵌字体版」使用，同时作为发布页可选字体包 `transgo-font-pack-noto-sans-sc.otf` 的来源。
- 子集包含：ASCII 与 Latin-1 基本字符、常用标点/符号/箭头、GB2312 全部汉字（6763 个）、平假名与片假名、项目界面与文档中出现的字符（含 `한국어` 所需谚文），以及韩文字母区。文件名沿用 `.otf`（CFF 轮廓），`eframe`/`egui` 通过内存字节加载，不依赖扩展名。
- 生成命令（在仓库根目录执行）：

```bash
pyftsubset /usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc \
  --font-number=2 \
  --text-file=font-chars.txt \
  --output-file=crates/transgo-gui/assets/embedded-font.otf \
  --layout-features='kern,liga,ccmp,locl,mark,mkmk' \
  --name-IDs='*' --name-languages='*' --notdef-outline \
  --desubroutinize
```

- 许可：SIL Open Font License 1.1，完整文本与版权声明见同目录 `OFL.txt`。重新分发字体包时必须同时附带 `OFL.txt`。
- 标准版不内嵌字体，只读取用户指定的自定义字体文件或固定候选路径；启动路径禁止全量系统字体扫描。

## 应用图标

- `transgo-icon.svg`：应用图标矢量源文件（蓝色渐变圆角方块 + 白色对话气泡与双向箭头 V 形，不使用旧版「译」字或字母头像）。
- `transgo.ico`：由 `transgo-icon.svg` 生成的 Windows 多尺寸图标（16/24/32/48/64/128/256，PNG 压缩条目），通过 `build.rs`（`embed-resource`）嵌入 `transgo-gui.exe` 与 `transgo.exe`，并作为 NSIS 安装器/卸载器图标 `MUI_ICON`/`MUI_UNICON`。
- `transgo-icon-128.rgba`：128×128 RGBA 像素数据，供 `main.rs` 在创建窗口时通过 `ViewportBuilder::with_icon` 设置运行时窗口图标，避免 Windows 标题栏/任务栏使用 eframe 默认图标。
- 生成方式：对 SVG 用 `rsvg-convert` 渲染各目标尺寸 PNG，再用 Pillow `Image.save(..., format="ICO", sizes=[...])` 合并为 `transgo.ico`。托盘图标与窗口图标共用该品牌图标：托盘通过 `LoadImageW` 从 exe 内嵌的 `transgo.ico`（资源 ID 1）按系统小图标尺寸加载，窗口运行时使用 128px RGBA 数据。
