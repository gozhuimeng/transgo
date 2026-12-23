# transgo 重构规格说明（草案 v0.1）

> 状态：草案，待评审。本文是重构后的总规格；界面交互以已确认的 HTML 原型 `prototype/ui-prototype.html` 为视觉基线（原型顶部的演示工具栏、原型预览开关不属于成品）。  
> 旧版 transgo 归档项目仅作为资料参考，不再维护。
>
> 配套文档：
> - [界面与交互规格](ui.md)
> - [配置文件与数据结构](configuration.md)
> - [自动语言判定算法](language-detection.md)
> - [声明式 Provider 模板规范](provider-templates.md)
>
> 文档语言：本项目文档首版仅中文；界面与 CLI 文案仍保持中英双语。

---

## 1. 项目定位

- 轻量、启动快的跨平台翻译工具，**GUI 优先，同时保留管道友好的 CLI**。
- Windows 上以 GUI 使用体验为先；Linux 上 CLI 与 GUI 并重，兼容 Wayland 与 X11。
- 只调用提供商官方接口或用户自定义的声明式 HTTP 接口，不内置任何网页版逆向反代。
- 本地优先：配置、密钥、历史记录都只保存在本机，不上传、不云同步、不做遥测。
- 沿用项目名 `transgo`、常用命令名与子命令习惯，但代码与配置格式全新实现。

### 1.1 非目标（首版不做）

- 不做 Linux 托盘常驻、Linux 守护进程；Wayland 全局快捷键由桌面环境绑定命令实现。
- 不做后台剪贴板监听、划词自动翻译；仅在用户按下快捷键或点击粘贴时读取剪贴板。
- 不做自动更新安装；只做「关于」页里的手动检查更新与下载提示。
- 不做旧版 `config.toml` 自动迁移或导入命令，用户重新填写即可。
- 不做账号体系、云同步、遥测统计。
- 不做插件/脚本执行（Lua/JS/WASM）；Provider 扩展只使用声明式 TOML 模板。

---

## 2. 平台与发布物

### 2.1 支持平台

| 平台 | 架构 | 运行形态 |
|---|---|---|
| Windows 10 / 11 | x86_64 | GUI + CLI，托盘常驻，支持开机自启 |
| Linux（Wayland 与 X11） | x86_64 | GUI + CLI，按需启动，无托盘/无守护进程 |

### 2.2 发布物

| 发布物 | 说明 |
|---|---|
| Windows 安装版 | NSIS 安装包（按用户安装到 `%LOCALAPPDATA%\Programs\transgo`，无需管理员权限）；安装向导支持简体中文/English 语言选择（默认跟随系统语言）；含开始菜单快捷方式、卸载项、可配置开机自启；再次运行新版安装包会复用已有安装目录覆盖更新并保留用户配置与历史；PATH 由用户按文档手动添加 |
| Windows 便携版 | zip 压缩包，解压即用；配置与历史记录默认随用户数据目录保存；默认不注册开机自启 |
| Linux 独立发行包 | tar.gz，内含 `transgo`（CLI）与 `transgo-gui`（GUI）两个独立可执行文件；不依赖 GTK/WebKit 等系统 GUI 框架；链接方式确定为 **glibc 动态**（仅依赖 `libc`/`libm`/`libgcc_s`），不额外发布 musl 静态包 |

- 命名约定：`transgo-v<版本>-windows-x64-<standard|embedded-font>-<setup.exe|portable.zip>`、`transgo-v<版本>-linux-x64-<standard|embedded-font>.tar.gz`；可选字体包为 `transgo-v<版本>-font-pack-noto-sans-sc.zip`（内含 Noto Sans SC 子集与 `OFL.txt`）。
- 每个发布物均生成同名 `.sha256` 文件与汇总 `SHA256SUMS.txt`；发布流程同时生成中文 `RELEASE_NOTES.md`。

