# M2 开发记录：transgo-core 核心库

> 完成时间：2026-12-20  
> 范围：`crates/transgo-core`（配置、语言判定、Provider 模板引擎、翻译调度、历史记录、更新检查）及对应测试与规格同步。CLI/GUI 集成留待后续里程碑。

---

## 1. 已实现模块

| 模块 | 文件 | 内容 |
|---|---|---|
| 错误与退出码 | `src/error.rs` | `Error` 枚举与退出码映射：Config/Template→2，Io/Network/History→1，Remote/Unsupported→3 |
| 语种代码 | `src/lang.rs` | 中性语种代码规范化、别名映射（`zh-CN`/`zh-Hans`→`zh`、`zh-Hant`→`zh-TW`、`jp`→`ja` 等） |
| 配置 | `src/config.rs` | 平台路径与 `TRANSGO_CONFIG`、完整配置模型、默认值与生效值访问器、校验、稀疏 TOML 读写、原子保存、Unix 600/700 权限、热键字符串校验 |
| 自动语言判定 | `src/detect.rs` | 预处理（围栏/行内代码、URL、邮箱）、Unicode Script 分类计分、三分支目标决策、平局规则、本地源语回退 |
| 表达式与模板求值 | `src/template/expr.rs` | `{{ expr }}` 解析、变量/字面量/函数/`:upper`:lower`、模板校验、类型保留求值、全部内置函数（摘要/HMAC/编码/时间/随机/UUID） |
| Provider 模板 | `src/template/mod.rs` | 模板解析校验、参数解析与必填检查、语言映射、请求构造（headers/query/json/form/raw/vars）、路径提取（含 `[]` 投影）、响应清理、错误提取 |
| 内置模板 | `templates/{openai,baidu,baidu-llm,mymemory}.toml` | 4 个内置模板，随 `include_str!` 编入核心库 |
| HTTP 传输 | `src/transport.rs` | `HttpTransport` 抽象；默认 `UreqTransport`（ureq 2.12 + rustls，无 OpenSSL 依赖）；响应体上限 2 MiB |
| 引擎与注册表 | `src/engine.rs` | `ProviderEngine` 与 `EngineRegistry`：配置顺序选择、默认引擎、显式引擎、语向白名单、未配置引擎跟踪、MyMemory 始终可用 |
| 翻译调度 | `src/translate.rs` | `Translator`：目标/源语规范化、自动目标决策、指令过滤、单引擎翻译、对比模式独立执行 |
| 历史记录 | `src/history.rs` | SQLite（rusqlite bundled）建表、写入/禁用开关、保留策略（条数+天数）、搜索、清空、损坏库备份 `.bad` 重建 |
| 更新检查 | `src/update.rs` | 清单 JSON 解析、语义化版本比较、按平台/包类型（安装版/便携版/Linux 二进制）选下载项、通过传输层拉取清单 |

---

## 2. 验证结果

- 单元测试：**41 个通过**
- 集成测试（`tests/core_integration.rs`）：**16 个通过**，覆盖：
  - OpenAI 请求形状/指令注入/响应清理
  - OpenAI 401 错误、字段缺失错误
  - 百度通用表单 + MD5 签名（独立重算校验）+ 多行拼接
  - 百度大模型指令 `reference` + JSON 整数 `salt` + MD5 签名
  - 百度 HTTP 200 业务错误码、MyMemory `responseStatus` 业务错误
  - MyMemory 免配置自动可用、HTML 实体还原、备选清理
  - 第三语言按 `default_lang` 路由（en / zh）
  - 配置与选择错误（未配置引擎、默认引擎、白名单拒绝、非法语种、空文本、引擎顺序）
  - 自定义模板端到端、`templates.openai` 覆盖内置模板
  - 对比模式单个失败不影响其他
  - `UreqTransport` 针对本地 TCP 测试服务器的真实 POST/JSON 请求与 404 透传
  - 更新检查缺资产/已是最新
- `cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 均通过。

---

## 3. 实现中明确的决策与差异

1. **HTTP 库**：选用 `ureq 2.12` + `rustls`（default-features=false，启用 `tls`/`json`），不依赖系统 OpenSSL；网络错误与 HTTP 状态码分离，便于模板层提取业务错误。
2. **未知配置/模板字段**：当前反序列化默认忽略未知字段，不输出警告（已同步更新 `docs/configuration.md`；`docs/provider-templates.md` 也应保持此说明）。
3. **`baidu-llm` 鉴权**：内置模板只实现 APP ID + 密钥的 MD5 签名模式；旧版可选的 Bearer API Key 模式未内置，需要时可用自定义模板或后续扩展。`reference` 总是随请求发送（空指令时为空字符串），需真实 Key 验收确认官方接口是否接受。
4. **`mymemory`**：未提供邮箱参数（免费 5 千字符/天）；`success_codes = ["200"]` 用于识别 HTTP 200 下的业务错误；`cleanup = ["unescape_html"]`。
5. **OpenAI 模板清理顺序**：`trim → strip_separator_lines → strip_outer_quotes → trim`，处理模型在带分隔线时同时包外层引号的组合。
6. **路径语法**：点号数字段按数组下标解析（要求对应节点为数组）；支持 `[]` 投影（`trans_result[].dst`、`matches[].translation`）；`text` 若取到数组则按 `\n` 拼接，`alternatives` 清理后去重并去除与主译文相同项。
7. **自动档与源语**：`THIRD` 分支遵循 `general.default_lang`；本地判定只用于目标方向与展示回退，不冒充具体源语发送；`from` 引擎返回值优先，否则中文→`zh`、拉丁→`en`、第三语言→空。
8. **配置保存**：只序列化存在的字段；Unix 文件权限 600，新建目录 700；`TRANSGO_CONFIG` 只覆盖配置路径；写入采用临时文件 + rename，Windows 目标存在时回退为删除后重命名。
9. **历史记录**：`record()` 在禁用时不写入；写入后与手动 `prune()` 均执行天数与条数清理；损坏库会重命名为 `history.db.bad` 并重建。
10. **更新清单**：校验版本号语义化、下载 URL 必须 http/https、SHA-256 非空；当前清单未按字体变体细分（后续若有变体资产再扩展格式）。

---

## 4. 尚未覆盖 / 后续处理

- 真实翻译接口验收：需要用户提供可用 Key（OpenAI 兼容或百度）后执行；当前协议行为均由 mock 与本机 TCP 测试覆盖。
- `baidu-llm` Bearer API Key 与 `mymemory` 邮箱参数是否支持，待确认。
- 对比模式译文如何写入历史（全部成功引擎各记一条 / 仅主引擎）尚未接入上层，待 M4 前确定。
- 表达式长度/嵌套深度上限、CLI 的 `config` 对 secret 掩码显示等需在 CLICore/GUI 层落地或补测试。
- `docs/spec.md` 第 3 方分支与文档示例计数已按实现校正（`Knowledge is power` 3 词得 6 分；URL/行内代码示例汉字计数修正）。
