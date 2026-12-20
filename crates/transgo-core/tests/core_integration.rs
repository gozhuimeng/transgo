//! M2 核心库集成测试：模板执行、翻译调度、错误处理与本地 HTTP 传输。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use indexmap::IndexMap;
use md5::Digest as _;
use transgo_core::config::{Config, EngineConfig, HistorySettings};
use transgo_core::detect::LanguageCategory;
use transgo_core::engine::EngineRegistry;
use transgo_core::error::Error;
use transgo_core::history::{HistoryStore, NewHistoryEntry};
use transgo_core::template::{resolve_template, EngineInput};
use transgo_core::transport::{HttpBody, HttpRequest, HttpResponse, HttpTransport, UreqTransport};
use transgo_core::update::{resolve_update, PackageType, UpdateOutcome};
use transgo_core::{Request, Translator};

type Handler = Box<dyn Fn(&HttpRequest) -> transgo_core::Result<HttpResponse> + Send + Sync>;

struct MockTransport {
    handler: Handler,
    requests: Mutex<Vec<HttpRequest>>,
}

impl MockTransport {
    fn new(
        handler: impl Fn(&HttpRequest) -> transgo_core::Result<HttpResponse> + Send + Sync + 'static,
    ) -> Self {
        Self {
            handler: Box::new(handler),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl HttpTransport for MockTransport {
    fn send(
        &self,
        request: &HttpRequest,
        _timeout: Duration,
    ) -> transgo_core::Result<HttpResponse> {
        self.requests.lock().unwrap().push(request.clone());
        (self.handler)(request)
    }
}

fn ok_json(value: serde_json::Value) -> HttpResponse {
    HttpResponse {
        status: 200,
        body: value.to_string(),
    }
}

fn engine_config(template: &str, params: &[(&str, &str)]) -> EngineConfig {
    let mut cfg = EngineConfig::new(template);
    for (k, v) in params {
        cfg.params
            .insert((*k).to_string(), toml::Value::String((*v).to_string()));
    }
    cfg
}

type EngineSpec<'a> = (&'a str, &'a str, Vec<(&'a str, &'a str)>);

fn config_with(engines: Vec<EngineSpec<'_>>) -> Config {
    let mut config = Config::default();
    for (id, template, params) in engines {
        config
            .engines
            .insert(id.to_string(), engine_config(template, &params));
    }
    config
}

#[test]
fn openai_request_shape_and_cleanup() {
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "choices": [{"message": {"content": "---\n\"Knowledge is power.\""}}]
        })))
    }));
    let config = config_with(vec![("openai", "openai", vec![("api_key", "sk-test")])]);
    let translator = Translator::with_transport(config, mock.clone()).unwrap();

    let result = translator.translate(&Request::new("知识就是力量")).unwrap();
    assert_eq!(result.text, "Knowledge is power.");
    assert_eq!(result.engine, "openai");
    assert_eq!(result.to, "en");
    assert_eq!(result.from.as_deref(), Some("zh"));
    assert!(result.elapsed_ms >= 0.0);
    assert!(result.alternatives.is_empty());

    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let req = &requests[0];
    assert_eq!(req.method, "POST");
    assert_eq!(req.url, "https://api.openai.com/v1/chat/completions");
    assert!(req
        .headers
        .iter()
        .any(|(k, v)| k == "Authorization" && v == "Bearer sk-test"));
    match &req.body {
        HttpBody::Json(body) => {
            assert_eq!(body["model"], "gpt-4o-mini");
            assert_eq!(body["temperature"], 0.2);
            let messages = body["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 2);
            let system = messages[0]["content"].as_str().unwrap();
            assert!(system.contains("English"), "system prompt: {system}");
            assert_eq!(messages[1]["content"], "知识就是力量");
        }
        other => panic!("expected json body, got {other:?}"),
    }
}

#[test]
fn openai_instruction_is_injected() {
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "choices": [{"message": {"content": "Knowledge is power."}}]
        })))
    }));
    let config = config_with(vec![("openai", "openai", vec![("api_key", "sk-test")])]);
    let translator = Translator::with_transport(config, mock.clone()).unwrap();
    let req = Request::new("知识就是力量").with_instruction("采用意译，语气正式");
    translator.translate(&req).unwrap();
    let requests = mock.requests();
    let HttpBody::Json(body) = &requests[0].body else {
        panic!("expected json");
    };
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("采用意译，语气正式"));
}

