# 命令行（`transgo`）使用说明

> 适用于 `transgo` 0.1.x。CLI 与 GUI 共用 `transgo-core`，不初始化 GUI 框架；本地命令启动开销远低于 100ms。  
> 关联文档：[总规格](../design/spec.md) · [配置](../design/configuration.md) · [语言判定](../design/language-detection.md) · [Provider 模板](../design/provider-templates.md) · [故障排查](troubleshooting.md)

---

## 1. 约定

- **stdout 纯净**：`transgo` 的 `stdout` 只输出译文本身（或 `--json` 时的 JSON）；引擎、语种、耗时、备选译文、错误等元信息统一写 `stderr`，可直接接入管道。
- **退出码**：

  | 退出码 | 含义 |
  |---:|---|
  | `0` | 成功 |
  | `1` | 网络 / IO 错误（含超时、连接失败、读写配置文件失败） |
  | `2` | 配置或用法错误（非法参数、缺少必填参数、配置损坏、空输入等） |
  | `3` | 远端接口报错或语向不支持（HTTP 错误、服务端错误码、引擎不支持该语向） |

- **默认子命令**：首个参数不是子命令或全局选项时，自动等价于 `translate`，例如 `transgo "你好"` 等同于 `transgo translate "你好"`。
- **位置参数**：多个位置参数按单个空格连接为一段文本；以 `-` 开头的文本请放在 `--` 之后：`transgo -- -v`。
- **stdin**：不传文本或传 `-` 时从 stdin 读取；若 stdin 是交互式终端则直接报用法错误（退出码 2），不会等待输入。管道传入空内容同样退出码 2。
- **中英文**：帮助、参数说明、CLI 文案与来自 `transgo-core` 的错误详情均按配置 `ui.lang`（`zh` / `en` / `system`，默认 `zh`）输出中英文；核心错误通过双语文本保存并在 CLI/GUI 按当前界面语言本地化。
- **Unix 管道**：Unix 下恢复 `SIGPIPE` 默认行为，`transgo ... | head -n 1` 可正常退出。

---

## 2. 翻译：`transgo [TEXT]...` / `transgo translate [OPTIONS] [TEXT]...`

```bash
transgo "知识就是力量"
transgo -t en "今天天气不错"
transgo -f en -t zh "Actions speak louder than words"
echo "你好，世界" | transgo
transgo --json -a "hello"
transgo -e openai -i "使用更口语化的表达" "Good morning"
```

| 选项 | 说明 |
|---|---|
| `-f, --from <LANG>` | 源语言；省略时自动检测/使用引擎自动识别 |
| `-t, --to <LANG>` | 目标语言；默认 `auto`（自动档） |
| `-e, --engine <ID>` | 指定引擎实例 ID（如 `openai`、`baidu` 或自定义实例）；省略时按默认引擎/配置顺序选择 |
| `-i, --instruction <TEXT>` | 翻译指令/风格；仅 `supports_instruction = true` 的模板生效（OpenAI 兼容、百度大模型），其他引擎会忽略 |
| `-j, --json` | 输出 JSON：`text`（字符串）、`alternatives`（字符串数组）、`engine`（实例 ID）、`from`（字符串或 `null`）、`to`（字符串）、`elapsed_ms`（数字，两位小数） |
| `-a, --alternatives` | 将备选译文输出到 `stderr`（`备选 1: ...` / `Alternative 1: ...`）；即使同时 `--json` 也写 `stderr`，stdout 保持纯净 |
| `-v, --verbose` | 在 `stderr` 输出引擎、语向与耗时 |
| `-h, --help` / `-V, --version` | 帮助 / 版本 |

### 目标语言自动档（`--to auto`，默认）

- 中文 → 英语；
- 拉丁字母系文本 → 简体中文；
- 其他非拉丁语种（日、韩、俄、阿等）→ `general.default_lang`（默认 `en`，可设为 `zh`）；
- 混合文本按加权计分决定主要分支；URL、邮箱、行内/围栏代码块等会被忽略后再判定。

完整规则与示例向量见 [language-detection.md](../design/language-detection.md)。手动指定 `-f` / `-t` 时以手动值为准；只有引擎声明 `allowed_languages` 时才做白名单限制。

### 引擎选择优先级

1. 请求显式指定的 `-e <ID>`（必须存在、已配置且支持目标语向）；
2. 配置中的 `general.default_engine`（若设置）；
3. 配置顺序中第一个已配置且支持该语向的引擎；
4. 没有显式配置任何引擎时仍可选 MyMemory（免注册，5 千字符/天，翻译质量一般）。

未填写的引擎视为未配置，不出现在默认候选中；缺少必填参数时会返回配置错误（退出码 2）并提示缺少的参数名。

---

## 3. 引擎列表与测试：`transgo engines [--test] [-v]`

```bash
transgo engines          # 列出已配置实例与未被引用的内置模板
transgo engines -v       # 附带申请地址
transgo engines --test   # 对每个已配置引擎实发测试请求（hello → zh）
```

- 已配置实例显示实例 ID、模板、参数状态与额度说明；未配置的内置模板也会列出并标注未配置；MyMemory 始终可用。
- `--test` 对每个已配置引擎发送一次 `hello` → `zh` 测试请求；任一引擎失败则退出码为 `3`（所有结果行仍会先输出）。
- 测试失败常见原因见 [故障排查](troubleshooting.md)。

---

## 4. 语种列表：`transgo lang [-e ENGINE]`