### 2.3 构建变体（字体）

Windows 与 Linux 各发布两个构建变体，外加可选字体包：

| 构建变体 | 行为 |
|---|---|
| **标准版** | 不内嵌中文字体；支持「自定义字体文件」和「自动查找常见路径」，缺失字体时在设置页提示选择字体或下载字体包 |
| **内嵌字体版** | 内嵌精简中文字体（如 Noto Sans SC / 思源黑体子集，OFL 许可），开箱即用、启动最快；仍允许用户切换为自定义字体或自动查找 |
| **字体包（可选下载）** | 单独发布，供标准版用户手动选择使用；不强制捆绑 |

### 2.4 Windows 与 Linux 行为差异

| 能力 | Windows | Linux |
|---|---|---|
| 全局快捷键 | 应用内原生注册；默认 `Ctrl+Alt+T`（唤出并翻译剪贴板），可选 `Ctrl+Alt+V`（唤出、粘贴并翻译剪贴板） | 不监听全局按键；由 Hyprland 等桌面绑定命令（如 `transgo gui --clip`） |
| 托盘 | 常驻托盘，右键菜单，关闭窗口可最小化到托盘 | 无托盘 |
| 开机自启 | 支持（设置开关 / 安装器配置；安装版默认开启，便携版默认关闭） | 不做 |
| 单实例 | 已运行则把消息转给已有窗口并聚焦 | 同左（Linux 使用本地 socket / 抽象套接字） |
| 窗口置顶 | 可配置开关 | 可配置开关（由窗口管理器支持情况决定） |

---

## 3. 冷启动与性能指标

- **CLI**：本地启动开销 < **100ms**（不含网络请求；即 `--version`/`help`/`config`/`engines` 等本地命令端到端 < 100ms，翻译命令在发请求前的本地准备 < 100ms）。
- **GUI**：冷启动从进程启动到窗口首帧可交互（窗口可见、输入框可聚焦）< **1s**。
- **Windows 托盘常驻时**：按全局快捷键唤出窗口应即时显示（目标 < 150ms）。
- 旧版 Linux 冷启动需 3–7s 的问题必须解决，具体原因在 M1 实测定位。

约束（实现与验收检查项）：

1. 启动路径禁止扫描全部系统字体（不得全量 `load_system_fonts`）或预解析所有字体；只读取明确指定的单个字体文件或固定候选路径。
2. CLI 快路径不初始化 GUI 框架、不必要的异步运行时线程或网络栈；GUI 与 CLI 的依赖与启动路径需要解耦。
3. GUI 首帧不等待非必要资源（如系统字体枚举、历史记录全表加载、更新检查）。
4. 冷启动基准在 M1 确定参考环境并固化测量方法，后续作为回归项。

---

## 4. 功能范围总览

| 模块 | 首版内容 | 详细规格 |
|---|---|---|
| 翻译主页 | 输入、自动检测方向、目标语言选择、翻译指令、译文复制、加载/空/错误状态 | [ui.md](ui.md) |
| 多引擎与对比 | 单引擎为主；可选对比模式并行请求多个引擎，各自显示耗时/错误/重试/复制 | [ui.md](ui.md)、[provider-templates.md](provider-templates.md) |
| 引擎/Provider | 内置 4 个模板：OpenAI 兼容、百度翻译·通用、百度翻译·大模型、MyMemory；用户可用 TOML 声明式模板新增或覆盖 | [provider-templates.md](provider-templates.md) |
| 自动语言 | 自动档三分支：中文→英语；拉丁字母系→简体中文；其他非拉丁→`default_lang`；混合文本按计分判定 | [language-detection.md](language-detection.md) |
| 配置 | 单文件 TOML，只保存实际配置过的项；平台标准目录 + `TRANSGO_CONFIG`；明文 Key、Unix 权限 600 | [configuration.md](configuration.md) |
| 历史记录 | 本地 SQLite，默认开启，可搜索、回填、清空、条数/天数清理 | [ui.md](ui.md)、[configuration.md](configuration.md) |
| 设置界面 | 通用、快捷键、引擎、外观与字体、历史记录、关于（含检查更新） | [ui.md](ui.md) |
| 快捷键与托盘 | 录制逻辑、唤出/关闭切换、可选唤出并粘贴、Windows 托盘菜单 | [ui.md](ui.md) |
| 国际化 | 界面、CLI 帮助/报错中英双语；项目文档仅中文 | 本文档 + [ui.md](ui.md) |
| 更新检查 | 关于页手动检查；按构建包类型给出对应下载反馈 | 本文 §7 |
| CLI | 常用子命令与管道友好输出 | 本文 §6 |