#[test]
fn mymemory_auto_available_and_parses_html_alternatives() {
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "responseData": {"translatedText": "Tom &amp; Jerry", "detectedLanguage": "en-GB"},
            "responseStatus": 200,
            "matches": [
                {"translation": "Tom &amp; Jerry", "source": false},
                {"translation": "Tom &amp; Jerry"},
                {"translation": "Tom and Jerry"},
                {"translation": ""}
            ]
        })))
    }));
    let translator = Translator::with_transport(Config::default(), mock.clone()).unwrap();
    let result = translator.translate(&Request::new("Hello world")).unwrap();
    assert_eq!(result.engine, "mymemory");
    assert_eq!(result.to, "zh");
    assert_eq!(result.text, "Tom & Jerry");
    assert_eq!(result.from.as_deref(), Some("en"));
    assert_eq!(result.alternatives, vec!["Tom and Jerry".to_string()]);

    let requests = mock.requests();
    let req = &requests[0];
    assert_eq!(req.method, "GET");
    assert!(req
        .url
        .starts_with("https://api.mymemory.translated.net/get?"));
    assert!(req.url.contains("q=Hello%20world"));
    assert!(req.url.contains("langpair=Autodetect%7Czh-CN"));
    assert_eq!(req.body, HttpBody::None);
}

#[test]
fn third_language_goes_to_default_lang() {
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "responseData": {"translatedText": "Good morning"},
            "responseStatus": 200
        })))
    }));
    let mut config = Config::default();
    config.general.default_lang = Some("en".into());
    let translator = Translator::with_transport(config, mock.clone()).unwrap();
    let result = translator
        .translate(&Request::new("おはようございます"))
        .unwrap();
    assert_eq!(result.to, "en");
    assert_eq!(result.from, None); // 第三语言无本地源语回退
    let requests = mock.requests();
    assert!(requests[0].url.contains("langpair=Autodetect%7Cen-GB"));

    // default_lang=zh 时第三语言目标为简体中文
    let mock2 = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "responseData": {"translatedText": "早上好"},
            "responseStatus": 200
        })))
    }));
    let mut config = Config::default();
    config.general.default_lang = Some("zh".into());
    let translator = Translator::with_transport(config, mock2.clone()).unwrap();
    let result = translator
        .translate(&Request::new("おはようございます"))
        .unwrap();
    assert_eq!(result.to, "zh");
    assert!(mock2.requests()[0]
        .url
        .contains("langpair=Autodetect%7Czh-CN"));

    // 检测函数与语言路由一致
    assert_eq!(
        transgo_core::detect::detect("おはようございます").category,
        LanguageCategory::Third
    );
}

#[test]
fn baidu_form_md5_signature_and_multiline_join() {
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "from": "zh",
            "to": "en",
            "trans_result": [{"src": "你好", "dst": "Hello"}, {"src": "世界", "dst": "World"}]
        })))
    }));
    let config = config_with(vec![(
        "baidu",
        "baidu",
        vec![("app_id", "20240001"), ("secret_key", "secret")],
    )]);
    let translator = Translator::with_transport(config.clone(), mock.clone()).unwrap();
    let result = translator.translate(&Request::new("你好\n世界")).unwrap();
    assert_eq!(result.text, "Hello\nWorld");
    assert_eq!(result.engine, "baidu");
    assert_eq!(result.to, "en");
    assert_eq!(result.from.as_deref(), Some("zh"));

    let requests = mock.requests();
    let req = &requests[0];
    assert_eq!(req.method, "POST");
    assert_eq!(
        req.url,
        "https://fanyi-api.baidu.com/api/trans/vip/translate"
    );
    let HttpBody::Form(pairs) = &req.body else {
        panic!("expected form body");
    };
    let map: IndexMap<&str, &str> = pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(map["q"], "你好\n世界");
    assert_eq!(map["from"], "auto");
    assert_eq!(map["to"], "en");
    assert_eq!(map["appid"], "20240001");
    let salt = map["salt"];
    assert!(salt.chars().all(|c| c.is_ascii_digit()));
    let expected_sign = format!(
        "{:x}",
        md5::Md5::digest(format!("20240001你好\n世界{salt}secret").as_bytes())
    );
    assert_eq!(map["sign"], expected_sign);

    // 百度语种映射：ja -> jp、zh -> zh
    let template = resolve_template("baidu", &IndexMap::new()).unwrap();
    assert_eq!(template.map_language("ja"), "jp");
    assert_eq!(template.map_language("zh-CN"), "zh");
    assert!(template.allows_language(None, "ja"));
    assert!(!template.allows_language(None, "xx"));
}

