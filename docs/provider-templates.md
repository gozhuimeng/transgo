# 声明式 Provider 模板规格（草案 v0.1）

> 关联文档：[总规格](spec.md) · [配置](configuration.md) · [语言判定](language-detection.md) · [界面](ui.md)
>
> 目标：所有翻译提供方——内置的 OpenAI 兼容、百度翻译通用/大模型、MyMemory，以及用户自行添加的平台——都使用同一套声明式 TOML 模板和同一个执行器。模板只能描述 HTTP 请求/响应映射与内置纯函数，不支持任意代码执行。

---

## 1. 模板位置与解析

- 用户自定义或覆盖模板保存在 `config.toml` 的 `[templates.<id>]` 表中（见 [configuration.md](configuration.md)）。
- 引擎实例在 `[engines.<id>]` 中通过 `template = "<template-id>"` 引用模板。
- 解析顺序：先查用户 `[templates.<id>]`，找不到再查内置模板（内置 id：`openai`、`baidu`、`baidu-llm`、`mymemory`）。
- 用户定义与内置同名的 `[templates.<id>]` 即**覆盖**该内置模板；也可使用新 id 添加平台。
- 表键 `<id>` 必须与模板内 `id` 一致（若模板内 `id` 省略则以外层表键补全；两者都出现且不一致时报错）。
- 模板在保存/测试连接前需完整校验：字段类型、必填项、表达式语法、函数名、变量引用、请求体互斥等。
- 模板中未在本文档声明的未知字段当前会被静默忽略；未知枚举值（如 `cleanup` 项、参数 `type`、请求方法）会校验失败。

---

## 2. 模板结构

```toml
schema = 1
id = "deepl"
name = "DeepL"
signup = "https://www.deepl.com/pro-api"     # 可选：申请地址
quota = "50 万字符/月"                         # 可选：额度说明
supports_instruction = false                   # 可选，默认 false
allowed_languages = ["zh", "en", "ja"]         # 可选：不写 = 不限制

[language_map]
zh = "ZH"
"zh-TW" = "ZH-HANT"
ja = "JA"
en = "EN"
auto = "auto"

[params.api_key]
label = "API Key"
type = "secret"
required = true

[params.plan]
label = "套餐"
type = "select"
options = ["free", "pro"]
default = "free"

[request]
method = "POST"
url = "https://api-free.deepl.com/v2/translate"
headers = { Authorization = "DeepL-Auth-Key {{api_key}}" }

[request.vars]
# 可选：按声明顺序计算一次的请求级局部变量
# salt = "{{random_int(100000, 999999999)}}"

[request.json]
text = ["{{text}}"]
target_lang = "{{target_code}}"

[response]
text = "translations[0].text"
detected = "translations[0].detected_source_language"
```

### 2.1 根字段

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `schema` | integer | 是 | 当前为 `1`；其他值报错 |
| `id` | string | 建议/可省略 | 模板 id，`[a-z0-9][a-z0-9_-]*`；须与外层表键一致 |
| `name` | string | 是 | 展示名称（GUI/CLI/历史记录使用；引擎 `name` 字段可覆盖） |
| `signup` | string | 否 | 申请地址，展示在引擎信息中 |
| `quota` | string | 否 | 免费额度说明文本 |
| `supports_instruction` | bool | 否 | 是否支持翻译指令，默认 `false` |
| `allowed_languages` | string[] | 否 | 允许的中性语种代码白名单；省略表示不限制。目标/源语不在白名单时该引擎视为不支持该语向 |
| `[language_map]` | table | 否 | 中性语种代码 → 提供方代码映射；键 `auto` 表示源语自动检测时 `source_code` 的取值 |

### 2.2 `[params.<name>]`

声明该模板对用户暴露的参数；GUI 根据此生成表单，`config.toml` 中实际值保存在 `[engines.<id>.params]`。

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `label` | string | 否 | 表单标签；默认使用参数名 |
| `type` | string | 否 | `"text"`（默认）/ `"secret"` / `"select"` / `"bool"` / `"number"` |
| `required` | bool | 否 | 默认 `false`；`secret` 通常为 `true` |
| `default` | 对应类型 | 否 | 默认值；`select` 必须在 `options` 中 |
| `options` | string[] | `select` 必填 | 下拉选项 |
| `placeholder` | string | 否 | 输入提示（不得暗示 Key 以明文写入文件；只写「粘贴 API Key」等短文案） |