---

## 5. 关键交互决策摘要

完整界面说明见 [ui.md](ui.md)。此处列出必须遵守的产品级规则：

1. 界面上不出现旧版「译」字 Logo、引擎字母/汉字头像块；使用文字 `transgo` 标识与线条图标。
2. 窗口尺寸可配置（默认 560×800，可设宽高），支持整体窗口缩放比例 `90% / 100% / 110% / 125% / 150%`（默认 100%），可记住上次调整的尺寸；窗口宽度 < 480px 时设置导航从侧边栏切换为二级菜单（分类列表 → 详情页）。译文卡片高度可配置（默认 240px，范围 200–600px），支持设置页滑块与主界面卡片底部拖动手柄；顶栏图标按钮悬停时显示功能提示。
3. 全局快捷键录制规则（Windows）：
   - 点击快捷键按钮开始录制；再次点击同一按钮取消录制并保留原值；
   - 录制中按 `Esc` 清空该快捷键并停用（显示「未设置」），不保留旧值；
   - 不提供额外清除按钮；组合键必须包含修饰键；
   - 主快捷键与可选「唤出、粘贴并翻译」快捷键使用同一套逻辑。
4. 快捷键唤出行为：
   - 窗口未打开/隐藏：显示并聚焦窗口，自动聚焦原文输入框，读取剪贴板预填并立即翻译（剪贴板为空则打开空白窗口直接输入）；
   - 窗口已打开但在后台：置前聚焦已有窗口，自动聚焦原文输入框，读取剪贴板预填并立即翻译，不重复创建进程；
   - 窗口已打开且在前台：再次按下同一快捷键关闭/隐藏窗口（隐藏到托盘，如果启用托盘常驻）；未启用关闭时再次按下则聚焦原文输入框；
   - 可选「唤出、粘贴并翻译」：打开/聚焦窗口，把剪贴板内容填入输入框并立即翻译，同时聚焦原文输入框；
   - 唤出时若正处于设置/历史界面，先回到主视图再聚焦原文输入框；Linux 下 `transgo gui` / `transgo gui --clip`（含单实例转发与首次启动）保持一致行为。
   - Linux 首版不提供应用内全局热键；设置页展示桌面绑定命令说明。
5. 窗口关闭行为（Windows）：默认隐藏到托盘继续常驻，托盘菜单「退出」才真正退出；开机自启可在设置中开关（安装版默认开启，便携版默认关闭且不在启动时自动写注册表，用户显式开启后才写入，可关闭）。
6. 翻译指令仅对 `supports_instruction = true` 的引擎生效；不支持的引擎明确提示「未生效」。
7. 配置中的 API Key 输入框占位符只写「粘贴 API Key」，保存路径放在输入框下方说明，不在界面文案中提「明文」字样；不展示已保存 Key。
8. 自定义模板管理与密钥录入在 GUI 设置页内完成，支持粘贴 TOML、测试连接、保存；内置模板与自定义模板走同一执行器。
9. 所有 API Key 仅保存在本机配置文件中，不上传、不同步；不得写入日志或错误输出。

---

## 6. CLI 规格

### 6.1 通用约定

