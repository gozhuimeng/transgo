//! M3 CLI 集成测试：通过真实二进制运行本地命令与本地 HTTP mock 翻译流程。

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_transgo");

fn run_cli(config: &std::path::Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .env("TRANSGO_CONFIG", config)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn transgo");
    if let Some(input) = stdin {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().expect("wait transgo")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn assert_ok(output: &Output) {
    assert!(
        output.status.success(),
        "command failed: status={:?}\nstdout={}\nstderr={}",
        output.status.code(),
        stdout(output),
        stderr(output)
    );
}

struct MockServer {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MockServer {
    fn start(responses: Vec<(u16, String)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let responses: Arc<Mutex<VecDeque<(u16, String)>>> = Arc::new(Mutex::new(responses.into()));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let requests_thread = requests.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let Some(body) = read_http_request(&mut stream) else {
                    continue;
                };
                requests_thread.lock().unwrap().push(body);
                let (status, body) = responses
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or_else(|| (500, "{\"error\":\"no mock response\"}".to_string()));
                let status_line = match status {
                    200 => "HTTP/1.1 200 OK",
                    400 => "HTTP/1.1 400 Bad Request",
                    401 => "HTTP/1.1 401 Unauthorized",
                    _ => "HTTP/1.1 500 Internal Server Error",
                };
                let reply = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            }
        });
        Self { addr, requests }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn read_http_request(stream: &mut std::net::TcpStream) -> Option<String> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let header_end = pos + 4;
            let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
            let content_len = head
                .lines()
                .find_map(|line| {
                    let lower = line.to_ascii_lowercase();
                    lower
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while raw.len() < header_end + content_len {
                let n = stream.read(&mut buf).ok()?;
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
            }
            return Some(String::from_utf8_lossy(&raw).to_string());
        }
    }
    Some(String::from_utf8_lossy(&raw).to_string())
}

fn mock_template_config(addr: SocketAddr, extra_engines: &str) -> String {
    format!(
        r#"
[general]
default_lang = "en"

[templates.mock]
schema = 1
id = "mock"
name = "Mock"
supports_instruction = true

[templates.mock.request]
method = "POST"
url = "http://{addr}/translate"

[templates.mock.request.json]
q = "{{{{text}}}}"
target = "{{{{target_code}}}}"
instruction = "{{{{instruction}}}}"

[templates.mock.response]
text = "result"
detected = "src"
alternatives = "alts[].text"
error_code = "code"
error_message = "message"

[engines.mock]
template = "mock"

{extra_engines}
"#
    )
}

#[test]
fn version_help_and_completions() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");

    let out = run_cli(&cfg, &["--version"], None);
    assert_ok(&out);
    assert!(
        stdout(&out).contains(&format!("transgo {}", env!("CARGO_PKG_VERSION"))),
        "stdout: {}",
        stdout(&out)
    );

    let out = run_cli(&cfg, &["--help"], None);
    assert_ok(&out);
    let text = stdout(&out);
    assert!(text.contains("翻译文本"));
    assert!(text.contains("engines"));

    // ui.lang = en 时帮助切换为英文
    std::fs::write(&cfg, "[ui]\nlang = \"en\"\n").unwrap();
    let out = run_cli(&cfg, &["--help"], None);
    assert_ok(&out);
    let text = stdout(&out);
    assert!(text.contains("Translate text"), "help: {text}");
    assert!(text.contains("List engines"), "help: {text}");

    let out = run_cli(&cfg, &["completions", "bash"], None);
    assert_ok(&out);
    assert!(stdout(&out).contains("_transgo"));
    let out = run_cli(&cfg, &["completions", "zsh"], None);
    assert_ok(&out);
    assert!(stdout(&out).contains("#compdef transgo"));
}

