//! 翻译请求与结果类型。

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub text: String,
    /// 源语种中性代码；`None` / `"auto"` 表示自动检测。
    pub from: Option<String>,
    /// 目标语种中性代码；`None` / `"auto"` 表示自动档。
    pub to: Option<String>,
    /// 翻译指令（仅支持指令的引擎生效）。
    pub instruction: Option<String>,
    /// 指定引擎实例 id；`None` 使用默认引擎。
    pub engine: Option<String>,
}

impl Request {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            from: None,
            to: None,
            instruction: None,
            engine: None,
        }
    }

    pub fn with_from(mut self, from: impl Into<String>) -> Self {
        self.from = Some(from.into());
        self
    }

    pub fn with_to(mut self, to: impl Into<String>) -> Self {
        self.to = Some(to.into());
        self
    }

    pub fn with_instruction(mut self, instruction: impl Into<String>) -> Self {
        self.instruction = Some(instruction.into());
        self
    }

    pub fn with_engine(mut self, engine: impl Into<String>) -> Self {
        self.engine = Some(engine.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Translation {
    pub text: String,
    /// 实际使用的引擎实例 id。
    pub engine: String,
    /// 源语中性代码（优先引擎返回值，否则本地类别回退；第三语言/未知为 None）。
    pub from: Option<String>,
    /// 实际目标语中性代码。
    pub to: String,
    /// 请求耗时（毫秒）。
    pub elapsed_ms: f64,
    /// 备选译文（已清理、去重、去除与主译文相同项）。
    pub alternatives: Vec<String>,
}