- 可执行文件名：`transgo`。
- `stdout` 只输出译文本身；引擎、耗时、告警、进度等元信息一律走 `stderr`，保证可直接接入管道。
- 退出码：
  - `0` 成功
  - `1` 网络 / IO 错误
  - `2` 配置或用法错误
  - `3` 远端接口报错或语向不支持
- Unix 下恢复 `SIGPIPE` 默认行为；Windows 控制台确保 UTF-8 输出正常。
- 文本参数含空格可不加引号（多个位置参数按空格拼回）；以 `-` 开头的文本放到 `--` 之后；不传文本或传 `-` 时从 stdin 读取。
- `--to auto` 为默认目标策略，自动档规则见 [language-detection.md](language-detection.md)；`-f/--from`、`-t/--to` 手动覆盖优先。
- Windows 文档必须说明：使用命令行前需将安装目录添加到 `PATH` 环境变量（安装器是否自动写入 PATH 仍待确认；文档说明必须保留）。
- 无文本参数且在交互式终端（stdin is TTY）时直接报用法错误（退出码 2），不等待输入；通过管道/重定向传入空内容同样退出码 2。
- 多位置参数以单个空格连接；`--json` 字段已定稿：`text`（字符串）、`alternatives`（字符串数组）、`engine`（实例 id）、`from`（字符串或 null）、`to`（字符串）、`elapsed_ms`（数字，保留两位小数）。

### 6.2 子命令与参数

保留旧版常用命令语义：

| 命令 | 说明 |
|---|---|
| `transgo [TEXT]...` / `transgo translate [OPTIONS] [TEXT]...` | 翻译（默认子命令可省略） |
| `transgo engines [--test] [-v]` | 列出引擎实例与未使用的内置模板、配置状态、额度；`-v` 附申请地址；`--test` 对每个已配置引擎实发一次测试请求（文本 `hello` → 目标 `zh`），有失败时退出码 3 |
| `transgo lang [-e ENGINE]` | 列出支持的中性语种；`-e` 接受已配置引擎实例 id、内置模板 id 或自定义模板 id，按其 `allowed_languages` 过滤，不限制的引擎显示全部 |
| `transgo config init [--force]` | 生成带注释的模板配置（按界面语言）；文件已存在时报错（退出码 2），`--force` 覆盖 |
| `transgo config path` | 打印当前配置文件路径 |
| `transgo config list` / `get <KEY>` / `set <KEY> <VALUE>` / `unset <KEY>` | 点分路径读写配置项，例如 `general.default_lang`、`engines.openai.params.api_key`；密钥字段在 list/get 中掩码为 `"***"`；模板复合表需用 `config edit`/GUI；细节见 [configuration.md](configuration.md) |
| `transgo config edit` | 用 `$EDITOR`（未设置时类 Unix 用 `vi`，Windows 用 `notepad`）打开配置文件；文件不存在时先生成模板；退出后校验配置但不覆盖 |
| `transgo gui [--clip]` | 启动同目录的 `transgo-gui`（缺失时报错退出码 2）；`--clip` 传给 GUI 预填剪贴板并立即翻译 |
| `transgo completions <SHELL>` | 生成 shell 补全脚本（`clap_complete` 支持的 bash/zsh/fish/powershell/elvish 等） |
| `transgo --version` / `--help` | 版本与帮助（帮助正文按 `ui.lang` 输出中英文） |

翻译命令选项：

| 选项 | 说明 |
|---|---|
| `-f, --from <LANG>` | 源语言，默认自动 |
| `-t, --to <LANG>` | 目标语言，`auto` 为自动档（默认） |
| `-e, --engine <ID>` | 指定引擎实例 ID，不填按默认引擎/优先级选择 |
| `-i, --instruction <TEXT>` | 翻译指令/风格，仅支持指令的引擎生效 |
| `-j, --json` | 输出 JSON 完整结果（字段 `text`、`alternatives`、`engine`、`from`、`to`、`elapsed_ms`） |
| `-a, --alternatives` | 备选译文输出到 stderr（`备选 N: ...` / `Alternative N: ...`），stdout 保持纯净；即使同时 `--json` 也写 stderr |
| `-v, --verbose` | stderr 附上引擎、语种、耗时 |
| `-h, --help` / `-V, --version` | 帮助/版本 |