```bash
transgo lang
transgo lang -e openai
transgo lang -e baidu
```

输出中性语种代码与当前界面语言下的名称。`-e` 接受已配置引擎实例 ID、内置模板 ID 或自定义模板 ID；若该模板声明了 `allowed_languages`，仅列出其支持的语种，否则列出全部语种。未知引擎返回退出码 `2`。

---

## 5. 配置管理：`transgo config ...`

配置使用单文件稀疏 TOML，只保存用户实际设置过的项。默认路径按平台目录（Windows `%APPDATA%\transgo\config.toml`，Linux `$XDG_CONFIG_HOME/transgo/config.toml` 或 `~/.config/transgo/config.toml`）；环境变量 `TRANSGO_CONFIG` 可指定完整配置文件路径。Unix 下保存后权限收紧为 `600`、目录 `700`。

| 命令 | 说明 |
|---|---|
| `transgo config init [--force]` | 按当前界面语言生成带注释模板；文件已存在时退出码 `2`，`--force` 强制覆盖 |
| `transgo config path` | 打印当前配置文件路径（考虑 `TRANSGO_CONFIG`） |
| `transgo config list` | 列出当前配置（secret 字段显示为 `"***"`） |
| `transgo config get <KEY>` | 读取点分路径，如 `general.default_lang`、`engines.openai.params.api_key` |
| `transgo config set <KEY> <VALUE>` | 写入并按字段类型校验；非法值退出码 `2` 且不落盘 |
| `transgo config unset <KEY>` | 删除键/表；删除快捷键字段表示回到默认值；要停用快捷键请设置空字符串 `""` |
| `transgo config edit` | 用 `$EDITOR`（Unix 回退 `vi`，Windows 回退 `notepad`）打开配置；文件不存在先生成模板；退出后校验配置，非法则报错且不覆盖用户文件 |

示例：

```bash
transgo config path
transgo config set general.default_lang zh
transgo config set general.default_engine openai
transgo config set ui.theme dark
transgo config set ui.lang en
transgo config set ui.result_card_height 320
transgo config set engines.openai.params.model gpt-4o-mini
transgo config set engines.openai.params.api_key "sk-..."   # list/get 中掩码显示
transgo config get engines.openai.params.api_key
transgo config unset engines.openai.params.api_key
transgo config unset hotkeys.summon    # 回到默认快捷键
transgo config set hotkeys.summon ""   # 清空并停用主快捷键
```

- 点分路径对应 TOML 表结构，例如 `engines.<id>.template`、`engines.<id>.name`、`engines.<id>.params.<param>`、`general.*`、`ui.*`、`window.*`、`hotkeys.*`、`tray.*`、`history.*`。
- 参数按引用模板的 `type`（text/secret/select/bool/number）与 `options` 校验；必填参数缺失不阻止写入，该引擎保持「未配置」状态。
- 复合模板表 `[templates.<id>]` 不通过 `config set` 编辑，请使用 `config edit` 或 GUI 设置页引擎编辑器；`config unset templates.<id>` 可删除自定义模板。
- 保存/校验失败不会覆盖原文件；损坏的配置文件会报错并保留原样，GUI 也不会用默认值覆盖它。

---

## 6. 图形界面入口：`transgo gui [--clip]`

- `transgo gui`：启动 GUI；若已有实例在运行，只把「显示窗口」消息交给已有实例，聚焦已有窗口并自动聚焦原文输入框（若处于设置/历史界面则回到主视图），不创建第二个窗口。
- `transgo gui --clip`：读取一次剪贴板，非空时预填并立即翻译；剪贴板为空时打开空白窗口：
  - 未运行 GUI：启动后读取剪贴板并立即翻译，完成后自动聚焦原文输入框；
  - 已有实例：把剪贴板文本消息转发给已有窗口并立即翻译，完成后自动聚焦原文输入框；重复调用只聚焦/复用已有窗口。
- `transgo` 在自身可执行文件同目录查找 `transgo-gui`（Windows 为 `transgo-gui.exe`）；缺失时报错并返回退出码 `2`。
- Linux 不监听全局按键；请在桌面环境中绑定命令（Hyprland、X11 桌面快捷键设置），详见 README 与 [故障排查](troubleshooting.md)。

---

## 7. Shell 补全：`transgo completions <SHELL>`

```bash
transgo completions bash
transgo completions zsh
transgo completions fish
transgo completions powershell
transgo completions elvish
```

示例（bash）：

```bash
mkdir -p ~/.local/share/bash-completion/completions
transgo completions bash > ~/.local/share/bash-completion/completions/transgo
```

---

## 8. 与 GUI 配置互通

- CLI 与 GUI 读写同一份 `config.toml`；CLI 修改配置后重启 GUI 或重新打开对应设置页即可看到；GUI 内修改多数立即写回配置文件，CLI 下次执行命令时读取最新值。
- CLI `translate` 当前只输出译文，不写入 SQLite 历史记录；历史记录目前由 GUI 翻译记录（历史库由 `transgo-core` 提供）。
- API Key 只保存在本地配置文件；CLI 的 `list/get` 会掩码为 `"***"`，错误输出与 `--json` 不包含 Key。

---

## 9. 环境变量

| 变量 | 作用 |
|---|---|
| `TRANSGO_CONFIG` | 指定完整配置文件路径，优先级高于平台默认路径；不影响历史数据库位置 |
| `EDITOR` | `transgo config edit` 使用的编辑器；未设置时 Unix 回退 `vi`，Windows 回退 `notepad` |
