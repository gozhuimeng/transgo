//! `transgo` 命令行客户端。

mod config_cmd;
mod i18n;

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::process::{Command as ProcessCommand, ExitCode};

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use transgo_core::config::Config;
use transgo_core::error::{Error, Result};
use transgo_core::lang as core_lang;
use transgo_core::template::resolve_template;
use transgo_core::translate::Translator;
use transgo_core::types::Request;
use unicode_width::UnicodeWidthStr;

use config_cmd::ConfigCommand;
use i18n::{localize_command, tr, CliLang};

#[derive(Parser, Debug)]
#[command(
    name = "transgo",
    version,
    about = "轻量快速的跨平台翻译工具",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 翻译文本（默认命令，可省略）
    Translate(TranslateArgs),
    /// 列出引擎与额度，或测试已配置引擎
    Engines(EnginesArgs),
    /// 读写配置
    Config(ConfigArgs),
    /// 列出支持的语种
    Lang(LangArgs),
    /// 打开图形界面
    Gui(GuiArgs),
    /// 生成 shell 补全脚本
    Completions(CompletionsArgs),
}

#[derive(Args, Debug)]
struct TranslateArgs {
    /// 要翻译的文本，不传或传 - 则从 stdin 读取
    #[arg(value_name = "TEXT")]
    text: Vec<String>,
    /// 目标语种
    #[arg(short = 't', long = "to", value_name = "LANG")]
    to: Option<String>,
    /// 源语种，不填自动检测
    #[arg(short = 'f', long = "from", value_name = "LANG")]
    from: Option<String>,
    /// 引擎实例 id
    #[arg(short = 'e', long = "engine", value_name = "ID")]
    engine: Option<String>,
    /// 翻译指令（仅支持指令的引擎生效）
    #[arg(short = 'i', long = "instruction", value_name = "TEXT")]
    instruction: Option<String>,
    /// 用 JSON 输出完整结果
    #[arg(short = 'j', long = "json")]
    json: bool,
    /// 备选译文输出到 stderr
    #[arg(short = 'a', long = "alternatives")]
    alternatives: bool,
    /// 在 stderr 附上引擎、语种、耗时
    #[arg(short = 'v', long = "verbose")]
    verbose: bool,
}

#[derive(Args, Debug)]
struct EnginesArgs {
    /// 对每个已配置引擎实发一次测试请求
    #[arg(long)]
    test: bool,
    /// 显示申请地址
    #[arg(short = 'v', long = "verbose")]
    verbose: bool,
}

#[derive(Args, Debug)]
struct ConfigArgs {
    #[command(subcommand)]
    command: ConfigCommand,
}

#[derive(Args, Debug)]
struct LangArgs {
    /// 只看某个引擎支持的语种
    #[arg(short = 'e', long = "engine", value_name = "ENGINE")]
    engine: Option<String>,
}

#[derive(Args, Debug)]
struct GuiArgs {
    /// 启动时读取剪贴板并预填、立即翻译
    #[arg(long)]
    clip: bool,
}

#[derive(Args, Debug)]
struct CompletionsArgs {
    /// 目标 shell
    #[arg(value_enum)]
    shell: clap_complete::Shell,
}

fn main() -> ExitCode {
    restore_sigpipe();

    // 先尽力读取 ui.lang 用于帮助与文案；配置损坏时交给具体命令报错。
    let lang = match Config::load() {
        Ok(cfg) => CliLang::from_config(&cfg),
        Err(_) => CliLang::Zh,
    };
    let command = localize_command(<Cli as CommandFactory>::command(), lang);
    let matches = command.get_matches_from(normalize_argv());
    let cli = match <Cli as FromArgMatches>::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(err) => err.exit(),
    };

    match run(cli, lang) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("transgo: {}", err.localized(lang.core_error_lang()));
            ExitCode::from(err.exit_code())
        }
    }
}

fn run(cli: Cli, lang: CliLang) -> Result<()> {
    match cli.command {
        Commands::Translate(args) => run_translate(args, lang),
        Commands::Engines(args) => run_engines(args, lang),
        Commands::Config(args) => config_cmd::run(args.command, lang),
        Commands::Lang(args) => run_lang(args, lang),
        Commands::Gui(args) => launch_gui(args.clip, lang),
        Commands::Completions(args) => run_completions(args.shell, lang),
    }
}

/// 把 `transgo "hello"` 等价改写为 `transgo translate "hello"`。
fn normalize_argv() -> Vec<OsString> {
    const VERBS: &[&str] = &[
        "translate",
        "engines",
        "config",
        "lang",
        "gui",
        "completions",
        "help",
    ];
    const GLOBALS: &[&str] = &["-h", "--help", "-V", "--version"];

    let mut argv: Vec<OsString> = std::env::args_os().collect();
    let first = argv.get(1).and_then(|s| s.to_str()).unwrap_or("");
    if argv.len() < 2 || (!VERBS.contains(&first) && !GLOBALS.contains(&first)) {
        argv.insert(1, OsString::from("translate"));
    }
    argv
}

