//! 模板表达式解析、校验与求值。
//!
//! 只支持变量、字面量、函数调用与 `:upper` / `:lower` 后缀修饰符，不支持运算、
//! 条件、循环或任意代码。所有函数均为内置纯函数或安全随机/时间。

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use hmac::{Hmac, Mac};
use md5::{Digest as _, Md5};
use sha1::Sha1;
use sha2::Sha256;

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum EvalValue {
    Str(String),
    Int(i64),
    Bool(bool),
    Float(f64),
}

impl EvalValue {
    pub fn to_string_value(&self) -> String {
        match self {
            EvalValue::Str(s) => s.clone(),
            EvalValue::Int(n) => n.to_string(),
            EvalValue::Bool(b) => b.to_string(),
            EvalValue::Float(f) => f.to_string(),
        }
    }

    pub fn as_int(&self) -> Result<i64> {
        match self {
            EvalValue::Int(n) => Ok(*n),
            EvalValue::Str(s) => s.trim().parse::<i64>().map_err(|_| {
                Error::template(
                    format!("无法将 {s:?} 转为整数"),
                    format!("Cannot convert {s:?} to an integer"),
                )
            }),
            other => Err(Error::template(
                format!("期望整数，得到 {}", other.to_string_value()),
                format!("Expected an integer, got {}", other.to_string_value()),
            )),
        }
    }

    pub fn from_toml(value: &toml::Value) -> Option<Self> {
        match value {
            toml::Value::String(s) => Some(EvalValue::Str(s.clone())),
            toml::Value::Integer(n) => Some(EvalValue::Int(*n)),
            toml::Value::Boolean(b) => Some(EvalValue::Bool(*b)),
            toml::Value::Float(f) => Some(EvalValue::Float(*f)),
            _ => None,
        }
    }