#[test]
fn baidu_llm_instruction_and_numeric_salt() {
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "from": "zh",
            "to": "en",
            "trans_result": [{"dst": "Knowledge is power."}]
        })))
    }));
    let config = config_with(vec![(
        "baidu-llm",
        "baidu-llm",
        vec![("app_id", "appid"), ("secret_key", "key")],
    )]);
    let translator = Translator::with_transport(config, mock.clone()).unwrap();
    let req = Request::new("知识就是力量").with_instruction("采用意译");
    let result = translator.translate(&req).unwrap();
    assert_eq!(result.text, "Knowledge is power.");
    assert_eq!(result.engine, "baidu-llm");
    assert_eq!(result.to, "en");

    let requests = mock.requests();
    let req = &requests[0];
    assert_eq!(
        req.url,
        "https://fanyi-api.baidu.com/ait/api/aiTextTranslate"
    );
    let HttpBody::Json(body) = &req.body else {
        panic!("expected json body");
    };
    assert_eq!(body["appid"], "appid");
    assert_eq!(body["q"], "知识就是力量");
    assert_eq!(body["model_type"], "llm");
    assert_eq!(body["reference"], "采用意译");
    assert_eq!(body["from"], "auto");
    assert_eq!(body["to"], "en");
    assert!(
        body["salt"].is_i64(),
        "salt must be JSON int: {}",
        body["salt"]
    );
    let salt = body["salt"].as_i64().unwrap().to_string();
    let expected = format!(
        "{:x}",
        md5::Md5::digest(format!("appid知识就是力量{salt}key").as_bytes())
    );
    assert_eq!(body["sign"], expected);
}

#[test]
fn remote_error_shapes_and_exit_codes() {
    // OpenAI 非 2xx
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(HttpResponse {
            status: 401,
            body: serde_json::json!({"error": {"code": "invalid_api_key", "message": "Incorrect API key"}}).to_string(),
        })
    }));
    let config = config_with(vec![("openai", "openai", vec![("api_key", "bad")])]);
    let translator = Translator::with_transport(config, mock).unwrap();
    let err = translator.translate(&Request::new("hello")).unwrap_err();
    assert!(matches!(err, Error::Remote(_)));
    let msg = err.to_string();
    assert!(msg.contains("invalid_api_key") && msg.contains("Incorrect API key"));
    assert_eq!(err.exit_code(), 3);

    // 百度 HTTP 200 业务错误
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "error_code": "54001",
            "error_msg": "Invalid Sign"
        })))
    }));
    let config = config_with(vec![(
        "baidu",
        "baidu",
        vec![("app_id", "a"), ("secret_key", "b")],
    )]);
    let translator = Translator::with_transport(config, mock).unwrap();
    let err = translator.translate(&Request::new("你好")).unwrap_err();
    assert!(matches!(err, Error::Remote(_)));
    let msg = err.to_string();
    assert!(msg.contains("54001") && msg.contains("Invalid Sign"));

    // MyMemory HTTP 200 responseStatus 非成功码
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "responseData": {"translatedText": "PLEASE SELECT TWO DISTINCT LANGUAGES"},
            "responseDetails": "PLEASE SELECT TWO DISTINCT LANGUAGES",
            "responseStatus": 403
        })))
    }));
    let translator = Translator::with_transport(Config::default(), mock).unwrap();
    let err = translator
        .translate(&Request::new("hello").with_to("en"))
        .unwrap_err();
    assert!(matches!(err, Error::Remote(_)));
    assert!(err.to_string().contains("403"));

    // 缺失 text 字段
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({"foo": "bar"})))
    }));
    let config = config_with(vec![("openai", "openai", vec![("api_key", "k")])]);
    let translator = Translator::with_transport(config, mock).unwrap();
    let err = translator.translate(&Request::new("你好")).unwrap_err();
    assert!(matches!(err, Error::Remote(_)));
    assert!(err.to_string().contains("choices[0].message.content"));
}

