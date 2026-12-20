//! `transgo config` 子命令实现。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use clap::Subcommand;
use transgo_core::config::{self, Config};
use transgo_core::error::{Error, Result};
use transgo_core::template::{resolve_template, ParamKind};

use crate::i18n::{config_template, tr, CliLang};

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// 生成带注释的模板配置
    Init {
        /// 覆盖已存在的配置文件
        #[arg(long)]
        force: bool,
    },
    /// 打印配置文件路径
    Path,
    /// 列出配置文件中已配置的项
    List,
    /// 读取单个配置项
    Get { key: String },
    /// 写入单个配置项
    Set { key: String, value: String },
    /// 清除单个配置项
    Unset { key: String },
    /// 用 $EDITOR 打开配置文件
    Edit,
}

pub fn run(command: ConfigCommand, lang: CliLang) -> Result<()> {
    match command {
        ConfigCommand::Init { force } => run_init(force, lang),
        ConfigCommand::Path => {
            let path = config::config_path()?;
            println!("{}", path.display());
            Ok(())
        }
        ConfigCommand::List => run_list(lang),
        ConfigCommand::Get { key } => run_get(&key, lang),
        ConfigCommand::Set { key, value } => run_set(&key, &value, lang),
        ConfigCommand::Unset { key } => run_unset(&key, lang),
        ConfigCommand::Edit => run_edit(lang),
    }
}

fn run_init(force: bool, lang: CliLang) -> Result<()> {
    let path = config::config_path()?;
    if path.exists() && !force {
        return Err(Error::config(
            format!(
                "配置文件已存在：{}（如需覆盖请使用 --force）",
                path.display()
            ),
            format!(
                "Config file already exists: {} (use --force to overwrite)",
                path.display()
            ),
        ));
    }
    write_new_file(&path, config_template(lang).as_bytes())?;
    println!(
        "{} {}",
        tr(lang, "已生成配置模板：", "Created config template:"),
        path.display()
    );
    Ok(())
}

fn run_list(lang: CliLang) -> Result<()> {
    let cfg = Config::load()?;
    let mut rows = Vec::new();
    flatten_config(&cfg, &mut rows);
    if rows.is_empty() {
        println!(
            "{}",
            tr(lang, "（没有已配置项）", "(no configured entries)")
        );
        return Ok(());
    }
    for (key, value) in rows {
        let masked = if is_secret_path(&cfg, &key) {
            "\"***\"".to_string()
        } else {
            display_toml_value(&value)
        };
        println!("{key} = {masked}");
    }
    Ok(())
}

fn run_get(key: &str, _lang: CliLang) -> Result<()> {
    let cfg = Config::load()?;
    let value = get_config_value(&cfg, key)?.ok_or_else(|| {
        Error::config(
            format!("配置项不存在：{key}"),
            format!("Config entry does not exist: {key}"),
        )
    })?;
    if is_secret_path(&cfg, key) {
        println!("\"***\"");
    } else {
        println!("{}", display_toml_value(&value));
    }
    Ok(())
}

fn run_set(key: &str, value: &str, _lang: CliLang) -> Result<()> {
    let mut cfg = Config::load()?;
    set_config_value(&mut cfg, key, value)?;
    cfg.save()?;
    Ok(())
}

fn run_unset(key: &str, _lang: CliLang) -> Result<()> {
    let mut cfg = Config::load()?;
    let removed = unset_config_value(&mut cfg, key)?;
    if !removed {
        return Err(Error::config(
            format!("配置项不存在：{key}"),
            format!("Config entry does not exist: {key}"),
        ));
    }
    cfg.save()?;
    Ok(())
}

