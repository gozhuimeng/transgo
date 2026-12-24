# transgo

轻量、启动快的跨平台翻译工具。**GUI 优先，同时保留管道友好的 CLI**；Windows 上支持托盘常驻、全局快捷键与开机自启，Linux 上兼容 Wayland 与 X11 并按需启动。配置、API Key 与历史记录只保存在本机，不上传、不云同步、不做遥测。

- 当前版本：`0.1.2`
- 支持平台：Windows 10/11 x64、Linux x64（Wayland / X11）
- 技术栈：Rust Cargo workspace（`transgo-core`、`transgo-cli`、`transgo-gui`），GUI 使用原生 `eframe`/`egui` + Glow；不引入 Tauri、WebKit、GTK 等系统 WebView/GUI 依赖

> **测试说明**：项目仍在持续完善中，部分功能尚未经过充分测试（例如 Windows 安装/覆盖更新/卸载、Linux 不同桌面环境与剪贴板/输入法兼容性、部分 Provider 真实接口等）。如遇到问题，欢迎提交 [Issue](https://github.com/gozhuimeng/transgo/issues) 或 [Pull Request](https://github.com/gozhuimeng/transgo/pulls) 帮助改进。

## 功能概览

- **主界面**：自动检测源语言（中文 / 拉丁 / 其他非拉丁三分支）与目标语言选择；翻译指令（仅支持指令的引擎生效并明确提示）；粘贴/快捷键反馈短暂 toast；加载骨架屏、失败重试与切换引擎；译文卡片高度可通过设置或底部拖动手柄调整，并支持复制译文。
- **对比模式**：同时向多个已配置引擎并行发起请求，逐引擎显示耗时、错误、重试与复制。
- **历史记录**：本地 SQLite，支持搜索、日期分组、回填、清空、条数上限与过期清理；默认开启，可关闭。
- **设置**：通用、快捷键、引擎、外观与字体、历史记录、关于（含手动检查更新）；宽窗口侧边导航，`<480px` 自动切换为二级菜单。
- **外观**：浅色 / 深色 / 跟随系统主题；自定义圆角控件与线条图标；窗口尺寸（340–900 × 480–1000）、缩放比例（90%–150%）、记住大小与窗口置顶；译文卡片高度 200–600 px 可调（默认 240 px）；字体大小 80%–150%（仅缩放译文正文、对比译文正文与示例预览）。
- **Provider**：内置 `openai`（OpenAI 兼容）、`baidu`（百度翻译·通用）、`baidu-llm`（百度翻译·大模型）、`mymemory`；其他平台可在 GUI 中通过声明式 TOML 模板新增或覆盖，内置与自定义模板共用同一执行器，不执行脚本/插件。
- **平台行为**：Windows 托盘常驻、关闭到托盘、全局快捷键录制、开机自启、单实例；Linux 单实例聚焦、`transgo gui --clip` 桌面绑定入口；通过快捷键或单实例唤出窗口时自动聚焦原文输入框，无需再次点击即可输入。

## 下载与安装

发布页提供标准版与内嵌字体版两个构建变体，以及 Windows 安装包、Windows 便携 zip、Linux 发行包和可选字体包。

### Windows 10/11 x64

- **安装版**：运行 `transgo-v0.1.2-windows-x64-*-setup.exe`，按用户安装到 `%LOCALAPPDATA%\Programs\transgo`（无需管理员权限），自动创建开始菜单快捷方式与卸载项；安装完成页可直接启动。安装向导支持简体中文 / English 语言选择，默认跟随系统语言。再次运行新版安装包会在原安装目录覆盖更新并保留配置与历史；更新前请先从托盘退出 transgo。
- **便携版**：解压 `transgo-v0.1.2-windows-x64-*-portable.zip` 后直接运行 `transgo-gui.exe`。配置与历史记录仍保存在 `%APPDATA%\transgo\`，升级时退出旧版本后解压替换目录即可保留。
- **命令行与 PATH**：直接双击 `transgo.exe` 不便于输入参数。使用命令行前，请将安装目录（默认 `%LOCALAPPDATA%\Programs\transgo`）或便携版解压目录添加到 Windows 的 `PATH` 环境变量（设置 → 系统 → 关于 → 高级系统设置 → 环境变量 → 用户变量 `Path` → 编辑 → 新建），然后在新终端中运行：

  ```powershell
  transgo "你好"
  transgo --help
  ```

- **托盘与快捷键**：关闭窗口默认最小化到托盘，托盘右键菜单可翻译剪贴板、进入对比、打开历史/设置、切换开机自启或退出。默认 `Ctrl+Alt+T` 唤出/收起并翻译剪贴板，`Ctrl+Alt+V` 唤出、粘贴并翻译剪贴板（唤出后自动聚焦原文输入框，可在设置 → 快捷键中录制、取消或清空）。
- **开机自启**：安装版默认开启，便携版默认关闭；开启时使用 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `transgo` 项，可在设置中关闭，卸载时会移除。

### Linux x64（Wayland / X11）

发布包为 `transgo-v0.1.2-linux-x64-<variant>.tar.gz`，内含 `transgo`（CLI）与 `transgo-gui`（GUI）两个独立可执行文件，不依赖 GTK/WebKit 等系统 GUI 框架。解压后确保二者在同一目录并加入 `PATH`：

```bash
tar -xzf transgo-v0.1.2-linux-x64-standard.tar.gz -C ~/Applications/transgo
# 将 ~/Applications/transgo 加入 PATH，或直接使用 ./transgo
transgo gui
transgo gui --clip
```

Linux 版按需启动、无常驻托盘、不监听全局按键；重复执行 `transgo gui` / `transgo gui --clip` 会把消息交给已有窗口并聚焦，不创建第二个窗口，首次启动或重复唤出后均自动聚焦原文输入框。推荐在桌面环境中绑定快捷键：

Hyprland 示例（`~/.config/hypr/hyprland.conf`）：

```ini
bind = SUPER, T, exec, transgo gui --clip
bind = SUPER, V, exec, transgo gui
```

X11 桌面（GNOME/KDE/XFCE 等）在系统设置 → 键盘快捷键中绑定相同命令即可。

## 内置 Provider 与自定义模板

| 模板 ID | 名称 | 说明 |
|---|---|---|
| `openai` | OpenAI 兼容 | 任意 OpenAI Chat Completions 兼容接口；支持翻译指令与自定义 Base URL / 模型 |
| `baidu` | 百度翻译 · 通用 | APP ID + 密钥，MD5 签名；标准版 5 万字符/月，认证后高级版 100 万字符/月 |
| `baidu-llm` | 百度翻译 · 大模型 | 支持翻译指令；实名后一次性 100 万字符测试额度 |
| `mymemory` | MyMemory | 免注册即可使用，5 千字符/天；翻译质量一般（无需配置，始终可用） |

在「设置 → 引擎」中填写参数、测试连接并保存；未填写的引擎不会写入 `config.toml`。自定义平台通过 TOML 模板声明请求方法、URL、headers/query/json/form/raw、鉴权与响应取值路径，支持 `{{text}}` / `{{from}}` / `{{to}}` / `{{instruction}}` 变量以及 `md5()`、`sha256()`、`hmac()`、`base64()`、`urlencode()`、`timestamp()` 等内置函数。完整格式见 [docs/provider-templates.md](docs/provider-templates.md)。

## 字体变体

- **标准版**：不内嵌中文字体。启动时只按固定候选路径读取单个中文字体（Windows：微软雅黑/黑体/宋体；Linux：Noto Sans CJK / 文泉驿等常见路径），**不扫描全量系统字体**。找不到或自定义路径无效时回退自动查找并在设置页提示；可选择自备字体文件或发布页单独下载的字体包（Noto Sans SC 子集）。
- **内嵌字体版**：内嵌 Noto Sans CJK SC 精简子集（ASCII/标点、GB2312 常用汉字、假名及界面所需字符，约 3.6MB，OFL 开源许可），开箱即用、启动最快；仍可切换到自定义字体或自动查找。
- 「设置 → 外观与字体」中的自定义字体路径默认收起，带有「设置路径 ⌄ / 收起路径 ⌃」显式标识；字体大小滑杆仅缩放译文正文与示例预览。

## 配置与数据位置

| 内容 | Windows | Linux |
|---|---|---|
| 配置文件 | `%APPDATA%\transgo\config.toml` | `${XDG_CONFIG_HOME:-~/.config}/transgo/config.toml` |
| 历史数据库 | `%APPDATA%\transgo\history.db` | `${XDG_DATA_HOME:-~/.local/share}/transgo/history.db` |
| 字体包建议目录 | `%APPDATA%\transgo\fonts\` | `${XDG_DATA_HOME:-~/.local/share}/transgo/fonts/` |

- 配置使用单文件稀疏 TOML：只保存用户实际设置过的项；API Key 保存在 `[engines.<id>.params]` 的 `secret` 字段，Unix 下配置文件权限自动收紧为 `600`、目录 `700`。
- 环境变量 `TRANSGO_CONFIG` 可指定完整配置文件路径（不影响历史数据库位置）。
- 界面文案不展示已保存的 Key；日志与错误输出不会包含 API Key。请勿分享或提交 `config.toml` 与 `history.db`。
- 完整配置项见 [docs/configuration.md](docs/configuration.md)。

## 命令行

`transgo` 的 `stdout` 只输出译文或 JSON，引擎/耗时/备选等元信息走 `stderr`，适合直接接入管道。常用示例：

```bash
# 翻译（默认子命令可省略）；多个位置参数按空格拼接
transgo "知识就是力量"
transgo -t en "今天天气不错"

# 管道输入，stdout 仅输出译文
echo "Actions speak louder than words" | transgo -f en -t zh

# JSON 与备选译文
transgo --json -a "hello"
transgo --json -a "hello" 2>/dev/null | jq -r .text

# 查看引擎与支持语种
transgo engines
transgo engines --test
transgo lang -e openai

# 配置读写（secret 值掩码为 "***"）
transgo config path
transgo config set general.default_lang zh
transgo config get engines.openai.params.api_key

# 生成 shell 补全（bash/zsh/fish/powershell/elvish 等）
transgo completions bash > ~/.local/share/bash-completion/completions/transgo
```

退出码：`0` 成功；`1` 网络/IO 错误；`2` 配置或用法错误；`3` 远端接口报错或语向不支持。完整命令、选项与配置示例见 [docs/cli.md](docs/cli.md)。

## 从源码构建

环境要求：Rust 1.95+（开发环境使用 stable），Linux 构建 GUI 需要常规 C 工具链与 OpenGL 运行环境。

```bash
# 调试构建
cargo build --workspace

# 发布构建（标准版）
cargo build --release -p transgo-cli
cargo build --release -p transgo-gui

# 内嵌字体版 GUI
cargo build --release -p transgo-gui --features embedded-font

# 格式、静态检查与测试
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Linux 发布包（标准版 + 内嵌字体版 tar.gz）
scripts/package-linux.sh

# Windows 发布包（需在 Windows 上安装 NSIS；PowerShell）
pwsh -File scripts/package-windows.ps1
# 生成校验文件、双变体更新清单、字体包与中英双语 Release Notes
python3 scripts/generate_release_assets.py --dist-dir dist/release --version 0.1.2
```

- CI（`.github/workflows/ci.yml`）：Linux 与 Windows 上跑格式化检查、clippy、workspace 测试与内嵌字体特性检查。
- 发布流程（`.github/workflows/release.yml`）：推送 `v*` 标签后构建双字体变体、Windows NSIS 安装包与便携 zip、Linux 发行包、字体包、校验文件、更新清单与中英双语 Release Notes，并创建 GitHub Release。
- 内嵌字体子集来源与许可说明见 `crates/transgo-gui/assets/`。

## 文档

- [更新日志](CHANGELOG.md)
- [后续需求与待办](docs/backlog.md)
- [总规格与验收标准](docs/spec.md)
- [界面与交互规格](docs/ui.md)
- [配置文件与数据结构](docs/configuration.md)
- [声明式 Provider 模板规范](docs/provider-templates.md)
- [自动语言判定算法](docs/language-detection.md)
- [命令行详细说明](docs/cli.md)
- [常见问题与故障排查](docs/troubleshooting.md)
- 开发验证记录：[M1 技术验证](docs/validation-m1.md) · [M2 核心库](docs/validation-m2.md) · [M3 CLI](docs/validation-m3.md) · [M4 GUI](docs/validation-m4.md) · [M5 打包与发布](docs/validation-m5.md)

## 隐私与安全

- 不做账号系统、云同步、遥测；除用户手动触发的更新检查外，不发起后台网络请求。
- 剪贴板仅在用户显式触发 `--clip`、按下唤出快捷键、按下唤出并粘贴快捷键或点击粘贴按钮时读取，不做持续监听或划词翻译。
- 只调用提供商官方接口或用户以声明式模板定义并主动配置的 HTTP 接口，不内置网页版逆向反代。
- 不做自动更新或静默安装；应用内手动检查更新只打开浏览器下载链接。

## 第三方许可

- 内嵌字体子集基于 Noto Sans CJK SC，按 SIL Open Font License 1.1 分发；版权声明与完整许可文本见 `crates/transgo-gui/assets/OFL.txt`，再分发字体或内嵌字体版时请保留该文件。可选字体包 zip 内亦附 `OFL.txt`。

## 开源许可

本项目采用 [MIT License](LICENSE) 开源许可，Copyright (c) 2026 Zephyr.M.，完整许可文本见 [LICENSE](LICENSE)。

本项目由 `deepseek-v4.1-flash-1214` 完成开发。