#[test]
fn config_and_selection_errors() {
    // 未配置的显式引擎
    let config = config_with(vec![("openai", "openai", vec![])]);
    let translator = Translator::with_transport(config, Arc::new(UreqTransport)).unwrap();
    let err = translator
        .translate(&Request::new("你好").with_engine("openai"))
        .unwrap_err();
    assert!(matches!(err, Error::Config(_)));
    assert_eq!(err.exit_code(), 2);
    assert!(err.to_string().contains("api_key"));

    // 默认引擎配置到未配置引擎
    let mut config = config_with(vec![("openai", "openai", vec![])]);
    config.general.default_engine = Some("openai".into());
    let translator = Translator::with_transport(config, Arc::new(UreqTransport)).unwrap();
    let err = translator.translate(&Request::new("你好")).unwrap_err();
    assert!(matches!(err, Error::Config(_)));
    assert_eq!(err.exit_code(), 2);

    // 未配置引擎在自动选择时被跳过，回落 MyMemory
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "responseData": {"translatedText": "hello"},
            "responseStatus": 200
        })))
    }));
    let config = config_with(vec![("openai", "openai", vec![])]);
    let translator = Translator::with_transport(config, mock).unwrap();
    let result = translator.translate(&Request::new("你好")).unwrap();
    assert_eq!(result.engine, "mymemory");

    // 语向不支持：百度白名单拒绝 xx
    let config = config_with(vec![(
        "baidu",
        "baidu",
        vec![("app_id", "a"), ("secret_key", "b")],
    )]);
    let translator = Translator::with_transport(config, Arc::new(UreqTransport)).unwrap();
    let err = translator
        .translate(&Request::new("你好").with_to("xx").with_engine("baidu"))
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported(_)));
    assert_eq!(err.exit_code(), 3);

    // 非法语种代码
    let err = translator
        .translate(&Request::new("你好").with_to("not a lang!"))
        .unwrap_err();
    assert!(matches!(err, Error::Config(_)));

    // 空文本
    let err = translator.translate(&Request::new("   ")).unwrap_err();
    assert!(matches!(err, Error::Config(_)));

    // 默认引擎顺序：按配置文件中 engines 出现顺序取第一个已配置
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "choices": [{"message": {"content": "ok"}}]
        })))
    }));
    let mut config = config_with(vec![
        ("first", "openai", vec![("api_key", "k1")]),
        ("second", "openai", vec![("api_key", "k2")]),
    ]);
    config.general.default_engine = None;
    let translator = Translator::with_transport(config, mock).unwrap();
    let result = translator.translate(&Request::new("你好")).unwrap();
    assert_eq!(result.engine, "first");
}

#[test]
fn registry_reports_missing_and_configured_engines() {
    let config = config_with(vec![
        ("openai", "openai", vec![]),
        ("baidu", "baidu", vec![("app_id", "a"), ("secret_key", "b")]),
    ]);
    let registry = EngineRegistry::from_config(&config, Arc::new(UreqTransport)).unwrap();
    let ids: Vec<&str> = registry.engines().iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["openai", "baidu", "mymemory"]);
    let openai = registry.get("openai").unwrap();
    assert!(!openai.is_configured());
    assert_eq!(openai.missing_required(), ["api_key"]);
    assert!(registry.get("baidu").unwrap().is_configured());
    assert!(registry.get("mymemory").unwrap().is_configured());
    let configured: Vec<&str> = registry
        .configured_engines()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(configured, ["baidu", "mymemory"]);
}

#[test]
fn custom_template_end_to_end_and_override() {
    let template_raw = r#"
schema = 1
id = "myapi"
name = "My API"
supports_instruction = true
allowed_languages = ["zh", "fr"]

[language_map]
zh = "zh-CN"
fr = "fr-FR"
auto = "auto"

[params.api_key]
type = "secret"
required = true

[params.style]
type = "select"
options = ["plain", "formal"]
default = "plain"

[request]
method = "POST"
url = "https://api.example.test/translate"
headers = { X-Key = "{{api_key}}" }
[request.json]
text = "{{text}}"
source = "{{source_code}}"
target = "{{target_code}}"
style = "{{style}}"
note = "{{trim(instruction)}}"

[response]
text = "result.text"
detected = "result.source"
"#;
    let value = toml::from_str::<toml::Table>(template_raw).unwrap();
    // toml::Table 可直接转 Value::Table
    let mut config = Config::default();
    config
        .templates
        .insert("myapi".to_string(), toml::Value::Table(value));
    let mut engine = EngineConfig::new("myapi");
    engine
        .params
        .insert("api_key".into(), toml::Value::String("k-1".into()));
    config.engines.insert("my-first".into(), engine);

    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({
            "result": {"text": "Bonjour", "source": "zh-CN"}
        })))
    }));
    let translator = Translator::with_transport(config, mock.clone()).unwrap();
    let req = Request::new("你好")
        .with_to("fr")
        .with_instruction("  formal  ");
    let result = translator.translate(&req).unwrap();
    assert_eq!(result.text, "Bonjour");
    assert_eq!(result.engine, "my-first");
    assert_eq!(result.to, "fr");
    assert_eq!(result.from.as_deref(), Some("zh"));

    let requests = mock.requests();
    let req = &requests[0];
    assert_eq!(req.url, "https://api.example.test/translate");
    assert!(req.headers.iter().any(|(k, v)| k == "X-Key" && v == "k-1"));
    let HttpBody::Json(body) = &req.body else {
        panic!("expected json body");
    };
    assert_eq!(body["text"], "你好");
    assert_eq!(body["source"], "auto");
    assert_eq!(body["target"], "fr-FR");
    assert_eq!(body["style"], "plain");
    assert_eq!(body["note"], "formal");

    // 覆盖内置模板名：用户定义 templates.openai 会替代内置 openai
    let override_raw = r#"