fn run_edit(lang: CliLang) -> Result<()> {
    let path = config::config_path()?;
    if !path.exists() {
        write_new_file(&path, config_template(lang).as_bytes())?;
    }
    let editor = std::env::var("EDITOR").unwrap_or_else(|_| {
        if cfg!(windows) {
            "notepad".to_string()
        } else {
            "vi".to_string()
        }
    });
    let mut parts = editor.split_whitespace();
    let Some(program) = parts.next() else {
        return Err(Error::config("EDITOR 为空", "EDITOR is empty"));
    };
    let status = Command::new(program)
        .args(parts)
        .arg(&path)
        .status()
        .map_err(|e| {
            Error::io(
                format!("启动编辑器 {program} 失败：{e}"),
                format!("Failed to launch editor {program}: {e}"),
            )
        })?;
    if !status.success() {
        let code = status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".into());
        return Err(Error::io(
            format!("编辑器退出状态异常：{code}"),
            format!("Editor exited with an abnormal status: {code}"),
        ));
    }
    // 编辑后校验，但绝不覆盖用户的文件
    Config::load_from(&path)?;
    Ok(())
}

fn write_new_file(path: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = fs::DirBuilder::new();
                builder.recursive(true).mode(0o700);
                builder.create(parent)?;
            }
            #[cfg(not(unix))]
            {
                fs::create_dir_all(parent)?;
            }
        }
    }
    fs::write(path, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

// ------------------------------------------------------------ 配置项访问

fn config_to_value(cfg: &Config) -> Result<toml::Value> {
    toml::Value::try_from(cfg).map_err(|e| {
        Error::config(
            format!("序列化配置失败：{e}"),
            format!("Failed to serialize config: {e}"),
        )
    })
}

fn flatten_config(cfg: &Config, out: &mut Vec<(String, toml::Value)>) {
    let Ok(value) = config_to_value(cfg) else {
        return;
    };
    let mut prefix = String::new();
    flatten_value(&value, &mut prefix, out);
}

fn flatten_value(value: &toml::Value, prefix: &mut String, out: &mut Vec<(String, toml::Value)>) {
    if let Some(table) = value.as_table() {
        for (k, v) in table {
            let old_len = prefix.len();
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(k);
            // 模板内容较复杂，列表中只展示条目名与占位
            if prefix.starts_with("templates.") && prefix.matches('.').count() == 1 {
                out.push((
                    prefix.clone(),
                    toml::Value::String("(template)".to_string()),
                ));
            } else if v.is_table() {
                flatten_value(v, prefix, out);
            } else {
                out.push((prefix.clone(), v.clone()));
            }
            prefix.truncate(old_len);
        }
    }
}

fn get_config_value(cfg: &Config, key: &str) -> Result<Option<toml::Value>> {
    let root = config_to_value(cfg)?;
    let mut current = &root;
    for segment in key.split('.') {
        if segment.is_empty() {
            return Err(Error::config(
                format!("配置路径非法：{key}"),
                format!("Invalid config path: {key}"),
            ));
        }
        let Some(next) = current.get(segment) else {
            return Ok(None);
        };
        current = next;
    }
    Ok(Some(current.clone()))
}

fn is_secret_path(cfg: &Config, key: &str) -> bool {
    let segments: Vec<&str> = key.split('.').collect();
    if segments.len() == 4 && segments[0] == "engines" && segments[2] == "params" {
        let engine_id = segments[1];
        let param = segments[3];
        if let Some(engine) = cfg.engines.get(engine_id) {
            if let Ok(template) = resolve_template(&engine.template, &cfg.templates) {
                if let Some(spec) = template.params.get(param) {
                    return spec.kind == ParamKind::Secret;
                }
            }
        }
        let lower = param.to_ascii_lowercase();
        return lower.contains("key")
            || lower.contains("secret")
            || lower.contains("token")
            || lower.contains("password");
    }
    false
}

fn display_toml_value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => quote_string(s),
        toml::Value::Integer(n) => n.to_string(),
        toml::Value::Float(f) => {
            let s = f.to_string();
            if s.contains('.') || s.contains('e') || s.contains('E') {
                s
            } else {
                format!("{s}.0")
            }
        }
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Datetime(dt) => dt.to_string(),
        toml::Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(display_toml_value).collect();
            format!("[{}]", inner.join(", "))
        }
        toml::Value::Table(_) => "<table>".to_string(),
    }
}

