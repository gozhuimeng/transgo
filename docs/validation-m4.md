# M4 开发记录：完整 GUI

> 完成时间：2026-12-20  
> 范围：`crates/transgo-gui`（主翻译视图、对比模式、历史抽屉、设置页六分类、引擎编辑器、外观字体、快捷键录制、关于与更新检查、平台集成）。视觉与交互基线为 `prototype/ui-prototype.html` 与 `docs/ui.md`。Linux/WSLg 完成本地编译与单次冒烟；后续已在 Windows 11 x64 与原生 Arch Linux + Hyprland（Wayland）完成实机功能验证，并修复多处交互与布局问题（见 §4）。

---

## 1. 实现内容

- **应用结构**：`main.rs` 加载配置、解析 `--clip` / `--tray`、先把消息转发给已有实例、启动平台句柄并创建 `TransgoApp`；`app.rs` 维护业务状态与后台任务；`ui.rs` 渲染主界面/对比/历史/弹层与自定义控件；`settings.rs` 渲染六个设置分类与引擎编辑器；`icons.rs` 全部用 egui painter 绘制线条图标；`theme.rs` 定义浅色/深色/跟随系统配色与样式；`i18n.rs` 提供中英文案。
- **主界面**：顶栏只显示文字 `transgo` 与线条图标按钮（对比/历史/设置），无「译」字 Logo 与字母头像块。引擎选择器显示当前引擎名称与模板/模型副标题，菜单仅列已配置引擎，底部「管理引擎…」跳转设置 → 引擎；对比模式选择器支持复选、至少保留 1 个引擎与计费提示。输入卡片包含完整目标语言列表、粘贴/清空、`Enter` 翻译、`Shift+Enter` 换行、字符数、翻译指令展开/指示点与当前引擎支持提示；粘贴与快捷键反馈使用短暂 toast，不保留常驻剪贴板徽标。译文卡片包含空状态线条图标与键位提示、加载 spinner + 骨架屏、成功（复制按钮短暂显示「已复制」+ toast、引擎/语向/耗时、指令生效与未生效提示，默认紧凑高度、长译文内部滚动）、失败（重试 + 切换引擎）；对比卡片按引擎并行加载、独立失败重试与复制。
- **历史记录抽屉**：右侧滑出与半透明遮罩，标题 + 「本地 SQLite · 共 N 条」，实时子串搜索、日期分组（今天/昨天/更早）、点击回填并关闭、清空即时生效 + toast、区分「暂无历史记录」与「没有匹配的记录」、底部历史设置链接。历史数据库延迟到首次使用时打开并清理，不阻塞首帧。
- **设置页**：宽窗口左侧图标导航；窗口宽度 `< 480px` 自动切换为分类卡片列表 → 分类详情二级菜单，顶栏返回箭头与 `Esc` 按「编辑器 → 窄窗口二级页 → 设置 → 主界面」层级退出，从其他入口直达分类时窄窗口直接进入二级页。
  - 通用：默认引擎/默认目标语言/第三方语言译向、界面语言/主题、窗口宽高（抓取值 340–900 / 480–1000，实时改窗口尺寸）、缩放比例（90%–150%，实时 zoom）、记住大小、窗口置顶；Windows 下显示关闭到托盘与开机自启开关，Linux 显示按需启动说明。
  - 快捷键：Windows 下录制按钮（开始/再次点击取消并保留/Esc 清空并停用/无修饰键提示，无独立清除按钮）、启用开关、再次按下关闭、重复唤出聚焦、窗口内置快捷键列表；Linux 显示相同说明但无录制控件，并给出 Hyprland/Wayland 与 X11 绑定说明。
  - 引擎：引擎列表含默认/内置/自定义/支持指令/免注册/质量一般/未配置等标签与参数摘要；MyMemory 固定文案「免注册即可使用，5 千字符/天；翻译质量一般」且不使用「兜底」；测试按钮 toast 展示延迟或失败，未配置/缺参时提示先填写。添加引擎默认打开自定义模板；内置模板页为 4 个内置模板卡片 + 共用参数表单；自定义模板页含深色 `provider.toml` 代码编辑区、函数/变量提示、参数表单；secret 输入框占位固定「粘贴 API Key」/「Paste API key」、眼睛按钮切换显示、已保存值不回显且留空保持、下方显示保存路径且无「明文」字样；保存前校验模板、必填参数与参数类型；删除需二次确认，内置模板本身不会被删除。
  - 外观与字体：主题三张预览卡片；字体来源单选按钮（自定义字体文件默认收起路径，带「设置路径 ⌄ / 收起路径 ⌃」标识，展开后显示路径输入与「选择文件…」；自动查找固定候选路径；内嵌字体标准版置灰不可用）；当前字体来源/回退提示；字体大小滑杆 80%–150% + 实时示例文本，仅缩放译文正文、对比译文正文与示例预览，不改变界面标题/控件字号。
  - 历史记录：启用开关、最多保留、自动清理天数、清空（危险样式 + 条数与数据库体积估算 + toast）、说明块与打开历史按钮。
  - 关于：顶栏文字 `transgo`、版本/变体/平台、简介、命令行（含 Windows PATH 提示）、配置文件与数据目录路径、发布物说明（无文档行）、检查版本更新卡片（Idle/Checking/UpToDate/Available/Error 状态，含文件名/体积/SHA-256、按包类型切换主下载按钮与发布说明按钮；无原型预览开关）。