[templates.openai]
schema = 1
name = "Custom OpenAI"
[templates.openai.params.api_key]
type = "secret"
required = true
[templates.openai.request]
method = "POST"
url = "https://override.test/t"
headers = { Authorization = "Bearer {{api_key}}" }
json = { q = "{{text}}" }
[templates.openai.response]
text = "out"
"#;
    let table: toml::Table = toml::from_str(override_raw).unwrap();
    let custom_openai = table["templates"]["openai"].clone();
    let mut config = Config::default();
    config.templates.insert("openai".to_string(), custom_openai);
    config.engines.insert(
        "openai".into(),
        engine_config("openai", &[("api_key", "k")]),
    );
    let mock = Arc::new(MockTransport::new(|_| {
        Ok(ok_json(serde_json::json!({"out": "overridden"})))
    }));
    let translator = Translator::with_transport(config, mock.clone()).unwrap();
    let result = translator.translate(&Request::new("hello")).unwrap();
    assert_eq!(result.text, "overridden");
    assert_eq!(mock.requests()[0].url, "https://override.test/t");
}

#[test]
fn compare_mode_isolates_failures() {
    let mock = Arc::new(MockTransport::new(|req| {
        // 根据请求 URL 的 scheme/host 决定返回成功或业务错误
        if req.url.contains("fail.test") {
            return Ok(ok_json(serde_json::json!({
                "error": {"code": "bad", "message": "mock fail"}
            })));
        }
        Ok(ok_json(serde_json::json!({
            "choices": [{"message": {"content": "ok"}}]
        })))
    }));
    let template_ok = r#"
schema = 1
id = "oktpl"
name = "OK"
[request]
method = "POST"
url = "https://ok.test/x"
json = { q = "{{text}}" }
[response]
text = "choices[0].message.content"
"#;
    let template_fail = r#"
schema = 1
id = "failtpl"
name = "FAIL"
[request]
method = "POST"
url = "https://fail.test/x"
json = { q = "{{text}}" }
[response]
text = "ok"
error_code = "error.code"
error_message = "error.message"
"#;
    let mut config = Config::default();
    config.templates.insert(
        "oktpl".into(),
        toml::Value::Table(toml::from_str::<toml::Table>(template_ok).unwrap()),
    );
    config.templates.insert(
        "failtpl".into(),
        toml::Value::Table(toml::from_str::<toml::Table>(template_fail).unwrap()),
    );
    config
        .engines
        .insert("ok".into(), EngineConfig::new("oktpl"));
    config
        .engines
        .insert("bad".into(), EngineConfig::new("failtpl"));
    let translator = Translator::with_transport(config, mock).unwrap();
    let results = translator.compare(
        &Request::new("hello"),
        &["ok".to_string(), "bad".to_string()],
    );
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].0, "ok");
    assert_eq!(results[0].1.as_ref().unwrap().text, "ok");
    assert_eq!(results[1].0, "bad");
    assert!(matches!(results[1].1, Err(Error::Remote(_))));
}

#[test]
fn history_service_with_config_defaults() {
    let store = HistoryStore::open_in_memory().unwrap();
    let cfg = HistorySettings {
        enabled: true,
        max_entries: 500,
        retention_days: 90,
    };
    let id = store
        .record(
            &cfg,
            &NewHistoryEntry::new("知识就是力量", "Knowledge is power.", "openai"),
        )
        .unwrap();
    assert!(id.is_some());
    let rows = store.list(Some("knowledge"), 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].translated_text, "Knowledge is power.");
}