### 6.3 `transgo gui --clip`（Linux / Wayland 集成入口）

- 未运行：启动 GUI，读取一次剪贴板并预填，立即发起翻译，并自动聚焦原文输入框。
- 已运行：单实例机制把「显示窗口」或「翻译文本」消息发给已有窗口；重复唤起只聚焦已有窗口并自动聚焦原文输入框，若当前处于设置/历史界面则回到主视图，不创建第二个窗口。
- Hyprland 等桌面绑定示例写入文档；X11 下同样通过桌面快捷键调用命令。

---

## 7. 更新检查规格

首版不做自动更新，仅在「关于」页提供手动检查，并根据当前二进制包类型给出对应下载反馈。

### 7.1 触发与状态

- 入口：设置 → 关于 → 「检查版本更新」按钮；显示当前版本、构建变体（标准版/内嵌字体版）、包类型（安装版/便携版/Linux 二进制）。
- 状态：
  1. 检查中（按钮与结果区 loading，防重复点击）
  2. 已是最新版本（显示当前版本）
  3. 发现新版本：显示版本号、发布说明链接、带当前包类型的下载按钮、文件名、体积、SHA-256
  4. 检查失败：显示错误原因与重试（不阻塞其他界面）
- 原型中「原型预览：便携版/安装版」切换仅用于评审，不属于成品界面；成品按实际构建/安装形态自动判断。

### 7.2 不同包类型的反馈

| 包类型 | 提示与主按钮 |
|---|---|
| Windows 便携版 | 提示下载新版本 zip 压缩包，解压替换现有目录，配置与历史保留；按钮「下载便携版压缩包」 |
| Windows 安装版 | 提示下载安装包并运行覆盖安装，保留配置；按钮「下载安装包」 |
| Linux 独立二进制 | 提示下载新的独立可执行文件并替换；按钮「下载新版本」 |

- 下载动作：打开下载地址（默认浏览器/系统下载）或直接保存；**不静默安装**。
- 不提供静默自动更新/重启。

### 7.3 更新清单格式与托管

更新检查读取静态 JSON 清单；清单随 GitHub Release 发布在 latest/download 路径下，按构建变体拆分为两个文件：

- 标准版：`https://github.com/gozhuimeng/transgo/releases/latest/download/update-manifest.json`
- 内嵌字体版：`https://github.com/gozhuimeng/transgo/releases/latest/download/update-manifest-embedded-font.json`

```json
{
  "version": "0.2.0",
  "published_at": "2026-12-20T00:00:00Z",
  "notes_url": "https://github.com/gozhuimeng/transgo/releases/tag/v0.2.0",
  "platforms": {
    "windows-x64": {
      "installer": { "url": "https://github.com/gozhuimeng/transgo/releases/download/v0.2.0/transgo-v0.2.0-windows-x64-standard-setup.exe", "size": 10695475, "sha256": "..." },
      "portable":  { "url": "https://github.com/gozhuimeng/transgo/releases/download/v0.2.0/transgo-v0.2.0-windows-x64-standard-portable.zip", "size": 8808038, "sha256": "..." }
    },
    "linux-x64": {
      "binary": { "url": "https://github.com/gozhuimeng/transgo/releases/download/v0.2.0/transgo-v0.2.0-linux-x64-standard.tar.gz", "size": 9437184, "sha256": "..." }
    }
  }
}
```

