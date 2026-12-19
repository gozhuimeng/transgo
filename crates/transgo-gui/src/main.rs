//! transgo GUI（M1 技术验证最小骨架）。
//!
//! 验证目标：egui/eframe + Glow 在三端的最低启动路径，以及"只读单个字体文件、
//! 不扫描系统字体"策略的冷启动耗时。正式界面在后续里程碑按原型实现。

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::sync::Arc;
use std::time::Instant;

use eframe::egui;

const LINUX_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
];

const WINDOWS_FONT_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\msyh.ttc",
    r"C:\Windows\Fonts\msyh.ttf",
    r"C:\Windows\Fonts\simhei.ttf",
];

struct BenchApp {
    start: Instant,
    bench: bool,
    frames: u32,
    font_source: String,
    font_load_ms: f64,
    source_text: String,
    target_text: String,
    first_ui_ms: Option<f64>,
}

impl BenchApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        start: Instant,
        bench: bool,
        font_path_override: Option<String>,
        clip: bool,
    ) -> Self {
        let (font_source, font_load_ms) = match font_path_override.as_deref() {
            Some("none") => ("none".to_string(), 0.0),
            Some(path) => match load_cjk_font(&cc.egui_ctx, path) {
                Ok(ms) => (path.to_string(), ms),
                Err(err) => (format!("failed:{err}"), 0.0),
            },
            None => {
                let candidates: &[&str] = if cfg!(windows) {
                    WINDOWS_FONT_CANDIDATES
                } else {
                    LINUX_FONT_CANDIDATES
                };
                let mut loaded = None;
                for path in candidates {
                    if let Ok(ms) = load_cjk_font(&cc.egui_ctx, path) {
                        loaded = Some((path.to_string(), ms));
                        break;
                    }
                }
                loaded.unwrap_or_else(|| ("none".to_string(), 0.0))
            }
        };

        let source_text = if clip {
            "Actions speak louder than words".to_string()
        } else {
            "知识就是力量".to_string()
        };
        let target_text = if clip {
            "事实胜于雄辩。".to_string()
        } else {
            "Knowledge is power.".to_string()
        };

        Self {
            start,
            bench,
            frames: 0,
            font_source,
            font_load_ms,
            source_text,
            target_text,
            first_ui_ms: None,
        }
    }
}

fn emit_metric(line: &str) {
    #[cfg(not(windows))]
    eprintln!("{line}");
    #[cfg(windows)]
    {
        use std::io::Write as _;
        let path = std::env::var_os("TRANSGO_M1_METRICS")
            .unwrap_or_else(|| std::ffi::OsString::from("transgo-m1-metrics.txt"));
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn load_cjk_font(ctx: &egui::Context, path: &str) -> Result<f64, String> {
    let t0 = Instant::now();
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut font = egui::FontData::from_owned(bytes);
    font.index = 0;

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("cjk".to_string(), Arc::new(font));
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("cjk".to_string());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push("cjk".to_string());
    ctx.set_fonts(fonts);
    Ok(t0.elapsed().as_secs_f64() * 1000.0)
}

impl eframe::App for BenchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frames += 1;
        let elapsed_ms = self.start.elapsed().as_secs_f64() * 1000.0;
        if self.frames == 1 {
            self.first_ui_ms = Some(elapsed_ms);
            if self.bench {
                emit_metric(&format!(
                    "M1_GUI first_ui_ms={:.2} font_load_ms={:.2} font_source={}",
                    elapsed_ms, self.font_load_ms, self.font_source
                ));
            }
        }
        if self.bench && self.frames == 2 {
            emit_metric(&format!(
                "M1_GUI second_ui_ms={:.2} first_ui_ms={:.2}",
                elapsed_ms,
                self.first_ui_ms.unwrap_or(0.0)
            ));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.bench {
            ui.ctx().request_repaint();
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("transgo");
            ui.label("M1 技术验证：GUI 冷启动 / 单字体文件加载");
            ui.add_space(12.0);
            ui.label("原文");
            ui.text_edit_multiline(&mut self.source_text);
            ui.add_space(8.0);
            ui.label("译文");
            ui.label(&self.target_text);
            ui.add_space(12.0);
            ui.label(format!("字体来源：{}", self.font_source));
            if let Some(ms) = self.first_ui_ms {
                if self.bench {
                    ui.label(format!("首帧耗时：{ms:.2} ms"));
                }
            }
        });
    }
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn main() -> eframe::Result {
    let start = Instant::now();
    let args: Vec<String> = std::env::args().collect();
    let bench = std::env::var_os("TRANSGO_M1_BENCH").is_some();
    let clip = args.iter().any(|a| a == "--clip");
    let font_path_override = std::env::var("TRANSGO_M1_FONT")
        .ok()
        .or_else(|| arg_value(&args, "--font"));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 800.0])
            .with_title("transgo"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "transgo",
        options,
        Box::new(move |cc| {
            Ok(Box::new(BenchApp::new(
                cc,
                start,
                bench,
                font_path_override.clone(),
                clip,
            )))
        }),
    )
}