- **字体加载**：只读取显式自定义路径（支持 `~` 展开）或固定候选路径（Windows：`%WINDIR%\Fonts` 下 `msyh.ttc`/`msyh.ttf`/`simhei.ttf`/`simsun.ttc`；Linux：Noto Sans CJK、文泉驿常见路径），不调用系统全量字体扫描。自定义路径为空/不可读、标准版配置 `embedded` 时回退自动查找并在界面提示。
- **平台集成**：
  - Linux/Unix：`XDG_RUNTIME_DIR/transgo-gui.sock`（回退临时目录）单实例；`transgo gui --clip` 首次启动读取一次剪贴板并立即翻译，已有实例时转发文本消息；重复 `transgo gui` 聚焦已有窗口；关闭窗口即退出。
  - Windows：固定命名管道 `\\.\pipe\transgo-gui` 单实例转发；隐藏消息窗口线程 + Shell_NotifyIcon 托盘（从可执行文件嵌入的 `transgo.ico` 资源按系统小图标尺寸加载，左键单击/双击唤出，右键菜单：打开翻译窗口/翻译剪贴板/翻译并对比/历史记录/设置…/开机自启/退出）；RegisterHotKey 全局快捷键（默认为 `Ctrl+Alt+T` / `Ctrl+Alt+V`，可从设置录制更新）；HKCU Run 开机自启注册表项；关闭窗口按 `tray.close_to_tray` 隐藏到托盘，退出才结束进程；`--tray` 启动时隐藏窗口并写入/同步自启项。
  - 唤出热键语义：窗口隐藏或可见但在后台时显示、置前并读取剪贴板预填立即翻译；窗口已在前台且 `hotkeys.toggle_close = true` 时隐藏/关闭。唤出并粘贴同样预填后立即翻译。
- **更新检查**：当前清单地址暂定 `https://github.com/gozhuimeng/transgo/releases/latest/download/update-manifest.json`；包类型按可执行文件路径启发式判断（Windows 位于 Program Files/Programs\transgo 视为安装版，否则便携版；Linux 为独立二进制）。下载与发布说明按钮调用系统默认浏览器打开，不静默安装。

## 2. 测试与检查

- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 通过。
- 测试总数 **75**：`transgo-core` 单元 42 + 集成 16，`transgo-cli` 集成 9，`transgo-gui` 单元 8（新增：MyMemory 默认可用与引擎摘要、历史分组、热键组合转换、内置模板解析、默认自定义 DeepL 模板校验、跨实例协议往返）。
- Windows 目标检查：交叉 `cargo check`/`clippy`/测试编译通过（依赖 `windows-sys 0.61` 的 Foundation/Security/Threading/LibraryLoader/IO/Pipes/WindowsAndMessaging/Input_KeyboardAndMouse/Shell/Gdi/Registry/Storage_FileSystem 特性）；后续已在 Windows 11 x64 完成便携版实机交互验收（见 §4）。
- WSLg 冒烟：使用临时 `TRANSGO_CONFIG` 启动一个 GUI 实例运行 4 秒无崩溃；随后再次启动同一配置的实例，第二进程立即以退出码 0 退出（验证 Unix socket 单实例转发），未触发网络请求与真实配置写入。

## 3. 已知差异与未验证项

