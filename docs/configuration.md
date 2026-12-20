# 配置与本地数据规格（草案 v0.1）

> 关联文档：[总规格](spec.md) · [界面](ui.md) · [Provider 模板](provider-templates.md) · [语言判定](language-detection.md)

---

## 1. 存储原则

1. **单文件 TOML**：所有设置、引擎实例参数、自定义 Provider 模板都保存在同一个 `config.toml`。
2. **稀疏写入**：只保存用户实际配置过的内容：
   - 未配置的引擎不出现；不为内置引擎预置空表或空 Key。
   - 空字符串、空表、空数组不作为占位写入（唯一例外：快捷键用 `""` 表示「明确清空并停用」这一状态，见 §3.5）。
   - 某个设置恢复默认值时应删除对应键，而不是写回默认值。
   - 清除引擎 = 删除对应 `[engines.<id>]`；清除自定义模板 = 删除对应 `[templates.<id>]`。
3. **不迁移旧配置**：不读取、不导入旧版 `~/.config/transgo/config.toml`。
4. **明文保存 API Key**：Key 属于 `[engines.<id>.params]` 中的 `secret` 类型字段，直接保存在 TOML 中；Unix 下配置文件权限自动设为 `600`、目录 `700`。GUI 文案只说「保存在 `<路径>`」，不出现「明文」字样；已保存的 Key 不回显。
5. **原子写入**：写入临时文件 + `rename`，避免中途损坏；解析失败时报错并拒绝覆盖写回。

---

## 2. 路径

