//! transgo GUI 入口：参数解析、配置加载、字体与平台句柄初始化。
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod i18n;
mod icons;
mod platform;
mod settings;
mod theme;
mod ui;

use eframe::egui;
use transgo_core::config::Config;

use app::{clipboard_get, default_launch_at_startup, TransgoApp};
use platform::AppMessage;

fn load_config_for_gui() -> (Config, Option<String>) {
    match Config::load() {
        Ok(cfg) => (cfg, None),
        Err(err) => (Config::default(), Some(err.to_string())),
    }
}

fn main() -> eframe::Result {
    let (config, config_error) = load_config_for_gui();
    let args: Vec<String> = std::env::args().collect();
    let clip = args.iter().any(|a| a == "--clip");
    // 托盘启动仅 Windows 支持；Linux 下忽略 --tray，避免留下不可见进程。
    let tray_start = cfg!(windows) && args.iter().any(|a| a == "--tray");

    // 先尝试把消息交给已有实例；成功则本进程直接退出。
    let forward_msg = if clip {
        clipboard_get()
            .map(AppMessage::Translate)
            .unwrap_or(AppMessage::Show)
    } else {
        AppMessage::Show
    };
    if platform::try_forward_existing(&forward_msg) {
        return Ok(());
    }

    let initial_message = if tray_start {
        None
    } else if clip {
        Some(forward_msg)
    } else {
        Some(AppMessage::Show)
    };

    let hotkeys = config.effective_hotkeys();
    let autostart = config.launch_at_startup_or(default_launch_at_startup());
    let platform = match platform::start(tray_start, &hotkeys, autostart) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("transgo-gui: {err}");
            std::process::exit(2);
        }
    };

    let win = config.effective_window();
    let initial_visible = !tray_start;
    let window_icon = egui::IconData {
        rgba: include_bytes!("../assets/transgo-icon-128.rgba").to_vec(),
        width: 128,
        height: 128,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([win.width as f32, win.height as f32])
            .with_min_inner_size([340.0, 480.0])
            .with_title("transgo")
            .with_icon(window_icon)
            .with_app_id("transgo")
            .with_window_level(if win.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            })
            .with_visible(initial_visible),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "transgo",
        options,
        Box::new(move |cc| {
            Ok(Box::new(TransgoApp::new(
                cc,
                config,
                config_error,
                platform,
                initial_message,
                initial_visible,
            )))
        }),
    )
}
