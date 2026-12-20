//! 声明式 Provider 模板：解析、校验、请求构造与响应处理。

pub mod expr;

use std::collections::HashSet;

use indexmap::IndexMap;
use serde::Deserialize;

use crate::config::is_valid_engine_id;
use crate::error::{Error, Result};
use crate::lang;
use crate::transport::{HttpBody, HttpRequest, HttpResponse};

pub use expr::{EvalValue, TemplateString};

const RESERVED_VARS: &[&str] = &[
    "text",
    "instruction",
    "from",
    "to",
    "source_code",
    "target_code",
];

const BUILTIN_TEMPLATES: &[(&str, &str)] = &[
    ("openai", include_str!("../../templates/openai.toml")),
    ("baidu", include_str!("../../templates/baidu.toml")),
    ("baidu-llm", include_str!("../../templates/baidu-llm.toml")),
    ("mymemory", include_str!("../../templates/mymemory.toml")),
];

pub fn builtin_ids() -> Vec<&'static str> {
    BUILTIN_TEMPLATES.iter().map(|(id, _)| *id).collect()
}

pub fn builtin_source(id: &str) -> Option<&'static str> {
    BUILTIN_TEMPLATES
        .iter()
        .find(|(tid, _)| *tid == id)
        .map(|(_, src)| *src)
}