| 内容 | Windows | Linux |
|---|---|---|
| 配置目录 | `%APPDATA%\transgo\` | `$XDG_CONFIG_HOME/transgo/`（默认 `~/.config/transgo/`） |
| 配置文件 | `%APPDATA%\transgo\config.toml` | `$XDG_CONFIG_HOME/transgo/config.toml` |
| 数据目录 | `%APPDATA%\transgo\` | `$XDG_DATA_HOME/transgo/`（默认 `~/.local/share/transgo/`） |
| 历史数据库 | `%APPDATA%\transgo\history.db` | `$XDG_DATA_HOME/transgo/history.db` |
| 字体包/字体推荐目录 | `%APPDATA%\transgo\fonts\`（建议） | `$XDG_DATA_HOME/transgo/fonts/`（建议） |

- 环境变量 `TRANSGO_CONFIG`：指定完整的配置文件路径，优先级最高；不影响历史数据库位置（首版不提供数据目录环境变量）。
- 配置文件不存在时视为全部使用默认值，不自动创建空文件；首次写入时创建目录与文件。

---

## 3. 配置 Schema

所有表与键都是可选的（省略即使用默认值）。未在下文列出的未知键：读取时忽略；保存时不保证保留（当前版本不输出未知键警告）。

### 3.1 `[general]`

| 键 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `default_engine` | string | 省略 | 默认引擎实例 id（可为 `mymemory`）。省略时按 `[engines]` 在文件中的出现顺序取第一个可用引擎；未配置任何引擎时为 `mymemory` |
| `target_lang` | string | `"auto"` | 默认目标语言；`"auto"` 为自动档（三分支规则见 [language-detection.md](language-detection.md)），或任意支持的中性语种代码（`zh`、`en`、`ja`、`ko` 等） |
| `default_lang` | string | `"en"` | 其他非拉丁语言（日、韩、俄、阿等）在自动档下的目标语言；旧版 `default.lang` 的对应项；首版 GUI 提供 `en` / `zh` 两项 |
| `timeout_secs` | integer | `15` | 单次请求超时秒数（1–120） |

### 3.2 `[ui]` 与 `[ui.font]`

| 键 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `ui.lang` | string | `"zh"` | `"zh"` / `"en"` / `"system"`（跟随系统，无法判断时用 `zh`） |
| `ui.theme` | string | `"light"` | `"light"` / `"dark"` / `"system"` |
| `ui.result_card_height` | integer | `240` | 译文结果卡片高度（像素，范围 200–600）；设置页滑块与主界面卡片底部拖动手柄同步修改并保存；短译文保留卡片高度，长译文在卡片内部滚动 |
| `ui.font.source` | string | 按构建变体 | `"auto"` / `"custom"` / `"embedded"`；省略时：内嵌字体版默认 `embedded`，标准版默认 `auto`；标准版填写 `embedded` 时回退 `auto` 并给出提示 |
| `ui.font.path` | string | 省略 | `source = "custom"` 时的字体文件路径，支持 `~` 展开；缺失或不可读时回退 `auto` 并提示；可选 `selected_font` 的展示名由文件名生成。`source` 不是 `custom` 时不写入 |
| `ui.font.scale` | integer | `100` | 百分比，范围 80–150 |

说明：不扫描全量系统字体。`auto` 仅在固定候选路径中查找常用中文字体；`custom` 只读取 `path` 指向的单文件；`embedded` 使用构建时内嵌的精简字体子集。若选中 `.ttc` 字体集合，加载器会读取字体名称表优先选择简体中文字面（如 Noto Sans CJK SC、Microsoft YaHei、SimSun 等），无明确匹配时回退到第 0 个 face。

### 3.3 `[window]`

| 键 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `width` | integer | `560` | 窗口宽度像素（340–900） |
| `height` | integer | `800` | 窗口高度像素（480–1000） |
| `zoom` | float | `1.0` | 窗口整体缩放比例；GUI 提供选项 `0.9` / `1.0` / `1.1` / `1.25` / `1.5` |
| `remember_size` | bool | `true` | 关闭时保存当前窗口尺寸，下次启动恢复 |
| `always_on_top` | bool | `false` | 窗口置顶 |

说明：`remember_size = true` 时实际当前尺寸变化会更新 `width`/`height`；如果恢复尺寸超出当前屏幕可用区域，启动时夹回可见范围。

### 3.4 `[hotkeys]`（Windows）

| 键 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `enabled` | bool | `true` | 是否启用应用内全局快捷键 |
| `summon` | string | 省略等价于 `"Ctrl+Alt+T"` | 唤出翻译窗口；`""` 表示**明确清空并停用**；非空为标准加速键字符串（如 `Ctrl+Alt+T`，修饰键 + 主键） |
| `paste` | string | 省略等价于 `"Ctrl+Alt+V"` | 可选：唤出、粘贴并翻译；`""` 表示未设置/停用 |
| `toggle_close` | bool | `true` | 窗口在前台时再次按唤出快捷键关闭/隐藏窗口 |
| `focus_existing` | bool | `true` | 窗口在后台时按快捷键聚焦已有窗口，不新建进程 |

加速键字符串格式：`Ctrl` / `Alt` / `Shift` / `Meta` 以 `+` 连接一个主键（字母、数字、F1–F24、Space、Tab、方向键等）；至少包含一个修饰键。Linux 下本表忽略（由桌面环境绑定命令）。

### 3.5 `[tray]`（Windows）

| 键 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `close_to_tray` | bool | `true` | 关闭窗口时最小化到托盘 |
| `launch_at_startup` | bool | 安装版 `true` / 便携版 `false` | 开机自动启动（登录后隐藏到托盘）；显式配置后覆盖默认值 |

### 3.6 `[history]`

| 键 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `enabled` | bool | `true` | 是否写入新历史记录；关闭后已有记录保留 |
| `max_entries` | integer | `500` | 最多保留条数（最小 10） |
| `retention_days` | integer | `90` | 超过天数的记录自动清理（最小 1） |

### 3.7 `[engines.<id>]`

引擎实例；`<id>` 满足 `[a-z0-9][a-z0-9_-]*`，可自定义（如 `deepseek`、`openai_work`），用于 `-e`、`default_engine`、历史记录 `engine_id`。

| 键 | 类型 | 说明 |
|---|---|---|
| `template` | string | 必填；模板 id。解析顺序：同名 `[templates.<id>]` 优先，否则使用内置模板（`openai`、`baidu`、`baidu-llm`、`mymemory`） |
| `name` | string | 可选显示名覆盖；省略时显示模板 `name` |
| `[engines.<id>.params]` | table | 模板 `[params.*]` 对应的参数值；只写实际填过的参数（与模板 `default` 相同的值可省略，但 secret 必须显式提供） |

- 必填参数缺失的引擎视为「未配置」：不出现在可用引擎选择中，但设置页仍可展示其配置入口；保存前要校验必填项。
- 同一个模板可创建多个引擎实例（例如两个不同 `base_url`/`model` 的 OpenAI 兼容服务）。
- `mymemory` 免注册、始终可用，无需在 `[engines]` 中创建；只有需要覆盖参数时才写 `[engines.mymemory]`。
- 内置模板的能力与参数由 [provider-templates.md](provider-templates.md) 定义。

### 3.8 `[templates.<id>]`

用户自定义 Provider 模板，也是覆盖/参考内置模板的方式：定义 `[templates.openai]` 即覆盖内置 `openai`。

- 表键 `<id>` 与模板内 `id`：模板内 `id` 可省略（由外层表键补全）；若填写则必须与表键一致，否则报错。
- 模板内容结构见 [provider-templates.md](provider-templates.md)。
- 只有用户添加/修改过模板时才写入本表；内置模板默认不落盘。
- GUI 保存自定义模板时同时保留其原始字段值；注释与格式不保证保留（用户可直接编辑 `config.toml` 保留注释）。

---

## 4. 默认值速查

| 项 | 默认 |
|---|---|
| 默认引擎 | 未设置：按 `[engines]` 顺序第一个可用，否则 MyMemory |
| 目标语言 / `default_lang` | `auto` / `en` |
| 请求超时 | 15 秒 |
| 界面语言 / 主题 | `zh` / `light` |
| 字体来源（标准版 / 内嵌版） | `auto` / `embedded`；字体缩放 100% |
| 窗口 | 560×800，缩放 1.0，记住尺寸开，置顶关；译文卡片高度 240 px（200–600） |
| 快捷键（Windows） | 唤出并翻译剪贴板 `Ctrl+Alt+T`，唤出、粘贴并翻译剪贴板 `Ctrl+Alt+V`，启用开，前台再按关闭开，聚焦已有窗口开 |
| 托盘（Windows） | 关闭到托盘开；开机自启安装版默认开、便携版默认关 |
| 历史记录 | 开启，最多 500 条，90 天清理 |

---

## 5. 读写行为

### 5.1 解析与错误

- 文件不存在：使用默认值，不报错。
- TOML 语法错误/类型错误：报错包含文件路径与行列位置；CLI 退出码 2；GUI 启动时提示错误并使用默认值/拒绝覆盖保存，避免破坏用户文件。
- 枚举值非法：报错并指出字段与合法取值；`ui.font.source = embedded` 在标准版中是例外（回退 `auto` 并提示，不阻断启动）。
- 未知键忽略；保存时可能丢弃，不做保留承诺。
- 实现补充：`general.target_lang` / `general.default_lang` 接受常见别名输入（如 `zh-CN`、`zh-Hans`），生效值归一化为规范代码；`config.toml` 写回时保留用户原值。

### 5.2 写入与清除

- 读取 → 修改内存模型 → 稀疏序列化 → 原子写回。默认值不写入文件；被删除/恢复默认的键从文件移除。
- 快捷键清空：写 `summon = ""` 或 `paste = ""`（显式停用状态）；重新设定后写实际组合键；若用户改回与默认完全相同（如 `Ctrl+Alt+T`）且允许默认语义，可删除该键。
- 保存引擎时校验模板是否存在、参数类型与必填项；`secret` 字段未改动时保留原值（GUI 不回显已保存 Key）。
- 权限：Unix 写入后执行 `chmod 600 config.toml`；创建目录使用 `700`。Windows 使用用户配置目录默认 ACL。

### 5.3 `transgo config init`

- 生成带注释的完整示例模板（所有实际键均注释掉，保持有效且配置为空）；提示注释中包含所有字段说明与默认值，注释语言跟随当前 `ui.lang`（zh/en）。
- 目标文件已存在时默认报错退出（退出码 2），需显式覆盖参数 `--force` 才覆盖；不静默清空用户配置；Unix 下新配置文件权限 600、新建目录 700。

### 5.4 CLI `config` 子命令

- 路径语法为点分键：`general.default_lang`、`window.zoom`、`ui.font.source`、`hotkeys.summon`、`engines.openai.params.api_key`、`engines.openai.template` 等。
- `config set <KEY> <VALUE>`：
  - 顶层/分组配置按目标字段类型解析（bool/number/string/enum）并在保存前整体校验；非法值报错退出码 2 且不落盘。
  - 支持设置 `engines.<id>.template`、`engines.<id>.name`、`engines.<id>.params.<param>`；设置参数时按该引擎模板 `[params]` 声明的类型/可选项校验，必填项缺失不阻止写入（引擎仍视为未配置）。
  - `templates.<id>` 复合 TOML 结构不支持通过 `config set` 写入，请使用 `config edit` 或 GUI 设置页；`config get templates.<id>....` 可读取，`config unset templates.<id>` 可删除。
  - 设置 `general.default_engine` 或 `engines.<id>.name` / `ui.font.path` 为空字符串表示清除该项。
- `config unset <KEY>`：删除键/条并重新校验；快捷键场景删除后表达「回到默认」，需要停用请执行 `config set hotkeys.summon ""`。
  - `unset engines.<id>` 或 `unset engines.<id>.template` 删除整个引擎实例；`unset engines.<id>.params` 清除该实例全部参数；`unset engines.<id>.params.<param>` 删除单个参数。
- `config list` 只列出当前文件中实际存在的键值（`templates.<id>` 以占位形式展示，不展开表内容）；`secret` 参数输出为 `"***"`。
- `config get <KEY>` 读取并按 TOML 标量格式化输出（字符串带引号）；`secret` 字段输出 `"***"`，避免终端泄露。
- `config edit`：文件不存在时先生成注释模板；编辑器正常退出后调用配置校验，若配置非法则报错（退出码 2）但不覆盖用户文件。

---

## 6. 配置示例

### 6.1 最小常见配置（OpenAI 兼容 + 默认设置省略）

```toml
[engines.openai]
template = "openai"