- 参数名规则：`[a-z_][a-z0-9_]*`，不得占用保留变量名：`text`、`instruction`、`from`、`to`、`source_code`、`target_code`。
- `secret` 参数：GUI 密码框 + 显示/隐藏切换；不回显已保存值；CLI `config get/list` 掩码；不写入日志。
- 参数默认值不写入 `config.toml`；用户输入与默认相同的值也可省略。

### 2.3 `[request]`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `method` | string | 否 | HTTP 方法，默认 `POST`；允许 `GET` / `POST` / `PUT` / `PATCH` / `DELETE` |
| `url` | string | 是 | 绝对 `http://` 或 `https://` 地址，支持模板表达式 |
| `headers` | table | 否 | 请求头，值支持模板表达式并转为字符串 |
| `query` | table | 否 | URL 查询参数（追加到 `url` 已有查询串），值支持模板表达式并转为字符串 |
| `json` | table / array / 标量 | 与 `form`/`raw` 三选一 | JSON 请求体，递归求值（见 §4.4） |
| `form` | table | 与 `json`/`raw` 三选一 | `application/x-www-form-urlencoded` 表单请求体，值转字符串 |
| `raw` | string | 与 `json`/`form` 三选一 | 原始请求体字符串；`content_type` 可指定 `Content-Type`（默认 `text/plain; charset=utf-8`） |
| `content_type` | string | 否 | 仅配合 `raw` 使用 |
| `[request.vars]` | table | 否 | 请求级局部变量：按 TOML 声明顺序逐个求值一次，可引用参数、内置变量和之前定义的局部变量；用于时间戳、随机串、签名等需在多处复用同一值的场景 |

- `json` / `form` / `raw` 同时出现多于一个 → 模板校验失败。
- 执行顺序：参数与默认值合并 → 求值 `request.vars`（按声明顺序）→ 求值 `url` → `query`、`headers` → 请求体。
- URL 解析失败或非 http/https 协议 → 模板校验/运行错误；不允许访问本地文件。

### 2.4 `[response]`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `text` | string | 是 | JSON 取值路径，提取译文；路径结果为字符串、字符串数组或 `[]` 通配收集的字符串数组（数组以换行符 `\n` 拼接）；缺失或类型错误报错 |
| `detected` | string | 否 | JSON 取值路径，提取引擎检测到的源语；按 `[language_map]` 反向映射中性代码，映射不到时原样保留（`auto`/空值忽略） |
| `alternatives` | string | 否 | JSON 取值路径，指向字符串数组（路径可含 `[]` 通配，如 `matches[].translation`）；缺失或无结果为无备选；数组元素经 `cleanup` 清理后去除空值、与主译文相同项并去重 |
| `error_code` | string | 否 | 错误码路径：**非 2xx 与 2xx 都会检查**；2xx 时若路径存在非空值且不在 `success_codes` 中同样视为业务错误（如百度 `error_code`、MyMemory `responseStatus`） |
| `error_message` | string | 否 | 错误消息路径；与 `error_code` 一起用于提取可读错误 |
| `success_codes` | string[] | 否 | 与 `error_code` 配合：列出的值视为成功码（默认空；此时只要 `error_code` 路径存在非空值就报错）。例：MyMemory `success_codes = ["200"]` |
| `cleanup` | string[] | 否 | 对译文（以及 `alternatives` 各项）的后处理，按数组顺序依次执行：`"trim"`、`"strip_outer_quotes"`（去掉包裹整段的外层引号，保留内部引号）、`"strip_separator_lines"`（去除开头回显的 `---` 分隔行）、`"unescape_html"`（还原常见 HTML 实体，`&amp;` 最后处理） |

