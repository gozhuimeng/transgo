//! CLI 中英文案与 clap 帮助本地化。

use clap::Command;
use transgo_core::config::Config;
use transgo_core::error::ErrorLang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliLang {
    Zh,
    En,
}

impl CliLang {
    pub fn from_config(config: &Config) -> Self {
        match config.ui.lang.as_deref().unwrap_or("zh") {
            "en" => CliLang::En,
            "zh" => CliLang::Zh,
            "system" => system_lang(),
            _ => CliLang::Zh,
        }
    }
}

impl CliLang {
    pub fn core_error_lang(self) -> ErrorLang {
        match self {
            CliLang::Zh => ErrorLang::Zh,
            CliLang::En => ErrorLang::En,
        }
    }
}

pub fn system_lang() -> CliLang {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let lower = value.to_ascii_lowercase();
            if lower.starts_with("zh") {
                return CliLang::Zh;
            }
            if lower.starts_with("en") {
                return CliLang::En;
            }
            if !value.is_empty() {
                break;
            }
        }
    }
    CliLang::Zh
}

pub fn tr(lang: CliLang, zh: &'static str, en: &'static str) -> &'static str {
    match lang {
        CliLang::Zh => zh,
        CliLang::En => en,
    }
}

/// 根据界面语言本地化命令的 about / long_about / 参数帮助。
pub fn localize_command(cmd: Command, lang: CliLang) -> Command {
    let mut cmd = cmd
        .about(tr(
            lang,
            "轻量快速的跨平台翻译工具",
            "Lightweight, fast cross-platform translation tool",
        ))
        .long_about(tr(
            lang,
            "轻量快速的跨平台翻译工具，CLI 优先，stdout 只输出译文。\n\
             示例：transgo \"你好\" / echo \"hello\" | transgo / transgo -t ja \"你好\"",
            "Lightweight, fast cross-platform translation tool. stdout contains only the translation.\n\
             Examples: transgo \"hello\" / echo \"hello\" | transgo / transgo -t ja \"hello\"",
        ));

    cmd = cmd.mut_subcommand("translate", |sub| {
        sub.about(tr(lang, "翻译文本（默认命令，可省略）", "Translate text (default command)"))
            .mut_arg("text", |a| {
                a.help(tr(
                    lang,
                    "要翻译的文本，不传或传 - 则从 stdin 读取；以 - 开头的文本放到 -- 之后",
                    "Text to translate; omit or use - to read stdin; text starting with - must follow --",
                ))
            })
            .mut_arg("to", |a| {
                a.help(tr(
                    lang,
                    "目标语种，如 zh / en / ja；auto = 自动目标语言",
                    "Target language, e.g. zh / en / ja; auto = automatic target",
                ))
            })
            .mut_arg("from", |a| {
                a.help(tr(lang, "源语种，不填自动检测", "Source language (auto-detected if omitted)"))
            })
            .mut_arg("engine", |a| {
                a.help(tr(lang, "引擎实例 id，不填使用默认引擎", "Engine instance id; uses default engine if omitted"))
            })
            .mut_arg("instruction", |a| {
                a.help(tr(
                    lang,
                    "翻译指令，控制文风（仅支持指令的引擎生效）",
                    "Translation instruction (only effective on supporting engines)",
                ))
            })
            .mut_arg("json", |a| {
                a.help(tr(lang, "用 JSON 输出完整结果", "Output full result as JSON"))
            })
            .mut_arg("alternatives", |a| {
                a.help(tr(lang, "备选译文输出到 stderr", "Output alternative translations to stderr"))
            })
            .mut_arg("verbose", |a| {
                a.help(tr(lang, "在 stderr 附上引擎、语种和耗时", "Show engine, languages and elapsed time on stderr"))
            })
    });

    cmd = cmd.mut_subcommand("engines", |sub| {
        sub.about(tr(
            lang,
            "列出引擎与额度，或测试已配置引擎",
            "List engines/quotas or test configured engines",
        ))
        .mut_arg("test", |a| {
            a.help(tr(
                lang,
                "对每个已配置引擎实发一次测试请求",
                "Send a test request to every configured engine",
            ))
        })
        .mut_arg("verbose", |a| {
            a.help(tr(lang, "显示申请地址", "Show signup URLs"))
        })
    });

    cmd = cmd.mut_subcommand("lang", |sub| {
        sub.about(tr(lang, "列出支持的语种", "List supported languages"))
            .mut_arg("engine", |a| {
                a.help(tr(
                    lang,
                    "只看某个引擎支持的语种",
                    "Show languages supported by one engine",
                ))
            })
    });

    cmd = cmd.mut_subcommand("config", |sub| {
        sub.about(tr(lang, "读写配置", "Read and edit configuration"))
            .mut_subcommand("init", |c| {
                c.about(tr(
                    lang,
                    "生成带注释的模板配置",
                    "Create a commented template config",
                ))
                .mut_arg("force", |a| {
                    a.help(tr(
                        lang,
                        "覆盖已存在的配置文件",
                        "Overwrite an existing config file",
                    ))
                })
            })
            .mut_subcommand("path", |c| {
                c.about(tr(lang, "打印配置文件路径", "Print config file path"))
            })
            .mut_subcommand("list", |c| {
                c.about(tr(
                    lang,
                    "列出配置文件中已配置的项",
                    "List explicitly configured entries",
                ))
            })
            .mut_subcommand("get", |c| {
                c.about(tr(lang, "读取单个配置项", "Get one config entry"))
                    .mut_arg("key", |a| {
                        a.help(tr(
                            lang,
                            "点分路径，如 general.default_lang",
                            "Dotted key, e.g. general.default_lang",
                        ))
                    })
            })
            .mut_subcommand("set", |c| {
                c.about(tr(lang, "写入单个配置项", "Set one config entry"))
                    .mut_arg("key", |a| a.help(tr(lang, "点分路径", "Dotted key")))
                    .mut_arg("value", |a| a.help(tr(lang, "配置值", "Value")))
            })
            .mut_subcommand("unset", |c| {
                c.about(tr(lang, "清除单个配置项", "Remove one config entry"))
                    .mut_arg("key", |a| a.help(tr(lang, "点分路径", "Dotted key")))
            })
            .mut_subcommand("edit", |c| {
                c.about(tr(
                    lang,
                    "用 $EDITOR 打开配置文件",
                    "Open config file in $EDITOR",
                ))
            })
    });

    cmd = cmd.mut_subcommand("gui", |sub| {
        sub.about(tr(lang, "打开图形界面", "Open the GUI window"))
            .mut_arg("clip", |a| {
                a.help(tr(
                    lang,
                    "启动时读取剪贴板并预填、立即翻译",
                    "Prefill from clipboard and translate immediately",
                ))
            })
    });

    cmd = cmd.mut_subcommand("completions", |sub| {
        sub.about(tr(
            lang,
            "生成 shell 补全脚本",
            "Generate shell completion script",
        ))
        .mut_arg("shell", |a| {
            a.help(tr(
                lang,
                "目标 shell：bash / zsh / fish / powershell",
                "Target shell: bash / zsh / fish / powershell",
            ))
        })
    });

    cmd
}