    pub fn to_json_value(&self) -> serde_json::Value {
        match self {
            EvalValue::Str(s) => serde_json::Value::String(s.clone()),
            EvalValue::Int(n) => serde_json::Value::from(*n),
            EvalValue::Bool(b) => serde_json::Value::from(*b),
            EvalValue::Float(f) => serde_json::Number::from_f64(*f)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Modifier {
    Upper,
    Lower,
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Str(String),
    Int(i64),
    Bool(bool),
    Ident(String),
    Call { name: String, args: Vec<Expr> },
    Modify { expr: Box<Expr>, modifier: Modifier },
}

#[derive(Debug, Clone, PartialEq)]
enum TemplatePart {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateString {
    parts: Vec<TemplatePart>,
}

impl TemplateString {
    pub fn parse(input: &str) -> Result<Self> {
        let chars: Vec<char> = input.chars().collect();
        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '{' && i + 1 < chars.len() && chars[i + 1] == '{' {
                if !literal.is_empty() {
                    parts.push(TemplatePart::Literal(std::mem::take(&mut literal)));
                }
                let start = i + 2;
                let mut j = start;
                let mut in_str = false;
                let mut escaped = false;
                let mut end = None;
                while j < chars.len() {
                    let c = chars[j];
                    if in_str {
                        if escaped {
                            escaped = false;
                        } else if c == '\\' {
                            escaped = true;
                        } else if c == '"' {
                            in_str = false;
                        }
                        j += 1;
                        continue;
                    }
                    if c == '"' {
                        in_str = true;
                        j += 1;
                        continue;
                    }
                    if c == '}' && j + 1 < chars.len() && chars[j + 1] == '}' {
                        end = Some(j);
                        break;
                    }
                    j += 1;
                }
                let Some(end_idx) = end else {
                    return Err(Error::template(
                        "模板占位符未闭合（缺少 }}）",
                        "Unclosed template placeholder (missing }})",
                    ));
                };
                let expr_text: String = chars[start..end_idx].iter().collect();
                if expr_text.trim().is_empty() {
                    return Err(Error::template(
                        "模板占位符内容为空",
                        "Template placeholder is empty",
                    ));
                }
                let expr = parse_expr(&expr_text)?;
                parts.push(TemplatePart::Expr(expr));
                i = end_idx + 2;
            } else {
                literal.push(chars[i]);
                i += 1;
            }
        }
        if !literal.is_empty() {
            parts.push(TemplatePart::Literal(literal));
        }
        Ok(Self { parts })
    }

    pub fn validate(&self, env: &HashSet<String>) -> Result<()> {
        for part in &self.parts {
            if let TemplatePart::Expr(expr) = part {
                validate_expr(expr, env)?;
            }
        }
        Ok(())
    }

    /// 计算结果为字符串（多段拼接）。
    pub fn eval_string(&self, vars: &indexmap::IndexMap<String, EvalValue>) -> Result<String> {
        let mut out = String::new();
        for part in &self.parts {
            match part {
                TemplatePart::Literal(s) => out.push_str(s),
                TemplatePart::Expr(expr) => {
                    out.push_str(&eval_expr(expr, vars)?.to_string_value());
                }
            }
        }
        Ok(out)
    }

    /// 若整个模板恰好是一个占位符，则保留表达式类型（供 JSON/request.vars 使用）。
    pub fn eval_typed(&self, vars: &indexmap::IndexMap<String, EvalValue>) -> Result<EvalValue> {
        if self.parts.len() == 1 {
            if let TemplatePart::Expr(expr) = &self.parts[0] {
                return eval_expr(expr, vars);
            }
        }
        self.eval_string(vars).map(EvalValue::Str)
    }

    pub fn is_literal(&self) -> Option<&str> {
        if self.parts.is_empty() {
            return Some("");
        }
        if self.parts.len() == 1 {
            if let TemplatePart::Literal(s) = &self.parts[0] {
                return Some(s);
            }
        }
        None
    }
}

// --------------------------------------------------------------- 解析器

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _marker: std::marker::PhantomData<&'a str>,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
            _marker: std::marker::PhantomData,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }

    fn parse_expr(&mut self) -> Result<Expr> {
        self.skip_ws();
        let mut expr = self.parse_primary()?;
        loop {
            self.skip_ws();
            if self.peek() == Some(':') {
                self.next();
                self.skip_ws();
                let modifier = self.parse_ident()?;
                let modifier = match modifier.as_str() {
                    "upper" => Modifier::Upper,
                    "lower" => Modifier::Lower,
                    other => {
                        return Err(Error::template(
                            format!("不支持的修饰符 :{other}（支持 :upper / :lower）"),
                            format!("Unsupported modifier :{other} (supported: :upper / :lower)"),
                        ))
                    }
                };
                expr = Expr::Modify {
                    expr: Box::new(expr),
                    modifier,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return Err(Error::template("表达式不完整", "Incomplete expression"));
        };
        if c == '"' {
            return self.parse_string_literal();
        }
        if c.is_ascii_digit() || c == '-' {
            return self.parse_int_literal();
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let ident = self.parse_ident()?;
            self.skip_ws();
            if self.peek() == Some('(') {
                self.next();
                let mut args = Vec::new();
                self.skip_ws();
                if self.peek() == Some(')') {
                    self.next();
                } else {
                    loop {
                        args.push(self.parse_expr()?);
                        self.skip_ws();
                        match self.next() {
                            Some(',') => {
                                self.skip_ws();
                                continue;
                            }
                            Some(')') => break,
                            Some(other) => {
                                return Err(Error::template(
                                    format!("函数参数之间期望 ',' 或 ')'，得到 {other:?}"),
                                    format!(
                                    "Expected ',' or ')' between function arguments, got {other:?}"
                                ),
                                ))
                            }
                            None => {
                                return Err(Error::template(
                                    "函数调用缺少右括号 )",
                                    "Missing closing parenthesis ')' in function call",
                                ))
                            }
                        }
                    }
                }
                return Ok(Expr::Call { name: ident, args });
            }
            return Ok(match ident.as_str() {
                "true" => Expr::Bool(true),
                "false" => Expr::Bool(false),
                _ => Expr::Ident(ident),
            });
        }
        Err(Error::template(
            format!("表达式出现意外字符 {c:?}"),
            format!("Unexpected character in expression: {c:?}"),
        ))
    }

    fn parse_ident(&mut self) -> Result<String> {
        self.skip_ws();
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                s.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        if s.is_empty() {
            return Err(Error::template("期望标识符", "Expected an identifier"));
        }
        if s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true) {
            return Err(Error::template(
                format!("非法标识符 {s:?}"),
                format!("Invalid identifier {s:?}"),
            ));
        }
        Ok(s)
    }

    fn parse_string_literal(&mut self) -> Result<Expr> {
        self.next(); // opening quote
        let mut out = String::new();
        let mut closed = false;
        while let Some(c) = self.next() {
            match c {
                '\\' => {
                    let Some(esc) = self.next() else {
                        return Err(Error::template(
                            "字符串字面量转义不完整",
                            "Incomplete escape sequence in string literal",
                        ));
                    };
                    match esc {
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        other => {
                            return Err(Error::template(
                                format!("不支持的转义序列 \\{other}"),
                                format!("Unsupported escape sequence \\{other}"),
                            ))
                        }
                    }
                }
                '"' => {
                    closed = true;
                    break;
                }
                other => out.push(other),
            }
        }
        if !closed {
            return Err(Error::template(
                "字符串字面量未闭合",
                "Unclosed string literal",
            ));
        }
        Ok(Expr::Str(out))
    }

    fn parse_int_literal(&mut self) -> Result<Expr> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.next();
        }
        let mut digits = 0;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.next();
                digits += 1;
            } else {
                break;
            }
        }
        if digits == 0 {
            return Err(Error::template("非法数字字面量", "Invalid numeric literal"));
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        let n = text.parse::<i64>().map_err(|_| {
            Error::template(
                format!("整数超出范围：{text}"),
                format!("Integer out of range: {text}"),
            )
        })?;
        Ok(Expr::Int(n))
    }
}