- 版本比较使用语义化版本；清单拉取超时或格式错误按「检查失败」展示。
- 两个清单格式相同，分别指向对应变体的 Windows 安装包/便携 zip 与 Linux 发行包（内嵌字体版文件名中的变体段为 `embedded-font`，清单文件为 `update-manifest-embedded-font.json`）。字体包作为独立可选资产发布，不写入更新清单。
- 发布流程通过 `scripts/generate_release_assets.py` 在推送 `v*` 标签时生成清单、逐文件 `.sha256`、`SHA256SUMS.txt` 与中文 `RELEASE_NOTES.md`。

---

## 8. 数据、隐私与安全

- 配置文件与历史数据库仅保存在本机用户目录（见 [configuration.md](configuration.md)）。
- API Key 以明文保存在 `config.toml`；Unix 下文件权限自动收紧为 `600`。文档提醒不要分享/提交该文件；界面不展示已保存的 Key。
- 不在日志、错误输出、`--json`、崩溃信息中输出 API Key、完整配置中的敏感参数。
- 剪贴板只在以下时机读取：用户触发 `--clip`、按下唤出快捷键、按下唤出并粘贴快捷键、点击粘贴按钮；不做持续监听。
- 历史记录可能包含敏感文本，仅本地保存；支持关闭记录与清空。
- 自定义 Provider 模板只能声明 HTTP 请求与内置纯函数，不执行任意代码、不读写本地任意文件。
- 默认不收集任何使用数据，不发起更新检查以外的后台网络请求。

---

## 9. 验收标准（首版）

### 9.1 性能与启动

- [ ] CLI 本地命令准备耗时 < 100ms（不含网络），翻译命令启动到发请求前 < 100ms。
- [ ] GUI Windows / Linux（Wayland 与 X11 各测）冷启动到首帧可交互 < 1s。
- [ ] 启动路径不扫描全量系统字体；标准版未配置/找不到字体时有明确提示且不阻塞窗口启动。
- [ ] Linux 无后台常驻进程即可完成 `transgo gui --clip` 流程；重复唤起只聚焦已有窗口。

### 9.2 功能

- [ ] 自动档三分支与混合文本计分按 [language-detection.md](language-detection.md) 全部通过单元测试（含平局归中文、URL/邮箱/代码块忽略、日韩俄、纯符号兜底）。
- [ ] OpenAI 兼容、百度通用、百度大模型、MyMemory 均能通过模板执行器完成翻译（有 Key 的三个用真实 Key 验证，MyMemory 免 Key 验证）。
- [ ] 用户可通过 GUI 自定义 TOML 模板新增 Provider（至少验证一个使用 md5 签名和一个使用 Bearer header 的示例）、测试连接、保存并用于翻译。
- [ ] 配置只写入已配置引擎与用户设置项；清除后对应键/表消失；Unix 权限 600；`TRANSGO_CONFIG` 生效。
- [ ] 历史记录默认开启，保存、搜索、回填、清空、条数/天数清理正常。
- [ ] Windows 托盘常驻、关闭到托盘、开机自启、全局快捷键录制/取消/清空、再次按下关闭前台窗口、可选唤出并粘贴全部符合 [ui.md](ui.md)。
- [ ] 窄窗口（<480px）设置二级菜单、自定义下拉框、主题切换、窗口尺寸与缩放、字体路径折叠与「设置路径/收起路径」提示均符合 [ui.md](ui.md)。
- [ ] 更新检查按安装版/便携版/Linux 二进制返回对应下载反馈，含加载/最新/失败状态；无原型预览开关。
- [ ] 中英文界面与 CLI 文案完整；Windows 文档包含 PATH 环境变量说明。

### 9.3 发布

- [ ] Windows 安装包、Windows 便携 zip、Linux 独立发行包均产出两个字体变体与校验文件。
- [ ] CI 在 Linux 与 Windows 跑通测试与 clippy/fmt；发布流程生成更新清单与中英双语 Release Notes。

---