/// `transgo config init` 生成的注释模板。
pub fn config_template(lang: CliLang) -> &'static str {
    match lang {
        CliLang::Zh => CONFIG_TEMPLATE_ZH,
        CliLang::En => CONFIG_TEMPLATE_EN,
    }
}

const CONFIG_TEMPLATE_ZH: &str = r#"# transgo 配置文件（所有表与键均为可选；未填写项使用默认值）
# 删除或注释某项即恢复默认值；API Key 保存在本机配置文件中，请勿分享该文件。
# 完整字段说明见仓库 docs/configuration.md。

# [general]
# default_engine = ""        # 默认引擎实例 id；省略时按 [engines] 顺序取第一个已配置，否则 MyMemory
# target_lang = "auto"       # 默认目标语：auto / zh / en / ja / ko ...
# default_lang = "en"        # 其他非拉丁语言（日韩俄阿等）的目标：en 或 zh
# timeout_secs = 15          # 单次请求超时秒数（1-120）

# [ui]
# lang = "zh"                # 界面语言：zh / en / system
# theme = "light"            # 主题：light / dark / system
# result_card_height = 240   # 译文卡片高度（200-600 像素，默认 240）

# [ui.font]
# source = "auto"            # 字体来源：auto / custom / embedded（标准版不可用 embedded）
# path = ""                  # source = "custom" 时的字体文件路径
# scale = 100                # 字体缩放百分比（80-150）

# [window]
# width = 560                # 默认窗口宽度（340-900）
# height = 800               # 默认窗口高度（480-1000）
# zoom = 1.0                 # 窗口缩放比例：0.9 / 1.0 / 1.1 / 1.25 / 1.5
# remember_size = true       # 记住上次调整的窗口大小
# always_on_top = false      # 窗口置顶