/// 解析模板：优先使用用户 `[templates.<id>]`，否则使用内置模板。
pub fn resolve_template(
    id: &str,
    custom_templates: &IndexMap<String, toml::Value>,
) -> Result<ProviderTemplate> {
    if let Some(value) = custom_templates.get(id) {
        let mut value = value.clone();
        if let Some(table) = value.as_table_mut() {
            table
                .entry("id".to_string())
                .or_insert_with(|| toml::Value::String(id.to_string()));
        }
        return ProviderTemplate::from_toml_value(Some(id), &value);
    }
    if let Some(src) = builtin_source(id) {
        return ProviderTemplate::parse_str(Some(id), src);
    }
    Err(Error::config(
        format!("引用了不存在的模板：{id:?}"),
        format!("Referenced template does not exist: {id:?}"),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ParamKind {
    #[default]
    Text,
    Secret,
    Select,
    Bool,
    Number,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ParamSpec {
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub kind: ParamKind,
    pub required: bool,
    pub default: Option<toml::Value>,
    pub options: Vec<String>,
    pub placeholder: Option<String>,
}

impl Default for ParamSpec {
    fn default() -> Self {
        Self {
            label: None,
            kind: ParamKind::Text,
            required: false,
            default: None,
            options: Vec::new(),
            placeholder: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RequestSpec {
    pub method: String,
    pub url: String,
    pub headers: IndexMap<String, String>,
    pub query: IndexMap<String, String>,
    pub json: Option<toml::Value>,
    pub form: Option<IndexMap<String, String>>,
    pub raw: Option<String>,
    pub content_type: Option<String>,
    pub vars: IndexMap<String, toml::Value>,
}

impl Default for RequestSpec {
    fn default() -> Self {
        Self {
            method: "POST".to_string(),
            url: String::new(),
            headers: IndexMap::new(),
            query: IndexMap::new(),
            json: None,
            form: None,
            raw: None,
            content_type: None,
            vars: IndexMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupOp {
    Trim,
    StripOuterQuotes,
    StripSeparatorLines,
    UnescapeHtml,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ResponseSpec {
    pub text: String,
    pub detected: Option<String>,
    pub alternatives: Option<String>,
    pub error_message: Option<String>,
    pub error_code: Option<String>,
    pub success_codes: Vec<String>,
    pub cleanup: Vec<CleanupOp>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProviderTemplate {
    pub schema: Option<u32>,
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub signup: Option<String>,
    #[serde(default)]
    pub quota: Option<String>,
    #[serde(default)]
    pub supports_instruction: bool,
    #[serde(default)]
    pub allowed_languages: Option<Vec<String>>,
    #[serde(default)]
    pub language_map: IndexMap<String, String>,
    #[serde(default)]
    pub params: IndexMap<String, ParamSpec>,
    pub request: RequestSpec,
    pub response: ResponseSpec,
}

impl ProviderTemplate {
    pub fn parse_str(id_hint: Option<&str>, raw: &str) -> Result<Self> {
        let mut template: ProviderTemplate = toml::from_str(raw).map_err(|err| {
            Error::template(
                format!("解析模板 TOML 失败：{err}"),
                format!("Failed to parse template TOML: {err}"),
            )
        })?;
        template.normalize_and_validate(id_hint)?;
        Ok(template)
    }

    pub fn from_toml_value(id_hint: Option<&str>, value: &toml::Value) -> Result<Self> {
        let mut template: ProviderTemplate = value.clone().try_into().map_err(|err| {
            Error::template(
                format!("解析模板字段失败：{err}"),
                format!("Failed to parse template fields: {err}"),
            )
        })?;
        template.normalize_and_validate(id_hint)?;
        Ok(template)
    }

    pub fn id(&self) -> &str {
        self.id.as_deref().unwrap_or("")
    }

    fn normalize_and_validate(&mut self, id_hint: Option<&str>) -> Result<()> {
        if self.schema != Some(1) {
            return Err(Error::template(
                "模板 schema 必须为 1",
                "Template schema must be 1",
            ));
        }
        match (&self.id, id_hint) {
            (None, None) => return Err(Error::template("模板缺少 id", "Template is missing id")),
            (None, Some(hint)) => self.id = Some(hint.to_string()),
            (Some(id), Some(hint)) if id != hint => {
                return Err(Error::template(
                    format!("模板 id {id:?} 与外层表键 {hint:?} 不一致"),
                    format!("Template id {id:?} does not match outer table key {hint:?}"),
                ))
            }
            _ => {}
        }
        let id = self.id.clone().unwrap_or_default();
        if !is_valid_engine_id(&id) {
            return Err(Error::template(
                format!("模板 id 非法：{id:?}（需匹配 [a-z0-9][a-z0-9_-]*）"),
                format!("Invalid template id {id:?} (must match [a-z0-9][a-z0-9_-]*)"),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(Error::template(
                "模板 name 不能为空",
                "Template name cannot be empty",
            ));
        }

        // language_map 键规范化
        let mut normalized_map = IndexMap::new();
        for (key, value) in std::mem::take(&mut self.language_map) {
            let Some(norm_key) = lang::normalize(&key) else {
                return Err(Error::template(
                    format!("language_map 含非法语种代码：{key:?}"),
                    format!("language_map contains an invalid language code: {key:?}"),
                ));
            };
            if value.trim().is_empty() {
                return Err(Error::template(
                    format!("language_map.{norm_key} 的提供方代码不能为空"),
                    format!("Provider code for language_map.{norm_key} cannot be empty"),
                ));
            }
            if normalized_map.insert(norm_key.clone(), value).is_some() {
                return Err(Error::template(
                    format!("language_map 存在重复语种：{norm_key}"),
                    format!("language_map contains a duplicate language: {norm_key}"),
                ));
            }
        }
        self.language_map = normalized_map;

        // allowed_languages 规范化
        if let Some(allowed) = self.allowed_languages.take() {
            let mut normalized = Vec::new();
            for code in allowed {
                let Some(norm) = lang::normalize(&code) else {
                    return Err(Error::template(
                        format!("allowed_languages 含非法语种代码：{code:?}"),
                        format!("allowed_languages contains an invalid language code: {code:?}"),
                    ));
                };
                if norm == "auto" {
                    return Err(Error::template(
                        "allowed_languages 不能包含 auto",
                        "allowed_languages cannot contain auto",
                    ));
                }
                if !normalized.contains(&norm) {
                    normalized.push(norm);
                }
            }
            self.allowed_languages = Some(normalized);
        }

        // params
        for (name, spec) in &self.params {
            validate_identifier(name, "参数名", "parameter name")?;
            if RESERVED_VARS.contains(&name.as_str()) {
                return Err(Error::template(
                    format!("参数名 {name:?} 与保留变量冲突"),
                    format!("Parameter name {name:?} conflicts with a reserved variable"),
                ));
            }
            match spec.kind {
                ParamKind::Select => {
                    if spec.options.is_empty() {
                        return Err(Error::template(
                            format!("参数 {name:?} 类型为 select 但缺少 options"),
                            format!("Parameter {name:?} has type select but no options"),
                        ));
                    }
                    if let Some(default) = &spec.default {
                        let Some(s) = default.as_str() else {
                            return Err(Error::template(
                                format!("参数 {name:?} 的 default 必须是字符串"),
                                format!("Default for parameter {name:?} must be a string"),
                            ));
                        };
                        if !spec.options.iter().any(|o| o == s) {
                            return Err(Error::template(
                                format!("参数 {name:?} 的 default {s:?} 不在 options 中"),
                                format!("Default {s:?} for parameter {name:?} is not in options"),
                            ));
                        }
                    }
                }
                ParamKind::Text | ParamKind::Secret => {
                    if let Some(default) = &spec.default {
                        if !matches!(default, toml::Value::String(_)) {
                            return Err(Error::template(
                                format!("参数 {name:?} 的 default 必须是字符串"),
                                format!("Default for parameter {name:?} must be a string"),
                            ));
                        }
                    }
                }
                ParamKind::Bool => {
                    if let Some(default) = &spec.default {
                        if !matches!(default, toml::Value::Boolean(_)) {
                            return Err(Error::template(
                                format!("参数 {name:?} 的 default 必须是布尔值"),
                                format!("Default for parameter {name:?} must be a boolean"),
                            ));
                        }
                    }
                }
                ParamKind::Number => {
                    if let Some(default) = &spec.default {
                        if !matches!(default, toml::Value::Integer(_) | toml::Value::Float(_)) {
                            return Err(Error::template(
                                format!("参数 {name:?} 的 default 必须是数字"),
                                format!("Default for parameter {name:?} must be a number"),
                            ));
                        }
                    }
                }
            }
        }

        // request 基础校验
        let method = self.request.method.trim().to_ascii_uppercase();
        if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
            return Err(Error::template(
                format!("不支持的请求方法：{:?}", self.request.method),
                format!("Unsupported request method: {:?}", self.request.method),
            ));
        }
        self.request.method = method;
        if self.request.url.trim().is_empty() {
            return Err(Error::template(
                "request.url 不能为空",
                "request.url cannot be empty",
            ));
        }
        let body_count = usize::from(self.request.json.is_some())
            + usize::from(self.request.form.is_some())
            + usize::from(self.request.raw.is_some());
        if body_count > 1 {
            return Err(Error::template(
                "request.json / request.form / request.raw 只能出现一个",
                "Only one of request.json / request.form / request.raw may be specified",
            ));
        }
        if self.request.content_type.is_some() && self.request.raw.is_none() {
            return Err(Error::template(
                "request.content_type 只能与 request.raw 一起使用",
                "request.content_type can only be used with request.raw",
            ));
        }
        for (name, _) in &self.request.headers {
            if name.trim().is_empty() || name.contains(['\r', '\n', ':']) {
                return Err(Error::template(
                    format!("非法请求头名称：{name:?}"),
                    format!("Invalid request header name: {name:?}"),
                ));
            }
        }

        // 表达式变量环境
        let mut env: HashSet<String> = RESERVED_VARS.iter().map(|s| s.to_string()).collect();
        for name in self.params.keys() {
            env.insert(name.clone());
        }
        let mut local_env = env.clone();
        for (name, value) in &self.request.vars {
            validate_identifier(name, "request.vars 变量名", "request.vars variable name")?;
            if local_env.contains(name) {
                return Err(Error::template(
                    format!("request.vars 变量名 {name:?} 与已有变量冲突"),
                    format!(
                        "request.vars variable name {name:?} conflicts with an existing variable"
                    ),
                ));
            }
            validate_vars_value(value, &local_env, name)?;
            local_env.insert(name.clone());
        }
        env = local_env;

        validate_template_field(&self.request.url, &env, "request.url")?;
        if let Ok(parsed_url) = TemplateString::parse(&self.request.url) {
            if let Some(literal) = parsed_url.is_literal() {
                if !(literal.starts_with("http://") || literal.starts_with("https://")) {
                    return Err(Error::template(
                        format!("request.url 必须使用 http:// 或 https://：{literal}"),
                        format!("request.url must use http:// or https://: {literal}"),
                    ));
                }
            }
        }
        for (key, value) in &self.request.headers {
            validate_template_field(value, &env, &format!("request.headers.{key}"))?;
        }
        for (key, value) in &self.request.query {
            validate_template_field(value, &env, &format!("request.query.{key}"))?;
        }
        if let Some(form) = &self.request.form {
            for (key, value) in form {
                validate_template_field(value, &env, &format!("request.form.{key}"))?;
            }
        }
        if let Some(raw) = &self.request.raw {
            validate_template_field(raw, &env, "request.raw")?;
        }
        if let Some(content_type) = &self.request.content_type {
            validate_template_field(content_type, &env, "request.content_type")?;
        }
        if let Some(json) = &self.request.json {
            validate_json_value(json, &env, "request.json")?;
        }

        // response
        if self.response.text.trim().is_empty() {
            return Err(Error::template(
                "response.text 路径不能为空",
                "response.text path cannot be empty",
            ));
        }
        validate_path(&self.response.text).map_err(|e| {
            Error::template(
                format!("response.text 路径非法：{}", e.zh),
                format!("Invalid response.text path: {}", e.en),
            )
        })?;
        for (field, path) in [
            ("response.detected", &self.response.detected),
            ("response.alternatives", &self.response.alternatives),
            ("response.error_message", &self.response.error_message),
            ("response.error_code", &self.response.error_code),
        ] {
            if let Some(path) = path {
                validate_path(path).map_err(|e| {
                    Error::template(
                        format!("{field} 路径非法：{}", e.zh),
                        format!("Invalid {field} path: {}", e.en),
                    )
                })?;
            }
        }
        Ok(())
    }

    pub fn allows_language(&self, from: Option<&str>, to: &str) -> bool {
        let Some(allowed) = &self.allowed_languages else {
            return true;
        };
        let to_ok = allowed.iter().any(|c| c == to);
        let from_ok = match from {
            None => true,
            Some(code) => allowed.iter().any(|c| c == code),
        };
        to_ok && from_ok
    }

    pub fn map_language(&self, code: &str) -> String {
        let key = lang::normalize(code).unwrap_or_else(|| code.to_string());
        self.language_map
            .get(&key)
            .cloned()
            .unwrap_or_else(|| key.clone())
    }

    /// 将提供方返回的语种代码反向映射为中性语种代码；映射不到时原样保留。
    pub fn reverse_language(&self, provider_code: &str) -> Option<String> {
        let trimmed = provider_code.trim();
        if trimmed.is_empty() {
            return None;
        }
        for (neutral, provider) in &self.language_map {
            if neutral != "auto" && provider.eq_ignore_ascii_case(trimmed) {
                return Some(neutral.clone());
            }
        }
        if let Some(norm) = lang::normalize(trimmed) {
            if norm == "auto" {
                return None;
            }
            return Some(norm);
        }
        Some(trimmed.to_string())
    }

    pub fn resolve_params(
        &self,
        configured: &IndexMap<String, toml::Value>,
    ) -> Result<EffectiveParams> {
        for name in configured.keys() {
            if !self.params.contains_key(name) {
                return Err(Error::config(
                    format!("模板 {} 未声明参数 {name:?}", self.id()),
                    format!("Template {} does not declare parameter {name:?}", self.id()),
                ));
            }
        }
        let mut values = IndexMap::new();
        let mut missing_required = Vec::new();
        for (name, spec) in &self.params {
            let value = if let Some(provided) = configured.get(name) {
                validate_param_value(name, spec, provided)?
            } else if let Some(default) = &spec.default {
                validate_param_value(name, spec, default)?
            } else {
                if spec.required {
                    missing_required.push(name.clone());
                }
                zero_value(spec.kind)
            };
            values.insert(name.clone(), value);
        }
        Ok(EffectiveParams {
            values,
            missing_required,
        })
    }

    pub fn build_request(
        &self,
        params: &EffectiveParams,
        input: &EngineInput<'_>,
    ) -> Result<HttpRequest> {
        let from_neutral = input.from.unwrap_or("auto");
        let to_neutral = input.to;
        let mut vars = IndexMap::new();
        vars.insert("text".to_string(), EvalValue::Str(input.text.to_string()));
        vars.insert(
            "instruction".to_string(),
            EvalValue::Str(input.instruction.unwrap_or("").to_string()),
        );
        vars.insert("from".to_string(), EvalValue::Str(from_neutral.to_string()));
        vars.insert("to".to_string(), EvalValue::Str(to_neutral.to_string()));
        vars.insert(
            "source_code".to_string(),
            EvalValue::Str(self.map_language(from_neutral)),
        );
        vars.insert(
            "target_code".to_string(),
            EvalValue::Str(self.map_language(to_neutral)),
        );
        for (name, value) in &params.values {
            vars.insert(name.clone(), value.clone());
        }

        for (name, value) in &self.request.vars {
            let evaluated = eval_vars_value(value, &vars, name)?;
            vars.insert(name.clone(), evaluated);
        }

        let url = eval_template(&self.request.url, &vars, "request.url")?;
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(Error::template(
                format!("请求 URL 必须使用 http:// 或 https://：{url}"),
                format!("Request URL must use http:// or https://: {url}"),
            ));
        }
        let mut url = url;
        for (key, value) in &self.request.query {
            let rendered = eval_template(value, &vars, &format!("request.query.{key}"))?;
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&encode_query_component(key));
            url.push('=');
            url.push_str(&encode_query_component(&rendered));
        }

        let mut headers = Vec::with_capacity(self.request.headers.len());
        for (name, value) in &self.request.headers {
            let rendered = eval_template(value, &vars, &format!("request.headers.{name}"))?;
            if rendered.contains(['\r', '\n']) {
                return Err(Error::template(
                    format!("请求头 {name} 渲染结果包含换行符"),
                    format!("Rendered request header {name} contains a newline"),
                ));
            }
            headers.push((name.clone(), rendered));
        }

        let body = if let Some(json) = &self.request.json {
            HttpBody::Json(eval_json_value(json, &vars, "request.json")?)
        } else if let Some(form) = &self.request.form {
            let mut pairs = Vec::with_capacity(form.len());
            for (key, value) in form {
                let rendered = eval_template(value, &vars, &format!("request.form.{key}"))?;
                pairs.push((key.clone(), rendered));
            }
            HttpBody::Form(pairs)
        } else if let Some(raw) = &self.request.raw {
            let content = eval_template(raw, &vars, "request.raw")?;
            let content_type = match &self.request.content_type {
                Some(ct) => Some(eval_template(ct, &vars, "request.content_type")?),
                None => None,
            };
            HttpBody::Raw {
                content,
                content_type,
            }
        } else {
            HttpBody::None
        };

        Ok(HttpRequest {
            method: self.request.method.clone(),
            url,
            headers,
            body,
        })
    }

    pub fn process_response(&self, response: &HttpResponse) -> Result<ProcessedResponse> {
        let parsed: Option<serde_json::Value> = serde_json::from_str(&response.body).ok();
        let status_ok = (200..=299).contains(&response.status);

        if !status_ok {
            return Err(self.remote_error(
                parsed.as_ref(),
                format!("HTTP {}", response.status),
                &response.body,
            ));
        }

        let Some(json) = parsed else {
            return Err(Error::remote(
                format!(
                    "{} 响应不是有效 JSON：{}",
                    self.name,
                    clip(&response.body, 200)
                ),
                format!(
                    "{} response is not valid JSON: {}",
                    self.name,
                    clip(&response.body, 200)
                ),
            ));
        };

        // 2xx 响应中也可能包含业务错误（如百度 error_code / MyMemory responseStatus）
        if let Some(code_path) = &self.response.error_code {
            if let Some(code_val) = extract_path(&json, code_path) {
                if let Some(code) = scalar_to_string(&code_val) {
                    if !code.is_empty()
                        && !self
                            .response
                            .success_codes
                            .iter()
                            .any(|ok| ok.eq_ignore_ascii_case(&code))
                    {
                        return Err(self.remote_error(Some(&json), code, &response.body));
                    }
                }
            }
        }

        let extracted = extract_path(&json, &self.response.text).ok_or_else(|| {
            Error::remote(
                format!("{} 响应中缺少字段：{}", self.name, self.response.text),
                format!(
                    "{} response is missing field: {}",
                    self.name, self.response.text
                ),
            )
        })?;
        let raw_text = match extracted {
            serde_json::Value::String(s) => s,
            serde_json::Value::Array(items) => {
                let mut parts = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        serde_json::Value::String(s) => parts.push(s),
                        serde_json::Value::Null => {}
                        _ => {
                            return Err(Error::remote(
                                format!(
                                    "{} 的字段 {} 数组元素不是字符串",
                                    self.name, self.response.text
                                ),
                                format!(
                                    "{} field {} array elements are not strings",
                                    self.name, self.response.text
                                ),
                            ))
                        }
                    }
                }
                parts.join("\n")
            }
            _ => {
                return Err(Error::remote(
                    format!(
                        "{} 的字段 {} 不是字符串或字符串数组",
                        self.name, self.response.text
                    ),
                    format!(
                        "{} field {} is not a string or array of strings",
                        self.name, self.response.text
                    ),
                ))
            }
        };
        let text = apply_cleanup(raw_text, &self.response.cleanup);
        if text.is_empty() {
            return Err(Error::remote(
                format!("{} 返回了空译文", self.name),
                format!("{} returned an empty translation", self.name),
            ));
        }

        let detected_raw = self
            .response
            .detected
            .as_ref()
            .and_then(|path| extract_path(&json, path))
            .and_then(|v| scalar_to_string(&v))
            .filter(|s| !s.trim().is_empty());
        let detected = detected_raw
            .as_deref()
            .and_then(|raw| self.reverse_language(raw));

        let alternatives = match &self.response.alternatives {
            Some(path) => match extract_path(&json, path) {
                None | Some(serde_json::Value::Null) => Vec::new(),
                Some(serde_json::Value::Array(items)) => {
                    let mut out = Vec::new();
                    for item in items {
                        match item {
                            serde_json::Value::String(s) => {
                                let cleaned = apply_cleanup(s, &self.response.cleanup);
                                if !cleaned.is_empty() && cleaned != text && !out.contains(&cleaned)
                                {
                                    out.push(cleaned);
                                }
                            }
                            serde_json::Value::Null => {}
                            _ => {
                                return Err(Error::remote(
                                    format!("{} 的字段 {path} 不是字符串数组", self.name),
                                    format!(
                                        "{} field {path} is not an array of strings",
                                        self.name
                                    ),
                                ))
                            }
                        }
                    }
                    out
                }
                Some(_) => {
                    return Err(Error::remote(
                        format!("{} 的字段 {path} 不是字符串数组", self.name),
                        format!("{} field {path} is not an array of strings", self.name),
                    ))
                }
            },
            None => Vec::new(),
        };

        Ok(ProcessedResponse {
            text,
            detected_raw,
            detected,
            alternatives,
        })
    }

    fn remote_error(
        &self,
        json: Option<&serde_json::Value>,
        fallback_code: String,
        raw_body: &str,
    ) -> Error {
        let code = self
            .response
            .error_code
            .as_ref()
            .and_then(|path| json.and_then(|j| extract_path(j, path)))
            .and_then(|v| scalar_to_string(&v))
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_code);
        let message = self
            .response
            .error_message
            .as_ref()
            .and_then(|path| json.and_then(|j| extract_path(j, path)))
            .and_then(|v| scalar_to_string(&v))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| clip(raw_body, 300));
        Error::remote(
            format!("{} 接口错误（{code}）：{message}", self.name),
            format!("{} API error ({code}): {message}", self.name),
        )
    }
}

#[derive(Debug, Clone)]
pub struct EffectiveParams {
    pub values: IndexMap<String, EvalValue>,
    pub missing_required: Vec<String>,
}

impl EffectiveParams {
    pub fn is_configured(&self) -> bool {
        self.missing_required.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct EngineInput<'a> {
    pub text: &'a str,
    pub instruction: Option<&'a str>,
    pub from: Option<&'a str>,
    pub to: &'a str,
}

#[derive(Debug, Clone)]
pub struct ProcessedResponse {
    pub text: String,
    pub detected_raw: Option<String>,
    pub detected: Option<String>,
    pub alternatives: Vec<String>,
}

// ------------------------------------------------------------------ helpers

fn validate_identifier(name: &str, what_zh: &str, what_en: &str) -> Result<()> {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c == '_' => {}
        _ => {
            return Err(Error::template(
                format!("{what_zh} {name:?} 非法（需匹配 [a-z_][a-z0-9_]*）"),
                format!("Invalid {what_en} {name:?} (must match [a-z_][a-z0-9_]*)"),
            ))
        }
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(Error::template(
            format!("{what_zh} {name:?} 非法（需匹配 [a-z_][a-z0-9_]*）"),
            format!("Invalid {what_en} {name:?} (must match [a-z_][a-z0-9_]*)"),
        ));
    }
    Ok(())
}

fn validate_param_value(name: &str, spec: &ParamSpec, value: &toml::Value) -> Result<EvalValue> {
    match spec.kind {
        ParamKind::Text | ParamKind::Secret => match value {
            toml::Value::String(s) => Ok(EvalValue::Str(s.clone())),
            _ => Err(Error::config(
                format!("参数 {name} 必须是字符串"),
                format!("Parameter {name} must be a string"),
            )),
        },
        ParamKind::Select => match value {
            toml::Value::String(s) => {
                if spec.options.iter().any(|o| o == s) {
                    Ok(EvalValue::Str(s.clone()))
                } else {
                    Err(Error::config(
                        format!("参数 {name} 的值 {s:?} 不在可选值 {:?} 中", spec.options),
                        format!(
                            "Value {s:?} for parameter {name} is not among options {:?}",
                            spec.options
                        ),
                    ))
                }
            }
            _ => Err(Error::config(
                format!("参数 {name} 必须是字符串"),
                format!("Parameter {name} must be a string"),
            )),
        },
        ParamKind::Bool => match value {
            toml::Value::Boolean(b) => Ok(EvalValue::Bool(*b)),
            _ => Err(Error::config(
                format!("参数 {name} 必须是布尔值"),
                format!("Parameter {name} must be a boolean"),
            )),
        },
        ParamKind::Number => match value {
            toml::Value::Integer(n) => Ok(EvalValue::Int(*n)),
            toml::Value::Float(f) => Ok(EvalValue::Float(*f)),
            _ => Err(Error::config(
                format!("参数 {name} 必须是数字"),
                format!("Parameter {name} must be a number"),
            )),
        },
    }
}

fn zero_value(kind: ParamKind) -> EvalValue {
    match kind {
        ParamKind::Text | ParamKind::Secret | ParamKind::Select => EvalValue::Str(String::new()),
        ParamKind::Bool => EvalValue::Bool(false),
        ParamKind::Number => EvalValue::Int(0),
    }
}

fn validate_template_field(raw: &str, env: &HashSet<String>, field: &str) -> Result<()> {
    let parsed = TemplateString::parse(raw).map_err(|e| prefix_error(field, &e))?;
    parsed.validate(env).map_err(|e| prefix_error(field, &e))?;
    Ok(())
}

fn validate_vars_value(value: &toml::Value, env: &HashSet<String>, field: &str) -> Result<()> {
    match value {
        toml::Value::String(s) => validate_template_field(s, env, field),
        toml::Value::Integer(_) | toml::Value::Boolean(_) => Ok(()),
        toml::Value::Float(_) => Ok(()),
        _ => Err(Error::template(
            format!("{field} 只支持字符串/整数/布尔/浮点值"),
            format!("{field} only supports string/integer/boolean/float values"),
        )),
    }
}

fn validate_json_value(value: &toml::Value, env: &HashSet<String>, field: &str) -> Result<()> {
    match value {
        toml::Value::String(s) => validate_template_field(s, env, field),
        toml::Value::Integer(_) | toml::Value::Float(_) | toml::Value::Boolean(_) => Ok(()),
        toml::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                validate_json_value(item, env, &format!("{field}[{i}]"))?;
            }
            Ok(())
        }
        toml::Value::Table(table) => {
            for (k, v) in table {
                validate_json_value(v, env, &format!("{field}.{k}"))?;
            }
            Ok(())
        }
        toml::Value::Datetime(_) => Err(Error::template(
            format!("{field} 不支持 TOML 日期时间值"),
            format!("{field} does not support TOML datetime values"),
        )),
    }
}

fn strip_error_prefix(err: &Error) -> (String, String) {
    match err {
        Error::Template(msg) | Error::Config(msg) => (msg.zh.clone(), msg.en.clone()),
        other => (
            other.to_string(),
            other.localized(crate::error::ErrorLang::En),
        ),
    }
}

fn prefix_error(prefix: &str, err: &Error) -> Error {
    let (zh, en) = strip_error_prefix(err);
    Error::template(format!("{prefix}: {zh}"), format!("{prefix}: {en}"))
}

fn eval_template(raw: &str, vars: &IndexMap<String, EvalValue>, field: &str) -> Result<String> {
    if !raw.contains("{{") {
        return Ok(raw.to_string());
    }
    let parsed = TemplateString::parse(raw).map_err(|e| prefix_error(field, &e))?;
    parsed
        .eval_string(vars)
        .map_err(|e| prefix_error(field, &e))
}

fn eval_vars_value(
    value: &toml::Value,
    vars: &IndexMap<String, EvalValue>,
    field: &str,
) -> Result<EvalValue> {
    match value {
        toml::Value::String(raw) => {
            let prefix = format!("request.vars.{field}");
            let parsed = TemplateString::parse(raw).map_err(|e| prefix_error(&prefix, &e))?;
            parsed
                .eval_typed(vars)
                .map_err(|e| prefix_error(&prefix, &e))
        }
        toml::Value::Integer(n) => Ok(EvalValue::Int(*n)),
        toml::Value::Float(f) => Ok(EvalValue::Float(*f)),
        toml::Value::Boolean(b) => Ok(EvalValue::Bool(*b)),
        _ => Err(Error::template(
            format!("request.vars.{field} 只支持标量值"),
            format!("request.vars.{field} only supports scalar values"),
        )),
    }
}

fn eval_json_value(
    value: &toml::Value,
    vars: &IndexMap<String, EvalValue>,
    field: &str,
) -> Result<serde_json::Value> {
    match value {
        toml::Value::String(raw) => {
            let parsed = TemplateString::parse(raw).map_err(|e| prefix_error(field, &e))?;
            let evaluated = parsed
                .eval_typed(vars)
                .map_err(|e| prefix_error(field, &e))?;
            Ok(evaluated.to_json_value())
        }
        toml::Value::Integer(n) => Ok(serde_json::Value::from(*n)),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .ok_or_else(|| {
                Error::template(
                    format!("{field} 含非法浮点数"),
                    format!("{field} contains an invalid floating-point number"),
                )
            }),
        toml::Value::Boolean(b) => Ok(serde_json::Value::from(*b)),
        toml::Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                out.push(eval_json_value(item, vars, &format!("{field}[{i}]"))?);
            }
            Ok(serde_json::Value::Array(out))
        }
        toml::Value::Table(table) => {
            let mut map = serde_json::Map::new();
            for (k, v) in table {
                map.insert(
                    k.clone(),
                    eval_json_value(v, vars, &format!("{field}.{k}"))?,
                );
            }
            Ok(serde_json::Value::Object(map))
        }
        toml::Value::Datetime(_) => Err(Error::template(
            format!("{field} 不支持 TOML 日期时间值"),
            format!("{field} does not support TOML datetime values"),
        )),
    }
}

fn encode_query_component(s: &str) -> String {
    use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
    const SET: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~');
    utf8_percent_encode(s, SET).to_string()
}

fn clip(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn scalar_to_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        // JSON 布尔值不是有效语种/错误码/文本字段；直接忽略，避免把 false 当成字符串。
        serde_json::Value::Bool(_) => None,
        _ => None,
    }
}

// ------------------------------------------------------------ 路径与清理

#[derive(Debug, Clone, PartialEq, Eq)]
enum PathSegment {
    Key(String),
    Index(usize),
    Wildcard,
}

fn validate_path(path: &str) -> std::result::Result<(), crate::error::ErrorText> {
    parse_path(path).map(|_| ())
}

fn parse_path(path: &str) -> std::result::Result<Vec<PathSegment>, crate::error::ErrorText> {
    use crate::error::ErrorText;
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(ErrorText::new("路径为空", "Path is empty"));
    }
    let mut segments = Vec::new();
    for part in trimmed.split('.') {
        if part.is_empty() {
            return Err(ErrorText::new(
                "路径包含空的段",
                "Path contains an empty segment",
            ));
        }
        // 解析 name[0][2] / name[] / 0 等
        let bytes = part.as_bytes();
        let mut idx = 0;
        let mut key_start = 0;
        while idx < bytes.len() {
            if bytes[idx] == b'[' {
                let key = &part[key_start..idx];
                if !key.is_empty() {
                    if key.chars().all(|c| c.is_ascii_digit()) {
                        let n = key.parse::<usize>().map_err(|_| {
                            ErrorText::new(
                                format!("非法数组下标 {key}"),
                                format!("Invalid array index {key}"),
                            )
                        })?;
                        segments.push(PathSegment::Index(n));
                    } else {
                        segments.push(PathSegment::Key(key.to_string()));
                    }
                }
                let close = part[idx + 1..]
                    .find(']')
                    .ok_or_else(|| ErrorText::new("缺少 ]", "Missing closing ]"))?;
                let inside = &part[idx + 1..idx + 1 + close];
                if inside.is_empty() {
                    segments.push(PathSegment::Wildcard);
                } else if inside.chars().all(|c| c.is_ascii_digit()) {
                    let n = inside.parse::<usize>().map_err(|_| {
                        ErrorText::new(
                            format!("非法数组下标 {inside}"),
                            format!("Invalid array index {inside}"),
                        )
                    })?;
                    segments.push(PathSegment::Index(n));
                } else {
                    return Err(ErrorText::new(
                        format!("非法下标 [{inside}]"),
                        format!("Invalid subscript [{inside}]"),
                    ));
                }
                idx = idx + 1 + close + 1;
                key_start = idx;
            } else {
                idx += 1;
            }
        }
        let tail = &part[key_start..];
        if !tail.is_empty() {
            if tail.chars().all(|c| c.is_ascii_digit()) {
                let n = tail.parse::<usize>().map_err(|_| {
                    ErrorText::new(
                        format!("非法数组下标 {tail}"),
                        format!("Invalid array index {tail}"),
                    )
                })?;
                segments.push(PathSegment::Index(n));
            } else {
                segments.push(PathSegment::Key(tail.to_string()));
            }
        }
        // 如果 part 只有 "[]" 之类导致没有 key
        if segments.is_empty() {
            return Err(ErrorText::new(
                format!("非法路径段 {part:?}"),
                format!("Invalid path segment {part:?}"),
            ));
        }
    }
    Ok(segments)
}

fn extract_path(value: &serde_json::Value, path: &str) -> Option<serde_json::Value> {
    let segments = parse_path(path).ok()?;
    extract_segments(value, &segments)
}

fn extract_segments(
    value: &serde_json::Value,
    segments: &[PathSegment],
) -> Option<serde_json::Value> {
    let Some((first, rest)) = segments.split_first() else {
        return Some(value.clone());
    };
    match first {
        PathSegment::Key(key) => {
            let obj = value.as_object()?;
            let child = obj.get(key)?;
            extract_segments(child, rest)
        }
        PathSegment::Index(index) => {
            let arr = value.as_array()?;
            let child = arr.get(*index)?;
            extract_segments(child, rest)
        }
        PathSegment::Wildcard => {
            let arr = value.as_array()?;
            let mut out = Vec::new();
            for item in arr {
                if let Some(v) = extract_segments(item, rest) {
                    out.push(v);
                }
            }
            Some(serde_json::Value::Array(out))
        }
    }
}

fn apply_cleanup(mut text: String, ops: &[CleanupOp]) -> String {
    for op in ops {
        text = match op {
            CleanupOp::Trim => text.trim().to_string(),
            CleanupOp::StripOuterQuotes => strip_outer_quotes(&text).to_string(),
            CleanupOp::StripSeparatorLines => strip_leading_separator_lines(&text).to_string(),
            CleanupOp::UnescapeHtml => unescape_html(&text),
        };
    }
    text
}

fn strip_outer_quotes(s: &str) -> &str {
    let t = s.trim();
    for (open, close) in [('"', '"'), ('\'', '\''), ('「', '」'), ('『', '』')] {
        if t.chars().count() >= 2 && t.starts_with(open) && t.ends_with(close) {
            let inner = &t[open.len_utf8()..t.len() - close.len_utf8()];
            if !inner.contains(open) {
                return inner.trim();
            }
        }
    }
    t
}

fn strip_leading_separator_lines(s: &str) -> &str {
    let mut t = s.trim();
    loop {
        if let Some(rest) = t.strip_prefix("---") {
            if let Some(after) = rest
                .strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix('\n'))
            {
                if !after.trim().is_empty() {
                    t = after.trim_start();
                    continue;
                }
            }
        }
        return t;
    }
}

