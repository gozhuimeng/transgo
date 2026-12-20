//! HTTP 传输抽象：生产使用 ureq（rustls），测试可注入 mock。

use std::io::Read;
use std::time::Duration;

use crate::error::{Error, Result};

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum HttpBody {
    None,
    Json(serde_json::Value),
    Form(Vec<(String, String)>),
    Raw {
        content: String,
        content_type: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: HttpBody,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: "GET".to_string(),
            url: url.into(),
            headers: Vec::new(),
            body: HttpBody::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

pub trait HttpTransport: Send + Sync {
    fn send(&self, request: &HttpRequest, timeout: Duration) -> Result<HttpResponse>;
}

/// 基于 ureq + rustls 的默认传输实现（不依赖系统 OpenSSL）。
#[derive(Debug, Default, Clone, Copy)]
pub struct UreqTransport;

impl HttpTransport for UreqTransport {
    fn send(&self, request: &HttpRequest, timeout: Duration) -> Result<HttpResponse> {
        let agent = ureq::AgentBuilder::new().timeout(timeout).build();
        let mut builder = agent.request(&request.method, &request.url);
        for (name, value) in &request.headers {
            builder = builder.set(name, value);
        }

        let result = match &request.body {
            HttpBody::None => builder.call(),
            HttpBody::Json(value) => {
                let builder = builder.set("Content-Type", "application/json");
                builder.send_json(value.clone())
            }
            HttpBody::Form(pairs) => {
                let refs: Vec<(&str, &str)> = pairs
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                builder.send_form(&refs)
            }
            HttpBody::Raw {
                content,
                content_type,
            } => {
                let builder = match content_type {
                    Some(ct) => builder.set("Content-Type", ct),
                    None => builder,
                };
                builder.send_string(content)
            }
        };

        match result {
            Ok(response) => read_response(response.status(), response),
            Err(ureq::Error::Status(status, response)) => read_response(status, response),
            Err(ureq::Error::Transport(err)) => Err(Error::network(
                format!("请求 {} 失败：{err}", request.url),
                format!("Request to {} failed: {err}", request.url),
            )),
        }
    }
}

fn read_response(status: u16, response: ureq::Response) -> Result<HttpResponse> {
    let mut buf = Vec::new();
    let mut reader = response.into_reader().take((MAX_RESPONSE_BYTES + 1) as u64);
    reader.read_to_end(&mut buf).map_err(|e| {
        Error::network(
            format!("读取响应失败：{e}"),
            format!("Failed to read response: {e}"),
        )
    })?;
    if buf.len() > MAX_RESPONSE_BYTES {
        return Err(Error::network(
            "响应体过大（超过 2 MiB 上限）",
            "Response body is too large (over 2 MiB limit)",
        ));
    }
    Ok(HttpResponse {
        status,
        body: String::from_utf8_lossy(&buf).into_owned(),
    })
}