#[cfg(unix)]
fn restore_sigpipe() {
    const SIGPIPE: std::os::raw::c_int = 13;
    const SIG_DFL: usize = 0;
    extern "C" {
        fn signal(signum: std::os::raw::c_int, handler: usize) -> usize;
    }
    // SAFETY: SIG_DFL 是信号处理的合法取值，恢复默认处置不涉及内存安全。
    unsafe {
        signal(SIGPIPE, SIG_DFL);
    }
}

#[cfg(not(unix))]
fn restore_sigpipe() {}

// ------------------------------------------------------------------ translate

fn run_translate(args: TranslateArgs, lang: CliLang) -> Result<()> {
    let text = collect_text(&args.text)?;
    let config = Config::load()?;
    let translator = Translator::new(config)?;
    let request = Request {
        text,
        from: args.from,
        to: args.to,
        instruction: args.instruction,
        engine: args.engine,
    };
    let translation = translator.translate(&request)?;

    if args.json {
        let elapsed_ms = (translation.elapsed_ms * 100.0).round() / 100.0;
        let value = serde_json::json!({
            "text": translation.text,
            "alternatives": translation.alternatives,
            "engine": translation.engine,
            "from": translation.from,
            "to": translation.to,
            "elapsed_ms": elapsed_ms,
        });
        let text = serde_json::to_string(&value).map_err(|e| {
            Error::io(
                format!("序列化 JSON 失败：{e}"),
                format!("Failed to serialize JSON: {e}"),
            )
        })?;
        println!("{text}");
    } else {
        println!("{}", translation.text);
    }

    if args.alternatives {
        for (idx, alt) in translation.alternatives.iter().enumerate() {
            eprintln!("{} {}: {alt}", tr(lang, "备选", "Alternative"), idx + 1);
        }
    }
    if args.verbose {
        let engine_name = translator
            .registry()
            .get(&translation.engine)
            .map(|e| e.name.as_str())
            .unwrap_or("");
        let from = translation
            .from
            .as_deref()
            .unwrap_or_else(|| tr(lang, "自动", "auto"));
        let direction = format!("{from} → {}", translation.to);
        let engine_label = if engine_name.is_empty() {
            translation.engine.clone()
        } else {
            format!("{} ({})", translation.engine, engine_name)
        };
        eprintln!(
            "{}: {} · {} · {:.2} s",
            tr(lang, "引擎", "Engine"),
            engine_label,
            direction,
            translation.elapsed_ms / 1000.0
        );
    }
    Ok(())
}

fn collect_text(args: &[String]) -> Result<String> {
    let read_stdin = args.is_empty() || (args.len() == 1 && args[0] == "-");
    if read_stdin {
        let stdin = std::io::stdin();
        if stdin.is_terminal() {
            return Err(Error::config(
                "未提供待翻译文本（请传参数或通过 stdin 输入）",
                "No text to translate (pass text or pipe via stdin)",
            ));
        }
        let mut buffer = String::new();
        stdin.lock().read_to_string(&mut buffer).map_err(|e| {
            Error::io(
                format!("读取 stdin 失败：{e}"),
                format!("Failed to read stdin: {e}"),
            )
        })?;
        let trimmed = buffer.trim_end_matches(['\r', '\n']);
        if trimmed.trim().is_empty() {
            return Err(Error::config(
                "stdin 没有可翻译的文本",
                "No translatable text on stdin",
            ));
        }
        Ok(trimmed.to_string())
    } else {
        Ok(args.join(" "))
    }
}

// -------------------------------------------------------------------- engines

fn run_engines(args: EnginesArgs, lang: CliLang) -> Result<()> {
    let config = Config::load()?;
    let translator = Translator::new(config)?;

    if args.test {
        let engines: Vec<(String, String)> = translator
            .registry()
            .configured_engines()
            .map(|e| (e.id.clone(), e.name.clone()))
            .collect();
        let mut failures = 0usize;
        for (id, name) in &engines {
            let request = Request::new("hello").with_to("zh").with_engine(id.clone());
            match translator.translate(&request) {
                Ok(result) => {
                    println!(
                        "{} ({}): {} ({:.2} s)",
                        id,
                        name,
                        tr(lang, "成功", "OK"),
                        result.elapsed_ms / 1000.0
                    );
                }
                Err(err) => {
                    failures += 1;
                    let status = tr(lang, "失败", "FAILED");
                    println!(
                        "{id} ({name}): {status}: {}",
                        err.localized(lang.core_error_lang())
                    );
                }
            }
        }
        if failures > 0 {
            return Err(Error::remote(
                format!("{failures} 个引擎测试失败"),
                format!("{failures} engine test(s) failed"),
            ));
        }
        return Ok(());
    }

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut used_template_ids: Vec<String> = Vec::new();
    for engine in translator.registry().engines() {
        used_template_ids.push(engine.template.id().to_string());
        let status = if engine.is_configured() {
            tr(lang, "已配置", "configured").to_string()
        } else {
            let missing = engine.missing_required().join(", ");
            format!(
                "{} ({missing})",
                tr(lang, "未配置，缺少", "unconfigured, missing")
            )
        };
        let mut row = vec![
            engine.id.clone(),
            engine.name.clone(),
            status,
            engine.template.id().to_string(),
            engine.template.quota.clone().unwrap_or_default(),
        ];
        if args.verbose {
            row.push(engine.template.signup.clone().unwrap_or_default());
        }
        rows.push(row);
    }

    // 未配置的内置模板也列出，便于发现可用平台；MyMemory 始终已在 registry 中。
    for id in transgo_core::template::builtin_ids() {
        if used_template_ids.iter().any(|t| t == id) {
            continue;
        }
        let template = resolve_template(id, &translator.config().templates)?;
        let mut row = vec![
            id.to_string(),
            template.name.clone(),
            format!("{} ({id})", tr(lang, "未配置", "unconfigured")),
            id.to_string(),
            template.quota.clone().unwrap_or_default(),
        ];
        if args.verbose {
            row.push(template.signup.clone().unwrap_or_default());
        }
        rows.push(row);
    }

    let mut headers = vec![
        "ID".to_string(),
        tr(lang, "名称", "Name").to_string(),
        tr(lang, "状态", "Status").to_string(),
        tr(lang, "模板", "Template").to_string(),
        tr(lang, "额度", "Quota").to_string(),
    ];
    if args.verbose {
        headers.push(tr(lang, "申请地址", "Signup").to_string());
    }
    print_table(&headers, &rows);
    Ok(())
}