fn unescape_html(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_parse_and_validate() {
        for id in builtin_ids() {
            let tpl = resolve_template(id, &IndexMap::new()).unwrap();
            assert_eq!(tpl.id(), id);
            assert!(!tpl.name.is_empty());
        }
        assert!(resolve_template("missing", &IndexMap::new()).is_err());
    }

    #[test]
    fn path_parser_and_extract() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"translations":[{"text":"你好","detected_source_language":"ZH"}],
                "matches":[{"translation":"a"},{"translation":"b"}],
                "a":[{"b":42}]}"#,
        )
        .unwrap();
        assert_eq!(
            extract_path(&json, "translations[0].text"),
            Some(serde_json::Value::String("你好".into()))
        );
        assert_eq!(
            extract_path(&json, "translations.0.detected_source_language"),
            Some(serde_json::Value::String("ZH".into()))
        );
        assert_eq!(
            extract_path(&json, "matches[].translation"),
            Some(serde_json::json!(["a", "b"]))
        );
        assert_eq!(extract_path(&json, "a.0.b"), Some(serde_json::json!(42)));
        assert_eq!(extract_path(&json, "missing"), None);
        assert!(parse_path("").is_err());
        assert!(parse_path("a..b").is_err());
        assert!(parse_path("a[x]").is_err());
        assert!(parse_path("a[").is_err());
    }

    #[test]
    fn cleanup_helpers() {
        assert_eq!(strip_outer_quotes("\"你好\""), "你好");
        assert_eq!(strip_outer_quotes("他说\"你好\""), "他说\"你好\"");
        assert_eq!(strip_outer_quotes("「注釈」"), "注釈");
        assert_eq!(strip_outer_quotes("\"a\" and \"b\""), "\"a\" and \"b\"");
        assert_eq!(strip_leading_separator_lines("---\n早起"), "早起");
        assert_eq!(strip_leading_separator_lines("---\r\n你好"), "你好");
        assert_eq!(strip_leading_separator_lines("---"), "---");
        assert_eq!(
            strip_leading_separator_lines("第一行\n---\n第二行"),
            "第一行\n---\n第二行"
        );
        assert_eq!(unescape_html("a &amp; b &lt;c&gt;"), "a & b <c>");
        let text = apply_cleanup(
            "  \"--- 你好\"  ".to_string(),
            &[CleanupOp::Trim, CleanupOp::StripOuterQuotes],
        );
        assert_eq!(text, "--- 你好");
    }

    #[test]
    fn resolve_params_types_and_missing_required() {
        let tpl = resolve_template("openai", &IndexMap::new()).unwrap();
        let empty = IndexMap::new();
        let params = tpl.resolve_params(&empty).unwrap();
        assert!(!params.is_configured());
        assert_eq!(params.missing_required, vec!["api_key".to_string()]);
        let mut configured = IndexMap::new();
        configured.insert("api_key".into(), toml::Value::String("sk-x".into()));
        let params = tpl.resolve_params(&configured).unwrap();
        assert!(params.is_configured());
        assert_eq!(
            params.values.get("base_url"),
            Some(&EvalValue::Str("https://api.openai.com/v1".into()))
        );
        configured.insert("unknown".into(), toml::Value::String("x".into()));
        assert!(tpl.resolve_params(&configured).is_err());

        let baidu = resolve_template("baidu", &IndexMap::new()).unwrap();
        let mut bad = IndexMap::new();
        bad.insert("app_id".into(), toml::Value::Integer(1));
        bad.insert("secret_key".into(), toml::Value::String("s".into()));
        assert!(baidu.resolve_params(&bad).is_err());
    }

    #[test]
    fn custom_template_overrides_builtin() {
        let raw = r#"
[templates.openai]
schema = 1
name = "My OpenAI"
[templates.openai.params.api_key]
type = "secret"
required = true
[templates.openai.request]
method = "POST"
url = "http://127.0.0.1:1/translate"
headers = { Authorization = "Bearer {{api_key}}" }
json = { q = "{{text}}" }
[templates.openai.response]
text = "result"
"#;
        let mut custom = IndexMap::new();
        let value: toml::Value = toml::from_str::<toml::Table>(raw).unwrap()["templates"]
            .as_table()
            .unwrap()["openai"]
            .clone();
        custom.insert("openai".to_string(), value);
        let tpl = resolve_template("openai", &custom).unwrap();
        assert_eq!(tpl.name, "My OpenAI");
        assert!(tpl.request.json.is_some());
        assert!(tpl.request.form.is_none());
    }

    #[test]
    fn invalid_templates_rejected() {
        let base = |extra: &str| -> String {
            format!(
                r#"
schema = 1
id = "x"
name = "X"
[request]
method = "POST"
url = "https://example.com"
json = {{ q = "{{{{text}}}}" }}
[response]
text = "result"
{extra}
"#
            )
        };
        assert!(ProviderTemplate::parse_str(Some("x"), &base("")).is_ok());
        assert!(ProviderTemplate::parse_str(Some("x"), &base("bad = 1")).is_ok()); // 未知字段忽略
        assert!(ProviderTemplate::parse_str(Some("y"), &base("")).is_err()); // id 不一致
        assert!(ProviderTemplate::parse_str(
            Some("x"),
            &base("").replace("schema = 1", "schema = 2")
        )
        .is_err());
        assert!(ProviderTemplate::parse_str(
            Some("x"),
            &base("").replace("https://example.com", "file:///etc/passwd")
        )
        .is_err());
        assert!(ProviderTemplate::parse_str(
            Some("x"),
            &base("").replace("method = \"POST\"", "method = \"TRACE\"")
        )
        .is_err());
        assert!(ProviderTemplate::parse_str(
            Some("x"),
            r#"
schema = 1
id = "x"
name = "X"
[request]
url = "https://example.com"
json = { a = 1 }
form = { b = 2 }
[response]
text = "result"
"#
        )
        .is_err());
        assert!(ProviderTemplate::parse_str(
            Some("x"),
            r#"
schema = 1
id = "x"
name = "X"
[request]
url = "https://example.com"
headers = { X = "{{ unknown_var }}" }
[response]
text = "result"
"#
        )
        .is_err());
        let bad_languages =
            base("").replace("schema = 1", "schema = 1\nallowed_languages = [\"auto\"]");
        assert!(ProviderTemplate::parse_str(Some("x"), &bad_languages).is_err());
        let bad_cleanup = base("").replace(
            "[response]\ntext = \"result\"",
            "[response]\ntext = \"result\"\ncleanup = [\"bogus\"]",
        );
        assert!(ProviderTemplate::parse_str(Some("x"), &bad_cleanup).is_err());
    }
}
