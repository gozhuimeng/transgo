# M3 开发记录：CLI 实现

> 完成时间：2026-12-20  
> 范围：`crates/transgo-cli`（命令、参数解析、中英文帮助/文案、配置编辑、补全、GUI 分发）以及 CLI 集成测试；Linux 本地验证，Windows 交叉编译通过并已在 Windows 11 x64 实机补充验证（见 §2、§4）。

---

## 1. 已实现命令

| 命令 | 实现 |
|---|---|
| `transgo [TEXT]...` / `translate` | 位置参数按空格拼接；无参数或 `-` 读 stdin（终端 TTY 下直接报错）；支持 `-t/-f/-e/-i/-j/-a/-v`；stdout 只输出译文或 JSON，元信息/备选走 stderr |
| `--json` | 输出 `text`、`alternatives`、`engine`、`from`、`to`、`elapsed_ms`（两位小数） |
| `engines [--test] [-v]` | 列出已配置实例 + 未被引用的内置模板；`-v` 显示申请地址；`--test` 对每个已配置引擎实发测试请求（`hello` → `zh`），任一失败退出码 3 |
| `lang [-e ENGINE]` | 输出中性语种代码与名称；`-e` 支持引擎实例 id / 模板 id，按 `allowed_languages` 过滤；未知引擎退出码 2 |
| `config init [--force]` | 按当前界面语言生成全注释模板；已存在时退出码 2，`--force` 覆盖；Unix 权限 600/目录 700 |
| `config path` / `list` / `get` / `set` / `unset` / `edit` | 稀疏读写；`secret` 参数在 list/get 中掩码 `"***"`；`set` 按字段/模板参数类型校验；`templates.<id>` 复合表用 `config edit`；`edit` 使用 `$EDITOR`（回退 vi/notepad）并在退出后校验 |
| `gui [--clip]` | 查找同目录 `transgo-gui(.exe)` 并启动；缺失时报错退出码 2 |
| `completions <SHELL>` | 使用 `clap_complete` 生成 bash/zsh/fish/powershell/elvish 等补全脚本 |
| 默认子命令归一化 | 预扫描 argv，把首个非命令/非全局选项参数前插入 `translate`；`--` 支持以 `-` 开头的文本 |
| 平台/国际化 | Unix 恢复 SIGPIPE；`ui.lang`（zh/en/system）控制 clap 帮助正文、选项说明、CLI 生成文案及 `config init` 模板；`config edit` / 错误前后缀等 |

## 2. 测试与性能

### 测试（67 个通过）

- `transgo-core` 单元测试：42（新增语言清单规范性与命名测试）
- `transgo-core` 集成测试：16
- `transgo-cli` 集成测试（`crates/transgo-cli/tests/cli.rs`）：9
  - 版本/帮助中英切换、bash/zsh 补全
  - 配置 init/path/set/get/list/unset、非法值拒绝、密钥掩码、权限、未知键
  - engines 列表、`-v` 申请地址、lang 全量与按引擎白名单/en 名称
  - 位置参数、stdin、多词拼接、自动目标（中文→en）、`-- -v`、`--json`/`-a`/`-v`、本地 HTTP mock 请求体核对
  - 空 stdin 错误、非法语种错误、远端 400 退出码 3、`engines --test` 本地 mock、GUI 缺失二进制报错
- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 均通过。

### 冷启动（release，Linux/WSLg，50 次/项）

| 命令 | 中位数 | p95 | 最大 |
|---|---:|---:|---:|
| `transgo --version` | 0.61 ms | 0.68 ms | 0.79 ms |
| `transgo --help` | 0.60 ms | 0.75 ms | 0.81 ms |
| `transgo config path` | 0.57 ms | 0.69 ms | 0.72 ms |
| `transgo lang` | 0.60 ms | 0.74 ms | 0.77 ms |
| `transgo engines` | 0.77 ms | 0.97 ms | 1.03 ms |