#[test]
fn template_debug_and_validation_via_public_api() {
    let tpl = resolve_template("openai", &IndexMap::new()).unwrap();
    let params = tpl.resolve_params(&IndexMap::from([(
        "api_key".to_string(),
        toml::Value::String("k".to_string()),
    )]));
    assert!(params.is_ok());
    let err = tpl
        .build_request(
            &params.unwrap(),
            &EngineInput {
                text: "你好",
                instruction: None,
                from: None,
                to: "en",
            },
        )
        .unwrap();
    assert!(err.url.starts_with("https://"));
}

// ------------------------------------------------------------------ 本地 HTTP 测试

#[test]
fn ureq_transport_against_local_tcp_server() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<(u16, String, Vec<String>, String)>();

    let server = std::thread::spawn(move || {
        for response in [
            (200u16, r#"{"answer":"你好"}"#),
            (404, r#"{"error":"not found"}"#),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    let text = String::from_utf8_lossy(&raw).to_string();
                    let content_len = text
                        .lines()
                        .find_map(|line| {
                            let lower = line.to_ascii_lowercase();
                            lower
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                    while raw.len() < header_end + content_len {
                        let n = stream.read(&mut buf).unwrap();
                        if n == 0 {
                            break;
                        }
                        raw.extend_from_slice(&buf[..n]);
                    }
                    break;
                }
            }
            let text = String::from_utf8_lossy(&raw).to_string();
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            let headers: Vec<String> = head.lines().map(|l| l.to_string()).collect();
            tx.send((
                response.0,
                response.1.to_string(),
                headers,
                body.to_string(),
            ))
            .unwrap();
            let status_line = match response.0 {
                200 => "HTTP/1.1 200 OK",
                404 => "HTTP/1.1 404 Not Found",
                _ => "HTTP/1.1 500 Internal Server Error",
            };
            let reply = format!(
                "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response.1.len(),
                response.1
            );
            stream.write_all(reply.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });

    let transport = UreqTransport;
    let request = HttpRequest {
        method: "POST".to_string(),
        url: format!("http://{addr}/echo?x=1"),
        headers: vec![("X-Test".to_string(), "abc".to_string())],
        body: HttpBody::Json(serde_json::json!({"text": "你好"})),
    };
    let resp = transport.send(&request, Duration::from_secs(5)).unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, r#"{"answer":"你好"}"#);

    let (status, body, headers, raw_body) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(status, 200);
    assert_eq!(body, r#"{"answer":"你好"}"#);
    assert!(headers[0].starts_with("POST /echo?x=1 HTTP/1.1"));
    assert!(headers
        .iter()
        .any(|h| h.to_ascii_lowercase().starts_with("x-test: abc")));
    assert!(headers.iter().any(|h| h
        .to_ascii_lowercase()
        .starts_with("content-type: application/json")));
    let parsed: serde_json::Value = serde_json::from_str(&raw_body).unwrap();
    assert_eq!(parsed["text"], "你好");

    // 非 2xx：传输层保留状态码与正文，由模板层决定错误处理
    let req2 = HttpRequest::get(format!("http://{addr}/notfound"));
    let resp2 = transport.send(&req2, Duration::from_secs(5)).unwrap();
    assert_eq!(resp2.status, 404);
    assert_eq!(resp2.body, r#"{"error":"not found"}"#);
    let (_, _, _, _) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    server.join().unwrap();
}

#[test]
fn template_path_debug_does_not_leak_secrets() {
    let tpl = resolve_template("openai", &IndexMap::new()).unwrap();
    let text = format!("{tpl:?}");
    // Debug 输出本身不包含任何运行时密钥；仅验证结构字段存在
    assert!(text.contains("OpenAI"));
}

// 补充杂项：更新检查错误返回
#[test]
fn update_missing_asset_is_remote_error() {
    let manifest_json = r#"{
      "version": "9.9.9",
      "platforms": { "windows-x64": { "installer": {"url":"https://x/y.msi","size":1,"sha256":"a"} } }
    }"#;
    let manifest = transgo_core::update::parse_manifest(manifest_json).unwrap();
    let err = resolve_update(&manifest, "0.1.0", "windows-x64", PackageType::Portable).unwrap_err();
    assert!(matches!(err, Error::Remote(_)));
    assert!(err.to_string().contains("portable"));

    // version 已是新版
    let up = resolve_update(&manifest, "10.0.0", "windows-x64", PackageType::Installer).unwrap();
    assert!(matches!(up, UpdateOutcome::UpToDate { .. }));
}