fn print_table(headers: &[String], rows: &[Vec<String>]) {
    let columns = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.width()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate().take(columns) {
            widths[i] = widths[i].max(cell.width());
        }
    }
    print_row(headers, &widths);
    for row in rows {
        print_row(row, &widths);
    }
}

fn print_row(row: &[String], widths: &[usize]) {
    let mut line = String::new();
    for (i, cell) in row.iter().enumerate() {
        if i > 0 {
            line.push_str("  ");
        }
        line.push_str(cell);
        if i + 1 < row.len() {
            let pad = widths[i].saturating_sub(cell.width());
            line.push_str(&" ".repeat(pad));
        }
    }
    println!("{}", line.trim_end());
}

// ----------------------------------------------------------------------- lang

fn run_lang(args: LangArgs, lang: CliLang) -> Result<()> {
    let config = Config::load()?;
    let allowed: Option<Vec<String>> = if let Some(engine_id) = &args.engine {
        let template = if let Some(engine) = config.engines.get(engine_id) {
            resolve_template(&engine.template, &config.templates)?
        } else {
            resolve_template(engine_id, &config.templates).map_err(|_| {
                Error::config(
                    format!("未知引擎或模板：{engine_id}"),
                    format!("Unknown engine or template: {engine_id}"),
                )
            })?
        };
        template.allowed_languages.clone()
    } else {
        None
    };

    let header_code = tr(lang, "代码", "Code");
    let header_name = tr(lang, "名称", "Name");
    println!("{header_code}    {header_name}");
    for info in core_lang::all_languages() {
        if let Some(list) = &allowed {
            if !list.iter().any(|c| c == info.code) {
                continue;
            }
        }
        let name = match lang {
            CliLang::Zh => info.name_zh,
            CliLang::En => info.name_en,
        };
        println!("{:<7} {}", info.code, name);
    }
    if let Some(list) = &allowed {
        // 白名单里有但中性清单未收录的代码也要显示，避免静默遗漏。
        for code in list {
            if core_lang::all_languages().iter().any(|l| l.code == code) {
                continue;
            }
            println!("{:<7} {code}", code);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------ gui

fn gui_binary_name() -> &'static str {
    if cfg!(windows) {
        "transgo-gui.exe"
    } else {
        "transgo-gui"
    }
}

fn launch_gui(clip: bool, _lang: CliLang) -> Result<()> {
    let current = std::env::current_exe().map_err(|e| {
        Error::io(
            format!("无法定位当前程序路径：{e}"),
            format!("Cannot locate current executable: {e}"),
        )
    })?;
    let gui = current.with_file_name(gui_binary_name());
    if !gui.exists() {
        return Err(Error::config(
            format!(
                "未找到 GUI 可执行文件：{}（开发环境请先构建 transgo-gui）",
                gui.display()
            ),
            format!(
                "GUI executable not found: {} (build transgo-gui first in dev)",
                gui.display()
            ),
        ));
    }
    let mut command = ProcessCommand::new(&gui);
    if clip {
        command.arg("--clip");
    }
    command.spawn().map(|_| ()).map_err(|e| {
        Error::io(
            format!("启动 GUI 失败：{e}"),
            format!("Failed to launch GUI: {e}"),
        )
    })
}

// ---------------------------------------------------------------- completions

fn run_completions(shell: clap_complete::Shell, lang: CliLang) -> Result<()> {
    let mut command = localize_command(<Cli as CommandFactory>::command(), lang);
    let mut out = std::io::stdout().lock();
    clap_complete::generate(shell, &mut command, "transgo", &mut out);
    out.flush().map_err(|e| {
        Error::io(
            format!("写入补全脚本失败：{e}"),
            format!("Failed to write completion script: {e}"),
        )
    })?;
    Ok(())
}