[engines.openai.params]
api_key = "sk-..."
```

（`base_url`、`model` 使用模板默认值，不写入文件。）

### 6.2 两个 OpenAI 兼容实例（不同服务商）

```toml
[general]
default_engine = "deepseek"

[engines.deepseek]
template = "openai"
name = "DeepSeek"

[engines.deepseek.params]
api_key = "sk-..."
base_url = "https://api.deepseek.com/v1"
model = "deepseek-chat"

[engines.openai]
template = "openai"

[engines.openai.params]
api_key = "sk-..."
```

### 6.3 常用偏好 + 自定义模板（DeepL）

```toml
[general]
default_lang = "zh"
timeout_secs = 20

[ui]
theme = "system"

[ui.font]
source = "custom"
path = "~/.local/share/transgo/fonts/NotoSansSC-Regular.otf"
scale = 110

[window]
width = 620
height = 840
zoom = 1.25

[hotkeys]
paste = ""

[history]
max_entries = 1000

[templates.deepl]
schema = 1
id = "deepl"
name = "DeepL"
signup = "https://www.deepl.com/pro-api"
quota = "50 万字符/月"

[templates.deepl.params.api_key]
label = "API Key"
type = "secret"
required = true

[templates.deepl.request]
method = "POST"
url = "https://api-free.deepl.com/v2/translate"
headers = { Authorization = "DeepL-Auth-Key {{api_key}}" }
json = { text = ["{{text}}"], target_lang = "{{target_code}}" }