- **路径语法**：点号与下标组合，如 `translations[0].text`、`choices[0].message.content`、`data.result.translations[0].dst`；也接受纯数字下标 `translations.0.text`（要求对应节点为数组）；`[]` 表示对当前数组每项投影取剩余路径并返回数组（如 `matches[].translation`、`trans_result[].dst`）。键名包含点号的情况首版不支持。
- **响应处理**：
  - HTTP 2xx：按 JSON 解析响应；若含业务错误码且未命中 `success_codes` → 远端响应错误（退出码 3）；若 `text` 路径不存在或类型错误 → 远端错误并说明缺失字段路径（不输出完整响应以避免泄露）。
  - 非 2xx：若配置了 `error_message`/`error_code` 路径且能解析则提取并展示；否则展示 HTTP 状态码与截断后的响应文本（最多 300 字符）。
  - 响应体超过 2 MiB 或 JSON 解析失败按错误处理，不崩溃。
- `cleanup` 只能包含上述已定义值，未知值校验失败；`cleanup` 顺序有语义（例如 OpenAI 模板需要先 `strip_separator_lines` 再 `strip_outer_quotes`）。

---

## 3. 内置变量

每次请求可用变量（模板中通过 `{{ name }}` 引用）：

| 变量 | 类型 | 说明 |
|---|---|---|
| `text` | string | 待翻译原文（未做任何裁剪） |
| `instruction` | string | 翻译指令文本；未提供时为 `""`；仅 `supports_instruction = true` 时由上层传入 |
| `from` | string | 中性源语代码；自动检测时为 `"auto"`；手动指定时为该代码 |
| `to` | string | 中性目标语代码（已经过自动判定或手动指定，不会是 `"auto"`） |
| `source_code` | string | `from` 经 `[language_map]` 映射后的提供方代码；映射缺失时透传 `from`；`auto` 映射缺失时为 `"auto"` |
| `target_code` | string | `to` 经 `[language_map]` 映射后的提供方代码；映射缺失时透传 `to` |

- 当前请求对应的 `[params]` 全部按默认值/用户值合并后作为同名变量可用（如 `api_key`、`base_url`、`model`）。
- `[request.vars]` 中定义的局部变量在后续变量与 request 字段中可用；不允许与保留变量/参数重名。
- 不存在环境变量、文件读取、网络通信等其他变量/能力。

---

## 4. 表达式与函数

### 4.1 占位语法

- 任意模板字符串中可用 `{{ 表达式 }}`，支持前后空白。
- 支持后缀修饰符语法：`{{ to:upper }}`、`{{ to:lower }}`，等价于 `upper(to)` / `lower(to)`。
- 字面量 `{{` 无特殊转义；模板中需要输出原样 `{{` 的情况首版不支持（如有需要可通过 `concat` 自行拼接，若确实需要会在 M2 补充转义规则并回写文档）。

### 4.2 语法

- 变量标识符：`[a-z_][a-z0-9_]*`
- 字符串字面量：双引号；整数/布尔字面量：`123`、`true`、`false`
- 函数调用：`name(arg1, arg2, ...)`，支持嵌套
- 无运算符、条件、循环、赋值或 lambda；括号仅改变计算顺序（不使用优先级运算）
- 表达式包含未闭合 `{{`、空表达式、未知变量/函数、参数个数错误、未知修饰符或末尾多余内容 → 模板校验失败
- 当前实现未设置表达式长度/嵌套深度上限（M3/后续按需补充）；模板校验阶段会检查变量引用与函数签名

### 4.3 内置函数