#[test]
fn config_lifecycle_and_secret_masking() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");

    // 初始无文件时 path 正常
    let out = run_cli(&cfg, &["config", "path"], None);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), cfg.display().to_string());

    // init 生成注释模板；再次 init 失败；--force 可覆盖
    let out = run_cli(&cfg, &["config", "init"], None);
    assert_ok(&out);
    assert!(cfg.exists());
    let content = std::fs::read_to_string(&cfg).unwrap();
    assert!(content.contains("配置文件") || content.contains("configuration file"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&cfg).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let out = run_cli(&cfg, &["config", "init"], None);
    assert_eq!(out.status.code(), Some(2));
    let out = run_cli(&cfg, &["config", "init", "--force"], None);
    assert_ok(&out);

    // set/get/list/unset
    assert_ok(&run_cli(
        &cfg,
        &["config", "set", "general.default_lang", "zh"],
        None,
    ));
    assert_ok(&run_cli(
        &cfg,
        &["config", "set", "window.zoom", "1.25"],
        None,
    ));
    assert_ok(&run_cli(
        &cfg,
        &["config", "set", "window.remember_size", "false"],
        None,
    ));
    assert_ok(&run_cli(
        &cfg,
        &["config", "set", "ui.result_card_height", "360"],
        None,
    ));
    assert_ok(&run_cli(
        &cfg,
        &["config", "set", "engines.openai.template", "openai"],
        None,
    ));
    assert_ok(&run_cli(
        &cfg,
        &[
            "config",
            "set",
            "engines.openai.params.api_key",
            "sk-secret",
        ],
        None,
    ));
    assert_ok(&run_cli(
        &cfg,
        &["config", "set", "engines.openai.params.model", "gpt-test"],
        None,
    ));

    let out = run_cli(&cfg, &["config", "get", "general.default_lang"], None);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "\"zh\"");

    let out = run_cli(&cfg, &["config", "get", "window.zoom"], None);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "1.25");

    // secret 不回显
    let out = run_cli(
        &cfg,
        &["config", "get", "engines.openai.params.api_key"],
        None,
    );
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "\"***\"");
    assert!(!stdout(&out).contains("sk-secret"));

    let out = run_cli(&cfg, &["config", "list"], None);
    assert_ok(&out);
    let list = stdout(&out);
    assert!(list.contains("general.default_lang = \"zh\""), "{list}");
    assert!(list.contains("window.zoom = 1.25"), "{list}");
    assert!(list.contains("window.remember_size = false"), "{list}");
    assert!(list.contains("ui.result_card_height = 360"), "{list}");
    assert!(
        list.contains("engines.openai.template = \"openai\""),
        "{list}"
    );
    assert!(
        list.contains("engines.openai.params.api_key = \"***\""),
        "{list}"
    );
    assert!(!list.contains("sk-secret"));
    assert!(
        list.contains("engines.openai.params.model = \"gpt-test\""),
        "{list}"
    );

    // 实际配置文件包含真实密钥（本地明文存储）
    let raw = std::fs::read_to_string(&cfg).unwrap();
    assert!(raw.contains("sk-secret"));

    // 非法值拒绝保存
    let out = run_cli(&cfg, &["config", "set", "window.zoom", "2.0"], None);
    assert_eq!(out.status.code(), Some(2));
    let out = run_cli(
        &cfg,
        &["config", "set", "ui.result_card_height", "100"],
        None,
    );
    assert_eq!(out.status.code(), Some(2));

    // 清除参数 / 引擎
    assert_ok(&run_cli(
        &cfg,
        &["config", "unset", "engines.openai.params.api_key"],
        None,
    ));
    let out = run_cli(
        &cfg,
        &["config", "get", "engines.openai.params.api_key"],
        None,
    );
    assert_eq!(out.status.code(), Some(2));
    assert_ok(&run_cli(&cfg, &["config", "unset", "engines.openai"], None));
    assert_ok(&run_cli(
        &cfg,
        &["config", "unset", "ui.result_card_height"],
        None,
    ));
    let out = run_cli(&cfg, &["config", "get", "ui.result_card_height"], None);
    assert_eq!(out.status.code(), Some(2));
    let out = run_cli(&cfg, &["config", "get", "engines.openai"], None);
    assert_eq!(out.status.code(), Some(2));

    // 未知键
    let out = run_cli(&cfg, &["config", "get", "no.such.key"], None);
    assert_eq!(out.status.code(), Some(2));
    let out = run_cli(&cfg, &["config", "set", "no.such.key", "x"], None);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn engines_and_lang_listing() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");

    let out = run_cli(&cfg, &["engines"], None);
    assert_ok(&out);
    let text = stdout(&out);
    for id in ["mymemory", "openai", "baidu", "baidu-llm"] {
        assert!(text.contains(id), "engines output missing {id}: {text}");
    }
    assert!(text.contains("OpenAI 兼容"));
    assert!(text.contains("未配置"));
    assert!(!text.contains("https://api.openai.com"));
    assert!(!text.contains("兜底"));

    let out = run_cli(&cfg, &["engines", "-v"], None);
    assert_ok(&out);
    assert!(stdout(&out).contains("https://platform.openai.com"));

    let out = run_cli(&cfg, &["lang"], None);
    assert_ok(&out);
    let text = stdout(&out);
    assert!(text.contains("zh") && text.contains("简体中文"));
    assert!(text.contains("en") && text.contains("英语"));
    assert!(text.contains("ja") && text.contains("日语"));

    let out = run_cli(&cfg, &["lang", "-e", "baidu"], None);
    assert_ok(&out);
    let text = stdout(&out);
    assert!(text.contains("ja") && text.contains("zh-TW"));
    assert!(
        !text.contains("sw"),
        "baidu whitelist should exclude sw: {text}"
    );

    let out = run_cli(&cfg, &["lang", "-e", "doesnotexist"], None);
    assert_eq!(out.status.code(), Some(2));

    // en 界面语种名切换
    std::fs::write(&cfg, "[ui]\nlang = \"en\"\n").unwrap();
    let out = run_cli(&cfg, &["lang"], None);
    assert_ok(&out);
    let text = stdout(&out);
    assert!(text.contains("Simplified Chinese"));
    assert!(text.contains("English"));
    assert!(!text.contains("简体中文"));
}