fn quote_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn parse_bool(key: &str, value: &str) -> Result<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(Error::config(
            format!("配置项 {key} 需要布尔值 true / false，当前为 {value:?}"),
            format!("Config entry {key} requires a boolean true / false, got {value:?}"),
        )),
    }
}

fn parse_u32(key: &str, value: &str) -> Result<u32> {
    value.trim().parse::<u32>().map_err(|_| {
        Error::config(
            format!("配置项 {key} 需要非负整数，当前为 {value:?}"),
            format!("Config entry {key} requires a non-negative integer, got {value:?}"),
        )
    })
}

fn parse_u64(key: &str, value: &str) -> Result<u64> {
    value.trim().parse::<u64>().map_err(|_| {
        Error::config(
            format!("配置项 {key} 需要非负整数，当前为 {value:?}"),
            format!("Config entry {key} requires a non-negative integer, got {value:?}"),
        )
    })
}

fn parse_f64(key: &str, value: &str) -> Result<f64> {
    value.trim().parse::<f64>().map_err(|_| {
        Error::config(
            format!("配置项 {key} 需要数字，当前为 {value:?}"),
            format!("Config entry {key} requires a number, got {value:?}"),
        )
    })
}

fn parse_engine_param(
    cfg: &Config,
    engine_id: &str,
    param: &str,
    raw: &str,
) -> Result<toml::Value> {
    let Some(engine) = cfg.engines.get(engine_id) else {
        return Err(Error::config(
            format!("引擎不存在：{engine_id}（请先设置 engines.{engine_id}.template）"),
            format!("Engine does not exist: {engine_id} (set engines.{engine_id}.template first)"),
        ));
    };
    let template = resolve_template(&engine.template, &cfg.templates)?;
    let Some(spec) = template.params.get(param) else {
        return Err(Error::config(
            format!("模板 {} 未声明参数 {param}", template.id()),
            format!(
                "Template {} does not declare parameter {param}",
                template.id()
            ),
        ));
    };
    let value = match spec.kind {
        ParamKind::Text | ParamKind::Secret => toml::Value::String(raw.to_string()),
        ParamKind::Select => {
            if !spec.options.iter().any(|o| o == raw) {
                return Err(Error::config(
                    format!("参数 {param} 可选值为 {:?}，当前为 {raw:?}", spec.options),
                    format!(
                        "Parameter {param} options are {:?}, got {raw:?}",
                        spec.options
                    ),
                ));
            }
            toml::Value::String(raw.to_string())
        }
        ParamKind::Bool => toml::Value::Boolean(parse_bool(param, raw)?),
        ParamKind::Number => {
            if let Ok(n) = raw.trim().parse::<i64>() {
                toml::Value::Integer(n)
            } else if let Ok(f) = raw.trim().parse::<f64>() {
                toml::Value::Float(f)
            } else {
                return Err(Error::config(
                    format!("参数 {param} 需要数字，当前为 {raw:?}"),
                    format!("Parameter {param} requires a number, got {raw:?}"),
                ));
            }
        }
    };
    Ok(value)
}

