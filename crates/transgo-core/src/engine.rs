//! Provider 引擎实例与注册表。

use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;

use crate::config::{Config, EngineConfig};
use crate::error::{Error, Result};
use crate::template::{
    resolve_template, EffectiveParams, EngineInput, ProcessedResponse, ProviderTemplate,
};
use crate::transport::{HttpTransport, UreqTransport};

pub struct ProviderEngine {
    pub id: String,
    pub name: String,
    pub template: ProviderTemplate,
    pub params: EffectiveParams,
    transport: Arc<dyn HttpTransport>,
}

impl std::fmt::Debug for ProviderEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderEngine")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("template_id", &self.template.id())
            .field("configured", &self.is_configured())
            .finish()
    }
}

impl ProviderEngine {
    pub fn from_config(
        id: &str,
        cfg: &EngineConfig,
        custom_templates: &IndexMap<String, toml::Value>,
        transport: Arc<dyn HttpTransport>,
    ) -> Result<Self> {
        let template = resolve_template(&cfg.template, custom_templates)?;
        let params = template.resolve_params(&cfg.params)?;
        let name = cfg
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| template.name.clone());
        Ok(Self {
            id: id.to_string(),
            name,
            template,
            params,
            transport,
        })
    }

    pub fn from_template(
        id: &str,
        template: ProviderTemplate,
        configured_params: &IndexMap<String, toml::Value>,
        transport: Arc<dyn HttpTransport>,
    ) -> Result<Self> {
        let params = template.resolve_params(configured_params)?;
        Ok(Self {
            id: id.to_string(),
            name: template.name.clone(),
            template,
            params,
            transport,
        })
    }

    pub fn is_configured(&self) -> bool {
        self.params.is_configured()
    }

    pub fn missing_required(&self) -> &[String] {
        &self.params.missing_required
    }

    pub fn supports(&self, from: Option<&str>, to: &str) -> bool {
        self.template.allows_language(from, to)
    }

    pub fn translate(
        &self,
        input: &EngineInput<'_>,
        timeout: Duration,
    ) -> Result<ProcessedResponse> {
        if !self.is_configured() {
            return Err(Error::config(
                format!(
                    "引擎 {} 未配置，缺少必填参数：{}",
                    self.id,
                    self.missing_required().join(", ")
                ),
                format!(
                    "Engine {} is not configured; missing required parameters: {}",
                    self.id,
                    self.missing_required().join(", ")
                ),
            ));
        }
        let request = self.template.build_request(&self.params, input)?;
        let response = self.transport.send(&request, timeout)?;
        self.template.process_response(&response)
    }
}

pub struct EngineRegistry {
    engines: Vec<ProviderEngine>,
}

impl EngineRegistry {
    pub fn from_config(config: &Config, transport: Arc<dyn HttpTransport>) -> Result<Self> {
        let mut engines = Vec::new();
        for (id, cfg) in &config.engines {
            let engine =
                ProviderEngine::from_config(id, cfg, &config.templates, transport.clone())?;
            engines.push(engine);
        }
        // MyMemory 免注册始终可用；没有显式配置时追加在列表末尾。
        if !config.engines.contains_key("mymemory") {
            let template = resolve_template("mymemory", &config.templates)?;
            let params = template.resolve_params(&IndexMap::new())?;
            engines.push(ProviderEngine {
                id: "mymemory".to_string(),
                name: template.name.clone(),
                template,
                params,
                transport,
            });
        }
        Ok(Self { engines })
    }

    pub fn default_transport() -> Arc<dyn HttpTransport> {
        Arc::new(UreqTransport)
    }

    pub fn engines(&self) -> &[ProviderEngine] {
        &self.engines
    }

    pub fn get(&self, id: &str) -> Option<&ProviderEngine> {
        self.engines.iter().find(|e| e.id == id)
    }

    pub fn configured_engines(&self) -> impl Iterator<Item = &ProviderEngine> {
        self.engines.iter().filter(|e| e.is_configured())
    }

    /// 选择要使用的引擎：
    /// 1. 请求显式指定的引擎（必须存在、已配置且支持该语向）；
    /// 2. 配置的默认引擎（同上）；
    /// 3. 按配置顺序第一个已配置且支持该语向的引擎（末尾始终有 MyMemory）。
    pub fn select(
        &self,
        requested_engine: Option<&str>,
        default_engine: Option<&str>,
        from: Option<&str>,
        to: &str,
    ) -> Result<&ProviderEngine> {
        if let Some(id) = requested_engine {
            let engine = self.get(id).ok_or_else(|| {
                Error::config(format!("未知引擎：{id}"), format!("Unknown engine: {id}"))
            })?;
            if !engine.is_configured() {
                return Err(Error::config(
                    format!(
                        "引擎 {} 未配置，缺少必填参数：{}",
                        id,
                        engine.missing_required().join(", ")
                    ),
                    format!(
                        "Engine {} is not configured; missing required parameters: {}",
                        id,
                        engine.missing_required().join(", ")
                    ),
                ));
            }
            if !engine.supports(from, to) {
                return Err(Error::unsupported(
                    format!(
                        "引擎 {} 不支持该语向（{} → {}）",
                        id,
                        from.unwrap_or("auto"),
                        to
                    ),
                    format!(
                        "Engine {} does not support language pair ({} → {})",
                        id,
                        from.unwrap_or("auto"),
                        to
                    ),
                ));
            }
            return Ok(engine);
        }
        if let Some(id) = default_engine {
            let engine = self.get(id).ok_or_else(|| {
                Error::config(
                    format!("默认引擎不存在：{id}"),
                    format!("Default engine does not exist: {id}"),
                )
            })?;
            if !engine.is_configured() {
                return Err(Error::config(
                    format!(
                        "默认引擎 {} 未配置，缺少必填参数：{}",
                        id,
                        engine.missing_required().join(", ")
                    ),
                    format!(
                        "Default engine {} is not configured; missing required parameters: {}",
                        id,
                        engine.missing_required().join(", ")
                    ),
                ));
            }
            if !engine.supports(from, to) {
                return Err(Error::unsupported(
                    format!(
                        "默认引擎 {} 不支持该语向（{} → {}）",
                        id,
                        from.unwrap_or("auto"),
                        to
                    ),
                    format!(
                        "Default engine {} does not support language pair ({} → {})",
                        id,
                        from.unwrap_or("auto"),
                        to
                    ),
                ));
            }
            return Ok(engine);
        }
        if let Some(engine) = self
            .engines
            .iter()
            .find(|e| e.is_configured() && e.supports(from, to))
        {
            return Ok(engine);
        }
        // 理论上 MyMemory 始终可用；这里兜底处理模板被覆盖且限制语种的情况。
        if let Some(engine) = self.engines.iter().find(|e| e.supports(from, to)) {
            if engine.is_configured() {
                return Ok(engine);
            }
            return Err(Error::config(
                format!(
                    "引擎 {} 未配置，缺少必填参数：{}",
                    engine.id,
                    engine.missing_required().join(", ")
                ),
                format!(
                    "Engine {} is not configured; missing required parameters: {}",
                    engine.id,
                    engine.missing_required().join(", ")
                ),
            ));
        }
        Err(Error::unsupported(
            format!(
                "没有可用的引擎支持语向（{} → {}）",
                from.unwrap_or("auto"),
                to
            ),
            format!(
                "No available engine supports language pair ({} → {})",
                from.unwrap_or("auto"),
                to
            ),
        ))
    }
}