# [hotkeys]                  # 仅 Windows 使用
# enabled = true             # 启用全局快捷键
# summon = "Ctrl+Alt+T"      # 唤出翻译窗口；空字符串 "" 表示清空并停用
# paste = "Ctrl+Alt+V"       # 唤出并粘贴（可选）；空字符串 "" 表示未设置
# toggle_close = true        # 窗口在前台时再次按下快捷键关闭窗口
# focus_existing = true      # 重复唤出时聚焦已有窗口

# [tray]                     # 仅 Windows 使用
# close_to_tray = true       # 关闭窗口时最小化到托盘
# launch_at_startup = true   # 开机自动启动

# [history]
# enabled = true             # 启用历史记录
# max_entries = 500          # 最多保留条数（最小 10）
# retention_days = 90        # 自动清理天数（最小 1）

# 引擎实例示例（只保存实际配置过的引擎）：
# [engines.openai]
# template = "openai"
# [engines.openai.params]
# api_key = "sk-..."
# base_url = "https://api.openai.com/v1"
# model = "gpt-4o-mini"

# 自定义/覆盖 Provider 模板示例（详见 docs/provider-templates.md）：
# [templates.deepl]
# schema = 1
# id = "deepl"
# name = "DeepL"
# [templates.deepl.params.api_key]
# type = "secret"
# required = true
# [templates.deepl.request]
# method = "POST"
# url = "https://api-free.deepl.com/v2/translate"
# headers = { Authorization = "DeepL-Auth-Key {{api_key}}" }
# json = { text = ["{{text}}"], target_lang = "{{target_code}}" }
# [templates.deepl.response]
# text = "translations[0].text"
"#;

const CONFIG_TEMPLATE_EN: &str = r#"# transgo configuration file (all tables/keys are optional; omitted keys use defaults)
# Remove or comment out an entry to restore its default. API keys are stored locally; do not share this file.
# Full field reference: docs/configuration.md (Chinese).

# [general]
# default_engine = ""        # Default engine instance id; omitted: first configured engine in [engines], else MyMemory
# target_lang = "auto"       # Default target: auto / zh / en / ja / ko ...
# default_lang = "en"        # Target for other non-Latin languages (ja/ko/ru/ar...): en or zh
# timeout_secs = 15          # Request timeout in seconds (1-120)

# [ui]
# lang = "zh"                # UI language: zh / en / system
# theme = "light"            # Theme: light / dark / system
# result_card_height = 240   # Result card height (200-600 px, default 240)

# [ui.font]
# source = "auto"            # Font source: auto / custom / embedded (embedded unavailable in standard build)
# path = ""                  # Font file path when source = "custom"
# scale = 100                # Font scale percent (80-150)

# [window]
# width = 560                # Default window width (340-900)
# height = 800               # Default window height (480-1000)
# zoom = 1.0                 # Window zoom: 0.9 / 1.0 / 1.1 / 1.25 / 1.5
# remember_size = true       # Remember last window size
# always_on_top = false      # Keep window on top

# [hotkeys]                  # Windows only
# enabled = true             # Enable global hotkeys
# summon = "Ctrl+Alt+T"      # Summon translation window; "" clears and disables
# paste = "Ctrl+Alt+V"       # Optional summon-and-paste hotkey; "" means unset
# toggle_close = true        # Press hotkey again to close when window is foreground
# focus_existing = true      # Focus existing window instead of creating another

# [tray]                     # Windows only
# close_to_tray = true       # Minimize to tray on close
# launch_at_startup = true   # Launch at login

# [history]
# enabled = true             # Enable history
# max_entries = 500          # Max entries (min 10)
# retention_days = 90        # Auto-cleanup age in days (min 1)

# Engine instance example (only explicitly configured entries are stored):
# [engines.openai]
# template = "openai"
# [engines.openai.params]
# api_key = "sk-..."
# base_url = "https://api.openai.com/v1"
# model = "gpt-4o-mini"

# Custom / override provider template example (see docs/provider-templates.md):
# [templates.deepl]
# schema = 1
# id = "deepl"
# name = "DeepL"
# [templates.deepl.params.api_key]
# type = "secret"
# required = true
# [templates.deepl.request]
# method = "POST"
# url = "https://api-free.deepl.com/v2/translate"
# headers = { Authorization = "DeepL-Auth-Key {{api_key}}" }
# json = { text = ["{{text}}"], target_lang = "{{target_code}}" }
# [templates.deepl.response]
# text = "translations[0].text"
"#;