fn set_config_value(cfg: &mut Config, key: &str, value: &str) -> Result<()> {
    let segments: Vec<&str> = key.split('.').collect();
    if segments.iter().any(|s| s.is_empty()) {
        return Err(Error::config(
            format!("配置路径非法：{key}"),
            format!("Invalid config path: {key}"),
        ));
    }
    match segments.as_slice() {
        ["general", "default_engine"] => {
            cfg.general.default_engine = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            };
        }
        ["general", "target_lang"] => cfg.general.target_lang = Some(value.to_string()),
        ["general", "default_lang"] => cfg.general.default_lang = Some(value.to_string()),
        ["general", "timeout_secs"] => cfg.general.timeout_secs = Some(parse_u64(key, value)?),
        ["ui", "lang"] => cfg.ui.lang = Some(value.to_string()),
        ["ui", "theme"] => cfg.ui.theme = Some(value.to_string()),
        ["ui", "result_card_height"] => cfg.ui.result_card_height = Some(parse_u32(key, value)?),
        ["ui", "font", "source"] => {
            let source: config::FontSource = toml::from_str(&format!("v = {value:?}"))
                .ok()
                .and_then(|table: toml::Table| table.get("v").cloned())
                .and_then(|v| v.try_into().ok())
                .ok_or_else(|| {
                    Error::config(
                        format!("字体来源非法：{value:?}（auto/custom/embedded）"),
                        format!("Invalid font source: {value:?} (auto/custom/embedded)"),
                    )
                })?;
            cfg.ui.font.source = Some(source);
        }
        ["ui", "font", "path"] => {
            cfg.ui.font.path = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        }
        ["ui", "font", "scale"] => cfg.ui.font.scale = Some(parse_u32(key, value)?),
        ["window", "width"] => cfg.window.width = Some(parse_u32(key, value)?),
        ["window", "height"] => cfg.window.height = Some(parse_u32(key, value)?),
        ["window", "zoom"] => cfg.window.zoom = Some(parse_f64(key, value)?),
        ["window", "remember_size"] => cfg.window.remember_size = Some(parse_bool(key, value)?),
        ["window", "always_on_top"] => cfg.window.always_on_top = Some(parse_bool(key, value)?),
        ["hotkeys", "enabled"] => cfg.hotkeys.enabled = Some(parse_bool(key, value)?),
        ["hotkeys", "summon"] => cfg.hotkeys.summon = Some(value.to_string()),
        ["hotkeys", "paste"] => cfg.hotkeys.paste = Some(value.to_string()),
        ["hotkeys", "toggle_close"] => cfg.hotkeys.toggle_close = Some(parse_bool(key, value)?),
        ["hotkeys", "focus_existing"] => cfg.hotkeys.focus_existing = Some(parse_bool(key, value)?),
        ["tray", "close_to_tray"] => cfg.tray.close_to_tray = Some(parse_bool(key, value)?),
        ["tray", "launch_at_startup"] => cfg.tray.launch_at_startup = Some(parse_bool(key, value)?),
        ["history", "enabled"] => cfg.history.enabled = Some(parse_bool(key, value)?),
        ["history", "max_entries"] => cfg.history.max_entries = Some(parse_u32(key, value)?),
        ["history", "retention_days"] => cfg.history.retention_days = Some(parse_u32(key, value)?),
        ["engines", id, "template"] => {
            if value.trim().is_empty() {
                return Err(Error::config(
                    "引擎 template 不能为空",
                    "Engine template cannot be empty",
                ));
            }
            let engine = cfg.engines.entry((*id).to_string()).or_default();
            engine.template = value.to_string();
        }
        ["engines", id, "name"] => {
            let engine = cfg.engines.get_mut(*id).ok_or_else(|| {
                Error::config(
                    format!("引擎不存在：{id}（请先设置 engines.{id}.template）"),
                    format!("Engine does not exist: {id} (set engines.{id}.template first)"),
                )
            })?;
            engine.name = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            };
        }
        ["engines", id, "params", param] => {
            let parsed = parse_engine_param(cfg, id, param, value)?;
            cfg.engines
                .get_mut(*id)
                .expect("engine checked")
                .params
                .insert((*param).to_string(), parsed);
        }
        ["templates", ..] => {
            return Err(Error::config(
                "自定义模板是复合 TOML 结构，请使用 config edit 或 GUI 设置页编辑",
                "Custom templates are nested TOML tables; use config edit or the GUI Settings page",
            ));
        }
        _ => {
            return Err(Error::config(
                format!("未知或不支持写入的配置项：{key}"),
                format!("Unknown or unsupported config entry to set: {key}"),
            ))
        }
    }
    cfg.validate()?;
    Ok(())
}