fn parse_expr(input: &str) -> Result<Expr> {
    let mut parser = Parser::new(input);
    let expr = parser.parse_expr()?;
    parser.skip_ws();
    if parser.peek().is_some() {
        let rest: String = parser.chars[parser.pos..].iter().collect();
        return Err(Error::template(
            format!("表达式末尾有多余内容：{rest:?}"),
            format!("Unexpected trailing content in expression: {rest:?}"),
        ));
    }
    Ok(expr)
}

// ------------------------------------------------------------- 校验与求值

fn validate_expr(expr: &Expr, env: &HashSet<String>) -> Result<()> {
    match expr {
        Expr::Str(_) | Expr::Int(_) | Expr::Bool(_) => Ok(()),
        Expr::Ident(name) => {
            if env.contains(name) {
                Ok(())
            } else {
                Err(Error::template(
                    format!("未知变量：{name}"),
                    format!("Unknown variable: {name}"),
                ))
            }
        }
        Expr::Call { name, args } => {
            validate_function(name, args.len())?;
            for arg in args {
                validate_expr(arg, env)?;
            }
            Ok(())
        }
        Expr::Modify { expr, .. } => validate_expr(expr, env),
    }
}

fn validate_function(name: &str, arg_count: usize) -> Result<()> {
    let expected: (usize, Option<usize>) = match name {
        "upper" | "lower" | "trim" | "md5" | "sha1" | "sha256" | "base64" | "hex" | "urlencode"
        | "int" | "str" => (1, Some(1)),
        "concat" => (1, None),
        "hmac_sha1" | "hmac_sha256" | "random_int" => (2, Some(2)),
        "timestamp" | "timestamp_ms" | "iso8601" | "uuid" => (0, Some(0)),
        other => {
            return Err(Error::template(
                format!("不支持的函数：{other}"),
                format!("Unsupported function: {other}"),
            ))
        }
    };
    if arg_count < expected.0 || matches!(expected.1, Some(max) if arg_count > max) {
        let zh = match expected.1 {
            Some(max) if max == expected.0 => {
                format!("函数 {name} 需要 {max} 个参数，实际 {arg_count} 个")
            }
            Some(max) => format!(
                "函数 {name} 需要 {}~{} 个参数，实际 {arg_count} 个",
                expected.0, max
            ),
            None => format!(
                "函数 {name} 至少需要 {} 个参数，实际 {arg_count} 个",
                expected.0
            ),
        };
        let en = match expected.1 {
            Some(max) if max == expected.0 => {
                format!("Function {name} expects {max} argument(s), got {arg_count}")
            }
            Some(max) => format!(
                "Function {name} expects {}-{} arguments, got {arg_count}",
                expected.0, max
            ),
            None => format!(
                "Function {name} expects at least {} argument(s), got {arg_count}",
                expected.0
            ),
        };
        return Err(Error::template(zh, en));
    }
    Ok(())
}

fn eval_expr(expr: &Expr, vars: &indexmap::IndexMap<String, EvalValue>) -> Result<EvalValue> {
    match expr {
        Expr::Str(s) => Ok(EvalValue::Str(s.clone())),
        Expr::Int(n) => Ok(EvalValue::Int(*n)),
        Expr::Bool(b) => Ok(EvalValue::Bool(*b)),
        Expr::Ident(name) => vars.get(name).cloned().ok_or_else(|| {
            Error::template(
                format!("未知变量：{name}"),
                format!("Unknown variable: {name}"),
            )
        }),
        Expr::Modify { expr, modifier } => {
            let value = eval_expr(expr, vars)?.to_string_value();
            Ok(EvalValue::Str(match modifier {
                Modifier::Upper => value.to_uppercase(),
                Modifier::Lower => value.to_lowercase(),
            }))
        }
        Expr::Call { name, args } => {
            validate_function(name, args.len())?;
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                values.push(eval_expr(arg, vars)?);
            }
            eval_function(name, &values)
        }
    }
}