## 10. 待 M1 验证与后续确认项

1. GUI 技术选型：优先 egui/eframe（Glow 渲染）并实测三端启动速度与输入法兼容性；若不达标再对比 iced 等方案，结论回写本规格。当前已在 WSLg 的 X11/Wayland 通道实测通过（egui/eframe 0.38.1 + Glow，结果见 `docs/validation-m1.md`）；后续已在 Windows 11 与原生 Arch Linux（Hyprland / Wayland）完成功能实机测试，冷启动性能基准仍建议在目标机复核。
2. Linux 独立发行包链接方式已确定为 glibc 动态（依赖 `libc`/`libm`/`libgcc_s`）；原生 Arch Linux + Hyprland（Wayland）已完成基本功能验证，X11、其他合成器、Wayland 剪贴板与中文输入法兼容性仍需更多桌面环境实测（参见 `docs/validation-m4.md`、`docs/validation-m5.md`）。
3. Windows 安装器已确定为 NSIS（按用户安装到 `%LOCALAPPDATA%\Programs\transgo`）；PATH 不自动写入，由 README/安装目录说明引导用户手动添加。Windows 便携版/CLI 与托盘、热键、图标等交互已实机验证；安装器已本地编译并完成覆盖更新逻辑整理，最终安装/覆盖更新/卸载流程建议在发布前再实机确认。
4. 更新清单与下载页托管地址已确定为 GitHub Releases（latest/download 与 releases/tag），按标准版/内嵌字体版拆分为两份清单；脚本随发布流程生成。正式对外发布前仍可调整仓库/发布策略。
5. 托盘图标、窗口图标与可执行文件（`transgo-gui.exe`/`transgo.exe`）、NSIS 安装器/卸载器统一使用嵌入的多尺寸品牌图标 `transgo.ico`（蓝底白色对话气泡与双向箭头，不使用旧版「译」字 Logo）。内嵌字体子集与可选字体包（Noto Sans SC，OFL 1.1）已生成并随发布物附许可文本。
6. 内置模板真实接口验收：`baidu` 通用（Windows GUI/CLI 与 WSL CLI）与 OpenAI 兼容模板（对接本地 LLM 网关，Windows/WSL CLI）已实际验证通过；`baidu-llm` 大模型的真实接口与 `reference`/salt 行为仍待提供额度后验证，百度大模型是否增加 Bearer API Key 模式待确认；OpenAI 兼容本地免 Key 服务是否需要支持待确认。
7. CLI 是否把翻译结果写入历史记录尚未接入（当前 CLI 不写历史，历史库由 core 提供供 GUI/后续接入）；是否仅在 GUI 记录或 CLI 也记录待确认。
8. 核心库错误已实现中英文双语文本并提供按界面语言输出的本地化接口；CLI/GUI 帮助、文案与核心错误详情均随 `ui.lang` 切换。
9. Windows 原生 CLI 已完成基础实机验证（版本/帮助/配置/补全/退出码/stdin/JSON/`engines --test`，以及 MyMemory、百度通用与本地 OpenAI 兼容 LLM 的真实调用）；`baidu-llm` 与更多终端组合仍待补测。

---

## 11. 里程碑（摘要）

- **M0 规格定稿**：本组文档评审通过，锁定交互与数据格式。
- **M1 技术验证 + 脚手架**：初始化仓库/workspace，验证 GUI/CLI 冷启动、托盘/快捷键/单实例、字体方案、Linux 链接方式。
- **M2 核心库**：配置、语言判定、Provider 模板执行器与内置模板、翻译调度、SQLite 历史、更新检查。
- **M3 CLI**：命令与输出契约、补全、性能达标。
- **M4 GUI**：按原型实现全部页面与交互、Windows 托盘/快捷键、Linux 单例。
- **M5 打包与发布**：安装包/便携版/独立二进制、双字体变体、CI、测试与中文文档。