fn unset_config_value(cfg: &mut Config, key: &str) -> Result<bool> {
    let segments: Vec<&str> = key.split('.').collect();
    if segments.iter().any(|s| s.is_empty()) {
        return Err(Error::config(
            format!("配置路径非法：{key}"),
            format!("Invalid config path: {key}"),
        ));
    }
    let removed = match segments.as_slice() {
        ["general", "default_engine"] => cfg.general.default_engine.take().is_some(),
        ["general", "target_lang"] => cfg.general.target_lang.take().is_some(),
        ["general", "default_lang"] => cfg.general.default_lang.take().is_some(),
        ["general", "timeout_secs"] => cfg.general.timeout_secs.take().is_some(),
        ["ui", "lang"] => cfg.ui.lang.take().is_some(),
        ["ui", "theme"] => cfg.ui.theme.take().is_some(),
        ["ui", "result_card_height"] => cfg.ui.result_card_height.take().is_some(),
        ["ui", "font", "source"] => cfg.ui.font.source.take().is_some(),
        ["ui", "font", "path"] => cfg.ui.font.path.take().is_some(),
        ["ui", "font", "scale"] => cfg.ui.font.scale.take().is_some(),
        ["window", "width"] => cfg.window.width.take().is_some(),
        ["window", "height"] => cfg.window.height.take().is_some(),
        ["window", "zoom"] => cfg.window.zoom.take().is_some(),
        ["window", "remember_size"] => cfg.window.remember_size.take().is_some(),
        ["window", "always_on_top"] => cfg.window.always_on_top.take().is_some(),
        ["hotkeys", "enabled"] => cfg.hotkeys.enabled.take().is_some(),
        ["hotkeys", "summon"] => cfg.hotkeys.summon.take().is_some(),
        ["hotkeys", "paste"] => cfg.hotkeys.paste.take().is_some(),
        ["hotkeys", "toggle_close"] => cfg.hotkeys.toggle_close.take().is_some(),
        ["hotkeys", "focus_existing"] => cfg.hotkeys.focus_existing.take().is_some(),
        ["tray", "close_to_tray"] => cfg.tray.close_to_tray.take().is_some(),
        ["tray", "launch_at_startup"] => cfg.tray.launch_at_startup.take().is_some(),
        ["history", "enabled"] => cfg.history.enabled.take().is_some(),
        ["history", "max_entries"] => cfg.history.max_entries.take().is_some(),
        ["history", "retention_days"] => cfg.history.retention_days.take().is_some(),
        ["engines", id] => cfg.engines.shift_remove(*id).is_some(),
        ["engines", id, "template"] => {
            // 不支持把 template 清空留下无效引擎；按“删除整个引擎实例”处理
            cfg.engines.shift_remove(*id).is_some()
        }
        ["engines", id, "name"] => cfg
            .engines
            .get_mut(*id)
            .map(|e| e.name.take().is_some())
            .unwrap_or(false),
        ["engines", id, "params"] => cfg
            .engines
            .get_mut(*id)
            .map(|e| {
                let had = !e.params.is_empty();
                e.params.clear();
                had
            })
            .unwrap_or(false),
        ["engines", id, "params", param] => cfg
            .engines
            .get_mut(*id)
            .map(|e| e.params.shift_remove(*param).is_some())
            .unwrap_or(false),
        ["templates", id] => cfg.templates.shift_remove(*id).is_some(),
        ["templates", ..] => {
            return Err(Error::config(
                "请使用 config edit 或在 GUI 中编辑自定义模板",
                "Use config edit or the GUI to edit custom templates",
            ));
        }
        _ => {
            return Err(Error::config(
                format!("未知或不支持清除的配置项：{key}"),
                format!("Unknown or unsupported config entry to unset: {key}"),
            ))
        }
    };
    if removed {
        cfg.validate()?;
    }
    Ok(removed)
}

/// 供测试或未来 GUI 复用的路径辅助，避免重复分配。
#[allow(dead_code)]
pub fn resolve_path_for_display() -> Result<PathBuf> {
    config::config_path()
}