fn eval_function(name: &str, args: &[EvalValue]) -> Result<EvalValue> {
    let to_str = |v: &EvalValue| v.to_string_value();
    match name {
        "upper" => Ok(EvalValue::Str(to_str(&args[0]).to_uppercase())),
        "lower" => Ok(EvalValue::Str(to_str(&args[0]).to_lowercase())),
        "trim" => Ok(EvalValue::Str(to_str(&args[0]).trim().to_string())),
        "concat" => Ok(EvalValue::Str(
            args.iter().map(EvalValue::to_string_value).collect(),
        )),
        "str" => Ok(EvalValue::Str(to_str(&args[0]))),
        "int" => Ok(EvalValue::Int(args[0].as_int()?)),
        "md5" => Ok(EvalValue::Str(hex::encode(Md5::digest(
            to_str(&args[0]).as_bytes(),
        )))),
        "sha1" => Ok(EvalValue::Str(hex::encode(Sha1::digest(
            to_str(&args[0]).as_bytes(),
        )))),
        "sha256" => Ok(EvalValue::Str(hex::encode(Sha256::digest(
            to_str(&args[0]).as_bytes(),
        )))),
        "hmac_sha1" => {
            let mut mac =
                Hmac::<Sha1>::new_from_slice(to_str(&args[0]).as_bytes()).map_err(|e| {
                    Error::template(
                        format!("HMAC 初始化失败：{e}"),
                        format!("Failed to initialize HMAC: {e}"),
                    )
                })?;
            mac.update(to_str(&args[1]).as_bytes());
            Ok(EvalValue::Str(hex::encode(mac.finalize().into_bytes())))
        }
        "hmac_sha256" => {
            let mut mac =
                Hmac::<Sha256>::new_from_slice(to_str(&args[0]).as_bytes()).map_err(|e| {
                    Error::template(
                        format!("HMAC 初始化失败：{e}"),
                        format!("Failed to initialize HMAC: {e}"),
                    )
                })?;
            mac.update(to_str(&args[1]).as_bytes());
            Ok(EvalValue::Str(hex::encode(mac.finalize().into_bytes())))
        }
        "base64" => Ok(EvalValue::Str(
            base64::engine::general_purpose::STANDARD.encode(to_str(&args[0]).as_bytes()),
        )),
        "hex" => Ok(EvalValue::Str(hex::encode(to_str(&args[0]).as_bytes()))),
        "urlencode" => {
            use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
            const SET: &AsciiSet = &NON_ALPHANUMERIC
                .remove(b'-')
                .remove(b'.')
                .remove(b'_')
                .remove(b'~');
            Ok(EvalValue::Str(
                utf8_percent_encode(&to_str(&args[0]), SET).to_string(),
            ))
        }
        "timestamp" => Ok(EvalValue::Int(now_secs()?)),
        "timestamp_ms" => Ok(EvalValue::Int(now_millis()?)),
        "iso8601" => Ok(EvalValue::Str(format_rfc3339(now_secs()?))),
        "uuid" => Ok(EvalValue::Str(uuid::Uuid::new_v4().to_string())),
        "random_int" => {
            let min = args[0].as_int()?;
            let max = args[1].as_int()?;
            if min > max {
                return Err(Error::template(
                    format!("random_int 范围非法：{min} > {max}"),
                    format!("Invalid random_int range: {min} > {max}"),
                ));
            }
            let span = (max as i128 - min as i128 + 1) as u128;
            let offset = fastrand::u128(..span);
            Ok(EvalValue::Int((min as i128 + offset as i128) as i64))
        }
        other => Err(Error::template(
            format!("不支持的函数：{other}"),
            format!("Unsupported function: {other}"),
        )),
    }
}

fn now_secs() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .map_err(|e| {
            Error::template(
                format!("系统时间异常：{e}"),
                format!("System time error: {e}"),
            )
        })
}

fn now_millis() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .map_err(|e| {
            Error::template(
                format!("系统时间异常：{e}"),
                format!("System time error: {e}"),
            )
        })
}