| 函数 | 返回 | 说明 |
|---|---|---|
| `upper(s)` / `lower(s)` / `trim(s)` | string | 大小写/去首尾空白（Unicode 语义） |
| `concat(a, b, ...)` | string | 按顺序拼接（至少 1 个参数；非字符串参数转字符串；数值按十进制） |
| `int(x)` / `str(x)` | int / string | 类型转换；`int` 失败报错 |
| `md5(s)` / `sha1(s)` / `sha256(s)` | string | UTF-8 字节摘要，返回小写十六进制 |
| `hmac_sha1(key, msg)` / `hmac_sha256(key, msg)` | string | 返回小写十六进制 |
| `base64(s)` | string | UTF-8 字节标准 Base64（带 `=` 填充） |
| `hex(s)` | string | UTF-8 字节转小写十六进制 |
| `urlencode(s)` | string | UTF-8 百分号编码（空格编码为 `%20`） |
| `timestamp()` | int | 当前 Unix 时间戳（秒） |
| `timestamp_ms()` | int | 当前 Unix 时间戳（毫秒） |
| `iso8601()` | string | 当前 UTC 时间 RFC 3339（如 `2026-12-20T05:00:00Z`） |
| `uuid()` | string | 随机 UUID v4（小写带连字符） |
| `random_int(min, max)` | int | 闭区间随机整数（`min`/`max` 为整数且 `min <= max`） |

- 所有函数为纯函数或安全随机（随机/时间函数每次求值结果不同；需要多处一致时放进 `[request.vars]` 并复用变量）。
- 摘要/编码按 UTF-8 字节处理；输出格式固定，保证跨平台一致。
- 未知名或参数个数错误 → 模板校验错误（保存/测试连接时即报错）。

### 4.4 类型与 JSON 体规则

- 在 `url`、`headers`、`query`、`form`、`raw` 中，表达式结果统一按字符串处理（整数/布尔按 `true`/`false`/十进制字符串化）；`query` 的键值按 UTF-8 百分号编码追加到 URL。
- `[request.vars]` 的值只支持标量（字符串/整数/浮点/布尔）：若值为仅含单个占位符的字符串则保留表达式结果类型，否则拼接为字符串；按声明顺序求值，后续变量与请求字段可引用前面的结果。
- 在 `request.json` 中递归处理：
  - 不含占位符的字符串 → 原样 JSON string；
  - 字符串中恰好只有一个占位符且无其他字符 → 保留表达式结果类型（整数 → JSON number，布尔 → JSON boolean，浮点 → number，字符串 → JSON string）；
  - 含多个占位符或与普通文本混合 → 拼接为 JSON string；
  - 数组/表逐项递归；键名不求值；裸数字/布尔/浮点保持原类型。
- JSON 序列化自动处理引号/反斜杠/换行转义，模板中无需手动转义。
- 示例：百度大模型要求 `salt` 为 int64，可写 `salt = "{{salt}}"`，其中 `[request.vars] salt = "{{random_int(100000, 999999999)}}"`（int 结果保存在局部变量中，JSON 保留 number 类型）。

---

## 5. 内置模板

随程序分发的内置模板同样使用上述 TOML 结构；用户可通过同名 `[templates.<id>]` 覆盖。

| 模板 id | 展示名称 | 支持指令 | 优先级/默认可用 | 说明 |
|---|---|---|---|---|
| `openai` | OpenAI 兼容 | 是 | 用户配置后可用 | 任意 OpenAI Chat Completions 兼容接口；目标语种英文名注入 system prompt，可带翻译指令；清理外层引号/分隔线 |
| `baidu` | 百度翻译 · 通用 | 否 | 用户配置后可用 | APP ID + 密钥，表单 POST，MD5 签名；语种白名单 22 个 |
| `baidu-llm` | 百度翻译 · 大模型 | 是 | 用户配置后可用 | 百度大模型文本翻译；当前内置模板使用 APP ID + 密钥 MD5 签名；支持翻译指令（映射 `reference`） |
| `mymemory` | MyMemory | 否 | 免注册、始终可用；未配置任何引擎时自动可用 | 免注册即可使用，5 千字符/天；翻译质量一般。界面文案不使用「兜底」字样。源语自动检测使用 `Autodetect` |

内置模板参数与实际行为（与 `crates/transgo-core/templates/*.toml` 一致）：