- release CLI 二进制约 **3.7 MB**（含 ureq/rustls/SQLite/toml 等核心依赖），启动指标仍远低于 100ms 预算。
- Windows 交叉编译（`x86_64-pc-windows-gnu` + LLVM-MinGW UCRT）`cargo build --release -p transgo-cli` 成功，产出 `target/x86_64-pc-windows-gnu/release/transgo.exe`。
- **Windows 11 实机补充验证**：在 PowerShell 5.1 下用真实 `transgo.exe` + 临时 `TRANSGO_CONFIG` 验证 `--version`、`--help`（中英文）、`config path/set/get/list` 与非法配置退出码 `2`、稀疏 TOML、`engines`、`lang`（34 语种）、空 stdin 退出码 `2`、同目录缺失 `transgo-gui.exe` 时 `transgo gui` 退出码 `2`；真实调用 MyMemory、百度通用（中英双向）与本地 OpenAI 兼容 LLM（含 `--json`、`-i` 翻译指令、`-v`）均成功，stdout 保持纯净，`config list/get` 中 secret 显示 `***`。

## 3. 实现决策与已知差异

1. **核心错误文案英文模式**：CLI 自有帮助、参数说明与文案已双语；M3 时来自 `transgo-core` 的错误详情仍为中文，后续已补齐核心库双语错误与 CLI/GUI 本地化输出。
2. **clap 自动生成的帮助框架文字**（`Usage/Commands/Options/Print help` 等）仍为英文默认；`about`/参数 help 已本地化。
3. **CLI 不写历史记录**：`translate` 命令目前不写入 SQLite 历史；历史库由 core 提供，供后续接入（是否只 GUI 记录或 CLI 也记录待确认）。
4. **`config set` 不支持复合模板**：`templates.<id>` 的表结构需通过 `config edit` 或后续 GUI 编辑；`config unset templates.<id>` 可删除。`unset engines.<id>.template` 会删除整个引擎实例以避免留下无效引擎。
5. **`engines` 列表**：除已配置实例外也会列出未被引用的内置模板（状态标记未配置），MyMemory 始终在实例列表中（免注册可用）；`--test` 会包含 MyMemory。
6. **`engines --test`**：测试请求固定为 `hello` → `zh`；任一引擎失败返回退出码 3，但所有结果行仍会先输出。
7. **`config get/list`** 对字符串值带双引号输出；secret 值显示 `"***"`。`config edit` 使用 `$EDITOR` 简单按空白拆分参数，不解析引号。
8. **Windows UTF-8 输出**：依赖 Rust 标准库 Windows 控制台 Unicode 输出；已在 Windows 11 PowerShell 5.1 下验证中文帮助/错误/译文正常显示，重定向输出为 UTF-8；旧版 cmd 仍建议 `chcp 65001` 或使用 Windows Terminal。
9. **`gui` 分发**：仅启动同目录 `transgo-gui` 后立即返回；单实例/参数转交等由后续 GUI 实现处理。

## 4. 后续修复补充（M3 后）

- **MyMemory 源语显示**：真实 MyMemory 响应中 `matches[0].source` 可能为 JSON 布尔 `false`，旧逻辑把它转成字符串 `"false"` 显示在 `from`/GUI 元信息中；已改用 `responseData.detectedLanguage`，并让模板响应字段提取忽略布尔值（`905d7db`），Windows/Linux 实测 `from` 正确为 `en`/`zh`。
- **耗时输出单位**：`engines --test` 与 `translate -v` 此前直接把 `elapsed_ms` 当秒打印并标注 `s`，已改为除以 `1000.0`（`e154703`），实测显示为 `0.xx s`/`2.xx s`。
- **GUI 分发测试稳定性**：`gui_missing_binary_reports_error` 复制测试二进制后首次 `exec` 在极端负载下可能出现短暂失败，已增加有限重试与诊断信息（`26ab2eb`）。

---

## 5. 后续计划（历史记录）

- 进入 M4 GUI 实现（按原型与规格）；同时按需补：真实 API Key 验收、核心错误国际化、历史记录接入策略、Windows 原生 CLI 实测。