[templates.deepl.response]
text = "translations[0].text"
detected = "translations[0].detected_source_language"

[engines.deepl]
template = "deepl"

[engines.deepl.params]
api_key = "your-key:fx"
```

---

## 7. 历史记录数据库

- 位置见 §2；独立于 `TRANSGO_CONFIG`。
- 引擎：SQLite；首次写入时建库建表；启动时若数据库损坏，重命名备份（如 `history.db.bad`）并创建新库，同时在日志提示，不阻断翻译。

```sql
CREATE TABLE IF NOT EXISTS history (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at      INTEGER NOT NULL,          -- Unix 毫秒时间戳
  source_text     TEXT NOT NULL,
  translated_text TEXT NOT NULL,
  engine_id       TEXT NOT NULL,
  from_lang       TEXT,                      -- 可空
  to_lang         TEXT,                      -- 可空
  elapsed_ms      REAL,                      -- 可空
  instruction     TEXT                       -- 可空，仅当使用了翻译指令
);
CREATE INDEX IF NOT EXISTS idx_history_created_at ON history(created_at DESC);
```

- 写入：翻译成功且 `history.enabled = true` 时写入一条；对比模式下各成功引擎结果如何入库在实现阶段确定（默认只记录最近一次单引擎译文，或按引擎各记一条，需在 M4 前回写本节）。
- 查询：历史列表按 `created_at DESC`；搜索对 `source_text` 与 `translated_text` 做大小写不敏感子串匹配。
- 清理：
  - 每次写入后与启动时执行：删除超出 `retention_days` 的记录；若总数超过 `max_entries`，保留最新 `max_entries` 条。
  - 清空：`DELETE FROM history`（可随后 VACUUM 或保留，实现阶段定）。
- 关闭历史记录：不再读取/写入新记录？规格为：不再写入新记录，已有记录仍可在历史抽屉与设置中查看、搜索与清空；UI 给出说明。
- 隐私：数据库仅存本地，不上传、不同步；备份/迁移不在首版范围。

---

## 8. 验收检查（配置部分）

- [ ] 未配置任何引擎时 `config.toml` 不存在或为空/仅用户改过的项；不会出现空 Key 占位。
- [ ] GUI 保存 OpenAI 兼容引擎时只写 `template` 与显式填写的 params；清空引擎后表被删除。
- [ ] 清除快捷键后文件写 `""` 且重载后不再注册；修改回默认可省略键。
- [ ] `TRANSGO_CONFIG` 生效；Windows/Linux 默认路径均定位正确。
- [ ] Unix 配置文件权限 600；`config get/list` 对 secret 掩码显示。
- [ ] 无效 TOML/类型错误给出路径与行列；不覆盖损坏文件。
- [ ] 历史数据库保留策略、搜索、清空、关闭写入行为符合 §7。