- **`openai`**
  - `api_key`（secret，必填）；`base_url`（text，默认 `https://api.openai.com/v1`，不要带末尾 `/`）；`model`（text，默认 `gpt-4o-mini`）。
  - 请求：POST `{{base_url}}/chat/completions`；`Authorization: Bearer`；JSON 体含 `model`、`temperature = 0.2`、`messages`（system 提示要求翻译为 `{{target_code}}` 并按 `{{instruction}}` 执行，user 为原文）。
  - 语言映射：`zh` → `Simplified Chinese` 等常见语种英文全名（未列出的语种回退为中性代码）。
  - 响应：`choices[0].message.content`；`cleanup = ["trim", "strip_separator_lines", "strip_outer_quotes", "trim"]`；错误取 `error.code` / `error.message`。
- **`baidu`**
  - `app_id`（text，必填）、`secret_key`（secret，必填）。
  - `allowed_languages`：旧版 22 个常见语种白名单；`[language_map]` 映射（`zh=zh`、`zh-TW=cht`、`ja=jp`、`ko=kor`、`en=en`、`auto=auto` 等）。
  - 请求：表单 POST 到 `https://fanyi-api.baidu.com/api/trans/vip/translate`；`request.vars` 生成随机整数 `salt` 与 `sign = md5(concat(app_id, text, salt, secret_key))`（对原文签名，不预先 URL 编码）。
  - 响应：`text = "trans_result[].dst"`（多行译文以 `\n` 拼接）、`detected = "from"`、`error_code = "error_code"`、`error_message = "error_msg"`。
- **`baidu-llm`**
  - `app_id`（text，必填）、`secret_key`（secret，必填）；当前内置模板只实现 MD5 签名模式（与 `baidu` 相同的 `appid + q + salt + 密钥`）；旧版的可选 Bearer API Key 模式首版未内置，如需使用可自定义模板（或后续版本再扩展条件能力）。
  - 请求：JSON POST 到 `https://fanyi-api.baidu.com/ait/api/aiTextTranslate`；字段 `appid`、`q`、`from`、`to`、`model_type = "llm"`、`reference = instruction`、`salt`（JSON 整数）、`sign`。
  - `supports_instruction = true`；响应同上（`trans_result[].dst` 等）。
- **`mymemory`**
  - 无必填参数（首版不支持配置邮箱 `de` 参数）；GET `https://api.mymemory.translated.net/get`，查询参数 `q` 与 `langpair={{source_code}}|{{target_code}}`。
  - 语言映射：`auto=Autodetect`、`zh=zh-CN`、`zh-TW=zh-TW`、`en=en-GB`；其余透传。
  - 响应：`text = "responseData.translatedText"`、`alternatives = "matches[].translation"`、`detected = "responseData.detectedLanguage"`、`error_code = "responseStatus"`、`success_codes = ["200"]`、`error_message = "responseDetails"`、`cleanup = ["unescape_html"]`。
  - 主译文严格取 `responseData.translatedText`，不依赖 `matches[]` 排序；未配置任何引擎时仍可作为默认可用引擎直接翻译。

---

## 6. 示例：带 MD5 签名的自定义模板（百度通用）

```toml
[templates.baidu]
schema = 1
id = "baidu"
name = "百度翻译 · 通用"
signup = "https://fanyi-api.baidu.com/product/11"
quota = "高级版 100 万字符/月"

[language_map]
zh = "zh"
"zh-TW" = "cht"
ja = "jp"
ko = "kor"
en = "en"
auto = "auto"

[templates.baidu.params.app_id]
label = "APP ID"
type = "text"
required = true

[templates.baidu.params.secret_key]
label = "密钥"
type = "secret"
required = true

[templates.baidu.request]
method = "POST"
url = "https://fanyi-api.baidu.com/api/trans/vip/translate"

[templates.baidu.request.form]
q = "{{text}}"
from = "{{source_code}}"
to = "{{target_code}}"
appid = "{{app_id}}"
salt = "{{salt}}"
sign = "{{sign}}"

[templates.baidu.request.vars]
salt = "{{random_int(100000, 999999999)}}"
sign = "{{md5(concat(app_id, text, salt, secret_key))}}"

[templates.baidu.response]
text = "trans_result[].dst"
detected = "from"
error_code = "error_code"
error_message = "error_msg"

[engines.baidu]
template = "baidu"

[engines.baidu.params]
app_id = "你的APPID"
secret_key = "你的密钥"
```

