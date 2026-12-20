//! 翻译调度：请求规范化、自动目标语言决策、引擎选择、单引擎与对比模式。

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::detect;
use crate::engine::EngineRegistry;
use crate::error::{Error, Result};
use crate::lang;
use crate::template::EngineInput;
use crate::transport::{HttpTransport, UreqTransport};
use crate::types::{Request, Translation};

pub struct Translator {
    config: Config,
    registry: EngineRegistry,
}

impl std::fmt::Debug for Translator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Translator")
            .field("config", &self.config)
            .field("engines", &self.registry.engines().len())
            .finish()
    }
}

impl Translator {
    pub fn new(config: Config) -> Result<Self> {
        Self::with_transport(config, Arc::new(UreqTransport))
    }

    pub fn with_transport(config: Config, transport: Arc<dyn HttpTransport>) -> Result<Self> {
        config.validate()?;
        let registry = EngineRegistry::from_config(&config, transport)?;
        Ok(Self { config, registry })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn registry(&self) -> &EngineRegistry {
        &self.registry
    }

    /// 单引擎翻译。
    pub fn translate(&self, request: &Request) -> Result<Translation> {
        self.translate_with_timeout(request, None)
    }

    pub fn translate_with_timeout(
        &self,
        request: &Request,
        timeout_override: Option<Duration>,
    ) -> Result<Translation> {
        let text = request.text.as_str();
        if text.trim().is_empty() {
            return Err(Error::config(
                "待翻译文本为空",
                "Text to translate is empty",
            ));
        }

        let from = normalize_optional_lang(request.from.as_deref(), "源语种", "source language")?;
        let requested_to =
            normalize_optional_lang(request.to.as_deref(), "目标语种", "target language")?;
        let target =
            requested_to.unwrap_or_else(|| detect::auto_target(text, &self.config.default_lang()));
        let instruction = request
            .instruction
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let engine = self.registry.select(
            request.engine.as_deref(),
            self.config.default_engine(),
            from.as_deref(),
            &target,
        )?;

        self.translate_with_engine(
            engine,
            text,
            from.as_deref(),
            &target,
            instruction,
            timeout_override,
        )
    }

    fn translate_with_engine(
        &self,
        engine: &crate::engine::ProviderEngine,
        text: &str,
        from: Option<&str>,
        target: &str,
        instruction: Option<&str>,
        timeout_override: Option<Duration>,
    ) -> Result<Translation> {
        let input = EngineInput {
            text,
            instruction,
            from,
            to: target,
        };
        let timeout = timeout_override.unwrap_or_else(|| self.config.timeout());
        let started = Instant::now();
        let processed = engine.translate(&input, timeout)?;
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

        let from_out = processed
            .detected
            .or_else(|| detect::fallback_source_code(text).map(|code| code.to_string()));

        Ok(Translation {
            text: processed.text,
            engine: engine.id.clone(),
            from: from_out,
            to: target.to_string(),
            elapsed_ms,
            alternatives: processed.alternatives,
        })
    }

    /// 对比模式：依次对给定引擎 id 发起独立翻译，单个失败不影响其他结果。
    pub fn compare(
        &self,
        request: &Request,
        engine_ids: &[String],
    ) -> Vec<(String, Result<Translation>)> {
        engine_ids
            .iter()
            .map(|id| {
                let mut req = request.clone();
                req.engine = Some(id.clone());
                (id.clone(), self.translate(&req))
            })
            .collect()
    }
}

/// `None` / 空串 / `"auto"` → `None`；其余必须为合法语种代码。
fn normalize_optional_lang(
    raw: Option<&str>,
    field_zh: &str,
    field_en: &str,
) -> Result<Option<String>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    let normalized = lang::normalize(trimmed).ok_or_else(|| {
        Error::config(
            format!("{field_zh}代码非法：{raw:?}"),
            format!("Invalid {field_en} code: {raw:?}"),
        )
    })?;
    if normalized == "auto" {
        Ok(None)
    } else {
        Ok(Some(normalized))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_optional_lang_cases() {
        assert_eq!(
            normalize_optional_lang(None, "目标语种", "target language").unwrap(),
            None
        );
        assert_eq!(
            normalize_optional_lang(Some("auto"), "目标语种", "target language").unwrap(),
            None
        );
        assert_eq!(
            normalize_optional_lang(Some("  "), "目标语种", "target language").unwrap(),
            None
        );
        assert_eq!(
            normalize_optional_lang(Some("zh-CN"), "目标语种", "target language").unwrap(),
            Some("zh".to_string())
        );
        assert!(
            normalize_optional_lang(Some("not-a-lang!"), "目标语种", "target language").is_err()
        );
    }
}