#[test]
fn translate_positional_stdin_json_and_auto_target() {
    let server = MockServer::start(vec![
        (
            200,
            r#"{"result":"你好","src":"en","alts":[{"text":"您好"},{"text":"你好"}]}"#.to_string(),
        ),
        (200, r#"{"result":"早上好","src":"en"}"#.to_string()),
        (
            200,
            r#"{"result":"您好","src":"en","alts":[{"text":"你好"},{"text":"您好"},{"text":""}]}"#
                .to_string(),
        ),
        (200, r#"{"result":"Knowledge is power."}"#.to_string()),
        (200, r#"{"result":"-v translated"}"#.to_string()),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    std::fs::write(&cfg, mock_template_config(server.addr, "")).unwrap();

    // 1. 位置参数 + 默认子命令 + 双词拼接
    let out = run_cli(&cfg, &["-e", "mock", "-t", "zh", "hello", "world"], None);
    assert_ok(&out);
    assert_eq!(stdout(&out), "你好\n");
    assert!(stderr(&out).is_empty(), "stderr: {}", stderr(&out));

    // 2. stdin
    let out = run_cli(&cfg, &["-e", "mock", "-t", "zh"], Some("good morning"));
    assert_ok(&out);
    assert_eq!(stdout(&out), "早上好\n");

    // 3. --json + -a + -v（stdout 仍只有 JSON）
    let out = run_cli(
        &cfg,
        &["-e", "mock", "-t", "zh", "-j", "-a", "-v", "hello"],
        None,
    );
    assert_ok(&out);
    let json: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(json["text"], "您好");
    assert_eq!(json["engine"], "mock");
    assert_eq!(json["from"], "en");
    assert_eq!(json["to"], "zh");
    assert_eq!(json["alternatives"], serde_json::json!(["你好"]));
    assert!(json["elapsed_ms"].is_number());
    let err = stderr(&out);
    assert!(err.contains("引擎:"), "stderr: {err}");
    assert!(err.contains("备选 1: 你好"), "stderr: {err}");

    // 4. 自动目标：中文 -> en
    let out = run_cli(&cfg, &["-e", "mock", "知识就是力量"], None);
    assert_ok(&out);
    assert_eq!(stdout(&out), "Knowledge is power.\n");

    // 5. -- 之后以 - 开头的文本
    let out = run_cli(&cfg, &["-e", "mock", "-t", "zh", "--", "-v"], None);
    assert_ok(&out);
    assert_eq!(stdout(&out), "-v translated\n");

    // 检查实际发送的请求体
    let requests = server.requests();
    assert_eq!(requests.len(), 5);
    let bodies: Vec<String> = requests
        .iter()
        .map(|r| {
            let (_, body) = r.split_once("\r\n\r\n").unwrap_or((r, ""));
            body.to_string()
        })
        .collect();
    let v0: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
    assert_eq!(v0["q"], "hello world");
    assert_eq!(v0["target"], "zh");
    let v1: serde_json::Value = serde_json::from_str(&bodies[1]).unwrap();
    assert_eq!(v1["q"], "good morning");
    let v3: serde_json::Value = serde_json::from_str(&bodies[3]).unwrap();
    assert_eq!(v3["q"], "知识就是力量");
    assert_eq!(v3["target"], "en");
    let v4: serde_json::Value = serde_json::from_str(&bodies[4]).unwrap();
    assert_eq!(v4["q"], "-v");
}

#[test]
fn translate_empty_stdin_and_tty_errors() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    // stdin 为空（非 TTY 管道）
    let out = run_cli(&cfg, &["translate"], Some("   \n"));
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("transgo:"));

    // 非法语种代码在初始化后立刻报错，不触发网络请求
    let out = run_cli(&cfg, &["-t", "not a code!", "hello"], None);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn translate_remote_error_exit_code_3() {
    let server = MockServer::start(vec![(
        400,
        r#"{"code":"E_BAD","message":"bad key"}"#.to_string(),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    std::fs::write(&cfg, mock_template_config(server.addr, "")).unwrap();
    let out = run_cli(&cfg, &["-e", "mock", "-t", "zh", "hello"], None);
    assert_eq!(out.status.code(), Some(3));
    assert!(stdout(&out).is_empty());
    let err = stderr(&out);
    assert!(
        err.contains("E_BAD") && err.contains("bad key"),
        "stderr: {err}"
    );
}

#[test]
fn engines_test_against_local_mock() {
    let server = MockServer::start(vec![
        (200, r#"{"result":"你好"}"#.to_string()),
        (200, r#"{"result":"你好"}"#.to_string()),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    // 同时覆盖内置 mymemory 模板，避免 engines --test 访问真实网络
    let mymemory_override = format!(
        r#"
[templates.mymemory]
schema = 1
id = "mymemory"
name = "MyMemory"
[templates.mymemory.request]
method = "POST"
url = "http://{}/translate"
json = {{ q = "{{{{text}}}}", target = "{{{{target_code}}}}" }}
[templates.mymemory.response]
text = "result"
"#,
        server.addr
    );
    std::fs::write(&cfg, mock_template_config(server.addr, &mymemory_override)).unwrap();

    let out = run_cli(&cfg, &["engines", "--test"], None);
    assert_ok(&out);
    let text = stdout(&out);
    assert!(text.contains("mock (Mock): 成功"), "{text}");
    assert!(text.contains("mymemory (MyMemory): 成功"), "{text}");
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    for req in requests {
        let (_, body) = req.split_once("\r\n\r\n").unwrap();
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["q"], "hello");
        assert_eq!(v["target"], "zh");
    }
}

#[test]
fn gui_missing_binary_reports_error() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    let exe_copy = dir.path().join("transgo");
    std::fs::copy(BIN, &exe_copy).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe_copy, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // 极少数文件系统/负载下，刚复制出的可执行文件首次 exec 可能短暂失败；带说明重试以排除测试环境抖动。
    let mut attempts = 0;
    let out = loop {
        match Command::new(&exe_copy)
            .arg("gui")
            .env("TRANSGO_CONFIG", &cfg)
            .output()
        {
            Ok(out) => break out,
            Err(err) if attempts < 4 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
                eprintln!("spawn copied transgo failed (attempt {attempts}): {err}");
            }
            Err(err) => panic!(
                "failed to spawn copied transgo at {}: {err}",
                exe_copy.display()
            ),
        }
    };
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("GUI"), "stderr: {err}");
}

#[test]
fn config_english_help_and_error_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    std::fs::write(&cfg, "[ui]\nlang = \"en\"\n").unwrap();
    let out = run_cli(&cfg, &["config", "get", "missing.key"], None);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("transgo: Config error: Config entry does not exist: missing.key"),
        "stderr: {}",
        stderr(&out)
    );

    let out = run_cli(&cfg, &["config", "set", "history.max_entries", "2"], None);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("history.max_entries cannot be less than 10"),
        "stderr: {}",
        stderr(&out)
    );

    let out = run_cli(&cfg, &["lang", "-e", "no-such-engine"], None);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("Unknown engine or template: no-such-engine"),
        "stderr: {}",
        stderr(&out)
    );
}