/// 将 Unix 秒格式化为 UTC RFC 3339（`YYYY-MM-DDTHH:MM:SSZ`）。
fn format_rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Howard Hinnant 的 civil_from_days 算法（days since 1970-01-01）。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use indexmap::IndexMap;

    fn vars(pairs: &[(&str, EvalValue)]) -> IndexMap<String, EvalValue> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn parser_and_typed_eval() {
        let t = TemplateString::parse("hello {{ name }}!").unwrap();
        let v = vars(&[("name", EvalValue::Str("世界".into()))]);
        assert_eq!(t.eval_string(&v).unwrap(), "hello 世界!");
        assert_eq!(
            t.eval_typed(&v).unwrap(),
            EvalValue::Str("hello 世界!".into())
        );

        let typed = TemplateString::parse("{{ random_int(1, 3) }}").unwrap();
        let out = typed.eval_typed(&vars(&[])).unwrap();
        match out {
            EvalValue::Int(n) => assert!((1..=3).contains(&n)),
            other => panic!("expected int, got {other:?}"),
        }

        let modified = TemplateString::parse("{{ to:upper }}").unwrap();
        let v = vars(&[("to", EvalValue::Str("zh-hans".into()))]);
        assert_eq!(modified.eval_string(&v).unwrap(), "ZH-HANS");
    }

    #[test]
    fn functions_match_known_vectors() {
        let v = vars(&[("s", EvalValue::Str("hello".into()))]);
        let get = |expr: &str| {
            TemplateString::parse(expr)
                .unwrap()
                .eval_string(&v)
                .unwrap()
        };
        assert_eq!(get("{{ md5(s) }}"), "5d41402abc4b2a76b9719d911017c592");
        assert_eq!(
            get("{{ sha1(s) }}"),
            "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d"
        );
        assert_eq!(
            get("{{ sha256(\"abc\") }}"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(get("{{ base64(s) }}"), "aGVsbG8=");
        assert_eq!(get("{{ hex(s) }}"), "68656c6c6f");
        assert_eq!(get("{{ urlencode(\"a b\") }}"), "a%20b");
        assert_eq!(get("{{ concat(s, \" \", 42) }}"), "hello 42");
        assert_eq!(get("{{ int(\"42\") }}"), "42");
        assert_eq!(get("{{ str(true) }}"), "true");
        assert_eq!(get("{{ upper(s) }}"), "HELLO");
    }

    #[test]
    fn hmac_and_time_helpers() {
        let v = vars(&[
            ("key", EvalValue::Str("key".into())),
            (
                "msg",
                EvalValue::Str("The quick brown fox jumps over the lazy dog".into()),
            ),
        ]);
        let mac = TemplateString::parse("{{ hmac_sha256(key, msg) }}")
            .unwrap()
            .eval_string(&v)
            .unwrap();
        assert_eq!(
            mac,
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        let ts = TemplateString::parse("{{ timestamp() }}")
            .unwrap()
            .eval_typed(&v)
            .unwrap();
        assert!(matches!(ts, EvalValue::Int(n) if n > 1_700_000_000));
        let iso = TemplateString::parse("{{ iso8601() }}")
            .unwrap()
            .eval_string(&v)
            .unwrap();
        assert!(
            iso.ends_with('Z') && iso.len() == 20,
            "unexpected iso {iso}"
        );
        let uuid = TemplateString::parse("{{ uuid() }}")
            .unwrap()
            .eval_string(&v)
            .unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(format_rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(format_rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn validation_rejects_bad_templates() {
        let env: HashSet<String> = ["text", "to"].into_iter().map(String::from).collect();
        assert!(TemplateString::parse("{{ text }}")
            .unwrap()
            .validate(&env)
            .is_ok());
        assert!(TemplateString::parse("{{ unknown }}")
            .unwrap()
            .validate(&env)
            .is_err());
        assert!(TemplateString::parse("{{ nope(text) }}")
            .unwrap()
            .validate(&env)
            .is_err());
        assert!(TemplateString::parse("{{ md5() }}")
            .unwrap()
            .validate(&env)
            .is_err());
        assert!(TemplateString::parse("{{ md5(text, to) }}")
            .unwrap()
            .validate(&env)
            .is_err());
        assert!(TemplateString::parse("{{ text:bogus }}").is_err());
        assert!(TemplateString::parse("{{ text").is_err());
        assert!(TemplateString::parse("{{  }}").is_err());
        assert!(TemplateString::parse("{{ text + to }}").is_err());
        let lit = TemplateString::parse("plain text").unwrap();
        assert_eq!(lit.is_literal(), Some("plain text"));
        let empty = TemplateString::parse("").unwrap();
        assert_eq!(empty.is_literal(), Some(""));
    }
}