1. **Windows 实机验证进展**：托盘图标、全局快捷键、命名管道单实例、关闭到托盘、便携版默认不自启、配置与窗口尺寸保存等已实机验证并修复相关问题；具体见 §4。
2. **Linux 全局热键**：按规格不提供应用内监听；X11 下也通过桌面绑定 `transgo gui --clip` / `transgo gui` 调用命令。
3. **主题/语言/字体实时生效范围**：主题、界面语言、字体来源与字号、缩放、窗口尺寸、置顶与引擎/历史设置在 GUI 内保存后即时生效；CLI 帮助与文案在下次执行命令时读取配置。
4. **字体 TTC**：后续已补齐：加载器解析 TTC `name` 表并按字体族名优先选择简体中文字面（如 Noto Sans CJK SC 索引 2、Microsoft YaHei/SimSun 等），找不到明确匹配时回退 face 0；`FontData.index` 使用所选索引。当前 Linux 冒烟环境未单独验证缺字体提示路径。
5. **核心错误文案**：后续已补齐：核心库错误保存中英双语文本并提供 `Error::localized(lang)`；CLI 与 GUI 按界面语言输出错误前缀与详情，新增英文错误测试。
6. **Windows 托盘/任务栏图标**：托盘图标与窗口图标、可执行文件及 NSIS 安装器/卸载器统一使用嵌入的多尺寸品牌图标 `assets/transgo.ico`（由 `transgo-icon.svg` 生成并嵌入资源）；早期运行时 CreateIcon 单色图标在 Windows 11 托盘中不可见，已改为通过 `LoadImageW` 从 exe 资源加载。
7. **更新清单**：清单地址为 GitHub Release latest/download 路径；M5 已按标准版/内嵌字体版拆分为两份清单并提供生成脚本，在线检查需在首次创建 Release 后验证；`focus_existing = false` 当前保存配置但单实例机制下仍聚焦已有窗口。
8. **包类型判断**：安装版/便携版通过路径启发式区分，尚未接入安装器写入的显式标记；M5 打包时确认是否需要在安装后写入标记或调整判断。
9. **Linux 剪贴板与输入法**：Wayland 读取依赖 `arboard` 的 data-control 协议或 egui-winit 剪贴板支持；原生 Arch Linux + Hyprland 上已完成基本 GUI 功能验证并修复窗口尺寸/窄窗口问题（见 §4），`--clip`、X11、其他合成器与中文输入法仍建议继续抽测。
10. **内嵌字体版**：`embedded-font` 特性的字体子集资源与双变体构建已在 M5 完成并打包，标准版/内嵌字体版均在 Windows 与 Linux 上基本验证通过。

## 4. 后续实机验证与修复记录（M4 后）

1. **Windows 11 x64 实机（便携版 GUI/CLI）**
   - GUI 主翻译流程、设置页宽/窄布局、引擎参数输入、托盘图标、关闭到托盘与单实例等完成实机验证。
   - 修复项：启用发布版 `windows_subsystem = "windows"` 消除启动时附带控制台窗口；托盘图标改为 `LoadImageW` 从 exe 内嵌 `transgo.ico` 资源加载，解决 Windows 11 托盘透明图标；引擎参数输入框启用 eframe `clipboard` 特性恢复 `Ctrl+V` 粘贴；字体大小滑杆仅作用于译文/对比正文与预览；历史搜索框、设置行右侧控件、引擎列表与关于页布局修复；普通结果卡片改为紧凑高度、移除挤压输入区的常驻剪贴板徽标；唤出快捷键与 `Ctrl+Alt+V` 在非前台状态下均读取剪贴板并立即翻译；便携版默认不注册开机自启，安装版默认开启。
   - 真实 Provider 验证：Windows CLI 与 WSL CLI 均实测通过百度通用（中英双向，含 `--json`）及本地 OpenAI 兼容 LLM 网关（翻译、`-i` 指令、`-v`/`--json`）；`baidu-llm` 仍未使用真实额度验证。
2. **原生 Linux 实机（Arch Linux x86_64 + Hyprland / Wayland）**
   - 发现 Wayland 不提供窗口全局坐标，导致 eframe `ViewportInfo::inner_rect` 为 `None`，窗口尺寸跟踪与窄窗口判断均未执行：界面表现为手动拖动后“默认窗口大小”不回填、窗口缩到最小仍不切换二级设置且内容横向截断/重叠。
   - 修复：`effective_window_size` 在 `inner_rect` 缺失时回退到 egui 根视口尺寸（由窗口 `inner_size` 计算），同时恢复窗口尺寸回填、`<480px` 窄窗口判断与退出尺寸保存；新增单元测试覆盖回退逻辑。
   - 修复后用户在 Arch Linux + Hyprland 复测基本通过；内嵌字体版与标准版打包产物均重新生成。
3. **Actions 与测试**：CI 在远端触发后发现 Windows 目标 Clippy 对 `MAKEINTRESOURCEW` 指针字面量报 `manual_dangling_ptr`（已局部 allow 并注释）以及 CLI 测试偶发复制二进制首次 spawn 失败（已增加有限重试）；后续 CI 与 `v0.1.0`、`v0.1.1` Release 工作流均通过，`v0.1.2` 功能分支 CI 通过后发布。

---

## 5. 后续计划（历史记录）

- 进入 M5：生成 OFL 字体子集资源与双构建变体、Windows 安装包/便携 zip 与 Linux 独立二进制打包、GitHub Actions CI/Release、更新清单生成、README/CLI 文档/发布与故障排查文档、补充 `validation-m5.md`。
