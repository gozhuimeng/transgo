# 常见问题与故障排查

> 关联文档：[README](../README.md) · [CLI 说明](cli.md) · [配置](configuration.md) · [界面规格](ui.md) · [更新检查与发布](spec.md#7-更新检查规格)

---

## 1. 安装、启动与平台差异

### Windows：提示“不是内部或外部命令” / 找不到 `transgo`

`transgo.exe` 所在目录未加入 `PATH`。安装版默认目录是 `%LOCALAPPDATA%\Programs\transgo`；便携版为解压目录。打开“设置 → 系统 → 关于 → 高级系统设置 → 环境变量”，在**用户变量** `Path` 中新增该目录，保存后**重新打开终端**再运行 `transgo --version`。

### Windows：SmartScreen 或杀毒软件拦截安装包

当前发布物未做商业代码签名，可能出现 SmartScreen 提示；确认文件来自本仓库 Releases 并核对发布页/SHA256SUMS 的 SHA-256 后，可选择“更多信息 → 仍要运行”。如组织策略禁止未签名程序，请改用便携版 zip 或从源码构建。

### Windows：托盘图标不见了 / 关不掉后台

- Windows 11 默认将新托盘图标收纳在任务栏溢出区（`^`）中，点击展开即可看到 transgo 蓝色品牌图标。
- 关闭窗口默认最小化到托盘继续驻留；要真正退出，请右键托盘图标选择“退出”。如不需要常驻，可在“设置 → 通用 → 窗口与启动”关闭“关闭窗口时最小化到托盘”和“开机自动启动”。便携版默认不注册开机自启，只有手动打开该开关后才会写入自启项。
- 卸载程序会删除 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `transgo` 值；如曾异常卸载，可在任务管理器 → 启动应用或注册表该位置手动清理。

### Windows：需要管理员权限吗？

不需要。安装版按当前用户安装到 `%LOCALAPPDATA%\Programs\transgo`，注册表只写 `HKCU`，不写系统级目录或 `HKLM`。

### Windows：运行新版安装包是覆盖更新吗？

是。安装包会读取 `HKCU\Software\transgo\InstallDir` 中的已有安装目录，默认复用该目录并覆盖其中的 `transgo.exe`、`transgo-gui.exe`、`README.txt`（内嵌字体版还含 `OFL.txt`）与卸载程序，同时更新开始菜单快捷方式和卸载项版本信息；`%APPDATA%\transgo` 中的配置、API Key 与历史记录会保留，不需要先卸载旧版。运行安装包前请先从托盘退出 transgo，避免正在运行的 exe 被占用导致覆盖失败。

### Linux：启动 GUI 报错或窗口空白

- 需要可用的 OpenGL 环境；在虚拟机/远程桌面中可尝试安装 Mesa 软件渲染（如 `mesa-utils`/`libgl1-mesa-dri`）并确认 `DISPLAY`（X11）或 `WAYLAND_DISPLAY`（Wayland）已设置。
- 发布包不依赖 GTK/WebKit，但仍动态链接 glibc/libm/libgcc_s；请使用当前主流 glibc 发行版。排查动态库：`ldd ./transgo-gui`。
- 确认 `transgo` 与 `transgo-gui` 位于同一目录；`transgo gui` 只查找同目录的 `transgo-gui`。

### Linux：桌面快捷键不生效或按了没反应

- Linux 版不注册应用内全局快捷键；确认已在桌面环境绑定命令。Hyprland 示例：

  ```ini
  bind = SUPER, T, exec, transgo gui --clip
  bind = SUPER, V, exec, transgo gui
  ```

- 桌面绑定的命令在非交互环境中可能找不到 `PATH` 中的 `transgo`，请在绑定里写绝对路径（例如 `/home/你/Applications/transgo/transgo gui --clip`）。
- 单实例使用 `${XDG_RUNTIME_DIR:-/tmp}/transgo-gui.sock`。若异常退出留下失效 socket，可直接删除该文件；若日志提示监听失败，检查该目录是否可写。
- Wayland 下 `--clip` 读取剪贴板依赖合成器支持 data-control 协议；若剪贴板内容读不到，可改用应用内粘贴按钮（Ctrl+V）或切换到支持 Wayland 剪贴板协议的桌面环境。X11 下请确认 `xclip`/X11 会话正常。

### Linux：没有托盘图标？后台有守护进程？

这是预期行为：Linux 版按需启动、无常驻托盘、不监听全局按键；关闭窗口即退出。重复唤起只会聚焦已有窗口。

---

## 2. 字体与界面

### 中文显示为方块 / 提示找不到中文字体

标准版不内嵌字体，只按固定候选路径读取单个字体：

- Windows：`%WINDIR%\Fonts` 下 `msyh.ttc`、`msyh.ttf`、`simhei.ttf`、`simsun.ttc`；
- Linux：Noto Sans CJK（`/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc` 等）与文泉驿常见路径。

处理方式（任选其一）：

1. 下载发布页的字体包 `transgo-v0.1.2-font-pack-noto-sans-sc.zip`，解压后在“设置 → 外观与字体 → 使用自定义字体文件 → 设置路径”填写 `.otf` 文件路径，或点击“选择文件…”；
2. 直接使用发布页的“内嵌字体版”，开箱即用；
3. 在“自动查找系统中文字体”下安装上述任一系统字体。

标准版不会扫描系统全部字体；如果自定义路径为空或文件不可读，会回退自动查找并在设置页给出提示。

### 内嵌字体版能显示所有中文吗？

内嵌字体是 Noto Sans CJK SC 精简子集（GB2312 常用汉字、ASCII/常用标点、假名及界面所需字符）。极少数生僻字或繁体/其他语种字符可能缺失；如有需要，可在“设置 → 外观与字体”切换到自定义完整字体（如完整 Noto Sans CJK/思源黑体）。

### TTC 字体字形或字符集不符合预期

读取字体集合（`.ttc`）时会解析字体名称表，优先选择简体中文字面（如 Noto Sans CJK SC 索引 2、Microsoft YaHei、SimSun 等）；仅在无法识别名称时回退 face 0。若自定义 TTC 仍出现字形不符合预期的情况，建议使用单 face 的 `.otf`/`.ttf` 文件（例如字体包内的 Noto Sans SC 子集）或完整 Noto Sans SC OTF。

### 界面显示不全/太窄

- 默认窗口 560×800；可在“设置 → 通用 → 窗口”修改宽高（340–900 / 480–1000）与缩放比例（90%–150%）。
- 窗口宽度小于 480px 时，设置页自动变为“分类列表 → 详情页”二级菜单；按返回箭头或 `Esc` 逐级返回。
- Wayland（如 Hyprland）下窗口尺寸跟踪使用根视口尺寸回退，不依赖 Wayland 不支持的全局窗口坐标；手动拖动窗口后会把实际尺寸回填到“默认窗口大小”。
- 窗口大小超出当前屏幕时会在启动后夹回可见范围；勾选“记住上次调整的大小”会在退出时保存尺寸。

### 译文卡片太高 / 太矮如何调整

- 直接拖动译文结果卡片底部中央的两条短横线手柄上下调整卡片高度，松开后自动保存（范围 200–600 px）。
- 也可以进入“设置 → 通用 → 窗口 → 译文卡片高度”使用滑块调整；默认高度为 240 px。
- 长译文始终在卡片内部滚动，不会继续撑高窗口；顶栏图标按钮悬停时会显示功能提示（如对比模式、历史记录、设置）。

---

## 3. Windows 托盘、快捷键与热键录制

### 全局快捷键没反应

- 默认 `Ctrl+Alt+T`（唤出/收起并翻译剪贴板）与 `Ctrl+Alt+V`（唤出、粘贴并翻译剪贴板）。先确认“设置 → 快捷键 → 启用全局快捷键”为开，且对应快捷键不是“未设置”。
- `Ctrl+Alt+T` 可能被其他软件占用；改用一个不冲突的组合键。录制时必须有修饰键（Ctrl/Alt/Shift/Meta）加一个主键，无修饰键会提示且不保存。
- 录制交互：点击按钮开始录制；再次点击同一按钮取消并保留原值；录制中按 `Esc` 清空并停用该快捷键（按钮回到“未设置”）。界面没有单独清除按钮。
- 以管理员身份运行的其他程序可能独占某些热键；尝试让运行级别一致或更换组合键。

### 按快捷键后没有读取剪贴板或自动翻译

- 唤出快捷键（默认 `Ctrl+Alt+T`）：窗口隐藏或已在后台时都会显示、置前并读取剪贴板，非空时立即开始翻译；窗口已在前台且开启“再次按下快捷键关闭窗口”时会隐藏到托盘。
- 可选“唤出并粘贴并翻译”（默认 `Ctrl+Alt+V`）：把剪贴板内容填入输入框后立即开始翻译。
- 若剪贴板为空，唤出窗口只显示原有内容，不会清空输入或发起翻译。

### 单实例与重复启动

重复双击或运行 `transgo-gui` / `transgo gui --clip` 会把消息通过本地 IPC（Linux Unix socket / Windows 命名管道）交给已有实例并聚焦，不会启动第二个窗口。若异常残留导致无法转发，结束残留进程后重启即可。

---

## 4. 引擎、密钥与网络

### 提示“缺少必填参数”/引擎未配置

在“设置 → 引擎”中打开对应内置或自定义模板填写必填项并保存。“测试”按钮可验证连接；未配置必填项的引擎不会出现在可用列表中。MyMemory 免配置，始终可用。

### API 请求失败 / 超时 / 401 / 403

- 检查 API Key 是否填写正确、是否过期；OpenAI 兼容服务还需确认 Base URL（默认 `https://api.openai.com/v1`）与模型名。
- 确认系统时间正确（百度签名使用时间戳/随机盐，时间偏差过大可能导致校验失败）。
- 检查代理与防火墙是否允许访问对应官方接口。默认超时 15 秒，可在配置中通过 `general.timeout_secs`（1–120）调整。
- 百度通用需使用 APP ID + 密钥；百度大模型需实名认证后的测试额度与对应参数；额度用尽、语种不在支持范围也会返回远端错误（CLI 退出码 `3`）。
- 错误信息中不应包含 API Key；如怀疑泄露，请立即在服务商控制台轮换密钥并更新本地配置。

### MyMemory 提示额度或质量

MyMemory 免注册即可使用（5 千字符/天；填写邮箱可提升到 5 万），翻译质量一般，适合作为未配置其他引擎时的临时可用方案；不要将其用于高准确度或大批量场景。

### 自定义模板保存/测试报错

请先修复 TOML 语法与必填字段；常见错误包括：`schema` 必须为 1、`id` 需匹配 `[a-z0-9][a-z0-9_-]*`、`request.method` 仅支持 GET/POST/PUT/PATCH/DELETE、`json`/`form`/`raw` 只能出现一个、表达式引用了未声明变量或函数等。模板只能访问 HTTP(S)，不能读取本地文件或执行任意代码。格式细节与示例见 [provider-templates.md](provider-templates.md)。

### 内置模板参数与真实服务差异

`baidu` / `baidu-llm` / `openai` 的请求形状由 `transgo-core` 本地 mock 集成测试覆盖；真实账号的额度、模型名与错误码需以服务商控制台为准。如遇特定账号模式（例如百度大模型 Bearer 模式）不适用，可在“设置 → 引擎”新增自定义模板覆盖请求头/签名表达式。

---

## 5. 配置、历史与更新

### 配置文件损坏或被误改

- 启动时若配置解析/校验失败，GUI 会显示错误并使用默认值，但**不会覆盖原配置文件**；CLI 会指出路径与行列并返回退出码 `2`。
- 用 `TRANSGO_CONFIG=/tmp/transgo.toml transgo config init` 在别处生成干净模板，或先备份原文件再修复。不支持旧版 `config.toml` 自动迁移，请按新格式重新填写。

### 为什么 `config.toml` 里看不到默认项？

配置采用稀疏 TOML：只保存实际设置过的内容；清除设置后对应键/表会消失。快捷键字段的特殊语义：`unset hotkeys.summon` 回到默认 `Ctrl+Alt+T`；要停用请设置为空字符串 `hotkeys.summon = ""`。

### 历史记录在哪里？如何清空？

GUI 历史记录保存在用户数据目录的 `history.db`（Windows `%APPDATA%\transgo\history.db`，Linux `${XDG_DATA_HOME:-~/.local/share}/transgo/history.db`）。在历史抽屉右上角或“设置 → 历史记录”中可一键清空；可关闭“启用历史记录”停止写入，或设置最多保留条数与自动清理天数。CLI `translate` 目前不写入历史。

### 检查更新失败

- 首次/手动检查需要访问 GitHub Releases 下载的更新清单；无网络、代理阻挡或发布页尚未生成对应变体清单时会显示失败，可在网络恢复后重试，不影响翻译功能。
- 清单按构建变体区分：标准版读取 `update-manifest.json`，内嵌字体版读取 `update-manifest-embedded-font.json`。若失败提示格式错误/缺少平台，请确认下载源完整。
- 更新检查不会自动下载或安装，只打开浏览器下载页面。

---

## 6. 命令行与终端

### 管道没有输出 / 输出混入日志

只有译文走 `stdout`；`-v`、`-a`、错误信息均在 `stderr`。需要安静输出时使用 `2>/dev/null`；需要备选或元信息时不要把 `2>&1` 直接接在译文后面。

### 在终端里运行 `transgo` 卡住？

无文本参数或在交互式终端传入 `-` 时，CLI 会直接报用法错误而非等待输入；若确实需要读取 stdin，请通过管道/重定向：`echo "hello" | transgo` 或 `transgo - < input.txt`。

### Windows 终端中文乱码

请使用 Windows Terminal / PowerShell 7 / 新版控制台并确认代码页支持 UTF-8；重定向输出到文件时文件为 UTF-8。旧版 cmd 的代码页可能需要 `chcp 65001`。若仍异常，请记录终端类型与命令输出用于排查。

### 已知功能边界

- CLI 不写入历史记录；`config set` 不支持复杂 `[templates.<id>]` 表（请用 `config edit`/GUI）。
- 百度通用与 OpenAI 兼容模板已完成真实接口验证；`baidu-llm` 大模型真实接口、部分 Linux 桌面（X11、不同合成器、Wayland 剪贴板/输入法）与 Windows 安装包最终安装/卸载流程仍建议继续抽测。

---

## 7. 反馈问题时请附上

`transgo --version`、操作系统与桌面环境（Windows 10/11 或 Linux 发行版 + Wayland/X11）、复现步骤、完整错误文本（**务必先移除 API Key、配置中的敏感项与历史记录内容**）。不要上传 `config.toml` 或 `history.db` 原文件。