> 内置 `baidu` 模板即使用这种表单 POST + MD5 签名方式；`request.vars` 保证 `salt` 与 `sign` 使用同一个随机值。

---

## 7. 示例：OpenAI 兼容自定义模板

```toml
[templates.my_llm]
schema = 1
id = "my_llm"
name = "我的 LLM"
supports_instruction = true

[templates.my_llm.params.api_key]
label = "API Key"
type = "secret"
required = true

[templates.my_llm.params.base_url]
label = "Base URL"
default = "https://api.example.com/v1"

[templates.my_llm.params.model]
label = "模型"
default = "my-model"

[templates.my_llm.request]
method = "POST"
url = "{{base_url}}/chat/completions"
headers = { Authorization = "Bearer {{api_key}}" }

[templates.my_llm.request.json]
model = "{{model}}"
temperature = 0.2
messages = [
  { role = "system", content = "Translate to {{target_code}}. Instruction: {{instruction}} Reply only with the translation." },
  { role = "user", content = "{{text}}" },
]

[templates.my_llm.response]
text = "choices[0].message.content"
cleanup = ["trim", "strip_separator_lines", "strip_outer_quotes", "trim"]
```

- 注意：`temperature = 0.2` 是 TOML 裸小数，原样进入 JSON number；模板只对字符串值求值。

---

## 8. 错误处理与安全边界

- 模板校验错误（保存/测试连接/加载配置时）应明确指出：字段路径、错误类型、出错表达式或变量名。
- 运行时错误分类（已实现）：
  - 模板/配置问题 → `Error::Template` / `Error::Config`，退出码 2；
  - 网络/传输或本地 IO 问题 → `Error::Network` / `Error::Io`，退出码 1；
  - 非 2xx、业务错误码、响应字段缺失/类型错误、非法 JSON、响应过大 → `Error::Remote`，退出码 3。
- 安全约束：
  - 仅允许 `http`/`https`；禁止 `file://`、本地 socket、任意协议（字面量 URL 在保存校验时检查，模板化 URL 在运行时检查）。
  - 不提供脚本、循环、条件分支、文件访问、环境变量读取或任意网络请求。
  - 当前实现未设置表达式长度/嵌套层数上限（后续按需补充）；响应体读取上限 2 MiB；请求超时由 `general.timeout_secs` 控制（默认 15 秒）。
  - 日志与错误中绝不输出 `secret` 参数或完整请求头中的认证值。

---

## 9. 实现与验收清单（Provider 部分）

- [x] TOML 解析与校验：必填字段、id 一致性、参数名/保留名、类型/default/options、请求体互斥、表达式语法与函数校验、路径语法校验。
- [x] 表达式求值：变量、后缀修饰符 `:upper/:lower`、内置函数、`request.vars` 顺序依赖与复用、JSON 类型保留规则。
- [x] 语言映射：`source_code`/`target_code` 映射与缺失透传；`allowed_languages` 过滤；`detected` 反向映射。
- [x] 响应处理：2xx 取 `text`，`detected`、`alternatives`、`cleanup`；业务错误码与 `success_codes`；非 2xx 错误提取与截断；非法 JSON/字段缺失错误。
- [x] 内置模板 4 个模板文件解析与 mock 协议测试通过；MyMemory 免配置可用；未配置引擎被正确跳过；**真实接口 Key 验收待用户提供 Key 后执行**。
- [x] 覆盖：用户 `[templates.openai]` 覆盖内置模板生效；删除后回退内置模板。
- [ ] GUI 编辑器能保存、测试连接；测试结果展示成功延迟或明确错误原因；保存后写回稀疏配置（待 M4）。
- [x] 安全：无任意代码执行；secret 不泄露；URL 协议限制生效。

已知限制（M2 现状）：`baidu-llm` 内置模板仅支持 APP ID + 密钥 MD5 签名，未内置 Bearer API Key 模式；`mymemory` 未提供邮箱参数；模板未知字段被静默忽略；表达式长度/嵌套深度上限尚未实现。
