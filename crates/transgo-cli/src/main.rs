//! transgo 命令行入口（M1 技术验证最小骨架）。
//!
//! 当前仅验证 CLI 快路径启动开销与 `gui` 启动独立 GUI 可执行文件的约定；
//! 翻译、配置、引擎等命令在后续里程碑实现。

use std::process::{Command, ExitCode};

use clap::{Parser, Subcommand};
use transgo_core::VERSION;

#[derive(Parser)]
#[command(
    name = "transgo",
    version = VERSION,
    about = "轻量快速的跨平台翻译工具（M1 启动验证骨架）",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// 打开图形界面（启动同目录的 transgo-gui）
    Gui {
        /// 启动时读取剪贴板并预填、立即翻译
        #[arg(long)]
        clip: bool,
    },
    /// 打印版本信息（本地快路径测试用）
    Version,
}

fn gui_binary_name() -> &'static str {
    if cfg!(windows) {
        "transgo-gui.exe"
    } else {
        "transgo-gui"
    }
}

fn launch_gui(clip: bool) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|e| format!("无法定位当前程序路径：{e}"))?;
    let gui = current.with_file_name(gui_binary_name());
    if !gui.exists() {
        return Err(format!(
            "未找到 GUI 可执行文件：{}（开发阶段请先构建 transgo-gui）",
            gui.display()
        ));
    }
    let mut cmd = Command::new(&gui);
    if clip {
        cmd.arg("--clip");
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("启动 GUI 失败：{e}"))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Commands::Gui { clip }) => launch_gui(clip),
        Some(Commands::Version) | None => {
            println!("transgo {VERSION}");
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("transgo: {msg}");
            ExitCode::from(2)
        }
    }
}
